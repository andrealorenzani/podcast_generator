// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The application: everything the page can ask for, on top of the modules.
//!
//! All methods are synchronous; the window calls the slow ones from worker threads. Everything
//! that touches the outside world is injected through [`Parts`], so tests use fakes.

mod cloud;
mod episodes;
mod instances;
pub mod offers;
mod voices;

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use uuid::Uuid;

pub use cloud::{CloudProvider, Offers, RealProviders};
pub use episodes::{EncodeOptions, EpisodeText};
pub use instances::{Costs, InstanceState, RentedInstance};
pub use voices::{RecordingView, ScriptView, TrainingDataView};

use crate::actors::{Actor, ActorInput, Actors, Voice};
use crate::cost::{Ledger, QuoteBook};
use crate::engine::EngineFactory;
use crate::episode::{self, Episode};
use crate::error::{Error, Result, refused};
use crate::jobs::{Job, JobHandle, JobManager, Kind, Monitor};
use crate::providers::ProviderKind;
use crate::python_env::{self, Downloader, UvRelease};
use crate::recording::{Capture, Recorder};
use crate::rental::Timing;
use crate::secrets::{KeyLocation, KeyStore, Keyring};
use crate::settings::{Config, ConfigStore, SettingsChange};
use crate::ssh::ShellProvider;
use crate::store::{DataDir, write_atomic};
use crate::system::System;
use crate::text::Language;
use crate::voices::VoiceMeta;

/// A job is not started with less free space than this.
const MIN_FREE_BYTES_FOR_JOBS: u64 = 5_000_000_000;

/// The connections to the outside world.
pub struct Parts {
    pub system: Arc<dyn System>,
    /// The keyring of Vast.ai.
    pub keyring: Box<dyn Keyring>,
    /// The keyrings of the other providers.
    pub provider_keyrings: Vec<(ProviderKind, Box<dyn Keyring>)>,
    pub capture: Arc<dyn Capture>,
    pub engines: Arc<dyn EngineFactory>,
    pub shells: Arc<dyn ShellProvider>,
    pub cloud: Arc<dyn CloudProvider>,
    pub downloader: Arc<dyn Downloader>,
    pub uv: Option<UvRelease>,
    pub timing: Timing,
    /// Where desktop launchers go; `None` where they are not supported.
    pub launcher_dir: Option<PathBuf>,
}

pub struct App {
    pub data: DataDir,
    pub config: ConfigStore,
    /// The Vast.ai key.
    pub keys: KeyStore,
    /// The keys of GPU.ai, Packet.ai and RunPod.
    provider_keys: BTreeMap<ProviderKind, KeyStore>,
    pub jobs: Arc<JobManager>,
    pub ledger: Ledger,
    pub recorder: Recorder,
    quotes: QuoteBook,
    /// Rentals whose owner has been told that they are about to end.
    warned: Mutex<HashSet<(Uuid, bool)>>,
    system: Arc<dyn System>,
    capture: Arc<dyn Capture>,
    engines: Arc<dyn EngineFactory>,
    shells: Arc<dyn ShellProvider>,
    cloud: Arc<dyn CloudProvider>,
    downloader: Arc<dyn Downloader>,
    uv: Option<UvRelease>,
    timing: Timing,
    launcher_dir: Option<PathBuf>,
    /// What the move of the 0.4.0 takes folders could not do.
    folder_problems: Vec<String>,
    /// Takes saved and waiting for their cleaned copy.
    clean_queue: Mutex<Vec<(Uuid, Language, String)>>,
    /// What each provider offered, and the searches that renew it.
    pub offers: Arc<offers::Board>,
}

/// Everything the main window shows.
#[derive(Debug, Serialize)]
pub struct Overview {
    pub version: &'static str,
    pub actors: Actors,
    pub settings: SettingsView,
    pub jobs: Vec<Job>,
    pub episodes: Vec<Episode>,
    pub voices: Vec<VoiceMeta>,
    pub recordings: Vec<RecordingView>,
    pub training_data: crate::app::voices::TrainingDataView,
}

