// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Reading the recordings made outside the app: WAV or MP3, whatever their name says.
//!
//! The files are not trusted. They are decoded a block at a time into a mono WAV on
//! disk, so memory does not grow with their length, and they may not last more than
//! two hours. Anything unreadable is an error.

use std::fs::File;
use std::io::{BufWriter, Read};
use std::path::Path;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as MediaError;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

use crate::error::{Error, Result, invalid};

/// Longest recording that is imported.
pub const MAX_SECONDS: u64 = 2 * 3600;
const RATES: std::ops::RangeInclusive<u32> = 8_000..=192_000;
const MAX_CHANNELS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileType {
    Wav,
    Mp3,
}

impl FileType {
    pub fn extension(self) -> &'static str {
        match self {
            FileType::Wav => "wav",
            FileType::Mp3 => "mp3",
        }
    }
}

/// The type of a file from its first bytes.
pub fn sniff(head: &[u8]) -> Option<FileType> {
    if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WAVE" {
        Some(FileType::Wav)
    } else if head.starts_with(b"ID3")
        // An MPEG audio frame: eleven bits set, then "layer III".
        || matches!(head, [0xff, second, ..] if second & 0xe6 == 0xe2)
    {
        Some(FileType::Mp3)
    } else {
        None
    }
}

fn unreadable() -> Error {
    invalid("this file cannot be read: it is damaged, cut short, or not a WAV or MP3 recording")
}

/// The mono file being written.
struct Mono {
    writer: hound::WavWriter<BufWriter<File>>,
    frames: u64,
    limit: u64,
}

impl Mono {
    fn create(target: &Path, rate: u32, channels: usize, max_seconds: u64) -> Result<Mono> {
        if !RATES.contains(&rate) || !(1..=MAX_CHANNELS).contains(&channels) {
            return Err(unreadable());
        }
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: rate,
            bits_per_sample: 24,
            sample_format: hound::SampleFormat::Int,
        };
        Ok(Mono {
            writer: hound::WavWriter::create(target, spec)?,
            frames: 0,
            limit: max_seconds * u64::from(rate),
        })
    }

    fn push(&mut self, frame: &[f32]) -> Result<()> {
        if self.frames >= self.limit {
            return Err(invalid(
                "the recording is longer than two hours: split it into shorter files",
            ));
        }
        let mixed = frame.iter().sum::<f32>() / frame.len() as f32;
        // A broken file may hold values that are not numbers.
        let mixed = if mixed.is_finite() { mixed } else { 0.0 };
        self.writer
            .write_sample((mixed.clamp(-1.0, 1.0) * 8_388_607.0) as i32)?;
        self.frames += 1;
        Ok(())
    }

    fn finish(self) -> Result<()> {
        if self.frames == 0 {
            return Err(unreadable());
        }
        Ok(self.writer.finalize()?)
    }
}

/// Decodes `source` into the mono 24-bit WAV `target`, at the rate of the source.
pub fn to_mono(source: &Path, target: &Path) -> Result<()> {
    to_mono_within(source, target, MAX_SECONDS)
}

fn to_mono_within(source: &Path, target: &Path, max_seconds: u64) -> Result<()> {
    let mut head = Vec::new();
    File::open(source)?.take(12).read_to_end(&mut head)?;
    let result = match sniff(&head) {
        Some(FileType::Wav) => wav(source, target, max_seconds),
        Some(FileType::Mp3) => mp3(source, target, max_seconds),
        None => Err(unreadable()),
    };
    if result.is_err() {
        let _ = std::fs::remove_file(target);
    }
    result
}

fn wav(source: &Path, target: &Path, max_seconds: u64) -> Result<()> {
    let mut reader = hound::WavReader::open(source).map_err(|_| unreadable())?;
    let spec = reader.spec();
    let channels = usize::from(spec.channels);
    let mut mono = Mono::create(target, spec.sample_rate, channels, max_seconds)?;
    let mut frame = Vec::with_capacity(channels);
    let mut add = |sample: std::result::Result<f32, hound::Error>| -> Result<()> {
        frame.push(sample.map_err(|_| unreadable())?);
        if frame.len() == channels {
            mono.push(&frame)?;
            frame.clear();
        }
        Ok(())
    };
    match spec.sample_format {
        hound::SampleFormat::Float => reader.samples::<f32>().try_for_each(&mut add)?,
        hound::SampleFormat::Int => {
            let scale = (1u64 << (spec.bits_per_sample.clamp(1, 32) - 1)) as f32;
            reader
                .samples::<i32>()
                .try_for_each(|s| add(s.map(|v| v as f32 / scale)))?;
        }
    }
    mono.finish()
}

