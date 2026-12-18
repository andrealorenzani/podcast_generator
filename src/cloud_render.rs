// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Rendering the missing lines of an episode on a rented GPU. No voice is ever trained
//! here: the saved voices and the text go up, audio clips come down.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use uuid::Uuid;

use crate::audio::check::generation_flags;
use crate::audio::read_wav;
use crate::cost::{Needs, Quote};
use crate::engine::VoiceSpec;
use crate::error::{Result, failed, invalid, refused};
use crate::generation::{LineState, Manifest, Origin, ResolvedVoice, assemble_episode, clip_path};
use crate::jobs::Monitor;
use crate::rental::{Record, Rental, Session, Task};
use crate::settings::ModelSize;
use crate::store::{copy_tree, create_private_dir, write_json};
use crate::training::write_remote_scripts;

/// Disk of the rented machine, unless the owner chooses otherwise.
const DISK_GB: u32 = 40;
const MIN_DISK_GB: u32 = 30;
/// Renting, installing and downloading models, in hours (estimate).
const SETUP_HOURS: f64 = 0.25;

/// GPU memory that fits the chosen model (estimate).
pub fn gpu_ram_gb(model: ModelSize) -> u32 {
    match model {
        ModelSize::Large => 12,
        ModelSize::Small => 8,
    }
}

/// What a rendering machine needs for the model the voices were made with.
pub fn needs(model: ModelSize) -> Needs {
    Needs {
        gpu_ram_gb: gpu_ram_gb(model),
        min_gpu_ram_gb: gpu_ram_gb(model),
        disk_gb: DISK_GB,
        min_disk_gb: MIN_DISK_GB,
    }
}

/// Size of the models the rented machine downloads (estimate).
pub fn model_gb(model: ModelSize) -> f64 {
    match model {
        ModelSize::Large => 6.0,
        ModelSize::Small => 4.0,
    }
}

/// Hours of the machine setup (estimate).
pub const fn setup_hours() -> f64 {
    SETUP_HOURS
}

/// Hours of the rendering itself for an amount of audio.
pub fn work_hours(audio_seconds: f64, model: ModelSize) -> f64 {
    let ratio = match model {
        ModelSize::Large => 0.8,
        ModelSize::Small => 0.5,
    };
    audio_seconds / 3600.0 * ratio
}

/// Estimated hours of rental for an amount of audio.
pub fn estimated_hours(audio_seconds: f64, model: ModelSize) -> f64 {
    SETUP_HOURS + work_hours(audio_seconds, model)
}

pub const MIXED_WARNING: &str = "Some lines of this episode were made on this laptop and the \
others will be made on the rented machine: the two may sound slightly different. Listen before \
publishing.";

/// Writes the voices and the pending lines, nothing else.
pub fn build_bundle(manifest: &Manifest, voices: &[ResolvedVoice], folder: &Path) -> Result<usize> {
    create_private_dir(folder)?;
    let mut sent_voices: Vec<Uuid> = Vec::new();
    let mut voice_list: Vec<Value> = Vec::new();
    let mut lines: Vec<Value> = Vec::new();
    let mut keys: Vec<&str> = Vec::new();
    for line in &manifest.lines {
        if line.state != LineState::Pending || keys.contains(&line.key.as_str()) {
            continue;
        }
        keys.push(&line.key);
        let index = match sent_voices.iter().position(|v| *v == line.actor_id) {
            Some(index) => index,
            None => {
                let voice = voices
                    .iter()
                    .find(|v| v.actor_id == line.actor_id)
                    .ok_or_else(|| invalid("an actor of this episode has no voice"))?;
                let index = sent_voices.len();
                let sub = format!("voices/{index}");
                create_private_dir(&folder.join(&sub))?;
                voice_list.push(match &voice.spec {
                    VoiceSpec::Trained { model_dir, speaker } => {
                        copy_tree(model_dir, &folder.join(&sub).join("checkpoint"))?;
                        json!({"kind": "trained", "model_dir": format!("{sub}/checkpoint"),
                               "speaker": speaker})
                    }
                    VoiceSpec::Cloned {
                        model,
                        reference,
                        reference_text,
                    } => {
                        fs::copy(reference, folder.join(&sub).join("reference.wav"))?;
                        json!({"kind": "cloned", "model": model,
                               "reference": format!("{sub}/reference.wav"),
                               "reference_text": reference_text})
                    }
                    VoiceSpec::Design { .. } => {
                        return Err(refused(
                            "press Preview on the described actors first, to fix their voice",
                        ));
                    }
                });
                sent_voices.push(line.actor_id);
                index
            }
        };
        let mut entry = json!({
            "key": line.key, "voice": index, "text": line.text,
            "language": manifest.language.model_name(), "seed": line.seed,
        });
        let voice = voices.iter().find(|v| v.actor_id == line.actor_id);
        if let Some(emotion) = voice.and_then(|v| v.emotion(line, manifest.language)) {
            entry["emotion"] = json!(emotion.name);
            if let Some(reference) = emotion.reference {
                let name = format!(
                    "voices/{index}/references/{}/{}.wav",
                    manifest.language.code(),
                    emotion.name
                );
                let target = folder.join(&name);
                if let Some(parent) = target.parent() {
                    create_private_dir(parent)?;
                }
                fs::copy(&reference.audio, &target)?;
                entry["reference"] = json!(name);
                entry["reference_text"] = json!(reference.text);
                entry["reference_model"] = json!(reference.model);
            }
        }
        lines.push(entry);
    }
    write_json(
        &folder.join("job.json"),
        &json!({"mode": "render", "voices": voice_list, "lines": lines}),
    )?;
    write_remote_scripts(folder)?;
    Ok(lines.len())
}

