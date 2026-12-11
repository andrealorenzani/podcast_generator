// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The real server on a free loopback port, with a fake outside world.

use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::*;
use crate::store::DataDir;
use crate::testkit::{Fakes, fake_parts, ready_set};

struct Running {
    _tmp: TempDir,
    app: Arc<App>,
    fakes: Fakes,
    base: String,
    token: String,
    client: Client,
    server: Option<std::thread::JoinHandle<()>>,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
}

fn start() -> Running {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    let app = App::new(data, parts).unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let (ready, address) = std::sync::mpsc::channel();
    let served = app.clone();
    let server = std::thread::spawn(move || {
        let runtime = tokio::runtime::Runtime::new().unwrap();
        runtime.block_on(async {
            let bound = bind(served, 0).await.unwrap();
            assert!(bound.address().unwrap().ip().is_loopback());
            ready.send(bound.url()).unwrap();
            bound
                .serve(async {
                    let _ = stopped.await;
                })
                .await
                .unwrap();
        });
    });
    let base = address.recv().unwrap().trim_end_matches('/').to_string();
    let client = Client::builder()
        .timeout(Duration::from_secs(30))
        .build()
        .unwrap();
    let page = client.get(&base).send().unwrap().text().unwrap();
    let marker = "name=\"session-token\" content=\"";
    let rest = &page[page.find(marker).unwrap() + marker.len()..];
    let token = rest[..rest.find('"').unwrap()].to_string();
    Running {
        _tmp: tmp,
        app,
        fakes,
        base,
        token,
        client,
        server: Some(server),
        stop: Some(stop),
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        // The client keeps connections open, which would delay the shutdown.
        self.client = Client::new();
        if let Some(server) = self.server.take() {
            let _ = server.join();
        }
    }
}

impl Running {
    fn request(&self, method: Method, path: &str) -> RequestBuilder {
        self.client
            .request(method, format!("{}{path}", self.base))
            .header("origin", &self.base)
            .header(TOKEN_HEADER, &self.token)
    }

    fn send(&self, method: Method, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let mut request = self.request(method, &format!("/api{path}"));
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().unwrap();
        let status = response.status();
        let text = response.text().unwrap();
        (status, serde_json::from_str(&text).unwrap_or(json!(text)))
    }

    #[track_caller]
    fn get(&self, path: &str) -> Value {
        let (status, value) = self.send(Method::GET, path, None);
        assert_eq!(status, StatusCode::OK, "{path}: {value}");
        value
    }

    #[track_caller]
    fn post(&self, path: &str, body: Value) -> Value {
        let (status, value) = self.send(Method::POST, path, Some(body));
        assert_eq!(status, StatusCode::OK, "{path}: {value}");
        value
    }

    #[track_caller]
    fn put(&self, path: &str, body: Value) -> Value {
        let (status, value) = self.send(Method::PUT, path, Some(body));
        assert_eq!(status, StatusCode::OK, "{path}: {value}");
        value
    }

    fn status(&self, method: Method, path: &str, body: Value) -> StatusCode {
        self.send(method, path, Some(body)).0
    }

    fn file(&self, path: &str) -> (StatusCode, String, usize) {
        let response = self.request(Method::GET, path).send().unwrap();
        let status = response.status();
        let kind = response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
            .to_string();
        (status, kind, response.bytes().unwrap().len())
    }

    fn wait(&self, job: &Value) -> Value {
        let id = job["id"].as_str().unwrap();
        self.app.jobs.wait(id.parse().unwrap()).unwrap();
        self.get(&format!("/jobs/{id}"))
    }
}

fn id(value: &Value) -> String {
    value["id"].as_str().unwrap().to_string()
}

