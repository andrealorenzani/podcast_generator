// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! A take written to disk while it is recorded.
//!
//! The audio goes to `<name>.wav.part`, whose header is brought up to date and flushed
//! about once a second; finishing renames it to `<name>.wav`. After a crash the header
//! may be older than the data: [`repair`] recomputes it from the length of the file.

use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::audio::MASTER_RATE;
use crate::error::{Result, failed};

const BITS: u16 = 24;
const BYTES_PER_SAMPLE: u64 = BITS as u64 / 8;
/// The header of a WAV file is far shorter than this.
const MAX_HEADER: u64 = 512;

/// Where the audio of an unfinished take is.
pub fn part_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

pub struct TakeWriter {
    writer: hound::WavWriter<BufWriter<File>>,
    /// A second handle on the same file, to force it to the disk.
    disk: File,
    target: PathBuf,
}

impl TakeWriter {
    /// Starts a mono 48 kHz 24-bit take that will be called `target`.
    pub fn create(target: &Path) -> Result<Self> {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options.open(part_path(target))?;
        let disk = file.try_clone()?;
        let spec = hound::WavSpec {
            channels: 1,
            sample_rate: MASTER_RATE,
            bits_per_sample: BITS,
            sample_format: hound::SampleFormat::Int,
        };
        let mut writer = hound::WavWriter::new(BufWriter::new(file), spec)?;
        // From now on the file is a readable (empty) WAV.
        writer.flush()?;
        Ok(TakeWriter {
            writer,
            disk,
            target: target.to_path_buf(),
        })
    }

    pub fn push(&mut self, sample: f32) -> Result<()> {
        let full = ((1u32 << (BITS - 1)) - 1) as f32;
        self.writer
            .write_sample((sample.clamp(-1.0, 1.0) * full) as i32)?;
        Ok(())
    }

    /// Makes everything written so far survive a crash.
    pub fn flush(&mut self) -> Result<()> {
        self.writer.flush()?;
        self.disk.sync_data()?;
        Ok(())
    }

    pub fn finish(self) -> Result<PathBuf> {
        self.writer.finalize()?;
        self.disk.sync_all()?;
        std::fs::rename(part_path(&self.target), &self.target)?;
        Ok(self.target)
    }
}

/// Rewrites the sizes in the header from the length of the file. Returns `false` when
/// the file is not a WAV written by [`TakeWriter`].
pub fn repair(path: &Path) -> Result<bool> {
    let mut file = OpenOptions::new().read(true).write(true).open(path)?;
    let length = file.metadata()?.len();
    let mut header = Vec::new();
    (&mut file).take(MAX_HEADER).read_to_end(&mut header)?;
    if header.len() < 12 || &header[..4] != b"RIFF" || &header[8..12] != b"WAVE" {
        return Ok(false);
    }
    // Walk the chunks until the audio data.
    let mut at = 12;
    let data = loop {
        let Some(chunk) = header.get(at..at + 8) else {
            return Ok(false);
        };
        if &chunk[..4] == b"data" {
            break at as u64 + 8;
        }
        let size = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
        at = at.saturating_add(8).saturating_add(size + size % 2);
    };
    // A sample cut in half is dropped.
    let audio = (length - data) / BYTES_PER_SAMPLE * BYTES_PER_SAMPLE;
    let total = data + audio;
    let too_long = || failed("the take is too long to repair");
    let riff = u32::try_from(total - 8).map_err(|_| too_long())?;
    let size = u32::try_from(audio).map_err(|_| too_long())?;
    file.set_len(total)?;
    file.seek(SeekFrom::Start(4))?;
    file.write_all(&riff.to_le_bytes())?;
    file.seek(SeekFrom::Start(data - 4))?;
    file.write_all(&size.to_le_bytes())?;
    file.sync_all()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::read_wav;

    // covers: REQ-085
    #[test]
    fn the_header_is_rebuilt_from_the_length_of_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("take.wav");
        let mut writer = TakeWriter::create(&target).unwrap();
        for _ in 0..100 {
            writer.push(0.5).unwrap();
        }
        let done = writer.finish().unwrap();
        assert_eq!(read_wav(&done).unwrap().samples.len(), 100);
        // More audio reached the disk than the header says, with half a sample.
        let mut file = OpenOptions::new().append(true).open(&done).unwrap();
        file.write_all(&[0u8; 3 * 50 + 1]).unwrap();
        assert!(repair(&done).unwrap());
        assert_eq!(read_wav(&done).unwrap().samples.len(), 150);
        // Anything else is left alone.
        for bad in [&b"x"[..], b"RIFF\0\0\0\0WAVE", b"not a wav file at all"] {
            let path = tmp.path().join("bad");
            std::fs::write(&path, bad).unwrap();
            assert!(!repair(&path).unwrap());
        }
    }
}