pub struct CloudRender<'a> {
    pub rental: Rental<'a>,
    pub episode_id: Uuid,
    /// Folder of the episode.
    pub episode: &'a Path,
    /// Scratch folder of the job.
    pub work: &'a Path,
    pub title: &'a str,
}

impl CloudRender<'_> {
    pub fn run(
        &self,
        quote: &Quote,
        manifest: &mut Manifest,
        voices: &[ResolvedVoice],
        job: Uuid,
        monitor: &dyn Monitor,
    ) -> Result<String> {
        if manifest.pending() == 0 {
            return Err(refused(
                "every line is already generated: there is nothing to rent",
            ));
        }
        if manifest.done_by(Origin::Local) > 0 {
            monitor.log(MIXED_WARNING);
        }
        manifest.save(self.episode)?;
        let bundle = self.work.join("bundle");
        monitor.progress(0.01, "preparing the upload");
        let sent = build_bundle(manifest, voices, &bundle)?;
        let task = Task::Render {
            episode: self.episode_id,
            title: self.title.to_string(),
        };
        let outcome = self
            .rental
            .run(quote, job, self.work, task, monitor, |session| {
                session.start(&bundle)?;
                self.fetch(session, monitor)
            });
        self.finish(manifest, sent, outcome, monitor)
    }

    /// Follows a rendering started by an earlier run of the app, and fetches it.
    /// `manifest` is the one saved with the episode.
    pub fn resume(
        &self,
        record: Record,
        manifest: &mut Manifest,
        monitor: &dyn Monitor,
    ) -> Result<String> {
        let sent = manifest.pending();
        let outcome = self.rental.resume(record, self.work, monitor, |session| {
            self.fetch(session, monitor)
        });
        self.finish(manifest, sent, outcome, monitor)
    }

    fn fetch(&self, session: &Session, monitor: &dyn Monitor) -> Result<()> {
        session.follow()?;
        monitor.progress(0.88, "downloading the audio");
        session.download("/workspace/job/out/clips", &self.work.join("download"))
    }

    fn finish(
        &self,
        manifest: &mut Manifest,
        sent: usize,
        outcome: Result<()>,
        monitor: &dyn Monitor,
    ) -> Result<String> {
        // Clips that arrived are kept even if the job failed afterwards.
        let download = self.work.join("download");
        let received = self.collect(manifest, &download);
        if Record::load(self.work).map_or(true, |r| r.finished) {
            let _ = fs::remove_dir_all(self.work.join("bundle"));
            let _ = fs::remove_dir_all(&download);
        }
        let received = received?;
        outcome?;
        if manifest.pending() > 0 {
            return Err(failed(format!(
                "only {received} of {sent} lines came back; encode again to finish the others"
            )));
        }
        monitor.progress(0.98, "joining the episode");
        assemble_episode(manifest, self.episode, self.title)?;
        let flagged = manifest
            .lines
            .iter()
            .filter(|l| l.state == LineState::Flagged)
            .count();
        Ok(format!(
            "The episode is ready ({received} lines made on the rented machine, {flagged} to check)."
        ))
    }

    fn collect(&self, manifest: &mut Manifest, clips: &Path) -> Result<usize> {
        let pending: Vec<(String, String, u64)> = manifest
            .lines
            .iter()
            .filter(|l| l.state == LineState::Pending)
            .map(|l| (l.key.clone(), l.text.clone(), l.seed))
            .collect();
        let mut received = 0;
        for (key, text, seed) in pending {
            let source = clips.join(format!("{key}.wav"));
            // Only readable audio is accepted from the rented machine.
            let Ok(audio) = read_wav(&source) else {
                continue;
            };
            let target = clip_path(self.episode, &key);
            if let Some(parent) = target.parent() {
                create_private_dir(parent)?;
            }
            fs::copy(&source, target)?;
            manifest.finish(&key, seed, &generation_flags(&audio, &text), Origin::Cloud);
            received += 1;
        }
        manifest.save(self.episode)?;
        Ok(received)
    }
}

#[cfg(test)]
mod tests;
