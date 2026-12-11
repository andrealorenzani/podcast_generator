// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Capture from a sound card with `cpal`. It reads the hardware directly: no echo
//! cancellation, noise suppression or automatic gain is applied.

use std::any::Any;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample, StreamConfig};

use super::{Capture, Device};
use crate::audio::MASTER_RATE;
use crate::error::{Result, failed, invalid};

/// The sound cards of this computer.
pub struct SoundCard;

fn device_name(device: &cpal::Device) -> Option<String> {
    device.description().ok().map(|d| d.name().to_string())
}

/// Largest number of input channels the device offers at 48 kHz.
fn channels_at_48k(device: &cpal::Device) -> Option<u16> {
    device
        .supported_input_configs()
        .ok()?
        .filter(|c| c.min_sample_rate() <= MASTER_RATE && c.max_sample_rate() >= MASTER_RATE)
        .map(|c| c.channels())
        .max()
}

/// Copies one channel of interleaved frames into the ring buffer. It runs in the audio
/// callback, so it neither allocates nor blocks.
fn pick_channel<T>(data: &[T], channels: usize, channel: usize, sink: &mut rtrb::Producer<f32>)
where
    T: Sample,
    f32: FromSample<T>,
{
    for frame in data.chunks_exact(channels) {
        let _ = sink.push(f32::from_sample(frame[channel]));
    }
}

fn build<T>(
    device: &cpal::Device,
    config: StreamConfig,
    channel: usize,
    mut sink: rtrb::Producer<f32>,
) -> std::result::Result<cpal::Stream, cpal::Error>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = usize::from(config.channels);
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| pick_channel(data, channels, channel, &mut sink),
        |error| tracing::warn!("audio input: {error}"),
        None,
    )
}

impl Capture for SoundCard {
    fn devices(&self) -> Result<Vec<Device>> {
        let found = cpal::default_host()
            .input_devices()
            .map_err(|e| failed(format!("cannot list the audio inputs: {e}")))?;
        Ok(found
            .filter_map(|d| {
                Some(Device {
                    name: device_name(&d)?,
                    channels: channels_at_48k(&d)?,
                })
            })
            .collect())
    }

    fn open(&self, name: &str, channel: u16, sink: rtrb::Producer<f32>) -> Result<Box<dyn Any>> {
        let device = cpal::default_host()
            .input_devices()
            .map_err(|e| failed(format!("cannot list the audio inputs: {e}")))?
            .find(|d| device_name(d).as_deref() == Some(name))
            .ok_or_else(|| invalid("this audio input is not connected"))?;
        let supported = device
            .supported_input_configs()
            .map_err(|e| failed(format!("cannot use this audio input: {e}")))?
            .filter(|c| {
                c.channels() > channel
                    && c.min_sample_rate() <= MASTER_RATE
                    && c.max_sample_rate() >= MASTER_RATE
                    && matches!(
                        c.sample_format(),
                        SampleFormat::F32 | SampleFormat::I32 | SampleFormat::I16
                    )
            })
            // Prefer the most precise format.
            .max_by_key(|c| c.sample_format().sample_size())
            .ok_or_else(|| invalid("this input cannot record that channel at 48 kHz"))?;
        let config = StreamConfig {
            channels: supported.channels(),
            sample_rate: MASTER_RATE,
            buffer_size: cpal::BufferSize::Default,
        };
        let channel = usize::from(channel);
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, channel, sink),
            SampleFormat::I32 => build::<i32>(&device, config, channel, sink),
            _ => build::<i16>(&device, config, channel, sink),
        }
        .map_err(|e| failed(format!("cannot open this audio input: {e}")))?;
        stream
            .play()
            .map_err(|e| failed(format!("cannot start recording: {e}")))?;
        Ok(Box::new(stream))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-021
    #[test]
    fn only_the_chosen_channel_is_kept() {
        let (mut sink, mut source) = rtrb::RingBuffer::new(8);
        pick_channel(&[0i16, 16384, 0, -16384], 2, 1, &mut sink);
        assert_eq!(source.pop().unwrap(), 0.5);
        assert_eq!(source.pop().unwrap(), -0.5);
        assert!(source.pop().is_err());
    }

    #[test]
    fn a_missing_device_is_an_error_not_a_crash() {
        // Works with or without sound hardware.
        let _ = SoundCard.devices();
        let (sink, _source) = rtrb::RingBuffer::new(8);
        assert!(SoundCard.open("no such sound card 42", 0, sink).is_err());
    }
}