// covers: REQ-040, REQ-052, REQ-041, REQ-070
#[test]
fn the_page_has_the_editor_the_sidebar_and_the_popups() {
    let web = start();
    let response = web.client.get(&web.base).send().unwrap();
    let policy = response.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(policy.contains("default-src 'self'"));
    let page = response.text().unwrap();
    for part in [
        "id=\"actor-bar\"",
        "id=\"editor\"",
        "id=\"status-line\"",
        "<aside>",
        "<dialog id=\"settings-dialog\"",
        "<dialog id=\"training-dialog\"",
        "<dialog id=\"encoding-dialog\"",
        "value=\"local\" checked",
        "Send to Vast.ai",
    ] {
        assert!(page.contains(part), "{part}");
    }
    assert!(!page.contains("{{TOKEN}}"));
    // The editor takes four fifths of the width.
    let style = web
        .client
        .get(format!("{}/assets/style.css", web.base))
        .send()
        .unwrap();
    assert!(
        style
            .text()
            .unwrap()
            .contains("grid-template-columns: 4fr minmax(200px, 1fr)")
    );
    let script = web
        .client
        .get(format!("{}/assets/app.js", web.base))
        .send()
        .unwrap()
        .text()
        .unwrap();
    for part in [
        "lineNumbers()",
        "history()",
        "searchKeymap",
        "setDiagnostics",
        "setTimeout(() => run(save), 700)",
    ] {
        assert!(script.contains(part), "{part}");
    }
    let (status, kind, size) = web.file("/assets/codemirror.js");
    assert_eq!(status, StatusCode::OK);
    assert!(kind.starts_with("text/javascript") && size > 100_000);
    assert_eq!(web.file("/assets/index.html").0, StatusCode::NOT_FOUND);
    assert_eq!(web.file("/assets/nothing.js").0, StatusCode::NOT_FOUND);
}

// covers: REQ-001
#[test]
fn other_web_sites_cannot_use_the_server() {
    let web = start();
    assert!(web.base.starts_with("http://127.0.0.1:"));
    let state = format!("{}/api/state", web.base);
    let rebinding = web
        .client
        .get(&state)
        .header("host", "evil.example")
        .send()
        .unwrap();
    assert_eq!(rebinding.status(), StatusCode::FORBIDDEN);
    let quit = format!("{}/api/quit", web.base);
    let cases = [
        web.client.post(&quit),
        web.client.post(&quit).header("origin", &web.base),
        web.client.post(&quit).header(TOKEN_HEADER, &web.token),
        web.client
            .post(&quit)
            .header("origin", "http://evil.example")
            .header(TOKEN_HEADER, &web.token),
        web.client
            .post(&quit)
            .header("origin", &web.base)
            .header(TOKEN_HEADER, "guess"),
    ];
    for request in cases {
        assert_eq!(request.send().unwrap().status(), StatusCode::FORBIDDEN);
    }
    let huge = json!({"text": "a".repeat(3 * 1024 * 1024)});
    let (status, _) = web.send(Method::POST, "/parse", Some(huge));
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
}

#[test]
fn quit_stops_the_server() {
    let mut web = start();
    web.post("/quit", json!(null));
    web.client = Client::new();
    web.server.take().unwrap().join().unwrap();
}

// covers: REQ-002, REQ-003, REQ-006, REQ-016
#[test]
fn settings_are_saved_and_the_key_is_never_sent_back() {
    let web = start();
    assert_eq!(web.get("/state")["settings"]["key"], "notset");
    web.put("/key", json!({"key": "super-secret-key"}));
    let state = web.get("/state");
    assert_eq!(state["settings"]["key"], "keyring");
    assert!(!state.to_string().contains("super-secret-key"));
    assert_eq!(web.get("/credit")["usd"], 7.25);
    assert!(web.get("/disk")["disk"]["required_gb"].as_f64().unwrap() >= 35.0);
    let saved = web.put(
        "/settings",
        json!({
            "model_size": "0.6B",
            "limits": {"max_price_per_hour": 0.5, "max_hours": 4, "spending_limit": 3},
            "pronunciations": {"it": [{"word": "GitHub", "say": "ghitab"}], "en": []},
        }),
    );
    assert_eq!(saved["model_size"], "0.6B");
    assert_eq!(saved["limits"]["max_hours"], 4.0);
    let bad = json!({"limits": {"max_price_per_hour": -1, "max_hours": 4, "spending_limit": 3}});
    assert_eq!(
        web.status(Method::PUT, "/settings", bad),
        StatusCode::BAD_REQUEST
    );
    web.send(Method::DELETE, "/key", None);
    assert_eq!(web.get("/state")["settings"]["key"], "notset");
    assert_eq!(
        web.status(Method::GET, "/credit", json!(null)),
        StatusCode::CONFLICT
    );
    let launcher = web.post("/launcher", json!(null));
    assert!(
        launcher
            .as_str()
            .unwrap()
            .ends_with("voice-podcast.desktop")
    );
    let install = web.post("/install", json!(null));
    assert_eq!(web.wait(&install)["state"], "failed");
    // A stopped or failed free job can be resumed.
    let again = web.post(&format!("/jobs/{}/resume", id(&install)), json!(null));
    web.wait(&again);
    let cancel = format!("/jobs/{}/cancel", id(&again));
    assert_eq!(
        web.status(Method::POST, &cancel, json!(null)),
        StatusCode::CONFLICT
    );
}

