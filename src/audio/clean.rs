// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Cleans and levels a take with filters only (no model): a high-pass filter, a spectral
//! gate for steady hiss and hum, trimming of the silence at both ends and a gain to a
//! target peak. The raw take is only read. The work is done in three streaming passes,
//! so the memory used does not depend on the length of the take (ADR-076).
//!
//! All the constants that colour the sound are here, in one block, to be tuned by
//! listening.

use std::collections::BinaryHeap;
use std::fs;
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use serde::{Deserialize, Serialize};

use super::MASTER_RATE;
use super::check::{SILENCE_DBFS, SILENT_PEAK_DBFS, dbfs};
use crate::error::{Error, Result, failed, invalid, refused};

/// Version of the filters; a copy made by another version could be made again.
pub const CLEAN_VERSION: u32 = 1;

const HIGH_PASS_HZ: f64 = 80.0;
const HIGH_PASS_Q: f64 = 0.707;
const FFT_SIZE: usize = 2048;
const HOP: usize = 512;
/// How many of the quietest frames describe the noise.
const NOISE_FRAMES: usize = 2000;
/// A bin is speech when it is above the noise by this factor (+6 dB).
const GATE_MARGIN: f32 = 2.0;
/// A lowered bin keeps this gain (-12 dB): lowered, not removed.
const GATE_FLOOR_GAIN: f32 = 0.251;
const SMOOTH_FRAMES: usize = 3;
/// Silence kept at each end after trimming.
const TRIM_KEEP_MS: usize = 150;
const TARGET_PEAK_DBFS: f64 = -2.0;
const MAX_GAIN_DB: f64 = 30.0;
/// Free space left after the work, beside the size of the take.
const DISK_MARGIN: u64 = 5 * 1024 * 1024 * 1024;
const BITS: u16 = 24;

/// What the cleaning found in a take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Ok,
    /// A sample at full scale: reported, not repaired.
    Clipped,
    /// The gain needed to reach the target was more than the maximum.
    TooQuiet,
    /// Nothing but silence: no copy is made.
    Silent,
    /// No pause to learn the noise from: the gate was skipped.
    NoPause,
}

impl Verdict {
    /// Why the owner is told about the take; `None` when it is fine.
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Verdict::Ok => None,
            Verdict::Clipped => Some("clipped: the peak reached full scale, record it again"),
            Verdict::TooQuiet => Some("too quiet: raising it would raise the noise too"),
            Verdict::Silent => Some("silent: check the microphone and record it again"),
            Verdict::NoPause => {
                Some("no pause to measure the background noise: it was not reduced")
            }
        }
    }
}

/// The numbers of one cleaning.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CleanReport {
    pub verdict: Verdict,
    pub peak_before_dbfs: f64,
    pub peak_after_dbfs: f64,
    pub gain_db: f64,
    pub trimmed_start_ms: u32,
    pub trimmed_end_ms: u32,
}

/// Second-order high-pass filter (RBJ cookbook).
pub struct HighPass {
    b: [f64; 3],
    a: [f64; 2],
    x: [f64; 2],
    y: [f64; 2],
}

impl HighPass {
    pub fn new(rate: u32, hz: f64, q: f64) -> Self {
        let w0 = std::f64::consts::TAU * hz / f64::from(rate);
        let (sin, cos) = w0.sin_cos();
        let alpha = sin / (2.0 * q);
        let a0 = 1.0 + alpha;
        HighPass {
            b: [
                (1.0 + cos) / 2.0 / a0,
                -(1.0 + cos) / a0,
                (1.0 + cos) / 2.0 / a0,
            ],
            a: [-2.0 * cos / a0, (1.0 - alpha) / a0],
            x: [0.0; 2],
            y: [0.0; 2],
        }
    }

    /// The filter of the pipeline.
    pub fn voice() -> Self {
        Self::new(MASTER_RATE, HIGH_PASS_HZ, HIGH_PASS_Q)
    }

    pub fn process(&mut self, input: f32) -> f32 {
        let x0 = f64::from(input);
        let y0 = self.b[0] * x0 + self.b[1] * self.x[0] + self.b[2] * self.x[1]
            - self.a[0] * self.y[0]
            - self.a[1] * self.y[1];
        self.x = [x0, self.x[0]];
        self.y = [y0, self.y[0]];
        y0 as f32
    }
}

