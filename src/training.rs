// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Training a voice on a rented GPU: the owner's choices, local checks, upload, remote
//! training, download, checksum verification, and the choice of the best checkpoint.
//!
//! Only the owner starts a training; nothing in episode generation calls this module.

mod choices;
mod readiness;

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

pub use choices::{
    ASSUMED_HOURS_PER_EPOCH, Detail, NEEDS, Plan, TrainingInput, chosen_languages, estimated_hours,
    fixed_hours, measured_hours_per_epoch, model_gb, work_hours,
};
pub use readiness::{Need, Readiness, readiness};

use crate::audio::check::{MAX_CLIP_SECONDS, MIN_CLIP_SECONDS, analyse, take_warnings};
use crate::audio::clean::Verdict;
use crate::audio::{MODEL_SAMPLE_RATE, read_wav, resample, write_wav};
use crate::cost::Quote;
use crate::engine::{EngineFactory, VoiceSpec};
use crate::error::{Error, Result, failed, invalid, refused};
use crate::jobs::Monitor;
use crate::models;
use crate::python_env::write_scripts;
use crate::recording::{self, RecordingSet};
use crate::rental::{Record, Rental, Session, Task};
use crate::settings::ModelSize;
use crate::store::{
    DataDir, copy_tree, create_private_dir, is_safe_relative, read_json, sha256_file, write_atomic,
    write_json,
};
use crate::text::Language;
use crate::voices::{self, VoiceMeta};

/// Free space needed on the laptop for the downloaded checkpoints.
const LOCAL_FREE_BYTES: u64 = 15_000_000_000;
const TRIAL_CLIPS: usize = 12;
/// Name of the speaker inside every trained checkpoint.
const SPEAKER: &str = "owner";
/// The same sentences are rendered by every checkpoint, to compare them.
const TEST_SENTENCES: [(Language, &str); 4] = [
    (
        Language::It,
        "Ciao a tutti, e benvenuti a una nuova puntata del nostro podcast.",
    ),
    (
        Language::It,
        "Davvero? Non me l'aspettavo proprio: raccontami com'è andata!",
    ),
    (
        Language::En,
        "Hello everyone, and welcome to a new episode of our podcast.",
    ),
    (
        Language::En,
        "Really? I did not expect that at all: tell me how it went!",
    ),
];

#[derive(Debug, Clone)]
pub struct Clip {
    pub path: PathBuf,
    pub text: String,
    pub language: Language,
    /// Emotional style it was read in.
    pub style: String,
    pub seconds: f64,
}

/// The result of the local check, shown before anything is rented.
#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    /// Recordings that will not be used, and why.
    pub problems: Vec<String>,
    pub clips: usize,
    pub minutes: f64,
    pub held_out: usize,
    pub readiness: Readiness,
    pub trial_passed: bool,
}

/// What the recordings give for a training.
#[derive(Debug, Default)]
pub struct Selection {
    pub clips: Vec<Clip>,
    pub problems: Vec<String>,
    /// Recordings without a transcript.
    pub untranscribed: Vec<(Language, String)>,
}

/// The usable clips of the chosen languages, and what is wrong with the others.
pub fn select_clips(
    data: &DataDir,
    set: &RecordingSet,
    languages: &[Language],
) -> Result<Selection> {
    let mut out = Selection::default();
    for &language in languages {
        for take in recording::latest_takes(data, set.id, language)? {
            // The cleaned copy is the one that is uploaded, so it is the one that is judged.
            let path = recording::training_path(data, set.id, language, &take);
            let mut reject = |why: &str| {
                out.problems
                    .push(format!("Sentence {}: {why}", take.sentence))
            };
            if take.text.trim().is_empty() {
                reject("it has no transcript");
                out.untranscribed.push((language, take.sentence.clone()));
                continue;
            }
            let Ok(audio) = read_wav(&path) else {
                reject("the audio file is missing or damaged: record it again");
                continue;
            };
            // Length, clipping, silence and noise are measured again on the file.
            let blocking: Vec<String> = take_warnings(&analyse(&audio))
                .into_iter()
                .filter(|w| w.blocking)
                .map(|w| w.message)
                .collect();
            if blocking.is_empty() {
                // Kept, but the owner is told (REQ-137).
                let why = take.clean.as_ref().and_then(|c| match c.report {
                    Verdict::Clipped | Verdict::TooQuiet => c.report.reason(),
                    _ => None,
                });
                if let Some(why) = why {
                    out.problems
                        .push(format!("Sentence {}: {why}", take.sentence));
                }
                out.clips.push(Clip {
                    path,
                    text: take.text,
                    language,
                    style: take.style,
                    seconds: audio.seconds(),
                });
            } else {
                reject(&blocking.join("; "));
            }
        }
    }
    Ok(out)
}

