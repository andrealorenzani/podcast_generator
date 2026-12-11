// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording, saved voices and the choice after a training.

use std::path::{Path, PathBuf};

use serde::Serialize;
use uuid::Uuid;

use super::App;
use crate::actors::{ActorInput, Voice};
use crate::error::{Error, Result, refused};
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
