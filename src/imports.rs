// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recordings made outside the app: stored, decoded, cut into clips, and matched to the
//! sentences of the script by what the speech recogniser hears. A matched clip becomes a
//! take like any recorded one; the others wait for the owner.
//!
//! Layout: `recordings/<voice-id>/<lang>/imports/`, with `imports.json` listing the
//! files that are not takes (yet). Every file is named by the app.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audio::check::MIN_CLIP_SECONDS;
use crate::audio::cut::{self, FRAME_SECONDS};
use crate::audio::decode::{self, FileType};
use crate::audio::{Audio, MASTER_RATE, resample, write_wav};
use crate::engine::EngineFactory;
use crate::error::{Error, Result, invalid, refused};
use crate::jobs::Monitor;
use crate::recording::{self, Take, scripts};
use crate::store::{DataDir, create_private_dir, read_json_or_default, write_json};
use crate::text::Language;
use crate::text::normalize::normalise;
use crate::voices::check_consent;

/// Largest file accepted.
pub const MAX_UPLOAD_BYTES: u64 = 512 * 1024 * 1024;
const MAX_NAME_CHARS: usize = 120;
/// How alike what was heard and a sentence must be, from 0 to 1 (estimate).
const MATCH_RATIO: f64 = 0.80;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    /// Uploaded, not processed yet.
    Waiting,
    /// A clip that fits no sentence for sure: the owner says which it is.
    Unmatched,
    /// A long file with no pause to cut it at.
    Uncut,
    /// It could not be processed.
    Failed,
}

/// A file or clip that is not a take.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Item {
    pub id: Uuid,
    /// Name of the file the owner chose, only ever shown.
    pub name: String,
    /// Name in the imports folder.
    file: String,
    pub status: Status,
    /// What the recogniser heard.
    pub heard: String,
    pub seconds: f64,
    /// Why it is listed.
    pub reason: String,
}

fn folder(data: &DataDir, set: Uuid, language: Language) -> PathBuf {
    recording::language_dir(data, set, language).join("imports")
}

fn index(data: &DataDir, set: Uuid, language: Language) -> PathBuf {
    folder(data, set, language).join("imports.json")
}

pub fn items(data: &DataDir, set: Uuid, language: Language) -> Result<Vec<Item>> {
    recording::load_set(data, set)?;
    read_json_or_default(&index(data, set, language))
}

/// Changes the list; uploads and the running job may do it at the same time.
fn change(
    data: &DataDir,
    set: Uuid,
    language: Language,
    change: impl FnOnce(&mut Vec<Item>),
) -> Result<()> {
    static LIST: Mutex<()> = Mutex::new(());
    let _list = LIST.lock().unwrap_or_else(|e| e.into_inner());
    let mut all = items(data, set, language)?;
    change(&mut all);
    write_json(&index(data, set, language), &all)
}

fn item(data: &DataDir, set: Uuid, language: Language, id: Uuid) -> Result<Item> {
    items(data, set, language)?
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| Error::NotFound("no such imported file".into()))
}

/// The voice and language an imported file belongs to.
pub fn find(data: &DataDir, id: Uuid) -> Result<(Uuid, Language, Item)> {
    for set in recording::list_sets(data)? {
        for language in [Language::It, Language::En] {
            if let Ok(found) = item(data, set.id, language, id) {
                return Ok((set.id, language, found));
            }
        }
    }
    Err(Error::NotFound("no such imported file".into()))
}

/// A file being received, a piece at a time. Dropped before [`Upload::finish`], it
/// leaves nothing behind.
pub struct Upload {
    data: DataDir,
    pub set: Uuid,
    pub language: Language,
    id: Uuid,
    part: PathBuf,
    file: File,
    head: Vec<u8>,
    written: u64,
    limit: u64,
}

impl Upload {
    pub fn begin(data: &DataDir, set: Uuid, language: Language) -> Result<Upload> {
        let voice = recording::load_set(data, set)?;
        // Another person's voice needs the consent on record before anything is kept.
        check_consent(voice.owner, voice.consent.as_ref())?;
        let folder = folder(data, set, language);
        create_private_dir(&folder)?;
        let id = Uuid::new_v4();
        let part = folder.join(format!("{id}.part"));
        Ok(Upload {
            file: File::create_new(&part)?,
            data: data.clone(),
            set,
            language,
            id,
            part,
            head: Vec::new(),
            written: 0,
            limit: MAX_UPLOAD_BYTES,
        })
    }

    /// A lower limit than the usual one (tests).
    pub(crate) fn with_limit(mut self, limit: u64) -> Self {
        self.limit = limit.min(MAX_UPLOAD_BYTES);
        self
    }