fn hann() -> Vec<f32> {
    (0..FFT_SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / FFT_SIZE as f32).cos())
        .collect()
}

/// A frame that was quiet, with its spectrum. The loudest is the first to leave.
struct Quiet {
    energy: f32,
    magnitudes: Vec<f32>,
}

impl PartialEq for Quiet {
    fn eq(&self, other: &Self) -> bool {
        self.energy.total_cmp(&other.energy).is_eq()
    }
}
impl Eq for Quiet {}
impl PartialOrd for Quiet {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Quiet {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.energy.total_cmp(&other.energy)
    }
}

/// The noise of a take: the mean spectrum of its quietest frames.
pub struct NoiseProfile {
    magnitudes: Vec<f32>,
    /// The quietest frame is below the silence level, so there is a pause to learn from.
    pub has_pause: bool,
}

/// Learns the noise while the samples go by. It keeps at most [`NOISE_FRAMES`] frames.
pub struct ProfileBuilder {
    forward: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    frame: Vec<f32>,
    heap: BinaryHeap<Quiet>,
    spectrum: Vec<Complex32>,
}

impl Default for ProfileBuilder {
    fn default() -> Self {
        let forward = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        ProfileBuilder {
            spectrum: forward.make_output_vec(),
            forward,
            window: hann(),
            frame: Vec::with_capacity(FFT_SIZE + HOP),
            heap: BinaryHeap::new(),
        }
    }
}

impl ProfileBuilder {
    pub fn push(&mut self, sample: f32) {
        self.frame.push(sample);
        if self.frame.len() == FFT_SIZE {
            self.take_frame();
            self.frame.drain(..HOP);
        }
    }

    /// How many frames are kept.
    pub fn kept(&self) -> usize {
        self.heap.len()
    }

    fn take_frame(&mut self) {
        let energy = self.frame.iter().map(|s| s * s).sum::<f32>() / FFT_SIZE as f32;
        let full = self.heap.len() >= NOISE_FRAMES;
        if full
            && self
                .heap
                .peek()
                .is_some_and(|loudest| energy >= loudest.energy)
        {
            return;
        }
        let mut input: Vec<f32> = self
            .frame
            .iter()
            .zip(&self.window)
            .map(|(s, w)| s * w)
            .collect();
        if self
            .forward
            .process(&mut input, &mut self.spectrum)
            .is_err()
        {
            return;
        }
        let magnitudes = self.spectrum.iter().map(|c| c.norm()).collect();
        if full {
            self.heap.pop();
        }
        self.heap.push(Quiet { energy, magnitudes });
    }

    pub fn finish(self) -> Option<NoiseProfile> {
        let quietest = self.heap.iter().map(|q| q.energy).min_by(f32::total_cmp)?;
        let bins = FFT_SIZE / 2 + 1;
        let mut mean = vec![0.0f32; bins];
        for quiet in &self.heap {
            for (m, v) in mean.iter_mut().zip(&quiet.magnitudes) {
                *m += v;
            }
        }
        let count = self.heap.len() as f32;
        mean.iter_mut().for_each(|m| *m /= count);
        Some(NoiseProfile {
            magnitudes: mean,
            has_pause: dbfs(f64::from(quietest.sqrt())) <= SILENCE_DBFS,
        })
    }
}

/// Spectral gate over a stream: Hann 2048, hop 512, weighted overlap-add. Output
/// samples come out in the same number and position as the input ones.
pub struct Gate {
    forward: Arc<dyn RealToComplex<f32>>,
    inverse: Arc<dyn ComplexToReal<f32>>,
    window: Vec<f32>,
    noise: Vec<f32>,
    input: Vec<f32>,
    overlap: Vec<f32>,
    history: Vec<Vec<f32>>,
    spectrum: Vec<Complex32>,
    frame: Vec<f32>,
    /// Leading output that belongs to the padding.
    skip: usize,
    fed: usize,
    emitted: usize,
}

