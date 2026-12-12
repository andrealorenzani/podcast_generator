// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording the owner's voice: sets, takes, progress and the live capture.
//!
//! Layout: `training-data/<voice name>/set.json` (see [`folder`]) and, per language,
//! `takes.json` plus the 48 kHz 24-bit WAV files. A take is written to disk while it is recorded (see
//! [`take_file`]). Takes are never deleted, so a better model can be trained later
//! without recording again.

pub mod device;
pub mod folder;
pub mod progress;
pub mod script_doc;
pub mod scripts;
pub mod take_file;

use std::any::Any;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audio::check::{Warning, analyse, dbfs, take_warnings};
use crate::audio::clean::{CLEAN_VERSION, CleanReport, Verdict, clean_file};
use crate::audio::{Audio, MASTER_RATE, read_wav, write_wav};
use crate::error::{Error, Result, failed, refused};
use crate::store::{DataDir, create_private_dir, read_json, read_json_or_default, write_json};
use crate::text::Language;
use crate::voices::{Consent, check_consent};
use take_file::TakeWriter;

/// One take (one sentence) stops growing after this long, so that a forgotten recording
/// cannot fill the disk. There is no limit on the number of takes or on the total.
const MAX_TAKE_SECONDS: usize = 60;
/// How often the take on disk is made readable and flushed.
const FLUSH_SAMPLES: usize = MASTER_RATE as usize;
/// A take interrupted before this length holds nothing worth keeping.
const MIN_RECOVERED_SECONDS: f64 = 0.5;

/// One voice being recorded; the voice model made from it has the same id.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecordingSet {
    pub id: Uuid,
    pub name: String,
    pub owner: bool,
    pub consent: Option<Consent>,
    /// A trial training with these clips has worked.
    #[serde(default)]
    pub trial_passed: bool,
    pub created: u64,
    /// The owner deleted the voice; its takes stay until he deletes them too.
    #[serde(default)]
    pub deleted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Take {
    /// Identifier of the script sentence.
    pub sentence: String,
    pub file: String,
    pub text: String,
    pub seconds: f64,
    pub warnings: Vec<Warning>,
    /// Emotional style of the sentence; takes of version 0.1 were all neutral.
    #[serde(default = "neutral")]
    pub style: String,
    /// The cleaned copy, once it was made; takes saved before 0.6.0 have none.
    #[serde(default)]
    pub clean: Option<CleanRecord>,
}

/// What the cleaning of a take left, beside the take (`<take>.clean.wav`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CleanRecord {
    /// The copy; none when the take is silent.
    pub file: Option<String>,
    pub version: u32,
    pub report: Verdict,
    pub peak_before_dbfs: f64,
    pub peak_after_dbfs: f64,
    pub gain_db: f64,
    pub trimmed_start_ms: u32,
    pub trimmed_end_ms: u32,
}

impl CleanRecord {
    fn new(file: Option<String>, report: CleanReport) -> Self {
        CleanRecord {
            file,
            version: CLEAN_VERSION,
            report: report.verdict,
            peak_before_dbfs: report.peak_before_dbfs,
            peak_after_dbfs: report.peak_after_dbfs,
            gain_db: report.gain_db,
            trimmed_start_ms: report.trimmed_start_ms,
            trimmed_end_ms: report.trimmed_end_ms,
        }
    }
}

/// The name of the cleaned copy of a take file: `a-t1.wav` becomes `a-t1.clean.wav`.
pub fn clean_name(file: &str) -> String {
    format!("{}.clean.wav", file.strip_suffix(".wav").unwrap_or(file))
}

fn neutral() -> String {
    scripts::NEUTRAL.to_string()
}