/// Keeps 5% of the clips (at least one) out of training, spread over the recording.
pub fn split_holdout(clips: Vec<Clip>) -> (Vec<Clip>, Vec<Clip>) {
    let count = if clips.len() < 2 {
        0
    } else {
        ((clips.len() as f64 * 0.05).round() as usize).max(1)
    };
    let step = clips.len().checked_div(count).unwrap_or(0);
    let mut train = Vec::new();
    let mut held = Vec::new();
    for (i, clip) in clips.into_iter().enumerate() {
        if step > 0 && i % step == step - 1 && held.len() < count {
            held.push(clip);
        } else {
            train.push(clip);
        }
    }
    (train, held)
}

pub fn check(data: &DataDir, id: Uuid, languages: &[Language]) -> Result<CheckReport> {
    let set = recording::load_set(data, id)?;
    let selection = select_clips(data, &set, languages)?;
    let readiness = readiness(&selection.clips, &selection.untranscribed, languages);
    let minutes = selection.clips.iter().map(|c| c.seconds).sum::<f64>() / 60.0;
    let count = selection.clips.len();
    let (_, held) = split_holdout(selection.clips);
    Ok(CheckReport {
        problems: selection.problems,
        clips: count,
        minutes,
        held_out: held.len(),
        readiness,
        trial_passed: set.trial_passed,
    })
}

/// Refuses a training until the recordings are enough.
pub fn require_ready(report: &CheckReport) -> Result<()> {
    if report.readiness.passed {
        return Ok(());
    }
    let missing = &report.readiness.missing;
    let first: Vec<&str> = missing.iter().take(3).map(String::as_str).collect();
    Err(refused(format!(
        "the recordings are not complete yet ({} things missing): {}",
        missing.len(),
        first.join("; ")
    )))
}

/// What went into a bundle.
#[derive(Debug)]
pub struct Bundle {
    pub reference_text: String,
    /// Hours of audio the training goes through.
    pub audio_hours: f64,
}

/// Writes everything the rented machine needs into `folder`.
pub fn build_bundle(
    data: &DataDir,
    set: &RecordingSet,
    plan: &Plan,
    model: ModelSize,
    folder: &Path,
) -> Result<Bundle> {
    let mut clips = select_clips(data, set, &plan.languages)?.clips;
    if plan.trial {
        clips.truncate(TRIAL_CLIPS);
    }
    let audio_hours = clips.iter().map(|c| c.seconds).sum::<f64>() / 3600.0;
    let (train, held) = split_holdout(clips);
    // The same reference clip, of about eight seconds, is used on every line; a calm
    // one if there is any.
    let distance = |c: &Clip| {
        let calm = if c.style == recording::scripts::NEUTRAL {
            0.0
        } else {
            100.0
        };
        calm + (c.seconds - 8.0).abs()
    };
    let reference = train
        .iter()
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .ok_or_else(|| invalid("there are no clips to train on"))?
        .clone();
    create_private_dir(&folder.join("clips"))?;
    let convert = |source: &Path, target: &Path| -> Result<()> {
        let audio = resample(&read_wav(source)?, MODEL_SAMPLE_RATE)?;
        debug_assert!((MIN_CLIP_SECONDS..=MAX_CLIP_SECONDS + 0.1).contains(&audio.seconds()));
        write_wav(target, &audio, 16)
    };
    convert(&reference.path, &folder.join("ref.wav"))?;
    let mut number = 0;
    for (file, list) in [("train_raw.jsonl", &train), ("holdout.jsonl", &held)] {
        let mut lines = String::new();
        for clip in list {
            number += 1;
            let name = format!("clips/{number:04}.wav");
            convert(&clip.path, &folder.join(&name))?;
            lines.push_str(&format!(
                "{}\n",
                json!({
                    "audio": name, "text": clip.text, "ref_audio": "ref.wav",
                    "language": clip.language.model_name(), "style": clip.style,
                })
            ));
        }
        write_atomic(&folder.join(file), lines.as_bytes())?;
    }
    let sentences: Vec<_> = TEST_SENTENCES
        .iter()
        .map(|(language, text)| json!({"language": language.model_name(), "text": text}))
        .collect();
    write_json(
        &folder.join("job.json"),
        &json!({
            "mode": "train",
            "speaker": SPEAKER,
            "base_model": model.base_model(),
            "epochs": plan.epochs,
            "keep_checkpoints": plan.checkpoints,
            "batch_size": plan.batch_size,
            "learning_rate": plan.learning_rate,
            "test_sentences": sentences,
        }),
    )?;
    write_remote_scripts(folder)?;
    Ok(Bundle {
        reference_text: reference.text,
        audio_hours,
    })
}