impl Gate {
    pub fn new(profile: &NoiseProfile) -> Self {
        let mut planner = RealFftPlanner::<f32>::new();
        let forward = planner.plan_fft_forward(FFT_SIZE);
        let inverse = planner.plan_fft_inverse(FFT_SIZE);
        let padding = FFT_SIZE - HOP;
        Gate {
            spectrum: forward.make_output_vec(),
            forward,
            inverse,
            window: hann(),
            noise: profile.magnitudes.clone(),
            input: vec![0.0; padding],
            overlap: vec![0.0; FFT_SIZE],
            history: Vec::new(),
            frame: vec![0.0; FFT_SIZE],
            skip: padding,
            fed: 0,
            emitted: 0,
        }
    }

    pub fn push(&mut self, samples: &[f32], out: &mut Vec<f32>) {
        self.fed += samples.len();
        self.input.extend_from_slice(samples);
        while self.input.len() >= FFT_SIZE {
            self.process_frame();
            let ready = &self.overlap[..HOP];
            let skipped = self.skip.min(HOP);
            self.skip -= skipped;
            out.extend_from_slice(&ready[skipped..]);
            self.emitted += HOP - skipped;
            self.overlap.copy_within(HOP.., 0);
            self.overlap[FFT_SIZE - HOP..].fill(0.0);
            self.input.drain(..HOP);
        }
    }

    /// Flushes the end; the output has exactly as many samples as the input had.
    pub fn finish(&mut self, out: &mut Vec<f32>) {
        let fed = self.fed;
        self.push(&vec![0.0; FFT_SIZE], out);
        let extra = self.emitted - fed;
        out.truncate(out.len() - extra);
        self.fed = fed;
        self.emitted = fed;
    }

    fn process_frame(&mut self) {
        for ((f, s), w) in self.frame.iter_mut().zip(&self.input).zip(&self.window) {
            *f = s * w;
        }
        if self
            .forward
            .process(&mut self.frame, &mut self.spectrum)
            .is_err()
        {
            return;
        }
        let raw: Vec<f32> = self
            .spectrum
            .iter()
            .zip(&self.noise)
            .map(|(c, n)| {
                if c.norm() > n * GATE_MARGIN {
                    1.0
                } else {
                    GATE_FLOOR_GAIN
                }
            })
            .collect();
        // A bin opens at once and closes over a few frames.
        let gains: Vec<f32> = (0..raw.len())
            .map(|i| {
                let sum: f32 = raw[i] + self.history.iter().map(|h| h[i]).sum::<f32>();
                raw[i].max(sum / (self.history.len() + 1) as f32)
            })
            .collect();
        for (c, g) in self.spectrum.iter_mut().zip(&gains) {
            *c *= *g;
        }
        self.history.insert(0, raw);
        self.history.truncate(SMOOTH_FRAMES - 1);
        if let Some(first) = self.spectrum.first_mut() {
            first.im = 0.0;
        }
        if let Some(last) = self.spectrum.last_mut() {
            last.im = 0.0;
        }
        if self
            .inverse
            .process(&mut self.spectrum, &mut self.frame)
            .is_err()
        {
            return;
        }
        // The inverse is not normalised, and Hann windows at this hop add up to 2.
        let scale = 1.0 / (FFT_SIZE as f32 * 2.0);
        for (o, s) in self.overlap.iter_mut().zip(&self.frame) {
            *o += s * scale;
        }
    }
}

/// The samples kept at each end: from the first to the last frame that is not silent,
/// with [`TRIM_KEEP_MS`] around. `frames` are the 20 ms frames; `None` when all of them
/// are silent.
pub fn trim_plan(active: Option<(usize, usize)>, total: usize) -> (usize, usize) {
    let frame = MASTER_RATE as usize / 50;
    let keep = MASTER_RATE as usize * TRIM_KEEP_MS / 1000;
    match active {
        None => (0, total),
        Some((first, last)) => (
            (first * frame).saturating_sub(keep),
            ((last + 1) * frame + keep).min(total),
        ),
    }
}

