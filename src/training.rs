// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Training a voice on a rented GPU: local checks, upload, remote training, download,
//! checksum verification, and the owner's choice of the best checkpoint.
//!
//! Only the owner starts a training; nothing in episode generation calls this module.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::json;
use uuid::Uuid;

use crate::audio::check::{MAX_CLIP_SECONDS, MIN_CLIP_SECONDS, analyse, take_warnings};
use crate::audio::{MODEL_SAMPLE_RATE, read_wav, resample, write_wav};
use crate::cost::Quote;
use crate::engine::{EngineFactory, VoiceSpec};
use crate::error::{Error, Result, failed, invalid, refused};
use crate::jobs::Monitor;
use crate::models;
use crate::python_env::write_scripts;
use crate::recording::{self, RecordingSet};
use crate::rental::Rental;
use crate::settings::ModelSize;
use crate::store::{
    DataDir, copy_tree, create_private_dir, is_safe_relative, read_json, sha256_file, write_atomic,
    write_json,
};
use crate::text::Language;
use crate::voices::{self, VoiceMeta};

/// GPU memory needed for training.
pub const GPU_RAM_GB: u32 = 24;
/// Disk of the rented machine.
pub const REMOTE_DISK_GB: u32 = 80;
/// Free space needed on the laptop for the downloaded checkpoints.
const LOCAL_FREE_BYTES: u64 = 15_000_000_000;
const TRIAL_CLIPS: usize = 12;
const MIN_TRIAL_CLIPS: usize = 5;
const MIN_FULL_MINUTES: f64 = 10.0;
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

/// Estimated GPU hours, used for the price shown before renting.
pub fn estimated_hours(trial: bool) -> f64 {
    if trial { 0.5 } else { 2.0 }
}

#[derive(Debug, Clone)]
pub struct Clip {
    pub path: PathBuf,
    pub text: String,
    pub language: Language,
    pub seconds: f64,
}

/// The result of the local check, shown before anything is rented.
#[derive(Debug, Clone, Serialize)]
pub struct CheckReport {
    pub problems: Vec<String>,
    pub clips: usize,
    pub minutes: f64,
    pub held_out: usize,
    pub ready_for_trial: bool,
    pub ready_for_training: bool,
    pub trial_passed: bool,
}