fn mp3(source: &Path, target: &Path, max_seconds: u64) -> Result<()> {
    let stream = MediaSourceStream::new(Box::new(File::open(source)?), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("mp3");
    let mut format = symphonia::default::get_probe()
        .probe(
            &hint,
            stream,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
        .map_err(|_| unreadable())?;
    let track = format
        .default_track(TrackType::Audio)
        .ok_or_else(unreadable)?;
    let id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|p| p.audio())
        .ok_or_else(unreadable)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(|_| unreadable())?;
    let mut mono: Option<(Mono, usize)> = None;
    let mut block: Vec<f32> = Vec::new();
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            // A frame that stops half way: the file is not whole.
            Err(_) => return Err(unreadable()),
        };
        if packet.track_id != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            // One bad frame is skipped, as players do.
            Err(MediaError::DecodeError(_)) => continue,
            Err(_) => return Err(unreadable()),
        };
        let rate = decoded.spec().rate();
        let channels = decoded.spec().channels().count();
        decoded.copy_to_vec_interleaved(&mut block);
        let (out, expected) = match &mut mono {
            Some(open) => open,
            None => mono.insert((Mono::create(target, rate, channels, max_seconds)?, channels)),
        };
        if channels != *expected {
            return Err(unreadable());
        }
        for frame in block.chunks_exact(channels) {
            out.push(frame)?;
        }
    }
    mono.ok_or_else(unreadable)?.0.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::export::encode_mp3;
    use crate::audio::{read_wav, write_wav};
    use crate::testkit::tone;

    // covers: REQ-099
    #[test]
    fn mp3_written_by_lame_decodes_to_master() {
        let tmp = tempfile::tempdir().unwrap();
        let (source, target) = (tmp.path().join("a.mp3"), tmp.path().join("a.wav"));
        let audio = tone(2.0, 0.5, 44_100);
        std::fs::write(&source, encode_mp3(&audio, "t", "c").unwrap()).unwrap();
        to_mono(&source, &target).unwrap();
        let back = read_wav(&target).unwrap();
        assert_eq!(back.rate, 44_100);
        // The encoder adds a little silence at both ends.
        assert!((back.seconds() - 2.0).abs() < 0.1, "{}", back.seconds());
        let peak = back.samples.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!((peak - 0.5).abs() < 0.1, "{peak}");
    }

    // covers: REQ-099
    #[test]
    fn stereo_and_float_wav_files_are_mixed_to_one_channel() {
        let tmp = tempfile::tempdir().unwrap();
        let (source, target) = (tmp.path().join("s.wav"), tmp.path().join("m.wav"));
        for (bits, sample_format) in [
            (32, hound::SampleFormat::Float),
            (16, hound::SampleFormat::Int),
        ] {
            let spec = hound::WavSpec {
                channels: 2,
                sample_rate: 8_000,
                bits_per_sample: bits,
                sample_format,
            };
            let mut writer = hound::WavWriter::create(&source, spec).unwrap();
            for _ in 0..800 {
                for value in [0.5f32, -0.1] {
                    match sample_format {
                        hound::SampleFormat::Float => writer.write_sample(value).unwrap(),
                        hound::SampleFormat::Int => {
                            writer.write_sample((value * 32_767.0) as i16).unwrap()
                        }
                    }
                }
            }
            writer.finalize().unwrap();
            to_mono(&source, &target).unwrap();
            let audio = read_wav(&target).unwrap();
            assert_eq!(audio.samples.len(), 800);
            assert!((audio.samples[10] - 0.2).abs() < 1e-3);
        }
    }

    // covers: REQ-099
    #[test]
    fn truncated_mp3_is_error_not_panic() {
        let tmp = tempfile::tempdir().unwrap();
        let (source, target) = (tmp.path().join("a.mp3"), tmp.path().join("a.wav"));
        let whole = encode_mp3(&tone(1.0, 0.5, 44_100), "t", "c").unwrap();
        let mut noise = b"ID3\x04\x00\x00\x00\x00\x00\x00".to_vec();
        noise.extend((0..4000u32).map(|i| (i * 7 % 251) as u8));
        let wav = tmp.path().join("whole.wav");
        write_wav(&wav, &tone(0.5, 0.5, 8_000), 16).unwrap();
        let wav = std::fs::read(wav).unwrap();
        for (case, bytes) in [
            &whole[..40],
            &noise[..],
            &wav[..wav.len() / 2],
            &wav[..20],
            b"not audio at all",
            b"",
        ]
        .into_iter()
        .enumerate()
        {
            std::fs::write(&source, bytes).unwrap();
            let error = to_mono(&source, &target).expect_err(&format!("case {case}"));
            assert!(error.to_string().contains("cannot be read"), "{error}");
            assert!(!target.exists());
        }
        // An MP3 cut anywhere else cannot always be told from a shorter one: it gives
        // what is there, or an error.
        for length in (100..whole.len()).step_by(997) {
            std::fs::write(&source, &whole[..length]).unwrap();
            if to_mono(&source, &target).is_ok() {
                assert!(read_wav(&target).unwrap().seconds() < 1.1);
                std::fs::remove_file(&target).unwrap();
            }
        }
    }

    // covers: REQ-099
    #[test]
    fn decode_stops_at_two_hours() {
        assert_eq!(MAX_SECONDS, 7200);
        // The same limit, made small enough to reach.
        let tmp = tempfile::tempdir().unwrap();
        let (source, target) = (tmp.path().join("a.bin"), tmp.path().join("a.wav"));
        let audio = tone(3.0, 0.5, 8_000);
        write_wav(&source, &audio, 16).unwrap();
        let wav_error = to_mono_within(&source, &target, 2).unwrap_err();
        std::fs::write(&source, encode_mp3(&audio, "t", "c").unwrap()).unwrap();
        let mp3_error = to_mono_within(&source, &target, 2).unwrap_err();
        for error in [wav_error, mp3_error] {
            assert!(error.to_string().contains("two hours"), "{error}");
        }
        assert!(!target.exists());
    }

    #[test]
    fn the_type_comes_from_the_content() {
        assert_eq!(sniff(b"RIFF\0\0\0\0WAVEfmt "), Some(FileType::Wav));
        assert_eq!(sniff(b"ID3\x04"), Some(FileType::Mp3));
        assert_eq!(sniff(&[0xff, 0xfb, 0x90, 0x00]), Some(FileType::Mp3));
        // An AAC frame and a text file are not accepted.
        assert_eq!(sniff(&[0xff, 0xf1, 0x00, 0x00]), None);
        assert_eq!(sniff(b"RIFF\0\0\0\0AVI "), None);
        assert_eq!(sniff(b""), None);
    }
}
