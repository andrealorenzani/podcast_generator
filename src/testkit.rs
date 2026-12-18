// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Fakes of everything outside the program, shared by the tests. No test rents a
//! machine, downloads a model, runs the speech software or uses a sound card.

mod cloud;
pub mod servers;

use std::any::Any;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use cloud::{FakeCloud, FakeShells, FakeVastServer, Kinded, RemoteBehaviour, offer};

use crate::app::{CloudProvider, Parts};
use crate::audio::Audio;
use crate::engine::{Emotion, EngineFactory, Transcriber, TtsEngine, VoiceSpec};
use crate::error::{Result, failed, invalid};
use crate::jobs::Monitor;
use crate::python_env::{Downloader, UvRelease};
use crate::recording::device::Listing;
use crate::recording::{self, Capture, Device, RecordingSet};
use crate::rental::Timing;
use crate::secrets::{Keyring, Secret};
use crate::store::DataDir;
use crate::system::System;
use crate::text::Language;
use crate::vast::CloudApi;
use crate::voices::{self, VoiceMeta};

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A continuous sine wave.
pub fn tone(seconds: f64, amplitude: f32, rate: u32) -> Audio {
    let samples = (0..(seconds * f64::from(rate)) as usize)
        .map(|i| {
            let t = i as f64 / f64::from(rate);
            (t * 440.0 * std::f64::consts::TAU).sin() as f32 * amplitude
        })
        .collect();
    Audio { samples, rate }
}

/// A sound with a quiet beginning and end, like a recorded sentence.
pub fn speech(seconds: f64, peak: f32, rate: u32) -> Audio {
    let mut audio = tone(seconds, peak, rate);
    let edge = audio.samples.len() * 7 / 100;
    let end = audio.samples.len() - edge;
    audio.samples[..edge].fill(0.0);
    audio.samples[end..].fill(0.0);
    audio
}

#[derive(Default)]
pub struct FakeKeyring {
    broken: bool,
    value: Mutex<Option<String>>,
}

impl FakeKeyring {
    pub fn working() -> Self {
        FakeKeyring::default()
    }
    pub fn broken() -> Self {
        FakeKeyring {
            broken: true,
            ..Default::default()
        }
    }
    fn check(&self) -> std::result::Result<(), String> {
        if self.broken {
            Err("no secret service".into())
        } else {
            Ok(())
        }
    }
}

impl Keyring for FakeKeyring {
    fn get(&self) -> std::result::Result<Option<String>, String> {
        self.check()?;
        Ok(locked(&self.value).clone())
    }
    fn set(&self, value: &str) -> std::result::Result<(), String> {
        self.check()?;
        *locked(&self.value) = Some(value.to_string());
        Ok(())
    }
    fn delete(&self) -> std::result::Result<(), String> {
        self.check()?;
        *locked(&self.value) = None;
        Ok(())
    }
}

/// A computer with plenty of disk and a clock the test can move.
pub struct FakeSystem {
    free: Option<u64>,
    pub clock: Arc<AtomicU64>,
    awake: Arc<AtomicUsize>,
    /// Blocking sleep fails, as on a computer without a login manager.
    pub no_sleep_lock: AtomicBool,
    notifications: Mutex<Vec<String>>,
    opened: Mutex<Vec<std::path::PathBuf>>,
}

impl Default for FakeSystem {
    fn default() -> Self {
        FakeSystem::with_free_disk(500_000_000_000)
    }
}

impl FakeSystem {
    pub fn with_free_disk(bytes: u64) -> Self {
        FakeSystem {
            free: Some(bytes),
            clock: Arc::new(AtomicU64::new(1_800_000_000)),
            awake: Arc::default(),
            no_sleep_lock: AtomicBool::new(false),
            notifications: Mutex::default(),
            opened: Mutex::default(),
        }
    }
    pub fn advance(&self, seconds: u64) {
        self.clock.fetch_add(seconds, Ordering::SeqCst);
    }
    pub fn awake(&self) -> usize {
        self.awake.load(Ordering::SeqCst)
    }
    pub fn opened(&self) -> Vec<std::path::PathBuf> {
        locked(&self.opened).clone()
    }
    pub fn notifications(&self) -> Vec<String> {
        locked(&self.notifications).clone()
    }
}

