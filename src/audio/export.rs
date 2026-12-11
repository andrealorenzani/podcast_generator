// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Joining sentences into an episode, loudness, and the exported files.

use std::path::Path;

use ebur128::{EbuR128, Mode};
use mp3lame_encoder::{Bitrate, Builder, FlushNoGap, Id3Tag, MonoPcm, Quality};

use super::timeline::Timeline;
use super::{Audio, resample, write_wav};
use crate::error::{Result, failed};
use crate::store::write_atomic;
use crate::text::{Language, Link};

/// Loudness of the finished episode.
pub const TARGET_LUFS: f64 = -16.0;
/// Loudness each sentence is brought to before joining, so that voices match.
const CLIP_LUFS: f64 = -20.0;
/// Samples above this are softly limited so that the louder episode does not clip.
const KNEE: f32 = 0.89;

/// The note that the voices are synthetic.
pub fn disclosure(language: Language) -> &'static str {
    match language {
        Language::It => "Le voci di questo episodio sono sintetiche, generate al computer.",
        Language::En => "The voices in this episode are synthetic (computer-generated).",
    }
}

fn meter_error(error: ebur128::Error) -> crate::error::Error {
    failed(format!("cannot measure loudness: {error}"))
}

/// Integrated loudness in LUFS, or `None` for silence and very short sounds.
pub fn loudness(audio: &Audio) -> Result<Option<f64>> {
    let mut meter = EbuR128::new(1, audio.rate, Mode::I).map_err(meter_error)?;
    meter.add_frames_f32(&audio.samples).map_err(meter_error)?;
    let value = meter.loudness_global().map_err(meter_error)?;
    Ok(value.is_finite().then_some(value))
}

fn limit(sample: f32) -> f32 {
    let size = sample.abs();
    if size <= KNEE {
        sample
    } else {
        let head = 1.0 - KNEE - 0.005;
        (KNEE + head * ((size - KNEE) / head).tanh()).copysign(sample)
    }
}

/// Applies the gain that brings the audio to `target` LUFS.
pub fn set_loudness(audio: &mut Audio, target: f64) -> Result<()> {
    if let Some(current) = loudness(audio)? {
        // Never amplify by more than 30 dB: that would only raise noise.
        let gain = 10f64.powf((target - current).min(30.0) / 20.0) as f32;
        for sample in &mut audio.samples {
            *sample = limit(*sample * gain);
        }
    }
    Ok(())
}

/// One sentence to be joined.
pub struct Clip {
    pub audio: Audio,
    /// Silence after it.
    pub pause_ms: u32,
    /// Set on the first sentence of a turn: how the turn begins.
    pub turn_start: Option<Link>,
}

/// Joins clips in the given order, each followed by its pause, with matching loudness,
/// places the turns that overlap or interrupt, and brings the result to the target
/// loudness.
pub fn assemble(clips: impl IntoIterator<Item = Result<Clip>>, rate: u32) -> Result<Audio> {
    let mut timeline = Timeline::new(rate);
    let mut turn = Vec::new();
    let mut link = Link::Sequential;
    let mut pause = 0usize;
    for clip in clips {
        let clip = clip?;
        let mut audio = resample(&clip.audio, rate)?;
        set_loudness(&mut audio, CLIP_LUFS)?;
        match clip.turn_start {
            Some(next) if !turn.is_empty() => {
                timeline.add(link, std::mem::take(&mut turn), pause);
                link = next;
            }
            Some(next) => link = next,
            None => turn.resize(turn.len() + pause, 0.0),
        }
        turn.append(&mut audio.samples);
        pause = clip.pause_ms as usize * rate as usize / 1000;
    }
    timeline.add(link, turn, pause);
    let mut episode = Audio {
        samples: timeline.finish(),
        rate,
    };
    set_loudness(&mut episode, TARGET_LUFS)?;
    Ok(episode)
}

/// ID3 fields are plain bytes of limited length.
fn tag_text(text: &str) -> Vec<u8> {
    text.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c as u8
            } else {
                b'?'
            }
        })
        .take(200)
        .collect()
}