impl Take {
    pub fn usable(&self) -> bool {
        self.warnings.iter().all(|w| !w.blocking)
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Progress {
    pub language: Language,
    pub minutes: f64,
    pub target_minutes: f64,
    pub sentences_done: usize,
    pub sentences_total: usize,
    pub styles: Vec<StyleProgress>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StyleProgress {
    pub style: String,
    pub name: String,
    pub direction: String,
    pub minutes: f64,
    pub target_minutes: f64,
    pub sentences_done: usize,
    pub sentences_total: usize,
}

pub fn create_set(
    data: &DataDir,
    name: &str,
    owner: bool,
    consent: Option<Consent>,
    now: u64,
) -> Result<RecordingSet> {
    let name = folder::check_name(name)?;
    check_consent(owner, consent.as_ref())?;
    let set = RecordingSet {
        id: Uuid::new_v4(),
        name,
        owner,
        consent: if owner { None } else { consent },
        trial_passed: false,
        created: now,
        deleted: false,
    };
    folder::create(data, &set)?;
    script_doc::write(data, set.id, &set.name, false)?;
    Ok(set)
}

pub fn save_set(data: &DataDir, set: &RecordingSet) -> Result<()> {
    folder::save(data, set)
}

pub fn load_set(data: &DataDir, id: Uuid) -> Result<RecordingSet> {
    let path = data.recording(id).join("set.json");
    if !path.exists() {
        return Err(Error::NotFound("no such recording".into()));
    }
    read_json(&path)
}

pub fn list_sets(data: &DataDir) -> Result<Vec<RecordingSet>> {
    Ok(folder::sets(data))
}

pub(crate) fn language_dir(data: &DataDir, id: Uuid, language: Language) -> PathBuf {
    data.recording(id).join(language.code())
}

/// All takes, oldest first.
pub fn takes(data: &DataDir, id: Uuid, language: Language) -> Result<Vec<Take>> {
    read_json_or_default(&language_dir(data, id, language).join("takes.json"))
}

pub fn take_path(data: &DataDir, id: Uuid, language: Language, take: &Take) -> PathBuf {
    language_dir(data, id, language).join(&take.file)
}

/// The newest take of each sentence.
pub fn latest_takes(data: &DataDir, id: Uuid, language: Language) -> Result<Vec<Take>> {
    let mut latest = BTreeMap::new();
    for take in takes(data, id, language)? {
        latest.insert(take.sentence.clone(), take);
    }
    Ok(latest.into_values().collect())
}

fn find_sentence(
    data: &DataDir,
    set: Uuid,
    language: Language,
    sentence: &str,
) -> Result<scripts::Sentence> {
    script_doc::sentences(data, set, language)
        .into_iter()
        .find(|s| s.id == sentence)
        .ok_or_else(|| Error::NotFound("no such sentence".into()))
}

/// The name of the next take of a sentence, never one that already exists.
fn next_file(folder: &Path, all: &[Take], sentence: &str) -> String {
    let mut number = all.iter().filter(|t| t.sentence == sentence).count() + 1;
    loop {
        // The sentence id was checked against the script, so it is a safe file name.
        let file = format!("{sentence}-t{number}.wav");
        if !folder.join(&file).exists() && !take_file::part_path(&folder.join(&file)).exists() {
            return file;
        }
        number += 1;
    }
}

/// The recorder, an import and the cleaning may change the takes list at the same time.
static LIST: Mutex<()> = Mutex::new(());

/// Checks the audio of a take and adds it to the list, whatever its quality.
fn register(
    data: &DataDir,
    id: Uuid,
    language: Language,
    sentence: scripts::Sentence,
    file: String,
    audio: &Audio,
) -> Result<Take> {
    let take = Take {
        file,
        sentence: sentence.id,
        text: sentence.text,
        style: sentence.style.to_string(),
        seconds: audio.seconds(),
        warnings: take_warnings(&analyse(audio)),
        clean: None,
    };
    let _list = LIST.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = takes(data, id, language)?;
    all.push(take.clone());
    write_json(&language_dir(data, id, language).join("takes.json"), &all)?;
    Ok(take)
}

/// Keeps audio that is already in memory as a take.
pub fn save_take(
    data: &DataDir,
    id: Uuid,
    language: Language,
    sentence: &str,
    audio: &Audio,
) -> Result<Take> {
    load_set(data, id)?;
    let sentence = find_sentence(data, id, language, sentence)?;
    let folder = language_dir(data, id, language);
    create_private_dir(&folder)?;
    let file = next_file(&folder, &takes(data, id, language)?, &sentence.id);
    write_wav(&folder.join(&file), audio, 24)?;
    register(data, id, language, sentence, file, audio)
}

/// Moves a 48 kHz clip that is already on disk (an imported recording) among the takes
/// of a sentence. It is checked like any other take.
pub fn adopt_take(
    data: &DataDir,
    id: Uuid,
    language: Language,
    sentence: &str,
    clip: &Path,
) -> Result<Take> {
    load_set(data, id)?;
    let sentence = find_sentence(data, id, language, sentence)?;
    let audio = read_wav(clip)?;
    let folder = language_dir(data, id, language);
    create_private_dir(&folder)?;
    let file = next_file(&folder, &takes(data, id, language)?, &sentence.id);
    fs::rename(clip, folder.join(&file))?;
    register(data, id, language, sentence, file, &audio)
}

/// Adds the take that the recorder has written to disk.
pub fn finish_take(data: &DataDir, subject: &Subject, path: &Path) -> Result<Take> {
    let sentence = find_sentence(data, subject.set, subject.language, &subject.sentence)?;
    let file = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| failed("the take has no file name"))?
        .to_string();
    let audio = read_wav(path)?;
    register(data, subject.set, subject.language, sentence, file, &audio)
}

/// Where the audio of a take is used from: its cleaned copy when there is one.
pub fn training_path(data: &DataDir, id: Uuid, language: Language, take: &Take) -> PathBuf {
    let folder = language_dir(data, id, language);
    if let Some(copy) = take.clean.as_ref().and_then(|c| c.file.as_ref()) {
        let path = folder.join(copy);
        if path.exists() {
            return path;
        }
    }
    folder.join(&take.file)
}

/// Cleans one take (the raw file is only read) and writes what was found in the list
/// of takes. `free_bytes` is the free space of the disk, when known.
pub fn clean_take(
    data: &DataDir,
    id: Uuid,
    language: Language,
    file: &str,
    free_bytes: Option<u64>,
) -> Result<CleanRecord> {
    let take = takes(data, id, language)?
        .into_iter()
        .find(|t| t.file == file)
        .ok_or_else(|| Error::NotFound("no such take".into()))?;
    let raw = take_path(data, id, language, &take);
    let name = clean_name(&take.file);
    let report = clean_file(&raw, &raw.with_file_name(&name), free_bytes)?;
    let copy = (report.verdict != Verdict::Silent).then_some(name);
    let record = CleanRecord::new(copy, report);
    let _list = LIST.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = takes(data, id, language)?;
    for t in all.iter_mut().filter(|t| t.file == file) {
        t.clean = Some(record.clone());
    }
    write_json(&language_dir(data, id, language).join("takes.json"), &all)?;
    Ok(record)
}

/// Rescues the takes that were being recorded when the app or the computer stopped.
/// Call it only when nothing is being recorded. Returns how many were kept.
pub fn recover_takes(data: &DataDir) -> Result<usize> {
    let mut recovered = 0;
    for set in list_sets(data)? {
        for language in [Language::It, Language::En] {
            let Ok(entries) = fs::read_dir(language_dir(data, set.id, language)) else {
                continue;
            };
            for entry in entries {
                let part = entry?.path();
                match recover_one(data, set.id, language, &part) {
                    Ok(true) => recovered += 1,
                    Ok(false) => {}
                    // One damaged file must not stop the app from starting.
                    Err(error) => tracing::warn!("cannot recover a take: {error}"),
                }
            }
        }
    }
    Ok(recovered)
}

fn recover_one(data: &DataDir, id: Uuid, language: Language, part: &Path) -> Result<bool> {
    let Some(file) = part
        .file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.strip_suffix(".part"))
        .filter(|n| n.ends_with(".wav"))
    else {
        return Ok(false);
    };
    let sentence = file
        .rsplit_once("-t")
        .and_then(|(sentence, _)| find_sentence(data, id, language, sentence).ok());
    let Some(sentence) = sentence else {
        return Ok(false);
    };
    let long_enough = take_file::repair(part)?
        && read_wav(part).is_ok_and(|a| a.seconds() >= MIN_RECOVERED_SECONDS);
    if !long_enough {
        fs::remove_file(part)?;
        return Ok(false);
    }
    let path = part.with_file_name(file);
    fs::rename(part, &path)?;
    let audio = read_wav(&path)?;
    register(data, id, language, sentence, file.to_string(), &audio)?;
    Ok(true)
}

pub fn progress(data: &DataDir, id: Uuid) -> Result<Vec<Progress>> {
    [Language::It, Language::En]
        .into_iter()
        .map(|language| {
            let good: Vec<Take> = latest_takes(data, id, language)?
                .into_iter()
                .filter(Take::usable)
                .collect();
            let all = script_doc::sentences(data, id, language);
            let minutes = |takes: &mut dyn Iterator<Item = &Take>| {
                takes.map(|t| t.seconds).sum::<f64>() / 60.0
            };
            let styles = scripts::styles()
                .iter()
                .map(|style| StyleProgress {
                    style: style.id.clone(),
                    name: style.name.clone(),
                    direction: style.direction.clone(),
                    minutes: minutes(&mut good.iter().filter(|t| t.style == style.id)),
                    target_minutes: scripts::STYLE_MINUTES,
                    sentences_done: good.iter().filter(|t| t.style == style.id).count(),
                    sentences_total: all.iter().filter(|s| s.style == style.id).count(),
                })
                .collect();
            Ok(Progress {
                language,
                minutes: minutes(&mut good.iter()),
                target_minutes: scripts::target_minutes(language),
                sentences_done: good.len(),
                sentences_total: all.len(),
                styles,
            })
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Device {
    pub name: String,
    pub channels: u16,
    /// The device the system records from unless told otherwise.
    pub default: bool,
}

/// An audio input. Implementations deliver one channel as mono samples at 48 kHz,
/// without echo cancellation, noise suppression or automatic gain.
pub trait Capture: Send + Sync {
    fn devices(&self) -> Result<device::Listing>;
    /// Starts capturing channel `channel` (0-based) into `sink`; dropping the returned
    /// value stops it.
    fn open(&self, device: &str, channel: u16, sink: rtrb::Producer<f32>) -> Result<Box<dyn Any>>;
}

/// What is being recorded.
#[derive(Debug, Clone, PartialEq)]
pub struct Subject {
    pub set: Uuid,
    pub language: Language,
    pub sentence: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Level {
    /// Peak of the last moments, for the meter.
    pub peak_dbfs: f64,
    pub seconds: f64,
}

struct Active {
    subject: Subject,
    stop: Arc<AtomicBool>,
    peak: Arc<AtomicU32>,
    samples: Arc<AtomicUsize>,
    /// Ends with the finished file.
    thread: JoinHandle<Result<PathBuf>>,
}

/// At most one recording at a time.
#[derive(Default)]
pub struct Recorder {
    active: Mutex<Option<Active>>,
}

impl Recorder {
    /// Starts recording a sentence straight into a file of the recording set.
    pub fn start(
        &self,
        data: &DataDir,
        capture: Arc<dyn Capture>,
        device: &str,
        channel: u16,
        subject: Subject,
    ) -> Result<()> {
        find_sentence(data, subject.set, subject.language, &subject.sentence)?;
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.is_some() {
            return Err(refused("a recording is already running"));
        }
        let folder = language_dir(data, subject.set, subject.language);
        create_private_dir(&folder)?;
        let taken = takes(data, subject.set, subject.language)?;
        let path = folder.join(next_file(&folder, &taken, &subject.sentence));
        let stop = Arc::new(AtomicBool::new(false));
        let peak = Arc::new(AtomicU32::new(0));
        let samples = Arc::new(AtomicUsize::new(0));
        let (ready, opened) = mpsc::channel::<Result<()>>();
        let device = device.to_string();
        let thread = std::thread::spawn({
            let (stop, peak, count) = (stop.clone(), peak.clone(), samples.clone());
            move || {
                // Two seconds of buffer between the audio callback and this thread.
                let (sink, mut source) = rtrb::RingBuffer::new(MASTER_RATE as usize * 2);
                // The stream lives in this thread: it cannot move between threads.
                let stream = match capture.open(&device, channel, sink) {
                    Ok(stream) => stream,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return Err(failed("the recording did not start"));
                    }
                };
                let mut writer = match TakeWriter::create(&path) {
                    Ok(writer) => writer,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return Err(failed("the recording did not start"));
                    }
                };
                let _ = ready.send(Ok(()));
                let limit = MAX_TAKE_SECONDS * MASTER_RATE as usize;
                let mut written = 0;
                let mut unflushed = 0;
                loop {
                    let stopping = stop.load(Ordering::SeqCst);
                    let mut block_peak = 0.0f32;
                    let mut got = false;
                    while let Ok(sample) = source.pop() {
                        got = true;
                        block_peak = block_peak.max(sample.abs());
                        if written < limit {
                            writer.push(sample)?;
                            written += 1;
                            unflushed += 1;
                        }
                    }
                    if unflushed >= FLUSH_SAMPLES {
                        writer.flush()?;
                        unflushed = 0;
                    }
                    if got {
                        peak.store(block_peak.to_bits(), Ordering::SeqCst);
                        count.store(written, Ordering::SeqCst);
                    }
                    if stopping {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(30));
                }
                drop(stream);
                writer.finish()
            }
        });
        opened
            .recv()
            .map_err(|_| failed("the recording could not start"))??;
        *active = Some(Active {
            subject,
            stop,
            peak,
            samples,
            thread,
        });
        Ok(())
    }

    pub fn level(&self) -> Option<Level> {
        let active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        active.as_ref().map(|a| Level {
            peak_dbfs: dbfs(f64::from(f32::from_bits(a.peak.load(Ordering::SeqCst)))),
            seconds: a.samples.load(Ordering::SeqCst) as f64 / f64::from(MASTER_RATE),
        })
    }

    /// Stops and returns the file that holds the take.
    pub fn stop(&self) -> Result<(Subject, PathBuf)> {
        let active = self
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .ok_or_else(|| refused("nothing is being recorded"))?;
        active.stop.store(true, Ordering::SeqCst);
        let path = active
            .thread
            .join()
            .map_err(|_| failed("the recording failed"))??;
        Ok((active.subject, path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{FakeCapture, speech};

    fn setup() -> (tempfile::TempDir, DataDir, RecordingSet) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let set = create_set(&data, "Andrea", true, None, 5).unwrap();
        (tmp, data, set)
    }

    // covers: REQ-020, REQ-023
    #[test]
    fn takes_are_checked_and_progress_survives_a_restart() {
        let (tmp, data, set) = setup();
        let first = &scripts::sentences(Language::It)[0];
        let bad = save_take(
            &data,
            set.id,
            Language::It,
            &first.id,
            &speech(1.0, 0.3, 48_000),
        )
        .unwrap();
        assert!(!bad.usable());
        assert_eq!(progress(&data, set.id).unwrap()[0].sentences_done, 0);
        // Redo: the newest take counts.
        let good = save_take(
            &data,
            set.id,
            Language::It,
            &first.id,
            &speech(6.0, 0.35, 48_000),
        )
        .unwrap();
        assert!(good.usable(), "{:?}", good.warnings);
        assert_eq!(good.text, first.text);
        let reopened = DataDir::open(tmp.path()).unwrap();
        let progress = progress(&reopened, set.id).unwrap();
        assert_eq!(progress[0].sentences_done, 1);
        assert!((progress[0].minutes - 0.1).abs() < 0.001);
        assert_eq!(progress[0].target_minutes, 30.0);
        assert_eq!(progress[1].sentences_done, 0);
        assert_eq!(list_sets(&reopened).unwrap().len(), 1);
        // Minutes are also counted per style.
        let neutral = &progress[0].styles[0];
        assert_eq!(
            (neutral.style.as_str(), neutral.sentences_done),
            ("neutral", 1)
        );
        assert_eq!(progress[0].styles.len(), 11);
        assert_eq!(progress[0].styles[1].minutes, 0.0);
    }

    // covers: REQ-086, REQ-087
    #[test]
    fn a_take_carries_the_style_of_its_sentence_and_old_takes_are_neutral() {
        let (_tmp, data, set) = setup();
        let audio = speech(6.0, 0.35, 8_000);
        let take = save_take(&data, set.id, Language::En, "en-sad-001", &audio).unwrap();
        assert_eq!(take.style, "sad");
        let sad = &progress(&data, set.id).unwrap()[1].styles[3];
        assert_eq!(sad.style, "sad");
        assert!((sad.minutes - 0.1).abs() < 0.001);
        assert_eq!(sad.target_minutes, scripts::STYLE_MINUTES);
        let old: Take = serde_json::from_str(
            r#"{"sentence":"it-0001","file":"a.wav","text":"x","seconds":4.0,"warnings":[]}"#,
        )
        .unwrap();
        assert_eq!(old.style, "neutral");
    }

    // covers: REQ-085
    #[test]
    fn a_take_is_on_disk_while_it_is_recorded_and_survives_a_crash() {
        let (_tmp, data, set) = setup();
        let folder = language_dir(&data, set.id, Language::It);
        create_private_dir(&folder).unwrap();
        let mut writer = TakeWriter::create(&folder.join("it-0001-t1.wav")).unwrap();
        for sample in speech(2.0, 0.3, 48_000).samples {
            writer.push(sample).unwrap();
        }
        writer.flush().unwrap();
        for _ in 0..1000 {
            writer.push(0.1).unwrap();
        }
        // The program dies: nothing finishes the file.
        std::mem::forget(writer);
        // A take with almost nothing in it, and files that are not takes.
        let mut short = TakeWriter::create(&folder.join("it-0002-t1.wav")).unwrap();
        short.push(0.1).unwrap();
        short.flush().unwrap();
        std::mem::forget(short);
        fs::write(folder.join("it-0003-t1.wav.part"), b"garbage").unwrap();
        fs::write(folder.join("unknown-t1.wav.part"), b"garbage").unwrap();

        assert_eq!(recover_takes(&data).unwrap(), 1);
        let all = takes(&data, set.id, Language::It).unwrap();
        assert_eq!(all.len(), 1);
        assert!(
            all[0].seconds >= 2.0 && all[0].seconds < 2.1,
            "{}",
            all[0].seconds
        );
        let audio = read_wav(&take_path(&data, set.id, Language::It, &all[0])).unwrap();
        assert!((audio.seconds() - all[0].seconds).abs() < 1e-9);
        assert!(!folder.join("it-0002-t1.wav.part").exists());
        assert!(!folder.join("it-0003-t1.wav.part").exists());
        assert_eq!(recover_takes(&data).unwrap(), 0);
    }

    // covers: REQ-036, REQ-021
    #[test]
    fn every_take_is_kept_as_48_khz_24_bit_mono() {
        let (_tmp, data, set) = setup();
        let id = scripts::sentences(Language::En)[3].id.clone();
        for _ in 0..3 {
            save_take(&data, set.id, Language::En, &id, &speech(4.0, 0.3, 48_000)).unwrap();
        }
        let all = takes(&data, set.id, Language::En).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(latest_takes(&data, set.id, Language::En).unwrap().len(), 1);
        for take in &all {
            let spec = hound::WavReader::open(take_path(&data, set.id, Language::En, take))
                .unwrap()
                .spec();
            assert_eq!(
                (spec.channels, spec.sample_rate, spec.bits_per_sample),
                (1, 48_000, 24)
            );
        }
        assert!(
            save_take(
                &data,
                set.id,
                Language::En,
                "../x",
                &speech(4.0, 0.3, 48_000)
            )
            .is_err()
        );
    }

    // covers: REQ-020, REQ-038
    #[test]
    fn a_voice_needs_a_name_and_others_need_consent() {
        let (_tmp, data, _set) = setup();
        assert!(create_set(&data, "  ", true, None, 1).is_err());
        assert!(create_set(&data, "Bea", false, None, 1).is_err());
        let consent = Consent {
            person: "Beatrice".into(),
            date: "2026-12-01".into(),
        };
        let other = create_set(&data, "Bea", false, Some(consent), 9).unwrap();
        assert!(load_set(&data, other.id).unwrap().consent.is_some());
        assert!(load_set(&data, Uuid::new_v4()).is_err());
    }

    // covers: REQ-020, REQ-021
    #[test]
    fn record_with_the_chosen_device_and_channel() {
        let (_tmp, data, set) = setup();
        let capture = Arc::new(FakeCapture::new(speech(2.0, 0.5, 48_000).samples));
        let recorder = Recorder::default();
        let subject = Subject {
            set: set.id,
            language: Language::It,
            sentence: "it-0001".into(),
        };
        assert!(recorder.level().is_none());
        assert!(recorder.stop().is_err());
        assert!(
            recorder
                .start(&data, capture.clone(), "missing", 0, subject.clone())
                .is_err()
        );
        recorder
            .start(&data, capture.clone(), "USB card", 1, subject.clone())
            .unwrap();
        assert!(
            recorder
                .start(&data, capture.clone(), "USB card", 1, subject.clone())
                .is_err()
        );
        capture.wait_until_sent();
        let level = loop {
            let level = recorder.level().unwrap();
            if level.seconds >= 1.9 {
                break level;
            }
            std::thread::yield_now();
        };
        assert!(level.peak_dbfs.is_finite());
        // The audio is already in a file before the recording is stopped.
        let part = language_dir(&data, set.id, Language::It).join("it-0001-t1.wav.part");
        assert!(part.is_file());
        let (done, path) = recorder.stop().unwrap();
        assert_eq!(done, subject);
        assert!(!part.exists());
        let audio = read_wav(&path).unwrap();
        assert_eq!(audio.rate, 48_000);
        assert_eq!(audio.samples.len(), 96_000);
        assert_eq!(capture.opened(), vec![("USB card".to_string(), 1)]);
        let unknown = Subject {
            sentence: "it-9999".into(),
            ..subject
        };
        assert!(
            recorder
                .start(&data, capture, "USB card", 0, unknown)
                .is_err()
        );
        let take = finish_take(&data, &done, &path).unwrap();
        assert_eq!(take.file, "it-0001-t1.wav");
        assert_eq!(takes(&data, set.id, Language::It).unwrap().len(), 1);
    }
}
