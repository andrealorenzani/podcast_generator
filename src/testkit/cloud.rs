// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! A fake cloud: an in-memory provider, a fake rented machine, and a fake Vast.ai HTTP
//! server on this computer.

use std::collections::HashMap;
use std::io::Write;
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
use crate::vast::{CHARGES_PATH, Charge, CloudApi, CreateSpec, Instance, Offer, OfferFilter};

pub fn offer(id: u64, price_per_hour: f64) -> Offer {
    Offer {
        provider: crate::providers::ProviderKind::Vast,
        id,
        gpu_name: "RTX 3090".into(),
        gpu_ram_gb: 24.0,
        cpu_ram_gb: 64.0,
        disk_gb: 500.0,
        reliability: 0.99,
        location: "IT".into(),
        price_per_hour,
        storage_per_gb_month: 0.15,
        download_per_gb: 0.002,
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
    charges: Vec<Charge>,
    search_delay: std::time::Duration,
    failing: Vec<crate::providers::ProviderKind>,
    searches: usize,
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
    /// Every search of offers takes this long.
    pub fn set_search_delay(&self, delay: std::time::Duration) {
        locked(&self.state).search_delay = delay;
    }
    /// The searches of this provider fail.
    pub fn fail_search_of(&self, kind: crate::providers::ProviderKind) {
        locked(&self.state).failing.push(kind);
    }
    /// How many searches of offers were made.
    pub fn searches(&self) -> usize {
        locked(&self.state).searches
    }
    pub fn last_filter(&self) -> OfferFilter {
        locked(&self.state).filters.last().unwrap().clone()
    }
    /// What the provider says it billed.
    pub fn bill(&self, instance: u64, usd: f64) {
        locked(&self.state).charges.push(Charge { instance, usd });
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
            started: None,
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
    fn charges(&self, since: u64) -> Result<Vec<Charge>> {
        self.as_ref().charges(since)
    }
    fn credit(&self) -> Result<f64> {
        self.as_ref().credit()
    }
}

impl CloudApi for FakeCloud {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        let delay = locked(&self.state).search_delay;
        std::thread::sleep(delay);
        let mut state = locked(&self.state);
        state.searches += 1;
        state.filters.push(filter.clone());
        let offers = state
            .offers
            .clone()
            .unwrap_or_else(|| vec![offer(11, 0.5), offer(10, 0.4)]);
        Ok(offers
            .into_iter()
            .filter(|o| o.price_per_hour <= filter.max_price_per_hour)
            .filter(|o| filter.gpu_name.as_ref().is_none_or(|n| &o.gpu_name == n))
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
    fn charges(&self, _since: u64) -> Result<Vec<Charge>> {
        Ok(locked(&self.state).charges.clone())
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
    /// This many uploads arrive with a damaged file.
    pub damaged_uploads: usize,
    /// This many downloads stop half way.
    pub cut_downloads: usize,
    /// This many downloads arrive with wrong bytes.
    pub damaged_downloads: usize,
    /// How many seconds ago the job ended, as the machine tells it.
    pub ready_age: u64,
    /// The job keeps running until [`FakeShells::finish_job`].
    pub stall: bool,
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
            damaged_uploads: 0,
            cut_downloads: 0,
            damaged_downloads: 0,
            ready_age: 0,
            stall: false,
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
    offsets: Vec<u64>,
}

/// A rented machine simulated in a local folder.
#[derive(Clone)]
pub struct FakeShells {
    root: PathBuf,
    remote: Arc<Mutex<Remote>>,
}

/// Changes the bytes of a file without changing its length.
fn damage(path: &Path) {
    let mut bytes = std::fs::read(path).unwrap();
    match bytes.first_mut() {
        Some(first) => *first ^= 0xff,
        None => bytes.push(0),
    }
    std::fs::write(path, bytes).unwrap();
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
    /// The byte each download request started at.
    pub fn fetched_offsets(&self) -> Vec<u64> {
        locked(&self.remote).offsets.clone()
    }
    /// Where a remote path is on this computer.
    pub fn local(&self, remote: &str) -> PathBuf {
        self.root.join(remote.trim_start_matches('/'))
    }

    /// The status of a job that has ended, without running it.
    pub fn finish_status(&self) {
        self.write_status(json!({"stage": "finished", "progress": 1.0, "done": true}))
            .unwrap();
    }

    /// What `remote/run.sh` does until it ends.
    pub fn finish_job(&self) {
        self.run_job().unwrap();
    }

    fn write_status(&self, status: Value) -> Result<()> {
        let out = self.local("/workspace/job/out");
        std::fs::create_dir_all(&out)?;
        write_json(&out.join("status.json"), &status)
    }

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
        self.write_status(json!({
            "stage": "finished", "progress": 1.0, "done": behaviour.error.is_none(),
            "error": behaviour.error, "misreads": behaviour.misreads,
        }))
    }

    /// The folder named by `cd <folder> && ...`.
    fn folder_of(&self, command: &str) -> PathBuf {
        let folder = command.split_whitespace().nth(1).unwrap_or_default();
        self.local(folder)
    }
}

impl RemoteShell for FakeShells {
    fn run(&self, command: &str) -> Result<String> {
        if command.contains("nohup bash run.sh") {
            if locked(&self.remote).behaviour.stall {
                self.write_status(json!({"stage": "training", "progress": 0.5}))?;
            } else {
                self.run_job()?;
            }
        } else if command.starts_with("if [ -f /workspace/job/ready ]") {
            return Ok(format!("{}\n", locked(&self.remote).behaviour.ready_age));
        } else if command.starts_with("cat ") {
            let status = self.local("/workspace/job/out/status.json");
            return Ok(std::fs::read_to_string(status).unwrap_or_default());
        } else if command.contains("sha256sum -c") {
            let folder = self.folder_of(command);
            let sums = std::fs::read_to_string(folder.join("SHA256SUMS")).unwrap_or_default();
            return Ok(sums
                .lines()
                .filter_map(|l| l.split_once("  "))
                .map(|(sum, name)| {
                    let ok = sha256_file(&folder.join(name)).is_ok_and(|s| s == sum);
                    format!("{name}: {}\n", if ok { "OK" } else { "FAILED" })
                })
                .collect());
        } else if command.contains("-exec sha256sum") {
            let folder = self.folder_of(command);
            let mut listing = String::new();
            for name in list_files(&folder)? {
                listing.push_str(&format!(
                    "{}  ./{name}\n",
                    sha256_file(&folder.join(&name))?
                ));
            }
            return Ok(listing);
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
        let target = self.local(remote);
        let damaged = if local.is_dir() {
            state.uploaded = list_files(local)?;
            state.uploaded.retain(|f| f != "SHA256SUMS");
            state.json.clear();
            if let Ok(job) = read_json::<Value>(&local.join("job.json")) {
                state.json.insert("job.json".into(), job);
            }
            copy_tree(local, &target)?;
            // A clip, or else the job description.
            let victim = state.uploaded.iter().find(|f| f.starts_with("clips/"));
            Some(target.join(victim.map_or("job.json", String::as_str)))
        } else {
            std::fs::create_dir_all(target.parent().unwrap())?;
            std::fs::copy(local, &target)?;
            (!target.ends_with("SHA256SUMS")).then_some(target)
        };
        if let Some(file) = damaged
            && state.behaviour.damaged_uploads > 0
        {
            state.behaviour.damaged_uploads -= 1;
            damage(&file);
        }
        Ok(())
    }

    fn fetch(&self, remote: &str, offset: u64, into: &Path) -> Result<()> {
        let mut state = locked(&self.remote);
        state.offsets.push(offset);
        if state.behaviour.fail_download {
            return Err(Error::Cloud("ssh failed: connection reset".into()));
        }
        let bytes = std::fs::read(self.local(remote))?;
        let mut rest = bytes.get(offset as usize..).unwrap_or_default().to_vec();
        let cut = state.behaviour.cut_downloads > 0;
        if cut {
            state.behaviour.cut_downloads -= 1;
            rest.truncate((rest.len() / 2).max(1));
        } else if state.behaviour.damaged_downloads > 0 {
            state.behaviour.damaged_downloads -= 1;
            if let Some(first) = rest.first_mut() {
                *first ^= 0xff;
            }
        }
        let mut file = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(into)?;
        file.write_all(&rest)?;
        if cut {
            return Err(Error::Cloud("ssh failed: connection reset".into()));
        }
        Ok(())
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
    charges: Vec<(u64, f64)>,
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
    let gpu = |id: u64, ram: u32, price: f64| {
        json!({
            "id": id, "gpu_name": "RTX 3090", "gpu_ram": ram, "dph_total": price,
            "cpu_ram": 65_536, "disk_space": 500.0, "reliability2": 0.995,
            "geolocation": "IT", "storage_cost": 0.15, "inet_down_cost": 0.002,
        })
    };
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
                           "ssh_host": "ssh.example", "ssh_port": 2222, "dph_total": 0.4,
                           "start_date": 1_800_000_000.5})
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
        ("GET", CHARGES_PATH) => {
            // One charge per page.
            let page: usize = uri
                .query()
                .and_then(|q| q.split("next_token=").nth(1))
                .and_then(|t| t.parse().ok())
                .unwrap_or(0);
            let items: Vec<Value> = state
                .charges
                .iter()
                .skip(page)
                .take(1)
                .map(|(id, amount)| json!({"source": format!("instance-{id}"), "amount": amount}))
                .collect();
            let next = (page + 1 < state.charges.len()).then(|| (page + 1).to_string());
            json!({"results": items, "next_token": next})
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

    pub fn add_charge(&self, instance: u64, usd: f64) {
        locked(&self.state).charges.push((instance, usd));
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

/// The fake cloud as one provider: the searches of a provider set to fail fail.
pub struct Kinded {
    pub cloud: Arc<FakeCloud>,
    pub kind: crate::providers::ProviderKind,
}

impl CloudApi for Kinded {
    fn search_offers(&self, filter: &OfferFilter) -> Result<Vec<Offer>> {
        if locked(&self.cloud.state).failing.contains(&self.kind) {
            return Err(Error::Cloud(format!(
                "{} is not answering",
                self.kind.name()
            )));
        }
        self.cloud.search_offers(filter)
    }
    fn create_instance(&self, offer: u64, spec: &CreateSpec) -> Result<u64> {
        self.cloud.create_instance(offer, spec)
    }
    fn list_instances(&self) -> Result<Vec<Instance>> {
        self.cloud.list_instances()
    }
    fn destroy_instance(&self, id: u64) -> Result<()> {
        self.cloud.destroy_instance(id)
    }
    fn charges(&self, since: u64) -> Result<Vec<Charge>> {
        self.cloud.charges(since)
    }
    fn credit(&self) -> Result<f64> {
        self.cloud.credit()
    }
}
