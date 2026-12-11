// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! A fake cloud: an in-memory provider, a fake rented machine, and a fake Vast.ai HTTP
//! server on this computer.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use serde_json::{Value, json};

use super::{FakeSystem, locked, speech};
use crate::audio::write_wav;
use crate::error::{Error, Result};
use crate::ssh::{RemoteShell, ShellProvider, Target};
use crate::store::{copy_tree, list_files, read_json, sha256_file, write_json};
use crate::vast::{CloudApi, CreateSpec, Instance, Offer, OfferFilter};

pub fn offer(id: u64, price_per_hour: f64) -> Offer {
    Offer {
        id,
        gpu_name: "RTX 3090".into(),
        gpu_ram_gb: 24.0,
        price_per_hour,
        location: "IT".into(),
    }
}

#[derive(Default)]
struct CloudState {
    instances: Vec<Instance>,
    next_id: u64,
    created: usize,
    destroyed: usize,
    onstart: String,
    keys: Vec<String>,
    refuse_destroy: bool,
    lose_create_answer: bool,
    never_ready: Option<Arc<AtomicU64>>,
    offers: Option<Vec<Offer>>,
    filters: Vec<OfferFilter>,
}

#[derive(Default)]
pub struct FakeCloud {
    state: Mutex<CloudState>,
}

impl FakeCloud {
    pub fn running(&self) -> Vec<Instance> {
        locked(&self.state).instances.clone()
    }
    pub fn created(&self) -> usize {
        locked(&self.state).created
    }
    pub fn destroyed(&self) -> usize {
        locked(&self.state).destroyed
    }
    pub fn last_onstart(&self) -> String {
        locked(&self.state).onstart.clone()
    }
    pub fn refuse_destroy(&self, refuse: bool) {
        locked(&self.state).refuse_destroy = refuse;
    }
    pub fn lose_create_answer(&self) {
        locked(&self.state).lose_create_answer = true;
    }
    /// Instances stay "loading" and each look at them takes ten minutes.
    pub fn never_ready(&self, system: &FakeSystem) {
        locked(&self.state).never_ready = Some(system.clock.clone());
    }
    pub fn set_offers(&self, offers: Vec<Offer>) {
        locked(&self.state).offers = Some(offers);
    }
    pub fn last_filter(&self) -> OfferFilter {
        *locked(&self.state).filters.last().unwrap()
    }
    pub fn remember_key(&self, key: &str) {
        locked(&self.state).keys.push(key.to_string());
    }
    pub fn add_instance(&self, label: &str) -> u64 {
        let mut state = locked(&self.state);
        state.next_id += 1;
        let id = state.next_id;
        state.instances.push(Instance {
            id,
            label: label.to_string(),
            status: "running".into(),
            ssh_host: Some("fake.host".into()),
            ssh_port: Some(2222),
            price_per_hour: 0.4,
        });
        id
    }
}

impl CloudApi for Arc<FakeCloud> {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        self.as_ref().search_offers(filter)
    }
    fn create_instance(&self, offer: u64, spec: &CreateSpec) -> Result<u64> {
        self.as_ref().create_instance(offer, spec)
    }
    fn list_instances(&self) -> Result<Vec<Instance>> {
        self.as_ref().list_instances()
    }
    fn destroy_instance(&self, id: u64) -> Result<()> {
        self.as_ref().destroy_instance(id)
    }
    fn credit(&self) -> Result<f64> {
        self.as_ref().credit()
    }
}

impl CloudApi for FakeCloud {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let mut state = locked(&self.state);
        state.filters.push(*filter);
        let offers = state
            .offers
            .clone()
            .unwrap_or_else(|| vec![offer(11, 0.5), offer(10, 0.4)]);
        Ok(offers
            .into_iter()
            .filter(|o| o.price_per_hour <= filter.max_price_per_hour)
            .collect())
    }
    fn create_instance(&self, _offer: u64, spec: &CreateSpec) -> Result<u64> {
        let id = self.add_instance(&spec.label);
        let mut state = locked(&self.state);
        state.created += 1;
        state.onstart = spec.onstart.clone();
        if state.lose_create_answer {
            return Err(Error::Cloud("connection lost".into()));
        }
        Ok(id)
    }
    fn list_instances(&self) -> Result<Vec<Instance>> {
        let state = locked(&self.state);
        let mut list = state.instances.clone();
        if let Some(clock) = &state.never_ready {
            clock.fetch_add(600, Ordering::SeqCst);
            for instance in &mut list {
                instance.status = "loading".into();
            }
        }
        Ok(list)
    }
    fn destroy_instance(&self, id: u64) -> Result<()> {
        let mut state = locked(&self.state);
        if state.refuse_destroy {
            return Err(Error::Cloud("the service is down".into()));
        }
        let before = state.instances.len();
        state.instances.retain(|i| i.id != id);
        state.destroyed += before - state.instances.len();
        Ok(())
    }
    fn credit(&self) -> Result<f64> {
        Ok(7.25)
    }
}

