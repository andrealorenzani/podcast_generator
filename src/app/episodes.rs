// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Episodes and local encoding: parsing, voices, previews, the speed check.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::App;
use crate::actors::Voice;
use crate::audio::{read_wav, write_wav};
use crate::engine::VoiceSpec;
use crate::episode::{self, Episode, EpisodeChange};
use crate::error::{Error, Result, failed, invalid, refused};
use crate::generation::{
    Manifest, Origin, ResolvedVoice, assemble_episode, clip_path, plan, render_pending,
    speed_advice,
};
use crate::jobs::{Job, Kind, Monitor};
use crate::recording;
use crate::store::{
    create_private_dir, read_json_or_default, sha256_file, write_atomic, write_json,
};
use crate::text::split::{Segment, segments};
use crate::text::{self, Language, Parsed};

#[derive(Debug, Serialize)]
pub struct EpisodeText {
    #[serde(flatten)]
    pub episode: Episode,
    pub text: String,
}

/// The last measured speed of this laptop.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Speed {
    pub ratio: Option<f64>,
    pub peak_memory_mb: Option<u64>,
}

/// What the encoding popup shows before starting.
#[derive(Debug, Serialize)]
pub struct EncodeOptions {
    pub audio_seconds: f64,
    /// `None` until the speed has been measured on this laptop.
    pub local_seconds: Option<f64>,
    pub local_cost_usd: f64,
    pub cloud_hours: f64,
    /// Rough cost at the price limit; the real price is asked before renting.
    pub cloud_max_cost_usd: f64,
    pub errors: Vec<String>,
    /// Shown when the episode already has lines made in the cloud.
    pub warning: Option<String>,
    pub speed_advice: Option<String>,
}

const PREVIEW_TEXT: [&str; 2] = [
    "Ciao, questa è la mia voce. Benvenuti al podcast!",
    "Hello, this is my voice. Welcome to the podcast!",
];
/// The sentence a designed voice speaks to become its fixed reference.
const REFERENCE_TEXT: [&str; 2] = [
    "Buongiorno a tutti, oggi parliamo di una storia curiosa che mi è capitata la settimana scorsa.",
    "Good morning everyone, today we are talking about a curious thing that happened to me last week.",
];
const SPEED_TEXT: [&str; 3] = [
    "This is a test of how quickly this computer can speak.",
    "The seven forty-five train left twenty minutes late, which happens almost every Monday.",
    "When the test is over, you will see how long one hour of audio would take.",
];

