// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording, saved voices and the choice after a training.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use uuid::Uuid;

use super::App;
use crate::actors::{ActorInput, Voice};
use crate::audio::check::{HISTOGRAM_BINS, level_histogram};
use crate::error::{Error, Result, refused};
use crate::imports::{self, Import, Upload};
use crate::jobs::{Job, Kind};
use crate::recording::device::Listing;
use crate::recording::folder::{Orphan, Trouble};
use crate::recording::progress::{Completion, completion, next_missing};
use crate::recording::{self, Progress, RecordingSet, Subject, Take};
use crate::store::DataDir;
use crate::text::Language;
use crate::training;
use crate::voices::{Consent, VoiceMeta};

/// A voice being recorded, with how far it is.
#[derive(Debug, Serialize)]
pub struct RecordingView {
    #[serde(flatten)]
    pub set: RecordingSet,
    pub progress: Vec<Progress>,
    /// A finished training waits for the owner to listen and choose.
    pub has_candidates: bool,
}

#[derive(Debug, Serialize)]
pub struct SentenceView {
    pub id: String,
    pub text: String,
    /// The emotional style to read it in.
    pub style: &'static str,
    /// The newest take of this sentence.
    pub take: Option<Take>,
}

/// Where the script of a voice is, and what could not be read in it.
#[derive(Debug, Serialize)]
pub struct ScriptView {
    pub path: PathBuf,
    pub errors: Vec<String>,
}

/// The state of the training data folder: what the move of the old folders could not
/// do, voices without their folder, and the takes of deleted voices.
#[derive(Debug, Serialize)]
pub struct TrainingDataView {
    pub problems: Vec<String>,
    pub troubles: Vec<Trouble>,
    /// Takes without a voice.
    pub orphans: Vec<Orphan>,
}

/// What the recording step shows for one language.
#[derive(Debug, Serialize)]
pub struct StepView {
    pub completion: Completion,
    /// Index (in the script order of the language) of the first missing sentence of the
    /// chosen style, or of the whole script without a style.
    pub next: Option<usize>,
}

/// How the level of a take is spread.
#[derive(Debug, Serialize)]
pub struct Histogram {
    pub bins: [u32; HISTOGRAM_BINS],
    pub peak_dbfs: f64,
}

impl App {
    pub fn training_data_view(&self) -> TrainingDataView {
        TrainingDataView {
            problems: self.folder_problems.clone(),
            troubles: recording::folder::troubles(&self.data),
            orphans: recording::folder::orphans(&self.data),
        }
    }

    /// Opens the recording step of a voice: finds the folder again if it was renamed by
    /// hand, and gives the bar, the style row and the sentence to read.
    pub fn recording_step(
        &self,
        set: Uuid,
        language: Language,
        style: Option<&str>,
    ) -> Result<StepView> {
        recording::folder::repair_names(&self.data);
        recording::load_set(&self.data, set)?;
        let sentences = recording::script_doc::sentences(&self.data, set, language);
        let latest = recording::latest_takes(&self.data, set, language)?;
        Ok(StepView {
            completion: completion(&sentences, &latest),
            next: next_missing(&sentences, &latest, style),
        })
    }

    /// The level histogram of the newest take of a sentence, read from its file.
    pub fn take_histogram(
        &self,
        set: Uuid,
        language: Language,
        sentence: &str,
    ) -> Result<Histogram> {
        let path = self.take_audio(set, language, sentence)?;
        let (bins, peak_dbfs) = level_histogram(&crate::audio::read_wav(&path)?);
        Ok(Histogram { bins, peak_dbfs })
    }

    pub fn rename_voice(&self, set: Uuid, name: &str) -> Result<RecordingSet> {
        if self.recorder.level().is_some() {
            return Err(refused("stop the recording first"));
        }
        recording::folder::rename(&self.data, set, name)
    }

    /// Deletes a voice (and its trained model); its takes stay as takes without a voice.
    pub fn delete_recording_voice(&self, set: Uuid) -> Result<()> {
        recording::folder::delete_voice(&self.data, set)
    }

    /// Deletes the takes of a deleted voice. The window asks the owner first.
    pub fn delete_takes(&self, set: Uuid) -> Result<()> {
        recording::folder::delete_takes(&self.data, set)
    }