/// What the fake rented machine does.
#[derive(Clone)]
pub struct RemoteBehaviour {
    pub checkpoints: usize,
    pub error: Option<String>,
    pub corrupt_checksum: bool,
    pub fail_upload: bool,
    pub fail_download: bool,
    /// Lines of a rendering that never come back.
    pub skip_clips: usize,
    pub misreads: Vec<String>,
}

impl Default for RemoteBehaviour {
    fn default() -> Self {
        RemoteBehaviour {
            checkpoints: 1,
            error: None,
            corrupt_checksum: false,
            fail_upload: false,
            fail_download: false,
            skip_clips: 0,
            misreads: Vec::new(),
        }
    }
}

#[derive(Default)]
struct Remote {
    behaviour: RemoteBehaviour,
    uploaded: Vec<String>,
    json: HashMap<String, Value>,
}

/// A rented machine simulated in a local folder.
#[derive(Clone)]
pub struct FakeShells {
    root: PathBuf,
    remote: Arc<Mutex<Remote>>,
}

impl FakeShells {
    pub fn new(root: &Path) -> Self {
        FakeShells {
            root: root.to_path_buf(),
            remote: Arc::default(),
        }
    }
    pub fn set(&self, behaviour: RemoteBehaviour) {
        locked(&self.remote).behaviour = behaviour;
    }
    pub fn uploaded_files(&self) -> Vec<String> {
        locked(&self.remote).uploaded.clone()
    }
    pub fn uploaded_json(&self, name: &str) -> Value {
        locked(&self.remote).json[name].clone()
    }
    fn local(&self, remote: &str) -> PathBuf {
        self.root.join(remote.trim_start_matches('/'))
    }

    /// What `remote/run.sh` would do.
    fn run_job(&self) -> Result<()> {
        let behaviour = locked(&self.remote).behaviour.clone();
        let job_dir = self.local("/workspace/job");
        let job: Value = read_json(&job_dir.join("job.json"))?;
        let out = job_dir.join("out");
        std::fs::create_dir_all(&out)?;
        if job["mode"] == "train" {
            let results = out.join("results");
            let mut checkpoints = Vec::new();
            for i in 0..behaviour.checkpoints {
                let name = format!("checkpoint-epoch-{i}");
                let weights = results.join(&name).join("model.safetensors");
                std::fs::create_dir_all(results.join(&name))?;
                std::fs::write(&weights, format!("weights {i}"))?;
                let sha256 = if behaviour.corrupt_checksum {
                    "0".repeat(64)
                } else {
                    sha256_file(&weights)?
                };
                let sample = format!("samples/{name}-0.wav");
                write_wav(&results.join(&sample), &speech(0.5, 0.3, 24_000), 16)?;
                checkpoints.push(json!({
                    "name": name,
                    "files": [{"path": "model.safetensors", "sha256": sha256}],
                    "samples": [sample],
                }));
            }
            std::fs::create_dir_all(&results)?;
            write_json(
                &results.join("results.json"),
                &json!({"checkpoints": checkpoints}),
            )?;
        } else {
            std::fs::create_dir_all(out.join("clips"))?;
            let lines = job["lines"].as_array().cloned().unwrap_or_default();
            let keep = lines.len().saturating_sub(behaviour.skip_clips);
            for line in &lines[..keep] {
                let key = line["key"].as_str().unwrap_or_default();
                let path = out.join("clips").join(format!("{key}.wav"));
                write_wav(&path, &speech(2.5, 0.3, 24_000), 16)?;
            }
        }
        write_json(
            &out.join("status.json"),
            &json!({
                "stage": "finished", "progress": 1.0, "done": behaviour.error.is_none(),
                "error": behaviour.error, "misreads": behaviour.misreads,
            }),
        )
    }
}

impl RemoteShell for FakeShells {
    fn run(&self, command: &str) -> Result<String> {
        if command.contains("nohup bash run.sh") {
            self.run_job()?;
        } else if command.starts_with("cat ") {
            let status = self.local("/workspace/job/out/status.json");
            return Ok(std::fs::read_to_string(status).unwrap_or_default());
        } else if command.contains("rm -rf /workspace/job") {
            let _ = std::fs::remove_dir_all(self.local("/workspace/job"));
        } else if command.starts_with("tail ") {
            return Ok("last line of the remote log".into());
        }
        Ok(String::new())
    }

    fn upload(&self, local: &Path, remote: &str) -> Result<()> {
        let mut state = locked(&self.remote);
        if state.behaviour.fail_upload {
            return Err(Error::Cloud("scp failed: connection reset".into()));
        }
        state.uploaded = list_files(local)?;
        state.json.clear();
        if let Ok(job) = read_json::<Value>(&local.join("job.json")) {
            state.json.insert("job.json".into(), job);
        }
        copy_tree(local, &self.local(remote))
    }