/// A provider as shown in Settings.
#[derive(Debug, Serialize)]
pub struct ProviderView {
    pub code: &'static str,
    pub name: &'static str,
    pub key: KeyLocation,
    /// Said under the key: what is not known about the provider.
    pub note: Option<&'static str>,
    /// The provider can tell the credit that is left.
    pub has_credit: bool,
}

#[derive(Debug, Serialize)]
pub struct SettingsView {
    pub limits: crate::cost::Limits,
    pub model_size: crate::settings::ModelSize,
    pub pronunciations: crate::settings::PronunciationLists,
    pub upload_notice_accepted: bool,
    pub clean_takes: bool,
    /// The key itself is never sent to the page.
    pub key: KeyLocation,
    /// The keys of every provider: where each is kept, never the key itself.
    pub providers: Vec<ProviderView>,
    pub installed: bool,
    pub launcher_supported: bool,
}

impl App {
    pub fn new(data: DataDir, parts: Parts) -> Result<Arc<Self>> {
        let config = ConfigStore::open(data.config_file())?;
        let keys = KeyStore::new(parts.keyring, data.key_file());
        let provider_keys = parts
            .provider_keyrings
            .into_iter()
            .map(|(kind, keyring)| {
                (
                    kind,
                    KeyStore::new(keyring, data.provider_key_file(kind.code())),
                )
            })
            .collect();
        let jobs = JobManager::open(data.clone(), parts.system.clone())?;
        let ledger = Ledger::new(data.ledger_file());
        // The takes folders of 0.4.0 move to training-data once; nothing is copied or deleted.
        let moved = crate::recording::folder::migrate(&data);
        if moved.moved > 0 {
            tracing::info!("moved {} takes folders to training-data", moved.moved);
        }
        for problem in &moved.problems {
            tracing::warn!("takes folder: {problem}");
        }
        crate::recording::folder::repair_names(&data);
        // Takes that were being recorded when the app last stopped.
        match crate::recording::recover_takes(&data) {
            Ok(0) => {}
            Ok(count) => tracing::info!("recovered {count} interrupted recordings"),
            Err(error) => tracing::warn!("cannot look for interrupted recordings: {error}"),
        }
        Ok(Arc::new(App {
            config,
            keys,
            provider_keys,
            jobs,
            ledger,
            recorder: Recorder::default(),
            quotes: QuoteBook::default(),
            warned: Mutex::default(),
            system: parts.system,
            capture: parts.capture,
            engines: parts.engines,
            shells: parts.shells,
            cloud: parts.cloud,
            downloader: parts.downloader,
            uv: parts.uv,
            timing: parts.timing,
            launcher_dir: parts.launcher_dir,
            folder_problems: moved.problems,
            clean_queue: Mutex::default(),
            // Two searches of a provider are at least half a poll interval apart (5 s).
            offers: Arc::new(offers::Board::new(parts.timing.poll / 2)),
            data,
        }))
    }

    /// The place where the key of a provider is kept.
    pub fn key_store(&self, kind: ProviderKind) -> Option<&KeyStore> {
        match kind {
            ProviderKind::Vast => Some(&self.keys),
            other => self.provider_keys.get(&other),
        }
    }

    pub fn set_provider_key(&self, kind: ProviderKind, value: &str) -> Result<KeyLocation> {
        self.key_store(kind)
            .ok_or_else(|| refused("this provider has no place for a key"))?
            .set(value)
    }

    pub fn delete_provider_key(&self, kind: ProviderKind) -> Result<()> {
        self.key_store(kind)
            .ok_or_else(|| refused("this provider has no place for a key"))?
            .delete()
    }

    /// The providers whose key is set: the only ones used (REQ-108).
    pub fn keyed_providers(&self) -> Vec<ProviderKind> {
        ProviderKind::ALL
            .into_iter()
            .filter(|k| self.key_store(*k).is_some_and(|s| s.get().is_some()))
            .collect()
    }

