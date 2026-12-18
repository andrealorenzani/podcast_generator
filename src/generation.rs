// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Rendering an episode on the laptop: one clip per sentence, saved at once, one voice
//! loaded at a time, then joined in script order.
//!
//! The state is in `clips.json`; a clip file is named after the hash of its voice,
//! language and text, so unchanged sentences are never generated twice.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::audio::check::generation_flags;
use crate::audio::export::{Clip, assemble, export};
use crate::audio::{Audio, MODEL_SAMPLE_RATE, read_wav, write_wav};
use crate::engine::{Emotion, EngineFactory, StyleReference, TtsEngine, VoiceSpec};
use crate::error::{Error, Result, invalid, refused};
use crate::jobs::Monitor;
use crate::store::{read_json, sha256_hex, write_json};
use crate::text::split::Segment;
use crate::text::{Language, Link};

/// A suspicious clip is generated at most this many times.
const MAX_ATTEMPTS: u64 = 3;
/// Local generation should take at most this many hours per hour of audio.
pub const MAX_SPEED_RATIO: f64 = 5.0;

/// An actor's voice, ready to be loaded.
#[derive(Debug, Clone)]
pub struct ResolvedVoice {
    pub actor_id: Uuid,
    pub name: String,
    /// Changes when the voice changes.
    pub fingerprint: String,
    pub spec: VoiceSpec,
    /// The reference clips of the emotional styles; none for a voice that has no clips.
    pub styles: Option<crate::voices::StyleSet>,
}