    fn download(&self, remote: &str, local: &Path) -> Result<()> {
        if locked(&self.remote).behaviour.fail_download {
            return Err(Error::Cloud("scp failed: connection reset".into()));
        }
        let source = self.local(remote);
        let name = source.file_name().unwrap_or_default();
        copy_tree(&source, &local.join(name))
    }
}

impl ShellProvider for FakeShells {
    fn create_key(&self, folder: &Path) -> Result<(PathBuf, String)> {
        std::fs::create_dir_all(folder)?;
        Ok((
            folder.join("id_ed25519"),
            "ssh-ed25519 AAAAtest voice-podcast".into(),
        ))
    }
    fn connect(&self, _target: Target) -> Box<dyn RemoteShell> {
        Box::new(self.clone())
    }
}

#[derive(Default)]
struct ServerState {
    instances: Vec<(u64, String)>,
    next_id: u64,
    log: Vec<(String, Value)>,
    fail: Option<(usize, u16)>,
}

type Shared = Arc<Mutex<ServerState>>;

/// A stand-in for console.vast.ai listening on 127.0.0.1. The accepted key is
/// `good-key`.
pub struct FakeVastServer {
    pub url: String,
    state: Shared,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

async fn answer(
    State(state): State<Shared>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut state = locked(&state);
    let path = uri.path().to_string();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    state.log.push((path.clone(), body.clone()));
    let auth = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_string();
    if let Some((left, status)) = state.fail
        && left > 0
    {
        state.fail = Some((left - 1, status));
        let status = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        // A careless server that echoes the credentials back.
        return (status, format!("failure for {auth}")).into_response();
    }
    if auth != "Bearer good-key" {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let gpu = |id: u64, ram: u32, price: f64| json!({"id": id, "gpu_name": "RTX 3090", "gpu_ram": ram, "dph_total": price});
    let reply = match (method.as_str(), path.as_str()) {
        ("POST", "/api/v0/bundles/") => {
            let mut unverified = gpu(14, 24_564, 0.1);
            unverified["verification"] = json!("unverified");
            json!({"offers": [
                gpu(10, 24_564, 0.5), gpu(11, 24_564, 0.4), gpu(12, 24_564, 0.9),
                gpu(13, 12_288, 0.2), unverified,
            ]})
        }
        ("PUT", p) if p.starts_with("/api/v0/asks/") => {
            state.next_id += 1;
            let id = state.next_id;
            let label = body["label"].as_str().unwrap_or_default().to_string();
            state.instances.push((id, label));
            json!({"success": true, "new_contract": id})
        }
        ("GET", "/api/v1/instances/") => {
            // One instance per page.
            let page: usize = uri
                .query()
                .and_then(|q| q.strip_prefix("after_token="))
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            let items: Vec<Value> = state
                .instances
                .iter()
                .skip(page)
                .take(1)
                .map(|(id, label)| {
                    json!({"id": id, "label": label, "actual_status": "running",
                           "ssh_host": "ssh.example", "ssh_port": 2222, "dph_total": 0.4})
                })
                .collect();
            let next = (page + 1 < state.instances.len()).then(|| (page + 1).to_string());
            json!({"instances": items, "next_token": next})
        }
        ("DELETE", p) if p.starts_with("/api/v0/instances/") => {
            let id: u64 = p
                .trim_start_matches("/api/v0/instances/")
                .trim_end_matches('/')
                .parse()
                .unwrap_or(0);
            let before = state.instances.len();
            state.instances.retain(|(i, _)| *i != id);
            if state.instances.len() == before {
                return StatusCode::NOT_FOUND.into_response();
            }
            json!({"success": true})
        }
        ("GET", "/api/v0/users/current/") => json!({"credit": 12.5}),
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    Json(reply).into_response()
}

impl FakeVastServer {
    pub fn start() -> Self {
        let state = Shared::default();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let router = Router::new().fallback(answer).with_state(state.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let listener = tokio::net::TcpListener::from_std(listener).unwrap();
                tokio::select! {
                    _ = axum::serve(listener, router) => {}
                    _ = stopped => {}
                }
            });
        });
        FakeVastServer {
            url,
            state,
            stop: Some(stop),
        }
    }

    pub fn instances(&self) -> Vec<(u64, String)> {
        locked(&self.state).instances.clone()
    }

    /// The next `n` requests answer with `status`.
    pub fn fail_next(&self, n: usize, status: u16) {
        locked(&self.state).fail = Some((n, status));
    }

    pub fn requests(&self, prefix: &str) -> usize {
        locked(&self.state)
            .log
            .iter()
            .filter(|(p, _)| p.starts_with(prefix))
            .count()
    }

    pub fn last_body(&self, path: &str) -> Value {
        locked(&self.state)
            .log
            .iter()
            .rev()
            .find(|(p, _)| p == path)
            .map(|(_, b)| b.clone())
            .unwrap_or(Value::Null)
    }
}

impl Drop for FakeVastServer {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
    }
}