// covers: REQ-042, REQ-043, REQ-044, REQ-045, REQ-053, REQ-063, REQ-052
#[test]
fn an_episode_goes_from_text_to_audio_through_the_api() {
    let web = start();
    let anna = web.post("/actors", json!({"name": "Anna", "description": "calm"}));
    assert_eq!(
        web.status(
            Method::POST,
            "/actors",
            json!({"name": "anna", "description": "x"})
        ),
        StatusCode::BAD_REQUEST
    );
    let renamed = web.put(
        &format!("/actors/{}", id(&anna)),
        json!({"name": "Anne", "description": "calm"}),
    );
    assert_eq!(renamed["renamed_from"], "Anna");
    let text = web.post(
        "/rename-text",
        json!({"text": "Anna: hi", "format": "plain", "old": "Anna", "new": "Anne"}),
    );
    assert_eq!(text["text"], "Anne: hi");
    let turn = web.post(
        "/new-turn",
        json!({"text": "Anne: hi", "format": "plain", "actor": "anne"}),
    );
    assert!(turn["text"].as_str().unwrap().ends_with("Anne: "));

    let parsed = web.post(
        "/parse",
        json!({"text": "<discussion><Zed>hi</Zed></discussion>"}),
    );
    assert_eq!(parsed["format"], "xml");
    assert_eq!(parsed["diagnostics"][0]["severity"], "error");
    let forced = web.post("/parse", json!({"text": "<discussion>", "format": "plain"}));
    assert_eq!(forced["format"], "plain");
    assert!(forced["estimated_seconds"].is_number());

    let episode = web.post("/episodes", json!({"title": "Pilot", "language": "en"}));
    let path = format!("/episodes/{}", id(&episode));
    web.put(
        &path,
        json!({"text": "Anne: Hello there.", "language": "en", "format": "auto"}),
    );
    assert_eq!(web.get(&path)["text"], "Anne: Hello there.");
    assert_eq!(web.get("/state")["episodes"][0]["title"], "Pilot");
    assert!(
        web.get(&format!("{path}/options"))["errors"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(web.get(&format!("{path}/lines")).is_null());

    let preview = web.post(&format!("/actors/{}/preview", id(&anna)), json!(null));
    assert_eq!(web.wait(&preview)["state"], "done");
    let (status, kind, _) = web.file(&format!("/api/actors/{}/preview", id(&anna)));
    assert_eq!((status, kind.as_str()), (StatusCode::OK, "audio/wav"));

    let job = web.post(&format!("{path}/encode"), json!(null));
    assert_eq!(web.wait(&job)["state"], "done");
    assert!(!web.get("/jobs").as_array().unwrap().is_empty());
    assert_eq!(
        web.get(&format!("{path}/lines"))["lines"][0]["state"],
        "done"
    );
    assert_eq!(
        web.file(&format!("/api{path}/lines/0/audio")).0,
        StatusCode::OK
    );
    for (kind, mime) in [
        ("mp3", "audio/mpeg"),
        ("wav", "audio/wav"),
        ("notes", "text/plain"),
    ] {
        let (status, got, size) = web.file(&format!("/api{path}/export/{kind}"));
        assert_eq!(status, StatusCode::OK);
        assert!(got.starts_with(mime) && size > 0, "{got}");
    }
    let redo = web.post(&format!("{path}/lines/0/redo"), json!(null));
    assert_eq!(web.wait(&redo)["state"], "done");
    let speed = web.post("/speed-check", json!(null));
    assert_eq!(web.wait(&speed)["state"], "done");

    // Bad identifiers and files that do not exist.
    assert_eq!(
        web.file("/api/episodes/..%2F..%2Fetc/lines").0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        web.file(&format!("/api{path}/lines/9/audio")).0,
        StatusCode::NOT_FOUND
    );
    let removed = web.send(Method::DELETE, &format!("/actors/{}", id(&anna)), None);
    assert_eq!(removed.0, StatusCode::OK);
    assert_eq!(
        web.file(&format!("/api/actors/{}/preview", id(&anna))).0,
        StatusCode::NOT_FOUND
    );
}

// covers: REQ-020, REQ-031, REQ-032, REQ-010, REQ-035, REQ-038, REQ-014, REQ-081,
// covers: REQ-086, REQ-087, REQ-088, REQ-090, REQ-091, REQ-094
#[test]
fn recording_training_and_cloud_rendering_through_the_api() {
    let web = start();
    assert_eq!(web.get("/devices")[0]["name"], "USB card");
    // Another person's voice needs a consent.
    let other = json!({"name": "Friend", "owner": false});
    assert_eq!(
        web.status(Method::POST, "/recordings", other),
        StatusCode::CONFLICT
    );
    let set = web.post("/recordings", json!({"name": "Me", "owner": true}));
    let sentences = web.get(&format!("/recordings/{}/it", id(&set)));
    let sentence = sentences[0]["id"].as_str().unwrap().to_string();
    web.post(
        &format!("/recordings/{}/start", id(&set)),
        json!({"language": "it", "sentence": sentence, "device": "USB card", "channel": 0}),
    );
    web.fakes.capture.wait_until_sent();
    web.get("/recordings/level");
    let take = web.post("/recordings/stop", json!(null));
    assert_eq!(take["sentence"], sentence.as_str());
    assert_eq!(sentences[0]["style"], "neutral");
    // Minutes per style and language, with the minimum of each.
    let progress = &web.get("/state")["recordings"][0]["progress"][0];
    assert_eq!(progress["styles"].as_array().unwrap().len(), 11);
    assert!(progress["styles"][1]["target_minutes"].as_f64().unwrap() > 0.0);
    let audio = format!("/api/recordings/{}/it/{sentence}/audio", id(&set));
    assert_eq!(web.file(&audio).0, StatusCode::OK);
    assert_eq!(
        web.file(&format!("/api/recordings/{}/fr", id(&set))).0,
        StatusCode::NOT_FOUND
    );

    // Not enough recorded: what is missing is listed and no offer is made.
    web.put("/key", json!({"key": "good-key"}));
    let check = web.get(&format!("/training/{}/check?languages=it", id(&set)));
    assert_eq!(check["readiness"]["passed"], false);
    assert!(!check["readiness"]["missing"].as_array().unwrap().is_empty());
    let refused = format!("/training/{}/offers", id(&set));
    assert_eq!(
        web.status(Method::POST, &refused, json!({})),
        StatusCode::CONFLICT
    );
    assert_eq!(
        web.status(
            Method::GET,
            &format!("/training/{}/check?languages=fr", id(&set)),
            json!(null)
        ),
        StatusCode::NOT_FOUND
    );

    let voice = ready_set(&web.app.data).id.to_string();
    assert_eq!(
        web.get(&format!("/training/{voice}/check?languages=it"))["readiness"]["passed"],
        true
    );
    for trial in [true, false] {
        let choices = json!({"trial": trial, "languages": ["it"], "detail": "quick"});
        let offers = web.post(&format!("/training/{voice}/offers"), choices.clone());
        assert_eq!(offers["selected"], 10);
        assert_eq!(
            offers["offers"][0]["location"],
            offers["offers"][1]["location"]
        );
        assert!(offers["offers"][0]["cpu_ram_gb"].is_number());
        assert!(offers["offers"][0]["estimated_total"].is_number());
        assert_eq!(offers["rental"]["disk_gb"], 80);
        let quote = web.post(&format!("/training/{voice}/quote"), choices);
        assert_eq!(quote["offer"]["price_per_hour"], 0.4);
        let job = web.post(
            "/training/start",
            json!({"quote_id": quote["id"], "accept_upload_notice": true}),
        );
        let job = web.wait(&job);
        assert_eq!(job["state"], "done", "{job}");
        assert!(job["cost_usd"].is_number() && job["estimate_usd"].is_number());
    }
    let candidates = web.get(&format!("/training/{voice}/candidates"));
    let name = candidates["checkpoints"][0]["name"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        web.file(&format!("/api/training/{voice}/candidates/{name}/0"))
            .0,
        StatusCode::OK
    );
    let saved = web.post(
        &format!("/training/{voice}/choose"),
        json!({"checkpoint": name}),
    );

    let backup = tempfile::tempdir().unwrap();
    let archive = web.post(
        &format!("/voices/{}/export", id(&saved)),
        json!({"folder": backup.path()}),
    );
    web.send(Method::DELETE, &format!("/voices/{}", id(&saved)), None);
    assert!(web.get("/state")["voices"].as_array().unwrap().is_empty());
    web.post("/voices/import", json!({"file": archive}));
    assert_eq!(web.get("/state")["voices"][0]["name"], "Andrea");

    web.post("/actors", json!({"name": "Me", "voice_id": id(&saved)}));
    let episode = web.post("/episodes", json!({"title": "Cloud", "language": "it"}));
    let path = format!("/episodes/{}", id(&episode));
    web.put(&path, json!({"text": "Me: Ciao a tutti."}));
    let offers = web.post(&format!("{path}/offers"), json!({}));
    assert_eq!(offers["selected"], 10);
    let quote = web.post(&format!("{path}/cloud-quote"), json!({"offer_id": 11}));
    assert_eq!(quote["offer"]["id"], 11);
    let job = web.post("/cloud-render", json!({"quote_id": quote["id"]}));
    assert_eq!(web.wait(&job)["state"], "done");

    let old = web.fakes.cloud.add_instance("voice-podcast-old");
    assert_eq!(web.get("/instances")[0]["id"], old);
    assert_eq!(web.get("/instances")[0]["state"], "idle");
    assert!(
        web.post("/catch-up", json!(null))
            .as_array()
            .unwrap()
            .is_empty()
    );
    web.post(&format!("/instances/{old}/destroy"), json!(null));
    assert!(web.get("/instances").as_array().unwrap().is_empty());
    let costs = web.get("/costs");
    assert!(costs["total"].as_f64().unwrap() >= 0.0);
    assert_eq!(costs["rentals"].as_array().unwrap().len(), 3);
}

// covers: REQ-099, REQ-100, REQ-101
#[test]
fn audio_files_are_uploaded_listed_and_assigned_over_the_api() {
    let server = start();
    let set = server.post("/recordings", json!({"name": "Andrea", "owner": true}));
    let set = set["id"].as_str().unwrap().to_string();
    let path = format!("/voices/{set}/imports/it");
    let upload = |name: &str, bytes: Vec<u8>| {
        let form = reqwest::blocking::multipart::Form::new().part(
            "file",
            reqwest::blocking::multipart::Part::bytes(bytes).file_name(name.to_string()),
        );
        let response = server
            .request(Method::POST, &format!("/api{path}"))
            .multipart(form)
            .send()
            .unwrap();
        let status = response.status();
        (status, response.json::<Value>().unwrap())
    };
    let tmp = tempfile::tempdir().unwrap();
    let clip = tmp.path().join("a.wav");
    // Larger than the limit of every other request.
    crate::audio::write_wav(&clip, &crate::testkit::speech(14.0, 0.35, 96_000), 16).unwrap();
    let bytes = std::fs::read(clip).unwrap();
    assert!(bytes.len() > BODY_LIMIT);
    server.fakes.engines.will_hear(&["nothing like the script"]);
    let (status, job) = upload("mine.wav", bytes);
    assert_eq!(status, StatusCode::OK, "{job}");
    assert_eq!(job["kind"], "import");
    server
        .app
        .jobs
        .wait(job["id"].as_str().unwrap().parse().unwrap())
        .unwrap();
    let (status, error) = upload("notes.wav", b"just some text".to_vec());
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");

    let listed = server.get(&path);
    assert_eq!(listed[0]["status"], "unmatched");
    let item = format!("{path}/{}", listed[0]["id"].as_str().unwrap());
    let (status, _) = server.send(Method::GET, &format!("{item}/audio"), None);
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.send(Method::POST, &format!("{item}/process"), None);
    assert_eq!(status, StatusCode::OK);
    server.post(&format!("{item}/assign"), json!({"sentence": "it-sad-001"}));
    let (status, _) = server.send(Method::DELETE, &item, None);
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, list) = server.send(Method::GET, &format!("/voices/{set}/missing"), None);
    assert_eq!(status, StatusCode::OK);
    let list = list.as_str().unwrap();
    assert!(list.contains("[it-sad-002]") && !list.contains("[it-sad-001]"));
}

// covers: REQ-104
#[test]
fn lost_results_are_listed_and_dismissed_over_the_api() {
    let server = start();
    let job = uuid::Uuid::new_v4();
    server
        .app
        .ledger
        .reserve(crate::cost::Entry::new(job, 1.0), 5.0)
        .unwrap();
    server.app.ledger.set_lost(job, true).unwrap();
    assert_eq!(server.get("/lost")[0]["job"], job.to_string());
    let (status, _) = server.send(Method::POST, &format!("/lost/{job}/dismiss"), None);
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.get("/lost"), json!([]));
}