pub fn encode_mp3(audio: &Audio, title: &str, comment: &str) -> Result<Vec<u8>> {
    let fail = |what: String| failed(format!("cannot create the MP3: {what}"));
    let mut builder = Builder::new().ok_or_else(|| fail("no memory".into()))?;
    builder
        .set_num_channels(1)
        .and_then(|()| builder.set_sample_rate(audio.rate))
        .and_then(|()| builder.set_brate(Bitrate::Kbps128))
        .and_then(|()| builder.set_quality(Quality::Good))
        .map_err(|e| fail(e.to_string()))?;
    let (title, comment) = (tag_text(title), tag_text(comment));
    builder
        .set_id3_tag(Id3Tag {
            title: &title,
            artist: b"",
            album: b"",
            album_art: b"",
            year: b"",
            comment: &comment,
        })
        .map_err(|e| fail(format!("{e:?}")))?;
    let mut encoder = builder.build().map_err(|e| fail(e.to_string()))?;
    let mut out = Vec::new();
    for chunk in audio.samples.chunks(48_000) {
        let pcm: Vec<i16> = chunk
            .iter()
            .map(|s| (s.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16)
            .collect();
        out.reserve(mp3lame_encoder::max_required_buffer_size(pcm.len()));
        encoder
            .encode_to_vec(MonoPcm(&pcm), &mut out)
            .map_err(|e| fail(e.to_string()))?;
    }
    out.reserve(7200);
    encoder
        .flush_to_vec::<FlushNoGap>(&mut out)
        .map_err(|e| fail(e.to_string()))?;
    Ok(out)
}

/// Writes `episode.wav`, `episode.mp3` and `notes.txt`; both carry the disclosure note.
pub fn export(audio: &Audio, title: &str, language: Language, folder: &Path) -> Result<()> {
    let note = disclosure(language);
    write_wav(&folder.join("episode.wav"), audio, 16)?;
    write_atomic(
        &folder.join("episode.mp3"),
        &encode_mp3(audio, title, note)?,
    )?;
    write_atomic(
        &folder.join("notes.txt"),
        format!("{title}\n\n{note}\n").as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::tone;

    fn clip(audio: Audio, pause_ms: u32) -> Clip {
        Clip {
            audio,
            pause_ms,
            turn_start: Some(Link::Sequential),
        }
    }

    // covers: REQ-076
    #[test]
    fn the_episode_is_brought_to_minus_16_lufs() {
        for amplitude in [0.02, 0.1, 0.8] {
            let clips = vec![Ok(clip(tone(3.0, amplitude, 24_000), 300))];
            let episode = assemble(clips, 24_000).unwrap();
            let measured = loudness(&episode).unwrap().unwrap();
            assert!((measured - TARGET_LUFS).abs() < 0.5, "{measured}");
            assert!(episode.samples.iter().all(|s| s.abs() <= 1.0));
        }
    }

    // covers: REQ-075
    #[test]
    fn clips_keep_their_order_with_matching_loudness_and_pauses() {
        // A quiet long clip then a loud short one, at different rates.
        let clips = vec![
            Ok(clip(tone(2.0, 0.05, 24_000), 500)),
            Ok(clip(tone(1.0, 0.5, 48_000), 900)),
        ];
        let episode = assemble(clips, 24_000).unwrap();
        assert!(
            (episode.seconds() - 3.5).abs() < 0.05,
            "{}",
            episode.seconds()
        );
        let peak = |from: f64, to: f64| {
            episode.samples[(from * 24_000.0) as usize..(to * 24_000.0) as usize]
                .iter()
                .fold(0.0f32, |m, s| m.max(s.abs()))
        };
        assert_eq!(peak(2.05, 2.45), 0.0);
        assert!((peak(0.5, 1.5) / peak(2.7, 3.3) - 1.0).abs() < 0.1);
        assert!(assemble(vec![Err(failed("x"))], 24_000).is_err());
        assert!(loudness(&tone(1.0, 0.0, 24_000)).unwrap().is_none());
    }

    // covers: REQ-076, REQ-079
    #[test]
    fn exports_carry_the_disclosure_note() {
        let tmp = tempfile::tempdir().unwrap();
        let audio = tone(0.5, 0.2, 24_000);
        for language in [Language::It, Language::En] {
            export(&audio, "Pilot è", language, tmp.path()).unwrap();
            let note = disclosure(language);
            let notes = std::fs::read_to_string(tmp.path().join("notes.txt")).unwrap();
            assert!(notes.contains(note));
            let mp3 = std::fs::read(tmp.path().join("episode.mp3")).unwrap();
            assert_eq!(&mp3[..3], b"ID3");
            let marker = &note.as_bytes()[..20];
            assert!(mp3.windows(marker.len()).any(|w| w == marker));
            assert!(tmp.path().join("episode.wav").metadata().unwrap().len() > 20_000);
        }
    }
}