    pub fn settings_view(&self) -> SettingsView {
        let config: Config = self.config.get();
        SettingsView {
            limits: config.limits,
            model_size: config.model_size,
            pronunciations: config.pronunciations,
            upload_notice_accepted: config.upload_notice_accepted,
            clean_takes: config.clean_takes,
            key: self.keys.location(),
            providers: ProviderKind::ALL
                .into_iter()
                .map(|kind| ProviderView {
                    code: kind.code(),
                    name: kind.name(),
                    key: self
                        .key_store(kind)
                        .map_or(KeyLocation::NotSet, KeyStore::location),
                    note: kind.note(),
                    has_credit: kind == ProviderKind::Vast,
                })
                .collect(),
            installed: python_env::is_installed(&self.data),
            launcher_supported: self.launcher_dir.is_some(),
        }
    }

    pub fn overview(&self) -> Result<Overview> {
        Ok(Overview {
            version: env!("CARGO_PKG_VERSION"),
            actors: self.config.get().actors,
            settings: self.settings_view(),
            jobs: self.jobs.list().into_iter().take(30).collect(),
            episodes: episode::list(&self.data)?,
            voices: crate::voices::list(&self.data)?,
            recordings: self.recordings()?,
            training_data: self.training_data_view(),
        })
    }

    pub fn change_settings(&self, change: SettingsChange) -> Result<()> {
        self.config.apply(change)
    }

    pub fn disk(&self) -> python_env::DiskStatus {
        python_env::disk_status(self.system.as_ref(), self.data.root())
    }

    fn require_disk(&self) -> Result<()> {
        match self.system.free_disk_bytes(self.data.root()) {
            Some(free) if free < MIN_FREE_BYTES_FOR_JOBS => Err(refused(
                "less than 5 GB of disk space is free: free some space first",
            )),
            _ => Ok(()),
        }
    }

    /// Asks for the cleaned copy of a saved take, in the background (REQ-136). Does
    /// nothing when the owner turned the cleaning off. The take is read from its file,
    /// never from the recorder, so recording is not delayed.
    pub fn request_clean(self: &Arc<Self>, set: Uuid, language: Language, file: &str) {
        if !self.config.get().clean_takes {
            return;
        }
        self.clean_queue
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((set, language, file.to_string()));
        let app = self.clone();
        // Refused while a cleaning job runs: that job takes the new take from the queue.
        let _ = self.jobs.submit(
            Kind::Clean,
            None,
            "Cleaning of the takes",
            Box::new(move |job| app.clean_queued(job)),
        );
    }

    fn clean_queued(&self, job: &JobHandle) -> Result<String> {
        let (mut done, mut problems) = (0, 0);
        loop {
            let next = {
                let mut queue = self.clean_queue.lock().unwrap_or_else(|e| e.into_inner());
                (!queue.is_empty()).then(|| queue.remove(0))
            };
            let Some((set, language, file)) = next else {
                break;
            };
            job.check_cancelled()?;
            job.progress(0.5, &file);
            let free = self.system.free_disk_bytes(self.data.root());
            match crate::recording::clean_take(&self.data, set, language, &file, free) {
                Ok(record) => {
                    done += 1;
                    if let Some(why) = record.report.reason() {
                        job.log(&format!("{file}: {why}"));
                    }
                }
                Err(error) => {
                    problems += 1;
                    job.log(&format!("{file}: {error}"));
                }
            }
        }
        Ok(format!("{done} takes cleaned, {problems} could not be"))
    }

    /// Installs the speech software in the background.
    pub fn install(self: &Arc<Self>) -> Result<Job> {
        let app = self.clone();
        self.jobs.submit(
            Kind::Install,
            None,
            "Installation",
            Box::new(move |job| {
                python_env::install(
                    &app.data,
                    app.system.as_ref(),
                    app.downloader.as_ref(),
                    app.uv.clone(),
                    job,
                )
            }),
        )
    }

    /// Writes the entry that opens the app from the applications menu.
    pub fn create_launcher(&self, program: &std::path::Path) -> Result<PathBuf> {
        let folder = self
            .launcher_dir
            .as_ref()
            .ok_or_else(|| refused("desktop launchers are only made on Linux"))?;
        std::fs::create_dir_all(folder)?;
        let path = folder.join("voice-podcast.desktop");
        write_atomic(&path, desktop_entry(program)?.as_bytes())?;
        crate::store::set_mode(&path, 0o755)?;
        Ok(path)
    }