struct Awake(Arc<AtomicUsize>);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl System for FakeSystem {
    fn free_disk_bytes(&self, _path: &Path) -> Option<u64> {
        self.free
    }
    fn keep_awake(&self, _reason: &str) -> std::result::Result<Box<dyn Any>, String> {
        if self.no_sleep_lock.load(Ordering::SeqCst) {
            return Err("no login manager".into());
        }
        self.awake.fetch_add(1, Ordering::SeqCst);
        Ok(Box::new(Awake(self.awake.clone())))
    }
    fn notify(&self, title: &str, _body: &str) {
        locked(&self.notifications).push(title.to_string());
    }
    fn open_path(&self, path: &Path) -> std::result::Result<(), String> {
        locked(&self.opened).push(path.to_path_buf());
        Ok(())
    }
    fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }
}

#[derive(Default)]
struct EngineLog {
    loads: usize,
    alive: usize,
    max_alive: usize,
    rendered: Vec<String>,
    seeds: Vec<u64>,
    voices: Vec<VoiceSpec>,
    emotions: Vec<Option<Emotion>>,
}

/// Speech engines that produce tones as long as the text is.
#[derive(Default)]
pub struct FakeEngines {
    log: Arc<Mutex<EngineLog>>,
    fail_after: Option<usize>,
    silent_first: usize,
    /// What the recogniser hears, one file after the other.
    heard: Arc<Mutex<VecDeque<String>>>,
}

struct FakeTranscriber(Arc<Mutex<VecDeque<String>>>);

impl Transcriber for FakeTranscriber {
    fn transcribe(&mut self, audio: &Path, _language: Language) -> Result<String> {
        assert!(audio.is_file());
        locked(&self.0)
            .pop_front()
            .ok_or_else(|| failed("the recogniser crashed"))
    }
}

impl FakeEngines {
    /// The next files are heard as these texts.
    pub fn will_hear(&self, texts: &[&str]) {
        locked(&self.heard).extend(texts.iter().map(|t| t.to_string()));
    }
    /// Crashes after `n` sentences.
    pub fn failing_after(n: usize) -> Self {
        FakeEngines {
            fail_after: Some(n),
            ..Default::default()
        }
    }
    /// The first `n` attempts produce silence.
    pub fn silent_for(n: usize) -> Self {
        FakeEngines {
            silent_first: n,
            ..Default::default()
        }
    }
    pub fn loads(&self) -> usize {
        locked(&self.log).loads
    }
    pub fn max_alive(&self) -> usize {
        locked(&self.log).max_alive
    }
    pub fn rendered(&self) -> Vec<String> {
        locked(&self.log).rendered.clone()
    }
    pub fn seeds(&self) -> Vec<u64> {
        locked(&self.log).seeds.clone()
    }
    /// The emotion each rendered line was asked for, in order.
    pub fn emotions(&self) -> Vec<Option<Emotion>> {
        locked(&self.log).emotions.clone()
    }
    pub fn voices(&self) -> Vec<VoiceSpec> {
        locked(&self.log).voices.clone()
    }
}

impl EngineFactory for FakeEngines {
    fn transcriber(&self) -> Result<Box<dyn Transcriber>> {
        Ok(Box::new(FakeTranscriber(self.heard.clone())))
    }

    fn load(&self, voice: &VoiceSpec) -> Result<Box<dyn TtsEngine>> {
        let mut log = locked(&self.log);
        log.loads += 1;
        log.alive += 1;
        log.max_alive = log.max_alive.max(log.alive);
        log.voices.push(voice.clone());
        Ok(Box::new(FakeEngine {
            log: self.log.clone(),
            fail_after: self.fail_after,
            silent_first: self.silent_first,
        }))
    }
}

struct FakeEngine {
    log: Arc<Mutex<EngineLog>>,
    fail_after: Option<usize>,
    silent_first: usize,
}