/// The scripts of the rented machine, shared with cloud rendering.
pub fn write_remote_scripts(folder: &Path) -> Result<()> {
    write_scripts(folder, |name| {
        name == "models.json"
            || name == "speech.py"
            || name.starts_with("remote/")
            || name.starts_with("finetuning/")
    })?;
    write_atomic(
        &folder.join("run.sh"),
        b"#!/bin/bash\ncd \"$(dirname \"$0\")\"\nexec bash remote/run.sh\n",
    )
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckpointFile {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Checkpoint {
    pub name: String,
    pub files: Vec<CheckpointFile>,
    /// Test sentences rendered by this checkpoint, relative to the results folder.
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Results {
    checkpoints: Vec<Checkpoint>,
}

/// Downloaded checkpoints waiting for the owner's choice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Candidates {
    pub checkpoints: Vec<Checkpoint>,
    pub base_model: String,
    pub reference_text: String,
    pub sentences: Vec<String>,
}

/// Checks names and checksums of what was downloaded.
fn verify_results(folder: &Path) -> Result<Results> {
    let results: Results = read_json(&folder.join("results.json"))
        .map_err(|_| failed("the rented machine returned no result list"))?;
    if results.checkpoints.is_empty() {
        return Err(failed("the training produced no checkpoint"));
    }
    for checkpoint in &results.checkpoints {
        let simple = is_safe_relative(&checkpoint.name) && !checkpoint.name.contains('/');
        if !simple || checkpoint.files.is_empty() {
            return Err(failed("the result list is not valid"));
        }
        for file in &checkpoint.files {
            let path = folder.join(&checkpoint.name).join(&file.path);
            if !is_safe_relative(&file.path)
                || !path.is_file()
                || sha256_file(&path)? != file.sha256
            {
                return Err(failed(format!(
                    "checksum mismatch in {}: the download is damaged",
                    checkpoint.name
                )));
            }
        }
        if !checkpoint.samples.iter().all(|s| is_safe_relative(s)) {
            return Err(failed("the result list is not valid"));
        }
    }
    Ok(results)
}

/// What is needed to finish a training, also after the app was closed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrainingTask {
    pub voice: Uuid,
    pub plan: Plan,
    pub reference_text: String,
    pub base_model: String,
    pub audio_hours: f64,
}

/// A training that succeeded.
#[derive(Debug)]
pub struct Done {
    pub message: String,
    /// GPU hours per epoch and hour of audio, if it could be measured.
    pub hours_per_epoch: Option<f64>,
}

struct Fetched {
    misreads: usize,
    training_seconds: Option<u64>,
}

pub struct TrainingRun<'a> {
    pub data: &'a DataDir,
    pub rental: Rental<'a>,
    pub engines: &'a dyn EngineFactory,
}