/// The gain that brings `peak_dbfs` to the target, and whether it was cut at the maximum.
pub fn gain_for(peak_dbfs: f64) -> (f64, bool) {
    let needed = TARGET_PEAK_DBFS - peak_dbfs;
    (needed.min(MAX_GAIN_DB), needed > MAX_GAIN_DB)
}

/// Where the intermediate files of `out` are.
fn side_paths(out: &Path) -> (PathBuf, PathBuf) {
    (out.with_extension("part"), out.with_extension("tmp"))
}

/// Calls `each` with every sample of a mono 48 kHz WAV file, one at a time.
fn stream(path: &Path, mut each: impl FnMut(f32)) -> Result<()> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    if spec.channels != 1 || spec.sample_rate != MASTER_RATE {
        return Err(invalid(format!(
            "cleaning needs a mono {MASTER_RATE} Hz take; this file has {} channel(s) at {} Hz",
            spec.channels, spec.sample_rate
        )));
    }
    match spec.sample_format {
        hound::SampleFormat::Float => {
            for s in reader.samples::<f32>() {
                each(s?);
            }
        }
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32;
            for s in reader.samples::<i32>() {
                each(s? as f32 / scale);
            }
        }
    }
    Ok(())
}

/// What the first pass learns.
struct Survey {
    peak: f32,
    clipped: bool,
    total: usize,
    active: Option<(usize, usize)>,
    profile: Option<NoiseProfile>,
}

fn survey(raw: &Path) -> Result<Survey> {
    let frame = MASTER_RATE as usize / 50;
    let mut filter = HighPass::voice();
    let mut builder = ProfileBuilder::default();
    let (mut peak, mut clipped, mut total) = (0.0f32, false, 0usize);
    let (mut power, mut in_frame, mut index) = (0.0f64, 0usize, 0usize);
    let mut active: Option<(usize, usize)> = None;
    stream(raw, |sample| {
        peak = peak.max(sample.abs());
        clipped |= sample.abs() >= 0.999;
        total += 1;
        let filtered = filter.process(sample);
        builder.push(filtered);
        power += f64::from(filtered).powi(2);
        in_frame += 1;
        if in_frame == frame {
            if dbfs((power / frame as f64).sqrt()) > SILENCE_DBFS {
                active = Some(active.map_or((index, index), |(first, _)| (first, index)));
            }
            (power, in_frame, index) = (0.0, 0, index + 1);
        }
    })?;
    Ok(Survey {
        peak,
        clipped,
        total,
        active,
        profile: builder.finish(),
    })
}

struct Sink {
    writer: hound::WavWriter<BufWriter<fs::File>>,
    index: usize,
    start: usize,
    end: usize,
    peak: f32,
}

impl Sink {
    fn put(&mut self, sample: f32) -> Result<()> {
        if (self.start..self.end).contains(&self.index) {
            let sample = sample.clamp(-1.0, 1.0);
            self.peak = self.peak.max(sample.abs());
            self.writer.write_sample(to_int(sample))?;
        }
        self.index += 1;
        Ok(())
    }
}

fn to_int(sample: f32) -> i32 {
    (sample * ((1u32 << (BITS - 1)) - 1) as f32) as i32
}

fn spec() -> hound::WavSpec {
    hound::WavSpec {
        channels: 1,
        sample_rate: MASTER_RATE,
        bits_per_sample: BITS,
        sample_format: hound::SampleFormat::Int,
    }
}