    pub fn write(&mut self, bytes: &[u8]) -> Result<()> {
        self.written += bytes.len() as u64;
        if self.written > self.limit {
            return Err(invalid(
                "the file is larger than 512 MB: split it into smaller files",
            ));
        }
        let missing = 12usize.saturating_sub(self.head.len()).min(bytes.len());
        self.head.extend_from_slice(&bytes[..missing]);
        self.file.write_all(bytes)?;
        Ok(())
    }

    /// Keeps the file, if its content says it is a WAV or an MP3. `name` is only
    /// remembered to be shown.
    pub fn finish(self, name: &str) -> Result<Item> {
        let kind: FileType = decode::sniff(&self.head)
            .ok_or_else(|| invalid("this is not a WAV or MP3 recording"))?;
        self.file.sync_all()?;
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME_CHARS)
            .collect();
        let item = Item {
            id: self.id,
            name,
            file: format!("{}.{}", self.id, kind.extension()),
            status: Status::Waiting,
            heard: String::new(),
            seconds: 0.0,
            reason: "not processed yet".into(),
        };
        fs::rename(
            &self.part,
            folder(&self.data, self.set, self.language).join(&item.file),
        )?;
        change(&self.data, self.set, self.language, |all| {
            all.push(item.clone())
        })?;
        Ok(item)
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        // Already renamed when the upload was finished.
        let _ = fs::remove_file(&self.part);
    }
}

/// Text as it is compared: spoken form, lower case, words only.
fn comparable(text: &str, language: Language) -> Vec<char> {
    let spoken = normalise(text, language, &[]).to_lowercase();
    let words: Vec<&str> = spoken
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ").chars().collect()
}

/// 1 for equal texts, 0 for texts with nothing in common (Levenshtein distance).
fn likeness(a: &[char], b: &[char]) -> f64 {
    let longest = a.len().max(b.len());
    if longest == 0 {
        return 0.0;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let replace = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = replace.min(row[j] + 1).min(corner + 1);
        }
    }
    1.0 - row[b.len()] as f64 / longest as f64
}

/// The sentences of the script, ready to be compared.
struct Script {
    language: Language,
    sentences: Vec<(String, Vec<char>)>,
}

impl Script {
    fn new(data: &DataDir, set: Uuid, language: Language) -> Script {
        Script::of(
            language,
            crate::recording::script_doc::sentences(data, set, language),
        )
    }

    fn of(language: Language, sentences: Vec<scripts::Sentence>) -> Script {
        Script {
            language,
            sentences: sentences
                .into_iter()
                .map(|s| {
                    let text = comparable(&s.text, language);
                    (s.id, text)
                })
                .collect(),
        }
    }

    /// The one sentence that was clearly read, if there is one.
    fn matching(&self, heard: &str) -> Option<&str> {
        let heard = comparable(heard, self.language);
        let mut best: Option<(&str, f64)> = None;
        let mut tied = false;
        for (id, text) in &self.sentences {
            let (short, long) = (heard.len().min(text.len()), heard.len().max(text.len()));
            // Too different in length to be alike enough.
            if (short as f64) < MATCH_RATIO * long as f64 {
                continue;
            }
            let ratio = likeness(&heard, text);
            if ratio < MATCH_RATIO {
                continue;
            }
            match best {
                Some((_, top)) if ratio < top => {}
                Some((_, top)) if ratio == top => tied = true,
                _ => {
                    best = Some((id, ratio));
                    tied = false;
                }
            }
        }
        best.filter(|_| !tied).map(|(id, _)| id)
    }
}

/// Reads a mono WAV a range at a time.
struct Source {
    reader: hound::WavReader<std::io::BufReader<File>>,
    rate: u32,
    /// Samples in one frame of the level measure.
    step: usize,
}

impl Source {
    fn open(path: &Path) -> Result<Source> {
        let reader = hound::WavReader::open(path)?;
        let rate = reader.spec().sample_rate;
        Ok(Source {
            reader,
            rate,
            step: (f64::from(rate) * FRAME_SECONDS) as usize,
        })
    }

    fn seconds(&self) -> f64 {
        f64::from(self.reader.duration()) / f64::from(self.rate)
    }

    fn levels(&mut self) -> Result<Vec<f64>> {
        let mut levels = Vec::new();
        let mut frame = Vec::with_capacity(self.step);
        for sample in self.reader.samples::<i32>() {
            frame.push(sample? as f32 / 8_388_608.0);
            if frame.len() == self.step {
                levels.push(cut::level(&frame));
                frame.clear();
            }
        }
        if !frame.is_empty() {
            levels.push(cut::level(&frame));
        }
        Ok(levels)
    }