impl TrainingRun<'_> {
    /// The whole job for a confirmed quote.
    pub fn run(
        &self,
        quote: &Quote,
        voice: Uuid,
        job: Uuid,
        monitor: &dyn Monitor,
    ) -> Result<Done> {
        let plan = quote
            .training
            .clone()
            .ok_or_else(|| refused("this price is not for a training"))?;
        require_ready(&check(self.data, voice, &plan.languages)?)?;
        let free = self.rental.system.free_disk_bytes(self.data.root());
        if free.is_some_and(|f| f < LOCAL_FREE_BYTES) {
            return Err(refused(
                "free at least 15 GB of disk space for the downloaded model",
            ));
        }
        let set = recording::load_set(self.data, voice)?;
        let work = self.data.job_work(job);
        monitor.progress(0.01, "preparing the clips");
        let bundle = work.join("bundle");
        let built = build_bundle(self.data, &set, &plan, quote.model_size, &bundle)?;
        let task = TrainingTask {
            voice,
            plan,
            reference_text: built.reference_text,
            base_model: quote.model_size.base_model().to_string(),
            audio_hours: built.audio_hours,
        };
        let outcome = self.rental.run(
            quote,
            job,
            &work,
            Task::Training(task.clone()),
            monitor,
            |session| {
                session.start(&bundle)?;
                self.fetch(session, &task, &work, monitor)
            },
        );
        self.finish(&task, &work, outcome, monitor)
    }

    /// Follows a training started by an earlier run of the app, and fetches it.
    pub fn resume(&self, record: Record, monitor: &dyn Monitor) -> Result<Done> {
        let Task::Training(task) = record.task.clone() else {
            return Err(failed("this rental is not a training"));
        };
        let work = self.data.job_work(record.job);
        let outcome = self.rental.resume(record, &work, monitor, |session| {
            self.fetch(session, &task, &work, monitor)
        });
        self.finish(&task, &work, outcome, monitor)
    }

    /// Waits for the end of the remote job and brings the checkpoints here.
    fn fetch(
        &self,
        session: &Session,
        task: &TrainingTask,
        work: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Fetched> {
        let followed = session.follow()?;
        for misread in &followed.status.misreads {
            monitor.log(&format!("check this recording: {misread}"));
        }
        monitor.progress(0.88, "downloading the model");
        let download = work.join("download");
        session.download("/workspace/job/out/results", &download)?;
        let results = verify_results(&download)?;
        let target = self.data.candidates(task.voice);
        let _ = fs::remove_dir_all(&target);
        create_private_dir(&target)?;
        copy_tree(&download, &target)?;
        fs::copy(work.join("bundle/ref.wav"), target.join("reference.wav"))?;
        write_json(
            &target.join("candidates.json"),
            &Candidates {
                checkpoints: results.checkpoints,
                base_model: task.base_model.clone(),
                reference_text: task.reference_text.clone(),
                sentences: TEST_SENTENCES.iter().map(|s| s.1.to_string()).collect(),
            },
        )?;
        Ok(Fetched {
            misreads: followed.status.misreads.len(),
            training_seconds: followed.training_seconds,
        })
    }

    fn finish(
        &self,
        task: &TrainingTask,
        work: &Path,
        outcome: Result<Fetched>,
        monitor: &dyn Monitor,
    ) -> Result<Done> {
        // Clips and downloads are copies; the recordings stay where they are. They are
        // still needed while the machine is rented.
        if Record::load(work).map_or(true, |r| r.finished) {
            let _ = fs::remove_dir_all(work.join("bundle"));
            let _ = fs::remove_dir_all(work.join("download"));
        }
        let fetched = outcome?;
        let note = if fetched.misreads > 0 {
            format!(
                " {} recordings may be misread: see the log.",
                fetched.misreads
            )
        } else {
            String::new()
        };
        let hours_per_epoch = fetched.training_seconds.and_then(|seconds| {
            measured_hours_per_epoch(seconds, task.plan.epochs, task.audio_hours)
        });
        let message = if task.plan.trial {
            monitor.progress(0.97, "loading the result on this laptop");
            self.try_on_laptop(task.voice)?;
            let mut set = recording::load_set(self.data, task.voice)?;
            set.trial_passed = true;
            recording::save_set(self.data, &set)?;
            let _ = fs::remove_dir_all(self.data.candidates(task.voice));
            format!(
                "The trial worked, including loading the result here. You can start the full training.{note}"
            )
        } else {
            format!("Training finished: listen to the samples and choose the best one.{note}")
        };
        Ok(Done {
            message,
            hours_per_epoch,
        })
    }

    /// The last link of the chain: the downloaded model speaks on this computer.
    fn try_on_laptop(&self, voice: Uuid) -> Result<()> {
        let candidates = load_candidates(self.data, voice)?;
        let checkpoint = candidates
            .checkpoints
            .first()
            .ok_or_else(|| failed("no checkpoint to try"))?;
        let mut engine = self.engines.load(&VoiceSpec::Trained {
            model_dir: self.data.candidates(voice).join(&checkpoint.name),
            speaker: SPEAKER.into(),
        })?;
        let audio = engine.render(TEST_SENTENCES[0].1, TEST_SENTENCES[0].0, 1, None)?;
        if audio.samples.is_empty() {
            return Err(failed("the trained model produced no sound"));
        }
        Ok(())
    }
}