/// The usable clips of a recording, and what is wrong with the others.
pub fn select_clips(data: &DataDir, set: &RecordingSet) -> Result<(Vec<Clip>, Vec<String>)> {
    let mut clips = Vec::new();
    let mut problems = Vec::new();
    for language in [Language::It, Language::En] {
        for take in recording::latest_takes(data, set.id, language)? {
            let path = recording::take_path(data, set.id, language, &take);
            let mut reject =
                |why: &str| problems.push(format!("Sentence {}: {why}", take.sentence));
            if take.text.trim().is_empty() {
                reject("it has no transcript");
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
                clips.push(Clip {
                    path,
                    text: take.text,
                    language,
                    seconds: audio.seconds(),
                });
            } else {
                reject(&blocking.join("; "));
            }
        }
    }
    Ok((clips, problems))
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

pub fn check(data: &DataDir, id: Uuid) -> Result<CheckReport> {
    let set = recording::load_set(data, id)?;
    let (clips, mut problems) = select_clips(data, &set)?;
    let minutes = clips.iter().map(|c| c.seconds).sum::<f64>() / 60.0;
    let count = clips.len();
    let (_, held) = split_holdout(clips);
    let ready_for_trial = count >= MIN_TRIAL_CLIPS;
    let ready_for_training = ready_for_trial && minutes >= MIN_FULL_MINUTES;
    if !ready_for_trial {
        problems.push(format!(
            "Record at least {MIN_TRIAL_CLIPS} good sentences for a trial."
        ));
    } else if !ready_for_training {
        problems.push(format!(
            "A full training needs at least {MIN_FULL_MINUTES:.0} minutes; you have {minutes:.1}."
        ));
    }
    Ok(CheckReport {
        problems,
        clips: count,
        minutes,
        held_out: held.len(),
        ready_for_trial,
        ready_for_training,
        trial_passed: set.trial_passed,
    })
}

/// Whether a training of this kind may be started.
pub fn allowed(data: &DataDir, id: Uuid, trial: bool) -> Result<()> {
    let report = check(data, id)?;
    if trial && !report.ready_for_trial {
        return Err(refused(format!(
            "record at least {MIN_TRIAL_CLIPS} good sentences first"
        )));
    }
    if !trial && !report.ready_for_training {
        return Err(refused(format!(
            "record at least {MIN_FULL_MINUTES:.0} minutes of good sentences first"
        )));
    }
    if !trial && !report.trial_passed {
        return Err(refused(
            "run the short trial training first: it checks the whole chain",
        ));
    }
    Ok(())
}

/// Writes everything the rented machine needs into `folder`. Returns the reference text.
pub fn build_bundle(
    data: &DataDir,
    set: &RecordingSet,
    trial: bool,
    model: ModelSize,
    folder: &Path,
) -> Result<String> {
    let (mut clips, _) = select_clips(data, set)?;
    if trial {
        clips.truncate(TRIAL_CLIPS);
    }
    let (train, held) = split_holdout(clips);
    // The same reference clip, of about eight seconds, is used on every line.
    let reference = train
        .iter()
        .min_by(|a, b| (a.seconds - 8.0).abs().total_cmp(&(b.seconds - 8.0).abs()))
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
                    "language": clip.language.model_name(),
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
            "epochs": if trial { 1 } else { 6 },
            "keep_checkpoints": if trial { 1 } else { 2 },
            "batch_size": 2,
            "learning_rate": 2e-6,
            "test_sentences": sentences,
        }),
    )?;
    write_remote_scripts(folder)?;
    Ok(reference.text)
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
        trial: bool,
        job: Uuid,
        monitor: &dyn Monitor,
    ) -> Result<String> {
        allowed(self.data, voice, trial)?;
        let free = self.rental.system.free_disk_bytes(self.data.root());
        if free.is_some_and(|f| f < LOCAL_FREE_BYTES) {
            return Err(refused(
                "free at least 15 GB of disk space for the downloaded model",
            ));
        }
        let mut set = recording::load_set(self.data, voice)?;
        let work = self.data.job_work(job);
        let bundle = work.join("bundle");
        let download = work.join("download");
        monitor.progress(0.01, "preparing the clips");
        let reference_text = build_bundle(self.data, &set, trial, quote.model_size, &bundle)?;
        create_private_dir(&download)?;

        let outcome = self
            .rental
            .run(quote, job, &work, REMOTE_DISK_GB, monitor, |session| {
                let status = session.run_bundle(&bundle)?;
                for misread in &status.misreads {
                    monitor.log(&format!("check this recording: {misread}"));
                }
                session.check()?;
                monitor.progress(0.88, "downloading the model");
                session
                    .shell
                    .download("/workspace/job/out/results", &download)?;
                let results = verify_results(&download.join("results"))?;
                Ok((results, status.misreads.len()))
            });
        let outcome = outcome.and_then(|(results, misreads)| {
            let target = self.data.candidates(voice);
            let _ = fs::remove_dir_all(&target);
            create_private_dir(&target)?;
            copy_or_move(&download.join("results"), &target)?;
            fs::copy(bundle.join("ref.wav"), target.join("reference.wav"))?;
            write_json(
                &target.join("candidates.json"),
                &Candidates {
                    checkpoints: results.checkpoints,
                    base_model: quote.model_size.base_model().to_string(),
                    reference_text,
                    sentences: TEST_SENTENCES.iter().map(|s| s.1.to_string()).collect(),
                },
            )?;
            Ok(misreads)
        });
        // Clips and downloads are copies; the recordings stay where they are.
        let _ = fs::remove_dir_all(&bundle);
        let _ = fs::remove_dir_all(&download);
        let misreads = outcome?;
        let note = if misreads > 0 {
            format!(" {misreads} recordings may be misread: see the log.")
        } else {
            String::new()
        };
        if trial {
            monitor.progress(0.97, "loading the result on this laptop");
            self.try_on_laptop(voice)?;
            set.trial_passed = true;
            recording::save_set(self.data, &set)?;
            let _ = fs::remove_dir_all(self.data.candidates(voice));
            Ok(format!(
                "The trial worked, including loading the result here. You can start the full training.{note}"
            ))
        } else {
            Ok(format!(
                "Training finished: listen to the samples and choose the best one.{note}"
            ))
        }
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
        let audio = engine.render(TEST_SENTENCES[0].1, TEST_SENTENCES[0].0, 1)?;
        if audio.samples.is_empty() {
            return Err(failed("the trained model produced no sound"));
        }
        Ok(())
    }
}

/// Renames when possible (same disk), otherwise copies.
fn copy_or_move(from: &Path, to: &Path) -> Result<()> {
    if fs::rename(from, to).is_ok() {
        Ok(())
    } else {
        copy_tree(from, to)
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
    let saved = voices::install(
        data,
        meta,
        &folder.join(checkpoint),
        &folder.join("reference.wav"),
    )?;
    fs::remove_dir_all(folder)?;
    Ok(saved)
}

#[cfg(test)]
mod tests;
