// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording, saved voices and the choice after a training.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use uuid::Uuid;

use super::App;
use crate::actors::{ActorInput, Voice};
use crate::error::{Error, Result, refused};
use crate::imports::{self, Import, Upload};
use crate::jobs::{Job, Kind};
use crate::recording::{self, Device, Progress, RecordingSet, Subject, Take};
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

impl App {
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

    /// Decodes, cuts and matches an uploaded file, in the background.
    pub fn process_import(self: &Arc<Self>, item: Uuid) -> Result<Job> {
        let (set, language, found) = imports::find(&self.data, item)?;
        let app = self.clone();
        self.jobs.submit(
            Kind::Import,
            Some(item),
            format!("Import of {}", found.name),
            Box::new(move |job| {
                Import {
                    data: &app.data,
                    set,
                    language,
                    engines: app.engines.as_ref(),
                }
                .run(item, job)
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

    pub fn devices(&self) -> Result<Vec<Device>> {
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
        Ok(recording::scripts::sentences(language)
            .into_iter()
            .map(|s| SentenceView {
                take: takes.iter().find(|t| t.sentence == s.id).cloned(),
                id: s.id,
                text: s.text,
                style: s.style,
            })
            .collect())
    }

    pub fn start_recording(&self, device: &str, channel: u16, subject: Subject) -> Result<()> {
        recording::load_set(&self.data, subject.set)?;
        // The take is written to disk while it is recorded.
        self.require_disk()?;
        self.recorder
            .start(&self.data, self.capture.clone(), device, channel, subject)
    }

    pub fn stop_recording(&self) -> Result<Take> {
        let (subject, path) = self.recorder.stop()?;
        recording::finish_take(&self.data, &subject, &path)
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