    /// Keeps the entry of the applications menu pointing at the running program: written
    /// when it is missing or changed (the program moved). Does nothing where launchers
    /// are not made (macOS and Windows get theirs from the release files).
    pub fn ensure_launcher(&self, program: &std::path::Path) -> Result<Option<PathBuf>> {
        let Some(folder) = &self.launcher_dir else {
            return Ok(None);
        };
        let path = folder.join("voice-podcast.desktop");
        let wanted = desktop_entry(program)?;
        if std::fs::read_to_string(&path).is_ok_and(|now| now == wanted) {
            return Ok(None);
        }
        self.create_launcher(program).map(Some)
    }

    /// Opens a sound or text file in the program the owner chose for it.
    pub fn open_file(&self, path: &std::path::Path) -> Result<()> {
        self.system
            .open_path(path)
            .map_err(|e| crate::error::failed(format!("cannot open {}: {e}", path.display())))
    }

    pub fn add_actor(&self, input: &ActorInput) -> Result<Actor> {
        self.check_voice_exists(input)?;
        self.config.update(|c| c.actors.add(input))
    }

    /// Returns the old name when the actor was renamed.
    pub fn update_actor(&self, id: Uuid, input: &ActorInput) -> Result<Option<String>> {
        self.check_voice_exists(input)?;
        self.config.update(|c| c.actors.update(id, input))
    }

    pub fn remove_actor(&self, id: Uuid) -> Result<()> {
        self.config.update(|c| c.actors.remove(id))?;
        let _ = std::fs::remove_dir_all(self.data.actor(id));
        Ok(())
    }

    fn check_voice_exists(&self, input: &ActorInput) -> Result<()> {
        if let Some(voice) = input.voice_id {
            crate::voices::load(&self.data, voice)?;
        }
        Ok(())
    }

    /// An actor may not lose the voice model it points to.
    pub fn remove_voice(&self, id: Uuid) -> Result<()> {
        let used = self
            .config
            .get()
            .actors
            .0
            .iter()
            .find(|a| a.voice == Voice::Model { voice_id: id })
            .map(|a| a.name.clone());
        if let Some(name) = used {
            return Err(refused(format!("the actor {name} uses this voice")));
        }
        crate::voices::remove(&self.data, id)
    }

    pub fn cancel_job(&self, id: Uuid) -> Result<()> {
        self.jobs.cancel(id)
    }

    /// Starts again an unfinished job that costs nothing. Rentals need a new price.
    pub fn resume_job(self: &Arc<Self>, id: Uuid) -> Result<Job> {
        let job = self.jobs.get(id)?;
        if job.state.is_active() {
            return Err(refused("this job is still running"));
        }
        match (job.kind, job.target) {
            (Kind::Generation, Some(episode)) => self.encode_local(episode),
            (Kind::Install, _) => self.install(),
            (Kind::Preview, Some(actor)) => self.preview_actor(actor),
            (Kind::SpeedCheck, _) => self.speed_check(),
            (Kind::Import, Some(item)) => self.process_import(item),
            (Kind::Training | Kind::CloudRender, _) => Err(refused(
                "if its machine is still rented, press Reconnect; otherwise start it again from \
                 its popup, where you confirm the price",
            )),
            _ => Err(Error::NotFound("nothing to resume".into())),
        }
    }
}

/// The content of the `.desktop` file.
fn desktop_entry(program: &std::path::Path) -> Result<String> {
    let path = program
        .to_str()
        .filter(|p| !p.chars().any(char::is_control))
        .ok_or_else(|| crate::error::invalid("the program path cannot be written in a launcher"))?;
    let mut quoted = String::new();
    for c in path.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                quoted.push('\\');
                quoted.push(c);
            }
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=Voice Podcast\n\
         Comment=Write a dialogue and turn it into a podcast\n\
         Exec=\"{quoted}\"\nTerminal=false\nCategories=AudioVideo;Audio;\n"
    ))
}

#[cfg(test)]
mod cost_tests;
#[cfg(test)]
mod offers_tests;
#[cfg(test)]
mod recording_tests;
#[cfg(test)]
mod tests;