fn pick(texts: &[&'static str; 2], language: Language) -> &'static str {
    match language {
        Language::It => texts[0],
        Language::En => texts[1],
    }
}

impl App {
    pub fn episode_text(&self, id: Uuid) -> Result<EpisodeText> {
        Ok(EpisodeText {
            episode: episode::load(&self.data, id)?,
            text: episode::text(&self.data, id)?,
        })
    }

    pub fn create_episode(&self, title: &str, language: Language) -> Result<Episode> {
        episode::create(&self.data, title, language, self.system.now())
    }

    pub fn save_episode(&self, id: Uuid, change: &EpisodeChange) -> Result<Episode> {
        episode::save(&self.data, id, change, self.system.now())
    }

    pub fn parse(&self, text: &str, format: Option<text::Format>) -> Parsed {
        text::parse(text, format, &self.config.get().actors.names())
    }

    /// The text rewritten into another format, or the errors that stop it (REQ-134).
    pub fn reformat_text(
        &self,
        text: &str,
        from: text::Format,
        to: text::Format,
    ) -> std::result::Result<String, Vec<text::Diagnostic>> {
        text::reformat(text, from, to, &self.config.get().actors.names())
    }

    /// Writes episode text to a file the owner chose: temporary file, `fsync`, rename.
    /// The episode and the editor are not touched.
    pub fn save_text_file(&self, to: &Path, content: &str) -> Result<PathBuf> {
        if content.len() > text::MAX_TEXT_BYTES {
            return Err(invalid("the text is larger than 1 MB: split the episode"));
        }
        if to.file_name().is_none() || to.is_dir() {
            return Err(invalid("choose a file name"));
        }
        crate::store::write_atomic(to, content.as_bytes())?;
        Ok(to.to_path_buf())
    }

    /// The sentences of an episode, refusing a text that still has errors.
    pub(super) fn script(&self, id: Uuid) -> Result<(Episode, Vec<Segment>)> {
        let episode = episode::load(&self.data, id)?;
        let parsed = self.parse(&episode::text(&self.data, id)?, episode.format);
        if let Some(error) = parsed
            .diagnostics
            .iter()
            .find(|d| d.severity == text::Severity::Error)
        {
            return Err(invalid(format!(
                "fix the text first. Line {}: {}",
                error.line, error.message
            )));
        }
        let config = self.config.get();
        let segments = segments(
            &parsed.turns,
            episode.language,
            config.pronunciations.for_language(episode.language),
        );
        if segments.is_empty() {
            return Err(invalid("there is nothing to read: write the episode first"));
        }
        Ok((episode, segments))
    }

    fn reference_files(&self, actor: Uuid) -> (PathBuf, PathBuf) {
        let folder = self.data.actor(actor);
        (folder.join("reference.wav"), folder.join("reference.txt"))
    }

    /// Creates the fixed sample of a described voice, once.
    fn design(
        &self,
        actor: Uuid,
        description: &str,
        language: Language,
        monitor: &dyn Monitor,
    ) -> Result<String> {
        monitor.log("creating the voice from its description (done only once)");
        let text = pick(&REFERENCE_TEXT, language);
        let audio = self
            .engines
            .load(&VoiceSpec::Design {
                description: description.to_string(),
            })?
            .render(text, language, 1, None)?;
        let (wav, transcript) = self.reference_files(actor);
        create_private_dir(&self.data.actor(actor))?;
        write_wav(&wav, &audio, 16)?;
        write_atomic(&transcript, text.as_bytes())?;
        let hash = sha256_file(&wav)?;
        self.config.update(|c| {
            if let Voice::Description { reference, .. } = &mut c.actors.get_mut(actor)?.voice {
                *reference = Some(hash.clone());
            }
            Ok(())
        })?;
        Ok(hash)
    }

    /// The voices of the named actors. With `monitor`, a described voice without its
    /// sample gets one; without it, that is an error.
    pub(super) fn resolve_voices(
        &self,
        names: &[&str],
        language: Language,
        monitor: Option<&dyn Monitor>,
    ) -> Result<Vec<ResolvedVoice>> {
        let config = self.config.get();
        let mut out: Vec<ResolvedVoice> = Vec::new();
        for name in names {
            let actor = config
                .actors
                .by_name(name)
                .ok_or_else(|| invalid(format!("unknown actor '{name}'")))?;
            if out.iter().any(|v| v.actor_id == actor.id) {
                continue;
            }
            let mut styles = None;
            let (spec, fingerprint) = match &actor.voice {
                Voice::Model { voice_id } => {
                    let meta = crate::voices::verify(&self.data, *voice_id)?;
                    let spec = VoiceSpec::Trained {
                        model_dir: crate::voices::model_dir(&self.data, *voice_id),
                        speaker: meta.speaker.clone(),
                    };
                    styles = Some(crate::voices::style_set(&self.data, *voice_id, &meta));
                    (spec, meta.fingerprint())
                }
                Voice::Description {
                    description,
                    reference,
                } => {
                    let (wav, transcript) = self.reference_files(actor.id);
                    let kept = reference
                        .as_ref()
                        .filter(|hash| sha256_file(&wav).is_ok_and(|h| h == **hash));
                    let hash = match (kept, monitor) {
                        (Some(hash), _) => hash.clone(),
                        (None, Some(monitor)) => {
                            self.design(actor.id, description, language, monitor)?
                        }
                        (None, None) => {
                            return Err(refused(format!(
                                "press Preview on {} first, to fix its voice",
                                actor.name
                            )));
                        }
                    };
                    let model = config.model_size.base_model();
                    let spec = VoiceSpec::Cloned {
                        model: model.to_string(),
                        reference: wav,
                        reference_text: std::fs::read_to_string(transcript)?,
                    };
                    (spec, format!("{hash}:{model}"))
                }
            };
            out.push(ResolvedVoice {
                actor_id: actor.id,
                name: actor.name.clone(),
                fingerprint,
                spec,
                styles,
            });
        }
        Ok(out)
    }

    /// Plays a short sample of an actor's voice.
    pub fn preview_actor(self: &Arc<Self>, id: Uuid) -> Result<Job> {
        let name = self.config.get().actors.get(id)?.name.clone();
        let app = self.clone();
        let title = format!("Preview of {name}");
        self.jobs.submit(
            Kind::Preview,
            Some(id),
            title,
            Box::new(move |job| {
                let language = Language::It;
                let voice = app
                    .resolve_voices(&[&name], language, Some(job))?
                    .pop()
                    .ok_or_else(|| failed("no voice"))?;
                job.progress(0.5, "speaking");
                let audio = app.engines.load(&voice.spec)?.render(
                    pick(&PREVIEW_TEXT, language),
                    language,
                    1,
                    None,
                )?;
                write_wav(&app.preview_file(id), &audio, 16)?;
                Ok("The preview is ready.".into())
            }),
        )
    }

    pub fn preview_file(&self, actor: Uuid) -> PathBuf {
        self.data.actor(actor).join("preview.wav")
    }

    fn speed_file(&self) -> PathBuf {
        self.data.root().join("speed.json")
    }

    pub fn speed(&self) -> Speed {
        read_json_or_default(&self.speed_file()).unwrap_or_default()
    }

    /// Any voice that can be used to measure the speed.
    fn any_voice(&self) -> Result<VoiceSpec> {
        let config = self.config.get();
        let base = config.model_size.base_model().to_string();
        for actor in &config.actors.0 {
            if let Ok(mut voices) = self.resolve_voices(&[&actor.name], Language::En, None)
                && let Some(voice) = voices.pop()
            {
                return Ok(voice.spec);
            }
        }
        for set in recording::list_sets(&self.data)? {
            for language in [Language::En, Language::It] {
                let take = recording::latest_takes(&self.data, set.id, language)?
                    .into_iter()
                    .find(recording::Take::usable);
                if let Some(take) = take {
                    return Ok(VoiceSpec::Cloned {
                        model: base,
                        reference: recording::take_path(&self.data, set.id, language, &take),
                        reference_text: take.text,
                    });
                }
            }
        }
        Err(refused(
            "record one sentence, or press Preview on an actor, before measuring the speed",
        ))
    }

    /// Measures processing time against audio time, and the memory used.
    pub fn speed_check(self: &Arc<Self>) -> Result<Job> {
        let voice = self.any_voice()?;
        let app = self.clone();
        self.jobs.submit(
            Kind::SpeedCheck,
            None,
            "Speed check",
            Box::new(move |job| {
                job.progress(0.05, "loading the model");
                let mut engine = app.engines.load(&voice)?;
                let started = Instant::now();
                let mut audio_seconds = 0.0;
                for (i, sentence) in SPEED_TEXT.iter().enumerate() {
                    job.check_cancelled()?;
                    job.progress(0.2 + 0.25 * i as f32, "speaking");
                    audio_seconds += engine.render(sentence, Language::En, 1, None)?.seconds();
                }
                if audio_seconds <= 0.0 {
                    return Err(failed("the engine produced no sound"));
                }
                let speed = Speed {
                    ratio: Some(started.elapsed().as_secs_f64() / audio_seconds),
                    peak_memory_mb: engine.peak_memory_mb(),
                };
                write_json(&app.speed_file(), &speed)?;
                Ok(speed_report(&speed))
            }),
        )
    }

    pub fn encode_options(&self, id: Uuid) -> Result<EncodeOptions> {
        let episode = episode::load(&self.data, id)?;
        let parsed = self.parse(&episode::text(&self.data, id)?, episode.format);
        let config = self.config.get();
        let audio_seconds = parsed.estimated_seconds();
        let speed = self.speed();
        let cloud_hours = crate::cloud_render::estimated_hours(audio_seconds, config.model_size);
        let manifest = Manifest::load(&self.data.episode(id))?;
        Ok(EncodeOptions {
            audio_seconds,
            local_seconds: speed.ratio.map(|r| r * audio_seconds),
            local_cost_usd: 0.0,
            cloud_hours,
            cloud_max_cost_usd: cloud_hours * config.limits.max_price_per_hour,
            errors: parsed
                .diagnostics
                .iter()
                .filter(|d| d.severity == text::Severity::Error)
                .map(|d| format!("Line {}: {}", d.line, d.message))
                .collect(),
            warning: manifest.filter(|m| m.done_by(Origin::Cloud) > 0).map(|_| {
                "Some lines of this episode were made on a rented machine: lines made now on \
                     this laptop may sound slightly different."
                    .to_string()
            }),
            speed_advice: speed.ratio.and_then(speed_advice),
        })
    }

    /// Queues the rendering of an episode on this laptop. Run again after an
    /// interruption, it generates only what is missing.
    pub fn encode_local(self: &Arc<Self>, id: Uuid) -> Result<Job> {
        // Problems in the text are reported now, not after hours in the queue.
        let (episode, _) = self.script(id)?;
        self.require_disk()?;
        let app = self.clone();
        let title = if episode.title.is_empty() {
            "Episode".to_string()
        } else {
            episode.title
        };
        let job_title = title.clone();
        self.jobs.submit(
            Kind::Generation,
            Some(id),
            job_title,
            Box::new(move |job| {
                let (episode, segments) = app.script(id)?;
                let names: Vec<&str> = segments.iter().map(|s| s.actor.as_str()).collect();
                let voices = app.resolve_voices(&names, episode.language, Some(job))?;
                let folder = app.data.episode(id);
                let previous = Manifest::load(&folder)?;
                let mut manifest = plan(
                    &segments,
                    &voices,
                    episode.language,
                    previous.as_ref(),
                    &folder,
                )?;
                if manifest.done_by(Origin::Cloud) > 0 && manifest.pending() > 0 {
                    job.log("this episode will mix lines made in the cloud and on this laptop");
                }
                let stats =
                    render_pending(&mut manifest, &folder, &voices, app.engines.as_ref(), job)?;
                job.progress(0.98, "joining the episode");
                assemble_episode(&manifest, &folder, &title)?;
                let mut message = "The episode is ready.".to_string();
                if stats.flagged > 0 {
                    message.push_str(&format!(
                        " {} lines still look wrong: listen to them and redo them.",
                        stats.flagged
                    ));
                }
                if let Some(advice) = stats.ratio().and_then(speed_advice) {
                    message.push(' ');
                    message.push_str(&advice);
                }
                Ok(message)
            }),
        )
    }

    pub fn lines(&self, id: Uuid) -> Result<Option<Manifest>> {
        episode::load(&self.data, id)?;
        Manifest::load(&self.data.episode(id))
    }

    fn manifest(&self, id: Uuid) -> Result<Manifest> {
        self.lines(id)?
            .ok_or_else(|| Error::NotFound("this episode has not been encoded yet".into()))
    }

    pub fn line_audio(&self, id: Uuid, index: usize) -> Result<PathBuf> {
        let manifest = self.manifest(id)?;
        let line = manifest
            .lines
            .get(index)
            .ok_or_else(|| Error::NotFound("no such line".into()))?;
        let path = clip_path(&self.data.episode(id), &line.key);
        // The file must be readable audio, not a half-written one.
        read_wav(&path).map_err(|_| Error::NotFound("this line is not generated yet".into()))?;
        Ok(path)
    }

    /// Generates one line again, then joins the episode again.
    pub fn redo_line(self: &Arc<Self>, id: Uuid, index: usize) -> Result<Job> {
        if self.jobs.is_active(id) {
            return Err(refused("wait until the episode has finished encoding"));
        }
        self.manifest(id)?.redo(&self.data.episode(id), index)?;
        self.encode_local(id)
    }

    /// The exported file: `wav`, `mp3` or `notes`.
    pub fn export_file(&self, id: Uuid, kind: &str) -> Result<PathBuf> {
        episode::load(&self.data, id)?;
        let name = match kind {
            "wav" => "episode.wav",
            "mp3" => "episode.mp3",
            "notes" => "notes.txt",
            _ => return Err(Error::NotFound("unknown kind of file".into())),
        };
        let path = self.data.episode(id).join("out").join(name);
        if path.is_file() {
            Ok(path)
        } else {
            Err(Error::NotFound("encode the episode first".into()))
        }
    }
}

fn speed_report(speed: &Speed) -> String {
    let ratio = speed.ratio.unwrap_or_default();
    let mut text = format!("One hour of audio takes about {ratio:.1} hours on this laptop.");
    if let Some(memory) = speed.peak_memory_mb {
        text.push_str(&format!(" Peak memory: {:.1} GB.", memory as f64 / 1024.0));
    }
    if let Some(advice) = speed_advice(ratio) {
        text.push(' ');
        text.push_str(&advice);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-005, REQ-007
    #[test]
    fn the_speed_report_shows_ratio_and_memory() {
        let slow = speed_report(&Speed {
            ratio: Some(8.2),
            peak_memory_mb: Some(7168),
        });
        assert!(slow.contains("8.2 hours") && slow.contains("7.0 GB") && slow.contains("Vast.ai"));
        let fast = speed_report(&Speed {
            ratio: Some(3.0),
            peak_memory_mb: None,
        });
        assert!(!fast.contains("Vast.ai") && !fast.contains("memory"));
    }
}