impl TtsEngine for FakeEngine {
    fn render(
        &mut self,
        text: &str,
        _language: Language,
        seed: u64,
        emotion: Option<&Emotion>,
    ) -> Result<Audio> {
        let mut log = locked(&self.log);
        if self.fail_after.is_some_and(|n| log.rendered.len() >= n) {
            return Err(failed("the engine crashed"));
        }
        let silent = log.seeds.len() < self.silent_first;
        log.rendered.push(text.to_string());
        log.seeds.push(seed);
        log.emotions.push(emotion.cloned());
        let seconds = (text.chars().count() as f64 / 14.0).max(0.6);
        Ok(speech(seconds, if silent { 0.0 } else { 0.3 }, 24_000))
    }
    fn peak_memory_mb(&self) -> Option<u64> {
        Some(4096)
    }
}

impl Drop for FakeEngine {
    fn drop(&mut self) {
        locked(&self.log).alive -= 1;
    }
}

#[derive(Default)]
pub struct TestMonitor {
    cancelled: AtomicBool,
    logs: Mutex<Vec<String>>,
}

impl TestMonitor {
    pub fn cancelled() -> Self {
        let monitor = TestMonitor::default();
        monitor.cancel();
        monitor
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }
    pub fn logs(&self) -> Vec<String> {
        locked(&self.logs).clone()
    }
}

