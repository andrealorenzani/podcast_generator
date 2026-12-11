// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Where each turn of an episode is heard.
//!
//! A turn normally follows the previous one after its pause. A turn that overlaps or
//! interrupts starts at the middle of the previous one: on an overlap both play, the
//! previous voice 6 dB lower while they do; on an interruption the previous voice stops
//! there with a short fade.

use crate::text::Link;

/// Gain of the voice talked over (-6 dB).
const DUCKED: f32 = 0.5;
/// Loudest sample of the mix; the whole episode is scaled down to stay under it.
const PEAK: f32 = 0.98;

struct Placed {
    start: usize,
    samples: Vec<f32>,
    /// Silence before a turn that follows this one.
    pause: usize,
}

/// Turns are added in script order. Only the last one is still apart from the mix,
/// because the next one may change it.
pub struct Timeline {
    rate: usize,
    mix: Vec<f32>,
    last: Option<Placed>,
}

impl Timeline {
    pub fn new(rate: u32) -> Self {
        Timeline {
            rate: rate as usize,
            mix: Vec::new(),
            last: None,
        }
    }

    /// Adds a turn that is followed by `pause` samples of silence.
    pub fn add(&mut self, link: Link, samples: Vec<f32>, pause: usize) {
        let (ramp, fade) = (self.rate / 100, self.rate / 50);
        let start = match &mut self.last {
            None => 0,
            Some(previous) => {
                let middle = previous.samples.len() / 2;
                let start = previous.start + middle;
                match link {
                    // After everything that is still being said.
                    Link::Sequential => {
                        self.mix.len().max(previous.start + previous.samples.len()) + previous.pause
                    }
                    Link::Overlap => {
                        let end = previous.samples.len().min(middle + samples.len());
                        lower(&mut previous.samples[middle..end], ramp);
                        start
                    }
                    Link::Interrupt => {
                        cut(&mut previous.samples, middle, fade);
                        start
                    }
                }
            }
        };
        self.commit();
        self.last = Some(Placed {
            start,
            samples,
            pause,
        });
    }

    fn commit(&mut self) {
        if let Some(turn) = self.last.take() {
            let end = turn.start + turn.samples.len();
            if self.mix.len() < end {
                self.mix.resize(end, 0.0);
            }
            for (out, sample) in self.mix[turn.start..end].iter_mut().zip(turn.samples) {
                *out += sample;
            }
        }
    }

    /// The whole episode, never beyond full scale.
    pub fn finish(mut self) -> Vec<f32> {
        self.commit();
        let peak = self.mix.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        if peak > PEAK {
            let gain = PEAK / peak;
            self.mix.iter_mut().for_each(|s| *s *= gain);
        }
        self.mix
    }
}

/// Lowers a stretch of a voice, going down and up over `ramp` samples to avoid clicks.
fn lower(samples: &mut [f32], ramp: usize) {
    let length = samples.len();
    let ramp = ramp.max(1) as f32;
    for (i, sample) in samples.iter_mut().enumerate() {
        let depth = (((i + 1) as f32).min((length - i) as f32) / ramp).min(1.0);
        *sample *= 1.0 - (1.0 - DUCKED) * depth;
    }
}

/// Stops a voice at `at`, fading it out over `fade` samples.
fn cut(samples: &mut Vec<f32>, at: usize, fade: usize) {
    samples.truncate(at + fade);
    for (i, sample) in samples.iter_mut().skip(at).enumerate() {
        *sample *= 1.0 - (i + 1) as f32 / fade.max(1) as f32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 1000;

    /// Two seconds of a constant first voice, then one second of a second voice.
    fn two_turns(link: Link) -> Vec<f32> {
        let mut timeline = Timeline::new(RATE);
        timeline.add(Link::Sequential, vec![0.4; 2000], 300);
        timeline.add(link, vec![0.1; 600], 0);
        timeline.finish()
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-5
    }

    // covers: REQ-097
    #[test]
    fn overlap_starts_at_middle_of_previous_turn() {
        let sequential = two_turns(Link::Sequential);
        assert_eq!(sequential.len(), 2000 + 300 + 600);
        assert_eq!((sequential[1999], sequential[2100]), (0.4, 0.0));
        let overlap = two_turns(Link::Overlap);
        // The first voice goes on to its end.
        assert_eq!(overlap.len(), 2000);
        assert!(near(overlap[999], 0.4));
        assert!(overlap[1050] > 0.25 && overlap[1050] < 0.35);
    }

    // covers: REQ-097
    #[test]
    fn overlap_lowers_previous_six_db_while_both_play() {
        let mix = two_turns(Link::Overlap);
        // Both voices from 1.0 to 1.6 s: the first at half its level.
        assert!(near(mix[1300], 0.4 * 0.5 + 0.1), "{}", mix[1300]);
        // A 10 ms ramp on the way down and on the way up.
        assert!(mix[1000] > mix[1005] && mix[1005] > mix[1020]);
        assert!(mix[1599] > mix[1580]);
        // Once the second voice has finished, the first is back.
        assert!(near(mix[1600], 0.4));
        assert!((20.0 * DUCKED.log10() + 6.0).abs() < 0.1);
    }

    // covers: REQ-097
    #[test]
    fn interrupt_cuts_previous_with_20ms_fade() {
        let mix = two_turns(Link::Interrupt);
        assert_eq!(mix.len(), 1600);
        assert!(near(mix[999], 0.4));
        // Half way through the 20 ms fade.
        assert!(near(mix[1009], 0.4 * 0.5 + 0.1), "{}", mix[1009]);
        assert!(mix[1020..].iter().all(|s| near(*s, 0.1)));
        // What follows an interruption does not wait for the voice that was cut.
        let mut timeline = Timeline::new(RATE);
        timeline.add(Link::Sequential, vec![0.4; 2000], 300);
        timeline.add(Link::Interrupt, vec![0.1; 100], 200);
        timeline.add(Link::Sequential, vec![0.2; 100], 0);
        assert_eq!(timeline.finish().len(), 1100 + 200 + 100);
        // But it does wait for a voice that is still talking after an overlap.
        let mut timeline = Timeline::new(RATE);
        timeline.add(Link::Sequential, vec![0.4; 2000], 300);
        timeline.add(Link::Overlap, vec![0.1; 100], 200);
        timeline.add(Link::Sequential, vec![0.2; 100], 0);
        assert_eq!(timeline.finish().len(), 2000 + 200 + 100);
    }

    // covers: REQ-097
    #[test]
    fn timeline_never_clips() {
        let mut timeline = Timeline::new(RATE);
        timeline.add(Link::Sequential, vec![0.9; 200], 0);
        for _ in 0..4 {
            timeline.add(Link::Overlap, vec![0.9; 200], 0);
        }
        let mix = timeline.finish();
        let peak = mix.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(near(peak, PEAK), "{peak}");
        // Nothing at all, and a mark on the very first turn, are harmless.
        assert!(Timeline::new(RATE).finish().is_empty());
        let mut first = Timeline::new(RATE);
        first.add(Link::Interrupt, vec![0.5; 10], 0);
        assert_eq!(first.finish().len(), 10);
    }
}
