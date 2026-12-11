// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Cutting a long recording into clips at its pauses.

use super::check::{MAX_CLIP_SECONDS, MIN_CLIP_SECONDS, dbfs};

/// Length of the frames the level is measured on.
pub const FRAME_SECONDS: f64 = 0.02;
/// Quieter than this is a pause (estimate).
const PAUSE_DBFS: f64 = -40.0;
/// Shorter silences are part of the speech (estimate).
const PAUSE_SECONDS: f64 = 0.25;

/// Level of one frame.
pub fn level(frame: &[f32]) -> f64 {
    let power: f64 = frame.iter().map(|s| f64::from(*s).powi(2)).sum();
    dbfs((power / frame.len().max(1) as f64).sqrt())
}

fn frames(seconds: f64) -> usize {
    (seconds / FRAME_SECONDS).ceil() as usize
}

/// Middle and length (in frames) of every pause.
fn pauses(levels: &[f64]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut run = 0;
    for (i, quiet) in levels
        .iter()
        .map(|l| *l < PAUSE_DBFS)
        .chain([false])
        .enumerate()
    {
        if quiet {
            run += 1;
        } else {
            if run >= frames(PAUSE_SECONDS) {
                out.push((i - run / 2, run));
            }
            run = 0;
        }
    }
    out
}

/// Ranges of frames, each from 3 to 15 seconds long, that cover the recording and are
/// cut in the middle of pauses. A recording of at most 15 seconds stays whole. `None`
/// when there is no pause where one is needed.
///
/// Where several pauses would do, the first of the long ones is taken: sentences are
/// separated by longer silences than their words. The end of a long recording is cut
/// further only at pauses like the ones already used.
pub fn pieces(levels: &[f64]) -> Option<Vec<(usize, usize)>> {
    let (shortest, longest) = (
        frames(MIN_CLIP_SECONDS),
        (MAX_CLIP_SECONDS / FRAME_SECONDS) as usize,
    );
    let pauses = pauses(levels);
    let mut out = Vec::new();
    let mut start = 0;
    // The shortest pause that was cut at so far.
    let mut used: Option<usize> = None;
    while levels.len() - start >= 2 * shortest {
        let must = levels.len() - start > longest;
        if !must && used.is_none() {
            break;
        }
        let usable = |(middle, _): &&(usize, usize)| {
            (start + shortest..=start + longest).contains(middle)
                && levels.len() - middle >= shortest
        };
        let best = pauses.iter().filter(usable).map(|p| p.1).max();
        let wanted = match best {
            Some(best) if must || used.is_some_and(|u| best * 5 >= u * 4) => best,
            _ if must => return None,
            _ => break,
        };
        let (middle, length) = *pauses
            .iter()
            .filter(usable)
            .find(|(_, length)| length * 5 >= wanted * 4)?;
        out.push((start, middle));
        start = middle;
        used = Some(used.map_or(length, |u| u.min(length)));
    }
    out.push((start, levels.len()));
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Levels of a recording given as (seconds of speech, seconds of pause).
    fn recording(parts: &[(f64, f64)]) -> Vec<f64> {
        let mut out = Vec::new();
        for (speech, pause) in parts {
            out.resize(out.len() + frames(*speech), -12.0);
            out.resize(out.len() + frames(*pause), -80.0);
        }
        out
    }

    // covers: REQ-100
    #[test]
    fn long_file_cut_at_pauses_within_3_15s() {
        // Eight sentences of five seconds, one second apart, each with a short
        // breath in the middle that is not a place to cut.
        let levels = recording(&[(3.5, 0.3), (1.5, 1.0)].repeat(8));
        let pieces = pieces(&levels).unwrap();
        assert_eq!(pieces.len(), 8, "{pieces:?}");
        assert_eq!((pieces[0].0, pieces[7].1), (0, levels.len()));
        for (i, (start, end)) in pieces.iter().enumerate() {
            let seconds = (end - start) as f64 * FRAME_SECONDS;
            assert!((3.0..=15.0).contains(&seconds), "{seconds}");
            // Nothing is lost between two pieces, and each cut is in a pause.
            if i > 0 {
                assert_eq!(pieces[i - 1].1, *start);
                assert!(levels[*start] < PAUSE_DBFS);
            }
        }
        // A short recording is not touched, pauses or not.
        let short = recording(&[(5.0, 1.0), (5.0, 0.5)]);
        assert_eq!(super::pieces(&short).unwrap(), vec![(0, short.len())]);
    }

    // covers: REQ-100
    #[test]
    fn a_file_without_a_pause_in_reach_cannot_be_cut() {
        assert!(pieces(&recording(&[(20.0, 0.0)])).is_none());
        // The only pauses are too short, or too close to an end.
        assert!(pieces(&recording(&[(10.0, 0.1), (10.0, 0.0)])).is_none());
        assert!(pieces(&recording(&[(1.0, 1.0), (19.0, 0.0)])).is_none());
        assert!((level(&[0.1; 100]) + 20.0).abs() < 0.01);
        assert!(level(&[]) < -100.0);
    }
}