impl Monitor for TestMonitor {
    fn progress(&self, _fraction: f32, _stage: &str) {}
    fn log(&self, line: &str) {
        locked(&self.logs).push(line.to_string());
    }
    fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

/// A sound card that delivers prepared samples.
pub struct FakeCapture {
    samples: Vec<f32>,
    opened: Mutex<Vec<(String, u16)>>,
    sent: AtomicBool,
}

impl FakeCapture {
    pub fn new(samples: Vec<f32>) -> Self {
        FakeCapture {
            samples,
            opened: Mutex::default(),
            sent: AtomicBool::new(false),
        }
    }
    pub fn opened(&self) -> Vec<(String, u16)> {
        locked(&self.opened).clone()
    }
    pub fn wait_until_sent(&self) {
        while !self.sent.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
    }
}

impl Capture for FakeCapture {
    fn devices(&self) -> Result<Listing> {
        Ok(Listing {
            devices: vec![Device {
                name: "USB card".into(),
                channels: 2,
                default: true,
            }],
            note: None,
            hidden: Vec::new(),
        })
    }
    fn open(
        &self,
        device: &str,
        channel: u16,
        mut sink: rtrb::Producer<f32>,
    ) -> Result<Box<dyn Any>> {
        if device != "USB card" {
            return Err(invalid("this audio input is not connected"));
        }
        locked(&self.opened).push((device.to_string(), channel));
        // The samples must fit the two seconds of the ring buffer.
        for sample in &self.samples {
            if sink.push(*sample).is_err() {
                break;
            }
        }
        self.sent.store(true, Ordering::SeqCst);
        Ok(Box::new(sink))
    }
}

/// "Downloads" a prepared local file.
pub struct FileDownloader {
    source: PathBuf,
    calls: AtomicUsize,
}

impl FileDownloader {
    pub fn new(source: PathBuf) -> Self {
        FileDownloader {
            source,
            calls: AtomicUsize::new(0),
        }
    }
    pub fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Downloader for FileDownloader {
    fn fetch(&self, _url: &str, target: &Path) -> Result<()> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        std::fs::copy(&self.source, target)?;
        Ok(())
    }
}

/// A saved voice with a tiny "checkpoint".
pub fn sample_voice(data: &DataDir, name: &str) -> VoiceMeta {
    let source = data.root().join(format!("source-{name}"));
    std::fs::create_dir_all(source.join("checkpoint")).unwrap();
    std::fs::write(source.join("checkpoint/model.safetensors"), name).unwrap();
    std::fs::write(source.join("reference.wav"), b"reference").unwrap();
    let meta = VoiceMeta {
        id: uuid::Uuid::new_v4(),
        name: name.to_string(),
        speaker: "owner".into(),
        languages: vec![Language::It, Language::En],
        base_model: "Qwen/Qwen3-TTS-12Hz-1.7B-Base".into(),
        base_revision: crate::models::revision("Qwen/Qwen3-TTS-12Hz-1.7B-Base"),
        runtime: [("qwen-tts".to_string(), "0.1.1".to_string())].into(),
        checkpoint: "checkpoint-epoch-0".into(),
        reference_text: "hello".into(),
        owner: true,
        consent: None,
        created: 1,
        files: vec![],
    };
    let saved = voices::install(
        data,
        meta,
        &source.join("checkpoint"),
        &source.join("reference.wav"),
    )
    .unwrap();
    std::fs::remove_dir_all(source).unwrap();
    saved
}

/// A recording with `count` good Italian sentences of five seconds (at a low sample
/// rate, to keep the tests fast).
pub fn recorded_set(data: &DataDir, count: usize) -> RecordingSet {
    let set = recording::create_set(data, "Andrea", true, None, 1).unwrap();
    let audio = speech(5.0, 0.35, 8_000);
    for sentence in recording::scripts::sentences(Language::It)
        .iter()
        .take(count)
    {
        recording::save_take(data, set.id, Language::It, &sentence.id, &audio).unwrap();
    }
    set
}

/// A recording that is enough to train in Italian: two minutes of every style and
/// thirty in all, in as few and as small clips as that allows.
pub fn ready_set(data: &DataDir) -> RecordingSet {
    let set = recording::create_set(data, "Andrea", true, None, 1).unwrap();
    let audio = speech(14.9, 0.35, 4_000);
    let all = recording::scripts::sentences(Language::It);
    for style in recording::scripts::styles() {
        let count = if style.id == recording::scripts::NEUTRAL {
            32
        } else {
            9
        };
        for sentence in all.iter().filter(|s| s.style == style.id).take(count) {
            recording::save_take(data, set.id, Language::It, &sentence.id, &audio).unwrap();
        }
    }
    set
}

/// Handles to the fakes inside an application under test.
pub struct Fakes {
    pub system: Arc<FakeSystem>,
    pub engines: Arc<FakeEngines>,
    pub cloud: Arc<FakeCloud>,
    pub shells: Arc<FakeShells>,
    pub capture: Arc<FakeCapture>,
}

struct SharedCloud(Arc<FakeCloud>);

impl CloudProvider for SharedCloud {
    fn connect(
        &self,
        kind: crate::providers::ProviderKind,
        key: Secret,
    ) -> Result<Box<dyn CloudApi>> {
        self.0.remember_key(key.expose());
        Ok(Box::new(Kinded {
            cloud: self.0.clone(),
            kind,
        }))
    }
}

pub fn fake_parts(data: &DataDir, launcher: &Path) -> (Parts, Fakes) {
    let fakes = Fakes {
        system: Arc::new(FakeSystem::default()),
        engines: Arc::new(FakeEngines::default()),
        cloud: Arc::new(FakeCloud::default()),
        shells: Arc::new(FakeShells::new(&data.root().join("fake-remote"))),
        capture: Arc::new(FakeCapture::new(speech(1.9, 0.3, 48_000).samples)),
    };
    let parts = Parts {
        system: fakes.system.clone(),
        keyring: Box::new(FakeKeyring::working()),
        provider_keyrings: crate::providers::ProviderKind::ALL
            .into_iter()
            .filter(|k| *k != crate::providers::ProviderKind::Vast)
            .map(|k| (k, Box::new(FakeKeyring::working()) as Box<dyn Keyring>))
            .collect(),
        capture: fakes.capture.clone(),
        engines: fakes.engines.clone(),
        shells: fakes.shells.clone(),
        cloud: Arc::new(SharedCloud(fakes.cloud.clone())),
        downloader: Arc::new(FileDownloader::new(data.root().join("no-download"))),
        uv: Some(UvRelease {
            url: "https://example.invalid/uv".into(),
            sha256: "0".repeat(64),
        }),
        timing: Timing {
            poll: Duration::ZERO,
            destroy_attempts: 2,
        },
        launcher_dir: Some(launcher.to_path_buf()),
    };
    (parts, fakes)
}