    /// The audio of the frames from `start` to `end`.
    fn read(&mut self, start: usize, end: usize) -> Result<Audio> {
        let first = (start * self.step) as u32;
        let count = ((end - start) * self.step).min((self.reader.duration() - first) as usize);
        self.reader.seek(first)?;
        let samples = self
            .reader
            .samples::<i32>()
            .take(count)
            .map(|s| s.map(|v| v as f32 / 8_388_608.0))
            .collect::<std::result::Result<_, _>>()?;
        Ok(Audio {
            samples,
            rate: self.rate,
        })
    }
}

/// A clip made from the file, with the sentence it was matched to.
struct Clip {
    path: PathBuf,
    heard: String,
    seconds: f64,
    sentence: Option<String>,
}

/// Everything the processing of one file needs.
pub struct Import<'a> {
    pub data: &'a DataDir,
    pub set: Uuid,
    pub language: Language,
    pub engines: &'a dyn EngineFactory,
}

impl Import<'_> {
    /// Decodes, cuts and matches one uploaded file. Returns what happened, in words.
    pub fn run(&self, id: Uuid, monitor: &dyn Monitor) -> Result<String> {
        let found = item(self.data, self.set, self.language, id)?;
        if !matches!(found.status, Status::Waiting | Status::Failed) {
            return Err(refused("this file has already been processed"));
        }
        let folder = folder(self.data, self.set, self.language);
        let mono = folder.join(format!("{id}.mono.wav"));
        let mut made = Vec::new();
        let outcome = self.clips(&folder.join(&found.file), &mono, &mut made, monitor);
        let _ = fs::remove_file(&mono);
        match outcome {
            Ok(Some(())) => self.keep(&found, made),
            Ok(None) => {
                self.mark(
                    id,
                    Status::Uncut,
                    "longer than 15 seconds, with no pause to cut it at: record it again with a \
                     second of silence between sentences",
                )?;
                Ok(format!(
                    "{} could not be cut into clips: it has no pause where one is needed.",
                    found.name
                ))
            }
            Err(error) => {
                for clip in made {
                    let _ = fs::remove_file(clip.path);
                }
                self.mark(id, Status::Failed, &error.to_string())?;
                Err(error)
            }
        }
    }

    fn mark(&self, id: Uuid, status: Status, reason: &str) -> Result<()> {
        change(self.data, self.set, self.language, |all| {
            if let Some(item) = all.iter_mut().find(|i| i.id == id) {
                item.status = status;
                item.reason = reason.to_string();
            }
        })
    }

    /// Writes the 48 kHz clips of a file into `made`; `None` if it cannot be cut.
    fn clips(
        &self,
        original: &Path,
        mono: &Path,
        made: &mut Vec<Clip>,
        monitor: &dyn Monitor,
    ) -> Result<Option<()>> {
        monitor.progress(0.05, "reading the file");
        decode::to_mono(original, mono)?;
        let mut source = Source::open(mono)?;
        if source.seconds() < MIN_CLIP_SECONDS / 3.0 {
            return Err(invalid("the recording is too short to hold a sentence"));
        }
        let levels = source.levels()?;
        let Some(pieces) = cut::pieces(&levels) else {
            return Ok(None);
        };
        monitor.progress(0.2, "loading the speech recogniser");
        let mut recogniser = self.engines.transcriber()?;
        let script = Script::new(self.data, self.set, self.language);
        for (number, (start, end)) in pieces.iter().enumerate() {
            monitor.check_cancelled()?;
            monitor.progress(
                0.2 + 0.8 * number as f32 / pieces.len() as f32,
                &format!("listening to clip {} of {}", number + 1, pieces.len()),
            );
            let audio = resample(&source.read(*start, *end)?, MASTER_RATE)?;
            let path = mono.with_file_name(format!("{}.wav", Uuid::new_v4()));
            write_wav(&path, &audio, 24)?;
            made.push(Clip {
                path: path.clone(),
                heard: String::new(),
                seconds: audio.seconds(),
                sentence: None,
            });
            let heard = recogniser.transcribe(&path, self.language)?;
            if let Some(clip) = made.last_mut() {
                clip.sentence = script.matching(&heard).map(str::to_string);
                clip.heard = heard;
            }
        }
        Ok(Some(()))
    }

    /// Turns the matched clips into takes and lists the others.
    fn keep(&self, original: &Item, made: Vec<Clip>) -> Result<String> {
        let total = made.len();
        let (mut matched, mut flawed) = (0, 0);
        let mut unmatched = Vec::new();
        for (number, clip) in made.into_iter().enumerate() {
            if let Some(sentence) = &clip.sentence {
                let take = recording::adopt_take(
                    self.data,
                    self.set,
                    self.language,
                    sentence,
                    &clip.path,
                )?;
                matched += 1;
                flawed += usize::from(!take.usable());
            } else {
                let name = if total > 1 {
                    format!("{} (clip {})", original.name, number + 1)
                } else {
                    original.name.clone()
                };
                let id = Uuid::new_v4();
                let file = format!("{id}.wav");
                fs::rename(&clip.path, clip.path.with_file_name(&file))?;
                unmatched.push(Item {
                    id,
                    name,
                    file,
                    status: Status::Unmatched,
                    heard: clip.heard,
                    seconds: clip.seconds,
                    reason: "no sentence of the script matches what was heard".into(),
                });
            }
        }
        let left = unmatched.len();
        change(self.data, self.set, self.language, |all| {
            all.retain(|i| i.id != original.id);
            all.extend(unmatched);
        })?;
        // The audio is all in the clips now.
        let _ = fs::remove_file(folder(self.data, self.set, self.language).join(&original.file));
        let mut message = format!(
            "{}: {matched} of {total} clips matched to a sentence of the script.",
            original.name
        );
        if flawed > 0 {
            message.push_str(&format!(
                " {flawed} of them have problems (length, level or noise) and do not count: \
                 see their sentences."
            ));
        }
        if left > 0 {
            message.push_str(&format!(
                " {left} wait for you to say which sentence they are."
            ));
        }
        Ok(message)
    }
}

