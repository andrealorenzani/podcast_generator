// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Measurements on a clip: warnings on recorded takes and flags on generated sentences.

use serde::{Deserialize, Serialize};

use super::Audio;

pub const MIN_CLIP_SECONDS: f64 = 3.0;
pub const MAX_CLIP_SECONDS: f64 = 15.0;
/// Peaks should stay in this range.
const GOOD_PEAK_DBFS: (f64, f64) = (-12.0, -6.0);
pub(crate) const SILENT_PEAK_DBFS: f64 = -40.0;
pub(crate) const SILENCE_DBFS: f64 = -45.0;
const NOISY_FLOOR_DBFS: f64 = -45.0;
const TOO_NOISY_FLOOR_DBFS: f64 = -35.0;

#[derive(Debug, Clone, Serialize)]
pub struct Report {
    pub seconds: f64,
    pub peak_dbfs: f64,
    pub clipped_samples: usize,
    /// Level of the quietest parts.
    pub noise_floor_dbfs: f64,
    /// Longest pause, not counting the beginning and the end.
    pub longest_pause_seconds: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Warning {
    pub message: String,
    /// The take cannot be used for training.
    pub blocking: bool,
}

pub fn dbfs(amplitude: f64) -> f64 {
    20.0 * amplitude.max(1e-6).log10()
}

/// Bins of the level histogram: 5 dB each, from -60 to 0 dBFS.
pub const HISTOGRAM_BINS: usize = 12;
const BIN_DB: f64 = 5.0;
const FLOOR_DB: f64 = -60.0;

/// How the level of a take is spread: the number of 20 ms frames in each 5 dB bin from
/// -60 to 0 dBFS (quieter frames go in the first bin), and the peak in dBFS.
pub fn level_histogram(audio: &Audio) -> ([u32; HISTOGRAM_BINS], f64) {
    let frame = (audio.rate as usize / 50).max(1);
    let mut bins = [0u32; HISTOGRAM_BINS];
    let mut peak = 0.0f32;
    for chunk in audio.samples.chunks(frame) {
        let mut power = 0.0f64;
        for s in chunk {
            power += f64::from(*s).powi(2);
            peak = peak.max(s.abs());
        }
        let level = dbfs((power / chunk.len() as f64).sqrt());
        let bin = ((level - FLOOR_DB) / BIN_DB)
            .floor()
            .clamp(0.0, (HISTOGRAM_BINS - 1) as f64);
        bins[bin as usize] += 1;
    }
    (bins, dbfs(f64::from(peak)))
}

pub fn analyse(audio: &Audio) -> Report {
    let frame = (audio.rate as usize / 50).max(1); // 20 ms
    let mut levels: Vec<f64> = audio
        .samples
        .chunks(frame)
        .map(|c| {
            let power: f64 = c.iter().map(|s| f64::from(*s).powi(2)).sum();
            dbfs((power / c.len() as f64).sqrt())
        })
        .collect();
    let peak = audio.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
    // Clipping shows as runs of samples stuck at full scale.
    let mut clipped = 0;
    let mut run = 0;
    for sample in &audio.samples {
        if sample.abs() >= 0.999 {
            run += 1;
            if run >= 3 {
                clipped += 1;
            }
        } else {
            run = 0;
        }
    }
    let first = levels.iter().position(|l| *l > SILENCE_DBFS);
    let last = levels.iter().rposition(|l| *l > SILENCE_DBFS);
    let mut longest = 0usize;
    if let (Some(first), Some(last)) = (first, last) {
        let mut run = 0;
        for level in &levels[first..=last] {
            run = if *level <= SILENCE_DBFS { run + 1 } else { 0 };
            longest = longest.max(run);
        }
    }
    levels.sort_by(f64::total_cmp);
    let floor = levels.get(levels.len() / 20).copied().unwrap_or(-120.0);
    Report {
        seconds: audio.seconds(),
        peak_dbfs: dbfs(f64::from(peak)),
        clipped_samples: clipped,
        noise_floor_dbfs: floor,
        longest_pause_seconds: longest as f64 * frame as f64 / f64::from(audio.rate.max(1)),
    }
}

/// What to tell the owner about a recorded take.
pub fn take_warnings(report: &Report) -> Vec<Warning> {
    let mut out = Vec::new();
    let mut add = |blocking: bool, message: String| out.push(Warning { message, blocking });
    if report.peak_dbfs < SILENT_PEAK_DBFS {
        add(
            true,
            "Silence: check that the right input and channel are selected".into(),
        );
        return out;
    }
    if report.seconds < MIN_CLIP_SECONDS {
        add(
            true,
            format!("Too short: a clip lasts at least {MIN_CLIP_SECONDS} seconds"),
        );
    }
    if report.seconds > MAX_CLIP_SECONDS {
        add(
            true,
            format!("Too long: a clip lasts at most {MAX_CLIP_SECONDS} seconds"),
        );
    }
    if report.clipped_samples > 0 {
        add(true, "Clipping: lower the gain on the audio card".into());
    } else if report.peak_dbfs > GOOD_PEAK_DBFS.1 {
        add(
            false,
            "Loud: lower the gain so that peaks stay between -12 and -6 dBFS".into(),
        );
    } else if report.peak_dbfs < GOOD_PEAK_DBFS.0 {
        add(
            false,
            "Quiet: raise the gain so that peaks reach -12 to -6 dBFS".into(),
        );
    }
    if report.noise_floor_dbfs > TOO_NOISY_FLOOR_DBFS {
        add(
            true,
            "Noise: the background is too loud, or there is no pause around the sentence".into(),
        );
    } else if report.noise_floor_dbfs > NOISY_FLOOR_DBFS {
        add(
            false,
            "Some background noise: use the same quiet room".into(),
        );
    }
    out
}

/// Why a generated sentence looks wrong; empty when it looks right.
pub fn generation_flags(audio: &Audio, text: &str) -> Vec<String> {
    let report = analyse(audio);
    let expected = (text.chars().count() as f64 / 14.0).max(0.6);
    let mut flags = Vec::new();
    if report.peak_dbfs < SILENT_PEAK_DBFS {
        flags.push("silent".to_string());
    }
    if report.seconds < expected * 0.4 {
        flags.push("too short for its text".to_string());
    }
    if report.seconds > expected * 2.5 + 2.0 {
        flags.push("too long for its text".to_string());
    }
    if report.longest_pause_seconds > 1.5 {
        flags.push("long silence".to_string());
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{speech, tone};

    // covers: REQ-126
    #[test]
    fn histogram_bins_and_peak_of_a_take() {
        // One second at a constant -20 dBFS, then half a second of silence, then full scale.
        let mut samples = vec![0.1f32; 1000];
        samples.extend(vec![0.0; 500]);
        samples.extend(vec![1.0; 20]);
        let audio = Audio {
            samples,
            rate: 1000,
        };
        let (bins, peak) = level_histogram(&audio);
        assert_eq!(bins[8], 50, "{bins:?}");
        assert_eq!(bins[0], 25);
        assert_eq!(bins[HISTOGRAM_BINS - 1], 1);
        assert_eq!(bins.iter().sum::<u32>(), 76);
        assert!(peak.abs() < 0.01);
        assert_eq!(
            level_histogram(&Audio {
                samples: vec![],
                rate: 1000
            })
            .0,
            [0; HISTOGRAM_BINS]
        );
    }

    fn messages(audio: &Audio) -> Vec<Warning> {
        take_warnings(&analyse(audio))
    }

    fn has(warnings: &[Warning], start: &str) -> bool {
        warnings.iter().any(|w| w.message.starts_with(start))
    }

    // covers: REQ-022, REQ-026
    #[test]
    fn a_good_take_has_no_warning() {
        // Peak 0.35 is about -9 dBFS, with quiet edges.
        assert_eq!(messages(&speech(5.0, 0.35, 48_000)), vec![]);
    }

    // covers: REQ-022, REQ-026
    #[test]
    fn silence_clipping_noise_and_gain_are_reported() {
        let silence = tone(5.0, 0.001, 48_000);
        assert!(has(&messages(&silence), "Silence"));
        let mut clipped = speech(5.0, 0.35, 48_000);
        for s in &mut clipped.samples[48_000..48_100] {
            *s = 1.0;
        }
        assert!(has(&messages(&clipped), "Clipping"));
        assert!(has(&messages(&speech(5.0, 0.7, 48_000)), "Loud"));
        assert!(has(&messages(&speech(5.0, 0.1, 48_000)), "Quiet"));
        // A constant sound has no quiet part: that is noise.
        let noisy = messages(&tone(5.0, 0.35, 48_000));
        assert!(
            noisy
                .iter()
                .any(|w| w.blocking && w.message.starts_with("Noise"))
        );
        let mut hiss = speech(5.0, 0.35, 48_000);
        for (i, s) in hiss.samples.iter_mut().enumerate() {
            *s += if i % 2 == 0 { 0.008 } else { -0.008 };
        }
        assert!(has(&messages(&hiss), "Some background noise"));
    }

    // covers: REQ-024
    #[test]
    fn clips_must_last_three_to_fifteen_seconds() {
        assert!(has(&messages(&speech(2.0, 0.35, 48_000)), "Too short"));
        assert!(has(&messages(&speech(16.0, 0.35, 48_000)), "Too long"));
        assert!(!has(&messages(&speech(14.0, 0.35, 48_000)), "Too long"));
    }

    // covers: REQ-074
    #[test]
    fn suspicious_generated_clips_are_flagged() {
        let text = "A sentence of about thirty chars.";
        assert!(generation_flags(&speech(2.5, 0.3, 24_000), text).is_empty());
        assert!(generation_flags(&speech(0.5, 0.3, 24_000), text)[0].contains("short"));
        assert!(generation_flags(&speech(20.0, 0.3, 24_000), text)[0].contains("long"));
        assert_eq!(generation_flags(&tone(2.5, 0.0, 24_000), text)[0], "silent");
        let mut gap = speech(6.0, 0.3, 24_000);
        for s in &mut gap.samples[24_000..24_000 * 4] {
            *s = 0.0;
        }
        assert!(generation_flags(&gap, text).contains(&"long silence".to_string()));
    }
}