/// Pass 2: high-pass, gate and trim, at unit gain. Returns the peak written.
fn filter_pass(raw: &Path, part: &Path, found: &Survey, gate: Option<&mut Gate>) -> Result<f32> {
    let (start, end) = trim_plan(found.active, found.total);
    let mut sink = Sink {
        writer: hound::WavWriter::create(part, spec())?,
        index: 0,
        start,
        end,
        peak: 0.0,
    };
    let mut filter = HighPass::voice();
    let mut failure: Option<Error> = None;
    let mut gate = gate;
    let mut block = Vec::with_capacity(4096);
    let mut gated = Vec::with_capacity(4096 + HOP);
    let mut flush = |gate: &mut Option<&mut Gate>, block: &mut Vec<f32>, sink: &mut Sink| {
        if let Some(gate) = gate.as_deref_mut() {
            gated.clear();
            gate.push(block, &mut gated);
            for s in &gated {
                if let Err(e) = sink.put(*s) {
                    failure.get_or_insert(e);
                }
            }
        } else {
            for s in block.iter() {
                if let Err(e) = sink.put(*s) {
                    failure.get_or_insert(e);
                }
            }
        }
        block.clear();
    };
    stream(raw, |sample| {
        block.push(filter.process(sample));
        if block.len() == 4096 {
            flush(&mut gate, &mut block, &mut sink);
        }
    })?;
    flush(&mut gate, &mut block, &mut sink);
    if let Some(gate) = gate {
        gated.clear();
        gate.finish(&mut gated);
        for s in &gated {
            sink.put(*s)?;
        }
    }
    if let Some(error) = failure {
        return Err(error);
    }
    sink.writer.finalize()?;
    Ok(sink.peak)
}

/// Pass 3: the same audio with the gain, written under a temporary name.
fn gain_pass(part: &Path, tmp: &Path, gain_db: f64) -> Result<()> {
    let mut reader = hound::WavReader::open(part)?;
    let factor = 10f64.powf(gain_db / 20.0) as f32;
    let full = ((1u32 << (BITS - 1)) - 1) as f32;
    let mut writer = hound::WavWriter::create(tmp, spec())?;
    for s in reader.samples::<i32>() {
        let sample = (s? as f32 / full * factor).clamp(-1.0, 1.0);
        writer.write_sample(to_int(sample))?;
    }
    writer.finalize()?;
    Ok(())
}

fn forget(files: &[&Path]) {
    for file in files {
        let _ = fs::remove_file(file);
    }
}