    /// After a missing folder: starts again with an empty one.
    pub fn start_again(&self, set: Uuid) -> Result<RecordingSet> {
        recording::folder::start_again(&self.data, set)
    }

    /// Copies the script document to a place the owner chose.
    pub fn download_script(&self, set: Uuid, to: &Path) -> Result<PathBuf> {
        let view = self.voice_script(set)?;
        crate::store::write_atomic(to, &std::fs::read(&view.path)?)?;
        Ok(to.to_path_buf())
    }

    pub fn recordings(&self) -> Result<Vec<RecordingView>> {
        recording::list_sets(&self.data)?
            .into_iter()
            .map(|set| {
                Ok(RecordingView {
                    progress: recording::progress(&self.data, set.id)?,
                    has_candidates: training::load_candidates(&self.data, set.id).is_ok(),
                    set,
                })
            })
            .collect()
    }

    /// Starts receiving a recording made outside the app.
    pub fn begin_import(&self, set: Uuid, language: Language) -> Result<Upload> {
        self.require_disk()?;
        Upload::begin(&self.data, set, language)
    }

    /// Copies an audio file the owner chose into the data folder (a piece at a time,
    /// under a new identifier, after the check of its first bytes) and starts processing
    /// it. At most 512 MB.
    pub fn import_file(
        self: &Arc<Self>,
        set: Uuid,
        language: Language,
        path: &Path,
    ) -> Result<Job> {
        self.import_file_limited(set, language, path, imports::MAX_UPLOAD_BYTES)
    }

    pub(crate) fn import_file_limited(
        self: &Arc<Self>,
        set: Uuid,
        language: Language,
        path: &Path,
        limit: u64,
    ) -> Result<Job> {
        use std::io::Read;
        let meta = std::fs::metadata(path)
            .map_err(|_| crate::error::invalid("this file cannot be read"))?;
        if !meta.is_file() {
            return Err(crate::error::invalid("choose a file, not a folder"));
        }
        let mut upload = self.begin_import(set, language)?.with_limit(limit);
        let mut file = std::fs::File::open(path)?;
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let n = file.read(&mut chunk)?;
            if n == 0 {
                break;
            }
            upload.write(&chunk[..n])?;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("recording");
        let item = upload.finish(name)?;
        self.process_import(item.id)
    }

    /// Decodes, cuts and matches an uploaded file, in the background.
    pub fn process_import(self: &Arc<Self>, item: Uuid) -> Result<Job> {
        let (set, language, found) = imports::find(&self.data, item)?;
        let app = self.clone();
        self.jobs.submit(
            Kind::Import,
            Some(item),
            format!("Import of {}", found.name),
            Box::new(move |job| {
                let known = take_files(&app.data, set, language);
                let done = Import {
                    data: &app.data,
                    set,
                    language,
                    engines: app.engines.as_ref(),
                }
                .run(item, job);
                // The takes the import made get their cleaned copy.
                for file in take_files(&app.data, set, language).difference(&known) {
                    app.request_clean(set, language, file);
                }
                done
            }),
        )
    }

    /// The imported files that are not takes.
    pub fn imported(&self, set: Uuid, language: Language) -> Result<Vec<imports::Item>> {
        imports::items(&self.data, set, language)
    }

    pub fn assign_import(
        &self,
        set: Uuid,
        language: Language,
        item: Uuid,
        sentence: &str,
    ) -> Result<Take> {
        imports::assign(&self.data, set, language, item, sentence)
    }

    pub fn discard_import(&self, set: Uuid, language: Language, item: Uuid) -> Result<()> {
        imports::discard(&self.data, set, language, item)
    }

    pub fn import_audio(&self, set: Uuid, language: Language, item: Uuid) -> Result<PathBuf> {
        imports::audio_file(&self.data, set, language, item)
    }

    /// What is still to record, as text.
    pub fn missing_list(&self, set: Uuid) -> Result<String> {
        imports::missing_list(&self.data, set)
    }

    pub fn devices(&self) -> Result<Listing> {
        self.capture.devices()
    }

    pub fn create_recording(
        &self,
        name: &str,
        owner: bool,
        consent: Option<Consent>,
    ) -> Result<RecordingSet> {
        recording::create_set(&self.data, name, owner, consent, self.system.now())
    }

