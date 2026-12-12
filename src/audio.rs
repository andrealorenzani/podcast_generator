// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! WAV files and resampling. Samples are mono `f32` between -1 and 1.

pub mod check;
pub mod clean;
pub mod cut;
pub mod decode;
pub mod export;
pub mod timeline;

use std::path::Path;

use rubato::audioadapter_buffers::direct::InterleavedSlice;
use rubato::{Fft, FixedSync, Resampler};
use uuid::Uuid;

use crate::error::{Result, failed, invalid};

/// Rate of the recordings.
pub const MASTER_RATE: u32 = 48_000;
/// Rate of the speech model, for training clips and generated audio.
pub const MODEL_SAMPLE_RATE: u32 = 24_000;
/// Longest audio file the app reads (six hours at the model rate).
const MAX_SAMPLES: usize = 6 * 3600 * MODEL_SAMPLE_RATE as usize;

#[derive(Debug, Clone, PartialEq)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

impl Audio {
    pub fn seconds(&self) -> f64 {
        if self.rate == 0 {
            0.0
        } else {
            self.samples.len() as f64 / f64::from(self.rate)
        }
    }
}

/// Reads a WAV file, mixing all channels into one.
pub fn read_wav(path: &Path) -> Result<Audio> {
    let mut reader = hound::WavReader::open(path)?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    if channels == 0 || spec.sample_rate == 0 {
        return Err(invalid("the audio file has no channels or no sample rate"));
    }
    if reader.len() as usize / channels > MAX_SAMPLES {
        return Err(invalid("the audio file is too long"));
    }
    let interleaved: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .collect::<std::result::Result<_, _>>()?,
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32;
            reader
                .samples::<i32>()
                .map(|s| s.map(|v| v as f32 / scale))
                .collect::<std::result::Result<_, _>>()?
        }
    };
    let samples = interleaved
        .chunks_exact(channels)
        .map(|frame| frame.iter().sum::<f32>() / channels as f32)
        .collect();
    Ok(Audio {
        samples,
        rate: spec.sample_rate,
    })
}

fn wav_spec(rate: u32, bits: u16) -> hound::WavSpec {
    hound::WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: bits,
        sample_format: hound::SampleFormat::Int,
    }
}

/// Writes a mono PCM WAV (16 or 24 bits), complete or not at all.
pub fn write_wav(path: &Path, audio: &Audio, bits: u16) -> Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("path has no folder"))?;
    std::fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}.wav", Uuid::new_v4()));
    let written = (|| -> Result<()> {
        let mut writer = hound::WavWriter::create(&tmp, wav_spec(audio.rate, bits))?;
        let full = ((1u32 << (bits - 1)) - 1) as f32;
        for sample in &audio.samples {
            writer.write_sample((sample.clamp(-1.0, 1.0) * full) as i32)?;
        }
        writer.finalize()?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Converts to another sample rate.
pub fn resample(audio: &Audio, rate: u32) -> Result<Audio> {
    if audio.rate == rate || audio.samples.is_empty() {
        return Ok(Audio {
            samples: audio.samples.clone(),
            rate,
        });
    }
    let mut resampler = Fft::<f32>::new(
        audio.rate as usize,
        rate as usize,
        1024,
        1,
        FixedSync::Input,
    )
    .map_err(|e| failed(format!("cannot resample: {e}")))?;
    let length = audio.samples.len();
    let input = InterleavedSlice::new(&audio.samples, 1, length)
        .map_err(|e| failed(format!("cannot resample: {e}")))?;
    let output = resampler
        .process_all(&input, length, None)
        .map_err(|e| failed(format!("cannot resample: {e}")))?;
    Ok(Audio {
        samples: output.take_data(),
        rate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::tone;

    // covers: REQ-021
    #[test]
    fn lossless_wav_round_trip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.wav");
        let audio = tone(0.1, 0.5, MASTER_RATE);
        write_wav(&path, &audio, 24).unwrap();
        let spec = hound::WavReader::open(&path).unwrap().spec();
        assert_eq!(
            (spec.channels, spec.sample_rate, spec.bits_per_sample),
            (1, 48_000, 24)
        );
        let back = read_wav(&path).unwrap();
        assert_eq!(back.samples.len(), audio.samples.len());
        assert!(
            back.samples
                .iter()
                .zip(&audio.samples)
                .all(|(a, b)| (a - b).abs() < 1e-5)
        );
    }

    #[test]
    fn reads_stereo_float_files_as_mono() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.wav");
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: 8_000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut writer = hound::WavWriter::create(&path, spec).unwrap();
        for _ in 0..10 {
            writer.write_sample(0.5f32).unwrap();
            writer.write_sample(-0.1f32).unwrap();
        }
        writer.finalize().unwrap();
        let audio = read_wav(&path).unwrap();
        assert_eq!(audio.samples.len(), 10);
        assert!((audio.samples[0] - 0.2).abs() < 1e-6);
        assert!(read_wav(&tmp.path().join("missing.wav")).is_err());
    }

    // covers: REQ-021
    #[test]
    fn resampling_keeps_the_duration() {
        let audio = tone(1.0, 0.5, MASTER_RATE);
        let down = resample(&audio, MODEL_SAMPLE_RATE).unwrap();
        assert_eq!(down.rate, 24_000);
        assert!((down.seconds() - 1.0).abs() < 0.01, "{}", down.seconds());
        assert_eq!(resample(&audio, MASTER_RATE).unwrap(), audio);
    }
}
