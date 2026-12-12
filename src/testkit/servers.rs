// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Stand-ins for GPU.ai, Packet.ai and RunPod on 127.0.0.1, so that no test reaches a
//! real provider or spends money (REQ-115). A small HTTP server written on the standard
//! library, and one fake per provider that keeps its state in memory and answers the
//! few calls the adapters make. The accepted key is `good-key`.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::locked;

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    /// The path with its query.
    pub path: String,
    pub headers: Vec<(String, String)>,
    pub body: Value,
}

impl Request {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub struct Reply {
    pub status: u16,
    pub body: Value,
    /// Sent as `Retry-After`.
    pub retry_after: Option<u64>,
}

/// An answer 429: slow down, try again in `seconds`.
pub fn throttled(seconds: u64) -> Reply {
    Reply {
        status: 429,
        body: Value::Null,
        retry_after: Some(seconds),
    }
}

pub fn ok(body: Value) -> Reply {
    Reply {
        status: 200,
        body,
        retry_after: None,
    }
}

pub fn status(status: u16) -> Reply {
    Reply {
        status,
        body: Value::Null,
        retry_after: None,
    }
}

type Log = Arc<Mutex<Vec<Request>>>;

pub struct FakeServer {
    pub url: String,
    log: Log,
    stop: Arc<AtomicBool>,
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut reader = BufReader::new(stream.try_clone().ok()?);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let (method, path) = (parts.next()?.to_string(), parts.next()?.to_string());
    let mut headers = Vec::new();
    let mut length = 0usize;
    loop {
        let mut header = String::new();
        reader.read_line(&mut header).ok()?;
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        if name.eq_ignore_ascii_case("content-length") {
            length = value.trim().parse().ok()?;
        }
        headers.push((name.trim().to_string(), value.trim().to_string()));
    }
    // A test never sends more than this.
    let mut body = vec![0u8; length.min(1 << 20)];
    reader.read_exact(&mut body).ok()?;
    Some(Request {
        method,
        path,
        headers,
        body: serde_json::from_slice(&body).unwrap_or(Value::Null),
    })
}

impl FakeServer {
    pub fn start(mut handler: impl FnMut(&Request) -> Reply + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (log, stop) = (Log::default(), Arc::new(AtomicBool::new(false)));
        let (seen, stopped) = (log.clone(), stop.clone());
        std::thread::spawn(move || {
            while !stopped.load(Ordering::SeqCst) {
                let Ok((mut stream, _)) = listener.accept() else {
                    std::thread::sleep(Duration::from_millis(2));
                    continue;
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Duration::from_secs(5))).ok();
                let Some(request) = read_request(&mut stream) else {
                    continue;
                };
                locked(&seen).push(request.clone());
                let reply = handler(&request);
                let body = if reply.body.is_null() {
                    String::new()
                } else {
                    reply.body.to_string()
                };
                let extra = reply
                    .retry_after
                    .map_or(String::new(), |s| format!("Retry-After: {s}\r\n"));
                let _ = write!(
                    stream,
                    "HTTP/1.1 {} X\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    reply.status,
                    body.len()
                );
            }
        });
        FakeServer { url, log, stop }
    }

    /// Every request received, oldest first.
    pub fn requests(&self) -> Vec<Request> {
        locked(&self.log).clone()
    }

    pub fn count(&self, method: &str, prefix: &str) -> usize {
        self.requests()
            .iter()
            .filter(|r| r.method == method && r.path.starts_with(prefix))
            .count()
    }