impl ResolvedVoice {
    /// What the engine needs to speak a tagged line: the style, and its clip if the voice
    /// has one for the language. `None` for an untagged line.
    pub fn emotion(&self, line: &Line, language: Language) -> Option<Emotion> {
        let name = line.emotion.clone()?;
        let reference = self
            .styles
            .as_ref()
            .and_then(|set| set.find(language, &name).map(|clip| (set, clip)))
            .map(|(set, (info, path))| StyleReference {
                audio: path.clone(),
                text: info.text.clone(),
                model: set.model.clone(),
            });
        Some(Emotion { name, reference })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LineState {
    Pending,
    Done,
    /// Generated, but still looks wrong after several attempts.
    Flagged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    Local,
    Cloud,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Line {
    pub actor: String,
    pub actor_id: Uuid,
    pub text: String,
    pub pause_ms: u32,
    /// Set on the first line of a turn: how the turn begins.
    #[serde(default)]
    pub turn_start: Option<Link>,
    /// The emotion tag of the turn, if it has one.
    #[serde(default)]
    pub emotion: Option<String>,
    pub key: String,
    pub seed: u64,
    pub state: LineState,
    pub flags: Vec<String>,
    pub origin: Option<Origin>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Manifest {
    pub language: Language,
    pub lines: Vec<Line>,
}

pub fn clip_path(folder: &Path, key: &str) -> PathBuf {
    folder.join("clips").join(format!("{key}.wav"))
}

fn manifest_path(folder: &Path) -> PathBuf {
    folder.join("clips.json")
}

impl Manifest {
    pub fn load(folder: &Path) -> Result<Option<Manifest>> {
        let path = manifest_path(folder);
        path.exists().then(|| read_json(&path)).transpose()
    }

    pub fn save(&self, folder: &Path) -> Result<()> {
        write_json(&manifest_path(folder), self)
    }

    pub fn pending(&self) -> usize {
        self.lines
            .iter()
            .filter(|l| l.state == LineState::Pending)
            .count()
    }

    pub fn done_by(&self, origin: Origin) -> usize {
        self.lines
            .iter()
            .filter(|l| l.state != LineState::Pending && l.origin == Some(origin))
            .count()
    }

    /// Records a finished clip for every line that shares it.
    pub fn finish(&mut self, key: &str, seed: u64, flags: &[String], origin: Origin) {
        for line in self.lines.iter_mut().filter(|l| l.key == key) {
            line.state = if flags.is_empty() {
                LineState::Done
            } else {
                LineState::Flagged
            };
            line.seed = seed;
            line.flags = flags.to_vec();
            line.origin = Some(origin);
        }
    }

    /// Marks one line to be generated again with another seed.
    pub fn redo(&mut self, folder: &Path, index: usize) -> Result<()> {
        let line = self
            .lines
            .get(index)
            .ok_or_else(|| Error::NotFound("no such line".into()))?;
        let key = line.key.clone();
        let _ = std::fs::remove_file(clip_path(folder, &key));
        for line in self.lines.iter_mut().filter(|l| l.key == key) {
            line.state = LineState::Pending;
            line.seed = line.seed.wrapping_add(100);
            line.flags.clear();
            line.origin = None;
        }
        self.save(folder)
    }
}

/// Builds the list of lines, keeping what an earlier run already generated.
pub fn plan(
    segments: &[Segment],
    voices: &[ResolvedVoice],
    language: Language,
    previous: Option<&Manifest>,
    folder: &Path,
) -> Result<Manifest> {
    if segments.is_empty() {
        return Err(invalid("there is nothing to read: write the episode first"));
    }
    let lines = segments
        .iter()
        .map(|segment| {
            let voice = voices
                .iter()
                .find(|v| crate::actors::same_name(&v.name, &segment.actor))
                .ok_or_else(|| invalid(format!("no voice for actor '{}'", segment.actor)))?;
            // A line without a tag keeps the key it had before emotion tags existed.
            let style = segment
                .emotion
                .as_ref()
                .map_or(String::new(), |e| format!("\n{e}"));
            let key = sha256_hex(
                format!(
                    "{}\n{}\n{}{style}",
                    voice.fingerprint,
                    language.code(),
                    segment.text
                )
                .as_bytes(),
            )[..32]
                .to_string();
            let seed = u64::from_str_radix(&key[..8], 16).unwrap_or(1);
            let mut line = Line {
                actor: voice.name.clone(),
                actor_id: voice.actor_id,
                text: segment.text.clone(),
                pause_ms: segment.pause_ms,
                turn_start: segment.turn_start,
                emotion: segment.emotion.clone(),
                key,
                seed,
                state: LineState::Pending,
                flags: Vec::new(),
                origin: None,
            };
            if let Some(old) = previous.and_then(|m| m.lines.iter().find(|l| l.key == line.key)) {
                line.seed = old.seed;
                if old.state != LineState::Pending && clip_path(folder, &line.key).is_file() {
                    line.state = old.state;
                    line.flags = old.flags.clone();
                    line.origin = old.origin;
                }
            }
            Ok(line)
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Manifest { language, lines })
}

/// How fast the generation was.
#[derive(Debug, Clone, Default)]
pub struct Stats {
    pub rendered: usize,
    pub flagged: usize,
    pub audio_seconds: f64,
    pub work_seconds: f64,
}

impl Stats {
    /// Processing time divided by audio time.
    pub fn ratio(&self) -> Option<f64> {
        (self.audio_seconds > 0.0).then(|| self.work_seconds / self.audio_seconds)
    }
}

/// The message shown when the laptop is too slow. It never switches to the cloud.
pub fn speed_advice(ratio: f64) -> Option<String> {
    (ratio > MAX_SPEED_RATIO).then(|| {
        format!(
            "This laptop needs {ratio:.1} hours per hour of audio, more than {MAX_SPEED_RATIO:.0}. \
             You can choose 'Send to Vast.ai' for the next encoding, or the 0.6B model in Settings."
        )
    })
}

/// Generates a sentence, trying other seeds while it looks wrong.
fn render_checked(
    engine: &mut dyn TtsEngine,
    line: &Line,
    language: Language,
    emotion: Option<&Emotion>,
    monitor: &dyn Monitor,
) -> Result<(Audio, u64, Vec<String>)> {
    let mut best: Option<(Audio, u64, Vec<String>)> = None;
    for attempt in 0..MAX_ATTEMPTS {
        monitor.check_cancelled()?;
        let seed = line.seed.wrapping_add(attempt);
        let audio = engine.render(&line.text, language, seed, emotion)?;
        let flags = generation_flags(&audio, &line.text);
        if flags.is_empty() {
            return Ok((audio, seed, flags));
        }
        monitor.log(&format!(
            "a sentence of {} looks wrong ({}), trying another seed",
            line.actor,
            flags.join(", ")
        ));
        if best.as_ref().is_none_or(|(_, _, f)| flags.len() < f.len()) {
            best = Some((audio, seed, flags));
        }
    }
    best.ok_or_else(|| crate::error::failed("no clip was generated"))
}

/// Generates every pending line, one voice at a time, saving after each clip.
pub fn render_pending(
    manifest: &mut Manifest,
    folder: &Path,
    voices: &[ResolvedVoice],
    engines: &dyn EngineFactory,
    monitor: &dyn Monitor,
) -> Result<Stats> {
    manifest.save(folder)?;
    let total = manifest.pending().max(1);
    let mut order: Vec<Uuid> = Vec::new();
    for line in manifest
        .lines
        .iter()
        .filter(|l| l.state == LineState::Pending)
    {
        if !order.contains(&line.actor_id) {
            order.push(line.actor_id);
        }
    }
    let mut stats = Stats::default();
    let mut fallbacks = 0usize;
    for actor in order {
        let voice = voices
            .iter()
            .find(|v| v.actor_id == actor)
            .ok_or_else(|| invalid("an actor of this episode has no voice"))?;
        monitor.check_cancelled()?;
        monitor.progress(
            stats.rendered as f32 / total as f32,
            &format!("loading the voice of {}", voice.name),
        );
        // The engine of the previous actor is already dropped: one model in memory.
        let mut engine = engines.load(&voice.spec)?;
        while let Some(line) = manifest
            .lines
            .iter()
            .find(|l| l.actor_id == actor && l.state == LineState::Pending)
            .cloned()
        {
            monitor.progress(
                stats.rendered as f32 / total as f32,
                &format!("{} ({} of {total})", voice.name, stats.rendered + 1),
            );
            let started = Instant::now();
            let emotion = voice.emotion(&line, manifest.language);
            // The count is logged, never the text of the line.
            fallbacks += usize::from(emotion.as_ref().is_some_and(|e| e.reference.is_none()));
            let (audio, seed, flags) = render_checked(
                engine.as_mut(),
                &line,
                manifest.language,
                emotion.as_ref(),
                monitor,
            )?;
            stats.work_seconds += started.elapsed().as_secs_f64();
            stats.audio_seconds += audio.seconds();
            stats.rendered += 1;
            stats.flagged += usize::from(!flags.is_empty());
            write_wav(&clip_path(folder, &line.key), &audio, 16)?;
            manifest.finish(&line.key, seed, &flags, Origin::Local);
            manifest.save(folder)?;
        }
    }
    if fallbacks > 0 {
        monitor.log(&format!(
            "{fallbacks} tagged lines had no reference clip for their emotion and used the default voice reference"
        ));
    }
    Ok(stats)
}

/// Joins the clips in script order and writes the exported files into `out/`.
pub fn assemble_episode(manifest: &Manifest, folder: &Path, title: &str) -> Result<f64> {
    if manifest.pending() > 0 {
        return Err(refused(
            "some lines are not generated yet: encode the episode first",
        ));
    }
    let clips = manifest.lines.iter().map(|line| {
        Ok(Clip {
            audio: read_wav(&clip_path(folder, &line.key))?,
            pause_ms: line.pause_ms,
            turn_start: line.turn_start,
        })
    });
    let episode = assemble(clips, MODEL_SAMPLE_RATE)?;
    export(&episode, title, manifest.language, &folder.join("out"))?;
    Ok(episode.seconds())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{FakeEngines, TestMonitor};
    use crate::voices::{ClipInfo, StyleSet};

    fn voices() -> Vec<ResolvedVoice> {
        ["Andrea", "Beatrice"]
            .iter()
            .map(|name| ResolvedVoice {
                actor_id: Uuid::new_v4(),
                name: name.to_string(),
                fingerprint: format!("fp-{name}"),
                spec: VoiceSpec::Design {
                    description: name.to_string(),
                },
                styles: None,
            })
            .collect()
    }

    fn segments() -> Vec<Segment> {
        [
            ("Andrea", "First sentence of the episode."),
            ("Beatrice", "Second sentence, by the guest."),
            ("Andrea", "Third sentence, from the host."),
            ("Beatrice", "Fourth sentence closes it all."),
        ]
        .iter()
        .map(|(actor, text)| Segment {
            actor: actor.to_string(),
            text: text.to_string(),
            pause_ms: 200,
            turn_start: Some(Link::Sequential),
            emotion: None,
        })
        .collect()
    }

    // covers: REQ-075
    #[test]
    fn one_actor_at_a_time_then_script_order() {
        let tmp = tempfile::tempdir().unwrap();
        let voices = voices();
        let engines = FakeEngines::default();
        let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
        let stats = render_pending(
            &mut manifest,
            tmp.path(),
            &voices,
            &engines,
            &TestMonitor::default(),
        )
        .unwrap();
        assert_eq!(stats.rendered, 4);
        // Each voice is loaded once and never two at the same time.
        assert_eq!(engines.loads(), 2);
        assert_eq!(engines.max_alive(), 1);
        let rendered = engines.rendered();
        assert!(rendered[0].starts_with("First") && rendered[1].starts_with("Third"));
        // The manifest keeps the script order for assembly.
        assert!(manifest.lines[1].text.starts_with("Second"));
        let seconds = assemble_episode(&manifest, tmp.path(), "t").unwrap();
        assert!(seconds > 6.0);
        assert!(tmp.path().join("out/episode.mp3").is_file());
        assert!(tmp.path().join("out/notes.txt").is_file());
    }

    // covers: REQ-144
    #[test]
    fn a_tagged_line_gets_its_style_clip_and_untagged_keys_do_not_change() {
        let tmp = tempfile::tempdir().unwrap();
        let mut voices = voices();
        let clip = ClipInfo {
            language: Language::En,
            style: "cheerful".into(),
            file: "references/en/cheerful.wav".into(),
            text: "What a lovely day.".into(),
            seconds: 5.0,
            take: "a-t1.wav".into(),
        };
        voices[0].styles = Some(StyleSet {
            model: "base-model".into(),
            clips: vec![(clip, tmp.path().join("cheerful.wav"))],
        });
        let plain = segments();
        let untagged = plan(&plain, &voices, Language::En, None, tmp.path()).unwrap();
        // The key is what 0.6.0 computed: voice, language and text only.
        let old =
            sha256_hex(format!("fp-Andrea\nen\n{}", plain[0].text).as_bytes())[..32].to_string();
        assert_eq!(untagged.lines[0].key, old);

        let mut tagged = segments();
        for segment in &mut tagged {
            segment.emotion = Some("cheerful".into());
        }
        let mut manifest = plan(&tagged, &voices, Language::En, None, tmp.path()).unwrap();
        assert_ne!(manifest.lines[0].key, old);
        let engines = FakeEngines::default();
        let monitor = TestMonitor::default();
        render_pending(&mut manifest, tmp.path(), &voices, &engines, &monitor).unwrap();
        let asked = engines.emotions();
        // Andrea has the clip; Beatrice has none and falls back, counted but not quoted.
        let reference = asked[0].as_ref().unwrap().reference.as_ref().unwrap();
        assert_eq!(reference.text, "What a lovely day.");
        assert_eq!(reference.model, "base-model");
        assert!(asked[2].as_ref().unwrap().reference.is_none());
        assert!(asked.iter().all(|e| e.as_ref().unwrap().name == "cheerful"));
        let logs = monitor.logs().join("\n");
        assert!(logs.contains("2 tagged lines"), "{logs}");
        assert!(!logs.contains("sentence"), "{logs}");
    }

    // covers: REQ-096, REQ-097, REQ-072
    #[test]
    fn episode_with_overlap_is_shorter_and_keeps_clips() {
        let tmp = tempfile::tempdir().unwrap();
        let voices = voices();
        let engines = FakeEngines::default();
        let monitor = TestMonitor::default();
        let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
        render_pending(&mut manifest, tmp.path(), &voices, &engines, &monitor).unwrap();
        let sequential = assemble_episode(&manifest, tmp.path(), "t").unwrap();
        // The owner adds marks: the sentences are the same, so no clip is made again.
        let mut marked = segments();
        marked[1].turn_start = Some(Link::Overlap);
        marked[3].turn_start = Some(Link::Interrupt);
        let again = plan(&marked, &voices, Language::En, Some(&manifest), tmp.path()).unwrap();
        assert_eq!(again.pending(), 0);
        let overlapped = assemble_episode(&again, tmp.path(), "t").unwrap();
        // Each marked turn saves half of the turn before it, and its pause.
        let clip = |i: usize| {
            read_wav(&clip_path(tmp.path(), &again.lines[i].key))
                .unwrap()
                .seconds()
        };
        let saved = clip(0) / 2.0 + clip(2) / 2.0 + 0.4;
        assert!(
            (sequential - overlapped - saved).abs() < 0.05,
            "{sequential} {overlapped} {saved}"
        );
    }

    // covers: REQ-073, REQ-082
    #[test]
    fn a_crash_at_any_clip_resumes_where_it_stopped() {
        for crash_after in 0..4 {
            let tmp = tempfile::tempdir().unwrap();
            let voices = voices();
            let crashing = FakeEngines::failing_after(crash_after);
            let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
            let monitor = TestMonitor::default();
            assert!(
                render_pending(&mut manifest, tmp.path(), &voices, &crashing, &monitor).is_err()
            );
            assert!(assemble_episode(&manifest, tmp.path(), "t").is_err());
            // After the restart only what is missing is generated.
            let saved = Manifest::load(tmp.path()).unwrap().unwrap();
            let mut resumed =
                plan(&segments(), &voices, Language::En, Some(&saved), tmp.path()).unwrap();
            assert_eq!(resumed.pending(), 4 - crash_after);
            let engines = FakeEngines::default();
            render_pending(&mut resumed, tmp.path(), &voices, &engines, &monitor).unwrap();
            assert_eq!(engines.rendered().len(), 4 - crash_after);
            assert_eq!(resumed.done_by(Origin::Local), 4);
        }
    }

    // covers: REQ-074
    #[test]
    fn bad_clips_are_retried_with_another_seed_and_flagged() {
        let tmp = tempfile::tempdir().unwrap();
        let voices = voices();
        let one = &segments()[..1];
        // The first attempt is silent, the second is good.
        let engines = FakeEngines::silent_for(1);
        let mut manifest = plan(one, &voices, Language::En, None, tmp.path()).unwrap();
        let first_seed = manifest.lines[0].seed;
        render_pending(
            &mut manifest,
            tmp.path(),
            &voices,
            &engines,
            &TestMonitor::default(),
        )
        .unwrap();
        assert_eq!(manifest.lines[0].state, LineState::Done);
        assert_eq!(manifest.lines[0].seed, first_seed + 1);
        assert_eq!(engines.seeds(), vec![first_seed, first_seed + 1]);
        // Always silent: kept, but flagged for the owner.
        manifest.redo(tmp.path(), 0).unwrap();
        let silent = FakeEngines::silent_for(99);
        let monitor = TestMonitor::default();
        let stats = render_pending(&mut manifest, tmp.path(), &voices, &silent, &monitor).unwrap();
        assert_eq!(stats.flagged, 1);
        assert_eq!(silent.seeds().len(), 3);
        assert_eq!(manifest.lines[0].state, LineState::Flagged);
        assert!(monitor.logs().iter().any(|l| l.contains("another seed")));
    }

    // covers: REQ-078
    #[test]
    fn one_line_can_be_redone() {
        let tmp = tempfile::tempdir().unwrap();
        let voices = voices();
        let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
        let monitor = TestMonitor::default();
        render_pending(
            &mut manifest,
            tmp.path(),
            &voices,
            &FakeEngines::default(),
            &monitor,
        )
        .unwrap();
        let seed = manifest.lines[2].seed;
        manifest.redo(tmp.path(), 2).unwrap();
        assert!(manifest.redo(tmp.path(), 99).is_err());
        assert_eq!(manifest.pending(), 1);
        let engines = FakeEngines::default();
        render_pending(&mut manifest, tmp.path(), &voices, &engines, &monitor).unwrap();
        assert_eq!(engines.rendered().len(), 1);
        assert_eq!(engines.seeds(), vec![seed + 100]);
    }

    #[test]
    fn changed_voices_or_text_are_generated_again() {
        let tmp = tempfile::tempdir().unwrap();
        let mut voices = voices();
        let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
        render_pending(
            &mut manifest,
            tmp.path(),
            &voices,
            &FakeEngines::default(),
            &TestMonitor::default(),
        )
        .unwrap();
        voices[0].fingerprint = "retrained".into();
        let again = plan(
            &segments(),
            &voices,
            Language::En,
            Some(&manifest),
            tmp.path(),
        )
        .unwrap();
        assert_eq!(again.pending(), 2);
        let italian = plan(
            &segments(),
            &voices,
            Language::It,
            Some(&manifest),
            tmp.path(),
        )
        .unwrap();
        assert_eq!(italian.pending(), 4);
        assert!(plan(&[], &voices, Language::En, None, tmp.path()).is_err());
        assert!(plan(&segments(), &voices[..1], Language::En, None, tmp.path()).is_err());
    }

    #[test]
    fn cancelling_stops_before_the_next_clip() {
        let tmp = tempfile::tempdir().unwrap();
        let voices = voices();
        let mut manifest = plan(&segments(), &voices, Language::En, None, tmp.path()).unwrap();
        let monitor = TestMonitor::cancelled();
        let result = render_pending(
            &mut manifest,
            tmp.path(),
            &voices,
            &FakeEngines::default(),
            &monitor,
        );
        assert!(matches!(result, Err(Error::Cancelled)));
    }

    // covers: REQ-007
    #[test]
    fn a_slow_job_is_reported_without_switching_to_the_cloud() {
        assert!(speed_advice(4.9).is_none());
        assert!(speed_advice(5.0).is_none());
        let advice = speed_advice(7.5).unwrap();
        assert!(advice.contains("7.5") && advice.contains("Vast.ai"));
        let stats = Stats {
            audio_seconds: 10.0,
            work_seconds: 80.0,
            ..Default::default()
        };
        assert_eq!(stats.ratio(), Some(8.0));
        assert_eq!(Stats::default().ratio(), None);
    }
}