/// The owner says which sentence an unmatched clip reads.
pub fn assign(
    data: &DataDir,
    set: Uuid,
    language: Language,
    id: Uuid,
    sentence: &str,
) -> Result<Take> {
    let found = item(data, set, language, id)?;
    if found.status != Status::Unmatched {
        return Err(refused("only a clip that matched nothing can be assigned"));
    }
    let clip = folder(data, set, language).join(&found.file);
    let take = recording::adopt_take(data, set, language, sentence, &clip)?;
    change(data, set, language, |all| all.retain(|i| i.id != id))?;
    Ok(take)
}

/// Deletes an imported file that is not a take.
pub fn discard(data: &DataDir, set: Uuid, language: Language, id: Uuid) -> Result<()> {
    let found = item(data, set, language, id)?;
    change(data, set, language, |all| all.retain(|i| i.id != id))?;
    let _ = fs::remove_file(folder(data, set, language).join(found.file));
    Ok(())
}

/// The file of an item, to be played.
pub fn audio_file(data: &DataDir, set: Uuid, language: Language, id: Uuid) -> Result<PathBuf> {
    Ok(folder(data, set, language).join(item(data, set, language, id)?.file))
}

/// What is still to be recorded, as text to read from while recording elsewhere.
pub fn missing_list(data: &DataDir, set: Uuid) -> Result<String> {
    let voice = recording::load_set(data, set)?;
    let mut out = format!(
        "What is still to record for the voice \"{}\"\n\n\
         Record WAV or MP3 files with the same microphone, room and distance every time,\n\
         with peaks around -12 to -6 dBFS. One sentence per file is best (3 to 15 seconds);\n\
         in a longer file leave a second of silence between sentences. Read every sentence\n\
         exactly as written, with the emotion described above it.\n",
        voice.name
    );
    for progress in recording::progress(data, set)? {
        let done: Vec<String> = recording::latest_takes(data, set, progress.language)?
            .into_iter()
            .filter(Take::usable)
            .map(|t| t.sentence)
            .collect();
        let left = (progress.target_minutes - progress.minutes).max(0.0);
        out.push_str(&format!(
            "\n== {}: {:.1} of {} minutes recorded, {left:.1} still needed ==\n",
            progress.language.model_name(),
            // A sum of nothing is -0.0.
            progress.minutes + 0.0,
            progress.target_minutes
        ));
        let sentences = crate::recording::script_doc::sentences(data, set, progress.language);
        let mut complete = true;
        for style in &progress.styles {
            let lacking = style.target_minutes - style.minutes;
            // Once every style has its minimum, more of the neutral one fills the
            // total of the language.
            let fills_total = style.style == scripts::NEUTRAL && left > 0.001;
            if lacking <= 0.001 && !fills_total {
                continue;
            }
            complete = false;
            out.push_str(&format!(
                "\n-- {}: {:.1} minutes still needed for this style --\n{}\n\n",
                style.name,
                lacking.max(0.0),
                style.direction
            ));
            for sentence in sentences
                .iter()
                .filter(|s| s.style == style.style && !done.contains(&s.id))
            {
                out.push_str(&format!("[{}] {}\n", sentence.id, sentence.text));
            }
        }
        if complete {
            out.push_str("\nNothing: every minimum is reached.\n");
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests;