pub fn load_candidates(data: &DataDir, voice: Uuid) -> Result<Candidates> {
    let path = data.candidates(voice).join("candidates.json");
    if !path.exists() {
        return Err(Error::NotFound(
            "there is nothing to listen to for this voice".into(),
        ));
    }
    read_json(&path)
}

/// The sample `index` of a checkpoint.
pub fn sample_path(data: &DataDir, voice: Uuid, checkpoint: &str, index: usize) -> Result<PathBuf> {
    let candidates = load_candidates(data, voice)?;
    candidates
        .checkpoints
        .iter()
        .find(|c| c.name == checkpoint)
        .and_then(|c| c.samples.get(index))
        .map(|s| data.candidates(voice).join(s))
        .ok_or_else(|| Error::NotFound("no such sample".into()))
}

/// The usable takes of a recording, as possible reference clips of the emotional styles.
fn reference_candidates(data: &DataDir, voice: Uuid) -> Vec<voices::Candidate> {
    let mut out = Vec::new();
    for language in [Language::It, Language::En] {
        for take in recording::latest_takes(data, voice, language).unwrap_or_default() {
            if take.usable() {
                out.push(voices::Candidate {
                    language,
                    style: take.style.clone(),
                    source: recording::training_path(data, voice, language, &take),
                    text: take.text.clone(),
                    seconds: take.seconds,
                    take: take.file.clone(),
                });
            }
        }
    }
    out
}

/// Saves the chosen checkpoint as the voice and deletes the other downloads.
pub fn choose(data: &DataDir, voice: Uuid, checkpoint: &str, now: u64) -> Result<VoiceMeta> {
    let set = recording::load_set(data, voice)?;
    let candidates = load_candidates(data, voice)?;
    if !candidates.checkpoints.iter().any(|c| c.name == checkpoint) {
        return Err(Error::NotFound("no such checkpoint".into()));
    }
    let languages = [Language::It, Language::En]
        .into_iter()
        .filter(|l| recording::latest_takes(data, voice, *l).is_ok_and(|t| !t.is_empty()))
        .collect();
    let folder = data.candidates(voice);
    let meta = VoiceMeta {
        id: voice,
        name: set.name,
        speaker: SPEAKER.into(),
        languages,
        base_revision: models::revision(&candidates.base_model),
        base_model: candidates.base_model,
        runtime: [
            ("qwen-tts".to_string(), models::QWEN_TTS_VERSION.to_string()),
            ("python".to_string(), "3.12".to_string()),
        ]
        .into(),
        checkpoint: checkpoint.to_string(),
        reference_text: candidates.reference_text,
        owner: set.owner,
        consent: set.consent,
        created: now,
        files: Vec::new(),
    };
    let saved = voices::install_with_references(
        data,
        meta,
        &folder.join(checkpoint),
        &folder.join("reference.wav"),
        &reference_candidates(data, voice),
    )?;
    fs::remove_dir_all(folder)?;
    Ok(saved)
}

#[cfg(test)]
mod tests;