/// Cleans `raw` into `out` (a `.clean.wav` path). `free_bytes` is the free space on the
/// disk, when it is known: the work is refused unless the size of the take and 5 GB are
/// free. The raw file is never written. Nothing is left behind on an error, and a silent
/// take gets no copy.
pub fn clean_file(raw: &Path, out: &Path, free_bytes: Option<u64>) -> Result<CleanReport> {
    let size = fs::metadata(raw)?.len();
    if free_bytes.is_some_and(|free| free < size.saturating_add(DISK_MARGIN)) {
        return Err(refused(
            "not enough disk space to clean the take: free some space first",
        ));
    }
    let found = survey(raw)?;
    let peak_before = dbfs(f64::from(found.peak));
    let mut report = CleanReport {
        verdict: Verdict::Ok,
        peak_before_dbfs: peak_before,
        peak_after_dbfs: peak_before,
        gain_db: 0.0,
        trimmed_start_ms: 0,
        trimmed_end_ms: 0,
    };
    if found.total == 0 || peak_before < SILENT_PEAK_DBFS {
        report.verdict = Verdict::Silent;
        return Ok(report);
    }
    let (part, tmp) = side_paths(out);
    let result = (|| {
        let usable = found.profile.as_ref().filter(|p| p.has_pause);
        let mut gate = usable.map(Gate::new);
        let unit_peak = filter_pass(raw, &part, &found, gate.as_mut())?;
        let (gain, too_quiet) = gain_for(dbfs(f64::from(unit_peak)));
        gain_pass(&part, &tmp, gain)?;
        fs::rename(&tmp, out)?;
        let (start, end) = trim_plan(found.active, found.total);
        let ms = |samples: usize| (samples * 1000 / MASTER_RATE as usize) as u32;
        report.gain_db = gain;
        report.peak_after_dbfs = dbfs(f64::from(unit_peak)) + gain;
        report.trimmed_start_ms = ms(start);
        report.trimmed_end_ms = ms(found.total - end);
        report.verdict = if found.clipped {
            Verdict::Clipped
        } else if too_quiet {
            Verdict::TooQuiet
        } else if usable.is_none() {
            Verdict::NoPause
        } else {
            Verdict::Ok
        };
        Ok::<(), Error>(())
    })();
    forget(&[&part, &tmp]);
    if let Err(error) = result {
        forget(&[out]);
        return Err(match error {
            Error::Refused(_) | Error::Invalid(_) => error,
            other => failed(format!("cannot clean the take: {other}")),
        });
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deterministic noise between -amplitude and amplitude.
    fn noise(count: usize, amplitude: f32, seed: u32) -> Vec<f32> {
        let mut state = seed.max(1);
        (0..count)
            .map(|_| {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                (state as f32 / u32::MAX as f32 * 2.0 - 1.0) * amplitude
            })
            .collect()
    }

    fn sine(hz: f32, seconds: f32, amplitude: f32) -> Vec<f32> {
        (0..(seconds * 48_000.0) as usize)
            .map(|i| (i as f32 / 48_000.0 * hz * std::f32::consts::TAU).sin() * amplitude)
            .collect()
    }

    fn rms(samples: &[f32]) -> f64 {
        (samples.iter().map(|s| f64::from(*s).powi(2)).sum::<f64>() / samples.len() as f64).sqrt()
    }

    fn write(path: &Path, samples: &[f32]) {
        let mut writer = hound::WavWriter::create(path, spec()).unwrap();
        for s in samples {
            writer.write_sample(to_int(*s)).unwrap();
        }
        writer.finalize().unwrap();
    }

    /// Half a second of hiss, a voice-like sound on the hiss, then hiss again.
    fn take_with_hiss(hiss: f32, voice: f32) -> Vec<f32> {
        let mut take = noise(48_000 * 3, hiss, 7);
        for (t, s) in take[48_000..96_000].iter_mut().zip(sine(440.0, 1.0, voice)) {
            *t += s;
        }
        take
    }

    // covers: REQ-135
    #[test]
    fn highpass_removes_rumble_keeps_voice() {
        let run = |hz| {
            let mut filter = HighPass::voice();
            let out: Vec<f32> = sine(hz, 1.0, 0.5)
                .into_iter()
                .map(|s| filter.process(s))
                .collect();
            rms(&out[24_000..])
        };
        let rumble = run(25.0) / rms(&sine(25.0, 1.0, 0.5));
        let voice = run(1000.0) / rms(&sine(1000.0, 1.0, 0.5));
        assert!(rumble < 0.1, "{rumble}");
        assert!(voice > 0.95, "{voice}");
    }

    // covers: REQ-135
    #[test]
    fn gate_lowers_steady_hiss_keeps_speech() {
        let take = take_with_hiss(0.005, 0.3);
        let mut builder = ProfileBuilder::default();
        take.iter().for_each(|s| builder.push(*s));
        let profile = builder.finish().unwrap();
        assert!(profile.has_pause);
        let mut gate = Gate::new(&profile);
        let mut out = Vec::new();
        gate.push(&take, &mut out);
        gate.finish(&mut out);
        assert_eq!(out.len(), take.len());
        let hiss_before = rms(&take[4_000..40_000]);
        let hiss_after = rms(&out[4_000..40_000]);
        assert!(hiss_after < hiss_before * 0.5, "{hiss_before} {hiss_after}");
        let voice_before = rms(&take[60_000..90_000]);
        let voice_after = rms(&out[60_000..90_000]);
        assert!(
            voice_after > voice_before * 0.9,
            "{voice_before} {voice_after}"
        );
    }

    // covers: REQ-137
    #[test]
    fn gate_is_skipped_without_a_pause() {
        let mut builder = ProfileBuilder::default();
        noise(48_000 * 3, 0.2, 3)
            .iter()
            .for_each(|s| builder.push(*s));
        assert!(!builder.finish().unwrap().has_pause);
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        write(&raw, &noise(48_000 * 3, 0.2, 3));
        let report = clean_file(&raw, &out, None).unwrap();
        assert_eq!(report.verdict, Verdict::NoPause);
        assert!(out.exists());
    }

    // covers: REQ-135
    #[test]
    fn trim_keeps_150ms_padding() {
        let frame = 960;
        let (start, end) = trim_plan(Some((100, 200)), 48_000 * 10);
        assert_eq!(start, 100 * frame - 7_200);
        assert_eq!(end, 201 * frame + 7_200);
        assert_eq!(trim_plan(Some((2, 3)), 1_000), (0, 1_000));
        assert_eq!(trim_plan(None, 500), (0, 500));
    }

    // covers: REQ-135
    #[test]
    fn gain_targets_minus_2_dbfs() {
        let (gain, cut) = gain_for(-12.0);
        assert!((gain - 10.0).abs() < 1e-9 && !cut);
        assert!(gain_for(0.0).0 < 0.0);
    }

    // covers: REQ-137
    #[test]
    fn gain_capped_at_30_db() {
        assert_eq!(gain_for(-38.0), (30.0, true));
    }

    // covers: REQ-135
    #[test]
    fn reservoir_stays_bounded_on_a_ten_minute_take() {
        let mut builder = ProfileBuilder::default();
        for chunk in 0..600 {
            noise(48_000, 0.05, chunk + 1)
                .iter()
                .for_each(|s| builder.push(*s));
            assert!(builder.kept() <= NOISE_FRAMES);
        }
        assert_eq!(builder.kept(), NOISE_FRAMES);
    }

    // covers: REQ-135, REQ-136
    #[test]
    fn raw_take_untouched_by_cleaning() {
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        write(&raw, &take_with_hiss(0.003, 0.05));
        let before = fs::read(&raw).unwrap();
        let report = clean_file(&raw, &out, Some(u64::MAX)).unwrap();
        assert_eq!(fs::read(&raw).unwrap(), before);
        assert_eq!(report.verdict, Verdict::Ok);
        assert!(
            (report.peak_after_dbfs - TARGET_PEAK_DBFS).abs() < 0.2,
            "{report:?}"
        );
        let cleaned = crate::audio::read_wav(&out).unwrap();
        assert!(cleaned.seconds() < 3.0 && cleaned.seconds() > 1.0);
        let peak = cleaned.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((dbfs(f64::from(peak)) + 2.0).abs() < 0.2);
        let names: Vec<_> = fs::read_dir(tmp.path()).unwrap().flatten().collect();
        assert_eq!(names.len(), 2, "no leftovers");
    }

    // covers: REQ-137
    #[test]
    fn silent_take_gets_no_copy() {
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        write(&raw, &noise(48_000, 0.0005, 5));
        let report = clean_file(&raw, &out, None).unwrap();
        assert_eq!(report.verdict, Verdict::Silent);
        assert!(!out.exists());
        assert!(raw.exists());
    }

    // covers: REQ-137
    #[test]
    fn clipped_take_reported_and_kept() {
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        let mut take = take_with_hiss(0.003, 0.5);
        take[70_000] = 1.0;
        write(&raw, &take);
        let report = clean_file(&raw, &out, None).unwrap();
        assert_eq!(report.verdict, Verdict::Clipped);
        assert!(out.exists());
    }

    // covers: REQ-137
    #[test]
    fn too_quiet_take_reported_at_capped_gain() {
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        // A peak of -42 dBFS is silent; -38 is quiet but audible.
        write(&raw, &take_with_hiss(0.0001, 0.0126));
        let report = clean_file(&raw, &out, None).unwrap();
        assert_eq!(report.verdict, Verdict::TooQuiet, "{report:?}");
        assert!((report.gain_db - MAX_GAIN_DB).abs() < 1e-9);
        assert!(out.exists());
    }

    // covers: REQ-136
    #[test]
    fn no_partial_file_left_on_disk_full() {
        let tmp = tempfile::tempdir().unwrap();
        let (raw, out) = (tmp.path().join("a.wav"), tmp.path().join("a.clean.wav"));
        write(&raw, &take_with_hiss(0.003, 0.05));
        let error = clean_file(&raw, &out, Some(1024)).unwrap_err();
        assert!(error.to_string().contains("disk"), "{error}");
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    }

    // covers: REQ-135
    #[test]
    fn other_rates_and_channels_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let raw = tmp.path().join("a.wav");
        let spec = hound::WavSpec {
            sample_rate: 24_000,
            ..spec()
        };
        let mut writer = hound::WavWriter::create(&raw, spec).unwrap();
        writer.write_sample(1000).unwrap();
        writer.finalize().unwrap();
        let out = tmp.path().join("a.clean.wav");
        assert!(clean_file(&raw, &out, None).is_err());
        assert!(!out.exists());
    }
}