    pub fn sentences(&self, set: Uuid, language: Language) -> Result<Vec<SentenceView>> {
        recording::load_set(&self.data, set)?;
        let takes = recording::latest_takes(&self.data, set, language)?;
        Ok(recording::script_doc::sentences(&self.data, set, language)
            .into_iter()
            .map(|s| SentenceView {
                take: takes.iter().find(|t| t.sentence == s.id).cloned(),
                id: s.id,
                text: s.text,
                style: s.style,
            })
            .collect())
    }

    /// The script of a voice as a markdown file; a voice made before the file existed
    /// gets it now. Returns the path and what could not be read in it.
    pub fn voice_script(&self, set: Uuid) -> Result<ScriptView> {
        let voice = recording::load_set(&self.data, set)?;
        let path = recording::script_doc::path(&self.data, set);
        if !path.exists() {
            recording::script_doc::write(&self.data, set, &voice.name, false)?;
        }
        Ok(ScriptView {
            errors: recording::script_doc::load(&self.data, set).errors,
            path,
        })
    }

    /// Writes the script again, after the owner agreed to lose the changes in the file.
    pub fn reset_script(&self, set: Uuid) -> Result<ScriptView> {
        let voice = recording::load_set(&self.data, set)?;
        recording::script_doc::write(&self.data, set, &voice.name, true)?;
        self.voice_script(set)
    }

    pub fn start_recording(&self, device: &str, channel: u16, subject: Subject) -> Result<()> {
        recording::load_set(&self.data, subject.set)?;
        // The take is written to disk while it is recorded.
        self.require_disk()?;
        self.recorder
            .start(&self.data, self.capture.clone(), device, channel, subject)
    }

    pub fn stop_recording(self: &Arc<Self>) -> Result<Take> {
        let (subject, path) = self.recorder.stop()?;
        let take = recording::finish_take(&self.data, &subject, &path)?;
        self.request_clean(subject.set, subject.language, &take.file);
        Ok(take)
    }

    pub fn take_audio(&self, set: Uuid, language: Language, sentence: &str) -> Result<PathBuf> {
        recording::latest_takes(&self.data, set, language)?
            .iter()
            .find(|t| t.sentence == sentence)
            .map(|t| recording::take_path(&self.data, set, language, t))
            .ok_or_else(|| Error::NotFound("this sentence is not recorded".into()))
    }

    /// Saves the chosen checkpoint and, if asked, gives it to an actor.
    pub fn choose_voice(
        &self,
        set: Uuid,
        checkpoint: &str,
        actor: Option<Uuid>,
    ) -> Result<VoiceMeta> {
        // Check the actor before anything is changed.
        let config = self.config.get();
        let actor = actor.map(|id| config.actors.get(id).cloned()).transpose()?;
        let voice = training::choose(&self.data, set, checkpoint, self.system.now())?;
        if let Some(actor) = actor {
            let input = ActorInput {
                name: actor.name,
                voice_id: Some(voice.id),
                description: None,
            };
            self.update_actor(actor.id, &input)?;
            debug_assert!(matches!(
                self.config.get().actors.get(actor.id).map(|a| &a.voice),
                Ok(Voice::Model { .. })
            ));
        }
        Ok(voice)
    }

    pub fn export_voice(&self, id: Uuid, folder: &str) -> Result<PathBuf> {
        crate::voices::export(&self.data, id, Path::new(folder.trim()))
    }

    pub fn import_voice(&self, file: &str, consent: Option<Consent>) -> Result<VoiceMeta> {
        if self
            .system
            .free_disk_bytes(self.data.root())
            .is_some_and(|free| std::fs::metadata(file.trim()).is_ok_and(|m| m.len() >= free))
        {
            return Err(refused(
                "there is not enough free disk space for this voice",
            ));
        }
        crate::voices::import(&self.data, Path::new(file.trim()), consent)
    }
}

/// The file names of the takes of a voice in a language.
fn take_files(data: &DataDir, set: Uuid, language: Language) -> std::collections::HashSet<String> {
    recording::takes(data, set, language)
        .unwrap_or_default()
        .into_iter()
        .map(|t| t.file)
        .collect()
}