    pub fn last(&self, method: &str, prefix: &str) -> Option<Request> {
        self.requests()
            .into_iter()
            .rev()
            .find(|r| r.method == method && r.path.starts_with(prefix))
    }
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

fn authorised(request: &Request) -> bool {
    request.header("authorization") == Some("Bearer good-key")
}

/// The numbers of a fake provider: what was created, and what is left.
#[derive(Default)]
pub struct Shop {
    /// `(id, name, status)`.
    pub machines: Vec<(String, String, String)>,
    /// `(id, name)`.
    pub keys: Vec<(String, String)>,
    pub next: u64,
    /// The next create answers with this status.
    pub fail_create: Option<u16>,
}

pub type SharedShop = Arc<Mutex<Shop>>;

fn id_of(path: &str) -> &str {
    path.split('?')
        .next()
        .unwrap_or(path)
        .rsplit('/')
        .next()
        .unwrap_or_default()
}

/// A stand-in for GPU.ai.
pub fn gpuai() -> (FakeServer, SharedShop) {
    let shop = SharedShop::default();
    let state = shop.clone();
    let server = FakeServer::start(move |r| {
        if !authorised(r) {
            return status(401);
        }
        let mut shop = locked(&state);
        let path = r.path.split('?').next().unwrap_or_default().to_string();
        match (r.method.as_str(), path.as_str()) {
            ("GET", "/pricing") => ok(json!({"offerings": [
                {"offering_id": "off-1", "gpu_type": "RTX 4090", "gpu_count": 1, "region": "eu-1",
                 "tier": "on_demand", "price_per_hour": 0.5, "available": true, "ram_gb": 64,
                 "disk_price_per_gb_hour": 0.0001},
                {"offering_id": "off-2", "gpu_type": "RTX 4090", "gpu_count": 1, "region": "us-1",
                 "tier": "on_demand", "price_per_hour": 0.4, "available": false, "ram_gb": 64},
                {"offering_id": "off-3", "gpu_type": "H100", "gpu_count": 1, "region": "us-2",
                 "tier": "on_demand", "price_per_hour": 3.0, "available": true, "ram_gb": 256},
                {"offering_id": "off-4", "gpu_type": "RTX 3060", "gpu_count": 1, "region": "us-2",
                 "tier": "on_demand", "price_per_hour": 0.1, "available": true, "ram_gb": 32},
                {"offering_id": "off-5", "gpu_type": "RTX 4090", "gpu_count": 8, "region": "us-3",
                 "tier": "on_demand", "price_per_hour": 4.0, "available": true, "ram_gb": 32},
            ]})),
            ("GET", "/gpu-types") => ok(json!({"gpu_types": [
                {"gpu_type": "RTX 4090", "vram_gb": 24}, {"gpu_type": "H100", "vram_gb": 80},
                {"gpu_type": "RTX 3060", "vram_gb": 12},
            ]})),
            ("POST", "/ssh-keys") => {
                shop.next += 1;
                let id = format!("key-{}", shop.next);
                let name = r.body["name"].as_str().unwrap_or_default().to_string();
                shop.keys.push((id.clone(), name));
                ok(json!({"id": id}))
            }
            ("GET", "/ssh-keys") => ok(json!({"ssh_keys": shop.keys.iter()
                .map(|(id, name)| json!({"id": id, "name": name})).collect::<Vec<_>>()})),
            ("DELETE", p) if p.starts_with("/ssh-keys/") => {
                let id = id_of(p).to_string();
                shop.keys.retain(|(k, _)| *k != id);
                status(204)
            }
            ("POST", "/instances") => {
                if let Some(code) = shop.fail_create.take() {
                    return status(code);
                }
                shop.next += 1;
                let id = format!("inst-{}", shop.next);
                let name = r.body["name"].as_str().unwrap_or_default().to_string();
                shop.machines.push((id.clone(), name, "running".into()));
                Reply {
                    status: 202,
                    body: json!({"id": id}),
                    retry_after: None,
                }
            }
            ("GET", "/instances") => ok(
                json!({"instances": shop.machines.iter().map(|(id, name, st)| json!({
                "id": id, "name": name, "status": st, "price_per_hour": 0.5,
                "connection": {"ssh_host": "gpu.example", "ssh_port": 2200},
            })).collect::<Vec<_>>()}),
            ),
            ("DELETE", p) if p.starts_with("/instances/") => {
                let id = id_of(p).to_string();
                for m in shop.machines.iter_mut().filter(|m| m.0 == id) {
                    m.2 = "terminated".into();
                }
                Reply {
                    status: 202,
                    body: Value::Null,
                    retry_after: None,
                }
            }
            ("GET", "/usage") => ok(json!({"buckets": [
                {"instance_id": "inst-1", "cost_cents": 150.0}, {"instance_id": "inst-1", "cost_cents": 100.0},
            ]})),
            _ => status(404),
        }
    });
    (server, shop)
}

/// A stand-in for RunPod.
pub fn runpod() -> (FakeServer, SharedShop) {
    let shop = SharedShop::default();
    let state = shop.clone();
    let server = FakeServer::start(move |r| {
        if !authorised(r) {
            return status(401);
        }
        let mut shop = locked(&state);
        let path = r.path.split('?').next().unwrap_or_default().to_string();
        match (r.method.as_str(), path.as_str()) {
            ("GET", "/catalog/gpus") => ok(json!({"gpus": [
                {"id": "NVIDIA GeForce RTX 4090", "name": "RTX 4090", "memory": 24, "minRam": 50,
                 "price": 0.69, "secure": true, "availability": true, "dataCenters": ["EU-RO-1", "US-GA-1"]},
                {"id": "NVIDIA A40", "name": "A40", "memory": 48, "price": 0.4, "secure": false,
                 "dataCenters": ["EU-RO-1"]},
                {"id": "NVIDIA L4", "name": "L4", "memory": 24, "price": 0.3, "secure": true,
                 "availability": false, "dataCenters": ["EU-RO-1"]},
            ]})),
            ("POST", "/pods") => {
                if let Some(code) = shop.fail_create.take() {
                    return status(code);
                }
                shop.next += 1;
                let id = format!("pod{}", shop.next);
                let name = r.body["name"].as_str().unwrap_or_default().to_string();
                shop.machines.push((id.clone(), name, "RUNNING".into()));
                Reply {
                    status: 201,
                    body: json!({"id": id}),
                    retry_after: None,
                }
            }
            ("GET", "/pods") => ok(
                json!({"pods": shop.machines.iter().map(|(id, name, st)| json!({
                "id": id, "name": name, "status": st, "cost": 0.69,
                "ssh": {"direct": {"host": "pod.example", "port": 22001}},
            })).collect::<Vec<_>>()}),
            ),
            ("DELETE", p) if p.starts_with("/pods/") => {
                let id = id_of(p).to_string();
                let before = shop.machines.len();
                shop.machines.retain(|m| m.0 != id);
                if before == shop.machines.len() {
                    status(404)
                } else {
                    status(204)
                }
            }
            ("GET", "/billing/pods") => ok(json!({"records": [
                {"podId": "pod1", "totalAmount": 0.75}, {"podId": "pod1", "totalAmount": 0.25},
            ]})),
            _ => status(404),
        }
    });
    (server, shop)
}

/// A stand-in for Packet.ai.
pub fn packetai() -> (FakeServer, SharedShop) {
    let shop = SharedShop::default();
    let state = shop.clone();
    let server = FakeServer::start(move |r| {
        if !authorised(r) {
            return status(401);
        }
        let mut shop = locked(&state);
        let path = r.path.split('?').next().unwrap_or_default().to_string();
        match (r.method.as_str(), path.as_str()) {
            ("GET", "/instances/launch-options") => ok(json!({
                "products": [
                    {"product_id": "rtx4090", "name": "RTX 4090", "gpu_memory_gb": 24, "price_per_hour": 0.45, "ram_gb": 64},
                    {"product_id": "b200", "name": "B200", "gpu_memory_gb": 180, "price_per_hour": 4.99},
                    {"product_id": "nopice", "name": "Mystery", "gpu_memory_gb": 24},
                ],
                "regions": [{"id": 7}],
            })),
            ("POST", "/instances") => {
                if let Some(code) = shop.fail_create.take() {
                    return status(code);
                }
                shop.next += 1;
                let id = format!("{}", 100 + shop.next);
                let name = r.body["name"].as_str().unwrap_or_default().to_string();
                shop.machines.push((id.clone(), name, "running".into()));
                ok(json!({"id": id}))
            }
            ("GET", "/instances") => ok(json!({"instances": shop.machines.iter()
                .map(|(id, name, st)| json!({"id": id, "name": name, "status": st, "price_per_hour": 0.45}))
                .collect::<Vec<_>>()})),
            ("GET", p) if p.ends_with("/connection") => {
                ok(json!({"host": "packet.example", "port": 2222}))
            }
            ("DELETE", p) if p.starts_with("/instances/") => {
                let id = id_of(p).to_string();
                shop.machines.retain(|m| m.0 != id);
                status(204)
            }
            _ => status(404),
        }
    });
    (server, shop)
}
