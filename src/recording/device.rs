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

/// What the sound system says a device is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Input,
    Output,
    Duplex,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Microphone,
    Headset,
    Unknown,
    /// A speaker, headphones, a virtual route or anything else that is not a microphone.
    Other,
}

/// An input device as the sound system describes it. `described` is `None` when the
/// description could not be read: the device is then judged by its input configuration.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub name: String,
    /// Channels at 48 kHz.
    pub channels: u16,
    pub described: Option<(Direction, Kind)>,
    /// The device the system records from unless told otherwise.
    pub default: bool,
}

/// The microphones among the input devices, each name once, and a note when the rule
/// had to be dropped.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Listing {
    pub devices: Vec<Device>,
    pub note: Option<String>,
    /// Raw entries (ALSA `hw:`, `plughw:` ...) hidden because a named device exists. The
    /// window adds one back when it is the device the owner had chosen.
    pub hidden: Vec<Device>,
}

/// Raw sound-system routes, not named cards.
fn is_raw(name: &str) -> bool {
    const PREFIXES: [&str; 9] = [
        "hw:",
        "plughw:",
        "sysdefault:",
        "front:",
        "surround",
        "dsnoop:",
        "iec958:",
        "hdmi:",
        "usbstream:",
    ];
    let lower = name.to_ascii_lowercase();
    PREFIXES.iter().any(|p| lower.starts_with(p))
}

fn is_microphone(candidate: &Candidate) -> bool {
    match candidate.described {
        None => true,
        Some((direction, kind)) => {
            matches!(direction, Direction::Input | Direction::Duplex)
                && matches!(kind, Kind::Microphone | Kind::Headset | Kind::Unknown)
        }
    }
}

fn to_device(candidate: &Candidate) -> Device {
    Device {
        name: candidate.name.clone(),
        channels: candidate.channels,
        default: candidate.default,
    }
}

/// Keeps the microphones: input or duplex devices that are a microphone, a headset or of
/// unknown type; not speakers, headphones or virtual routes. If that leaves nothing,
/// every input is listed, with a note.
pub fn microphones(candidates: &[Candidate]) -> Listing {
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<&Candidate> = Vec::new();
    for c in candidates.iter().filter(|c| c.channels > 0) {
        if seen.insert(c.name.clone()) {
            unique.push(c);
        }
    }
    let mut chosen: Vec<Device> = unique
        .iter()
        .filter(|c| is_microphone(c))
        .map(|c| to_device(c))
        .collect();
    // Raw routes duplicate a named card: hide them when a named microphone is listed.
    // The default device stays visible.
    let mut hidden = Vec::new();
    if chosen.iter().any(|d| !is_raw(&d.name)) {
        let (raw, named): (Vec<Device>, Vec<Device>) = chosen
            .into_iter()
            .partition(|d| is_raw(&d.name) && !d.default);
        chosen = named;
        hidden = raw;
    }
    if chosen.is_empty() && !unique.is_empty() {
        return Listing {
            devices: unique.iter().map(|c| to_device(c)).collect(),
            note: Some(
                "No device says it is a microphone: all the audio inputs are listed.".into(),
            ),
            hidden: Vec::new(),
        };
    }
    Listing {
        devices: chosen,
        note: None,
        hidden,
    }
}

fn direction_of(d: cpal::DeviceDirection) -> Direction {
    match d {
        cpal::DeviceDirection::Input => Direction::Input,
        cpal::DeviceDirection::Output => Direction::Output,
        cpal::DeviceDirection::Duplex => Direction::Duplex,
        _ => Direction::Unknown,
    }
}

fn kind_of(t: cpal::DeviceType) -> Kind {
    match t {
        cpal::DeviceType::Microphone => Kind::Microphone,
        cpal::DeviceType::Headset => Kind::Headset,
        cpal::DeviceType::Unknown => Kind::Unknown,
        _ => Kind::Other,
    }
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
    fn devices(&self) -> Result<Listing> {
        let host = cpal::default_host();
        let default = host.default_input_device().and_then(|d| device_name(&d));
        let found = host
            .input_devices()
            .map_err(|e| failed(format!("cannot list the audio inputs: {e}")))?;
        let candidates: Vec<Candidate> = found
            .filter_map(|d| {
                let description = d.description().ok()?;
                let name = description.name().to_string();
                Some(Candidate {
                    channels: channels_at_48k(&d)?,
                    described: Some((
                        direction_of(description.direction()),
                        kind_of(description.device_type()),
                    )),
                    default: default.as_deref() == Some(name.as_str()),
                    name,
                })
            })
            .collect();
        Ok(microphones(&candidates))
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

    fn candidate(name: &str, direction: Direction, kind: Kind) -> Candidate {
        Candidate {
            name: name.into(),
            channels: 2,
            described: Some((direction, kind)),
            default: false,
        }
    }

    // covers: REQ-123
    #[test]
    fn only_microphones_are_listed() {
        let all = [
            candidate("Built-in mic", Direction::Input, Kind::Microphone),
            candidate("USB headset", Direction::Duplex, Kind::Headset),
            candidate("Interface", Direction::Input, Kind::Unknown),
            candidate("Speakers", Direction::Output, Kind::Other),
            candidate("Headphones", Direction::Input, Kind::Other),
            candidate("Pulse monitor", Direction::Input, Kind::Other),
            candidate("Output mic", Direction::Output, Kind::Microphone),
            Candidate {
                name: "No description".into(),
                channels: 1,
                described: None,
                default: false,
            },
            Candidate {
                name: "No 48 kHz".into(),
                channels: 0,
                described: Some((Direction::Input, Kind::Microphone)),
                default: false,
            },
        ];
        let listing = microphones(&all);
        let names: Vec<&str> = listing.devices.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(
            names,
            ["Built-in mic", "USB headset", "Interface", "No description"]
        );
        assert!(listing.note.is_none());
    }

    // covers: REQ-123
    #[test]
    fn device_in_use_is_marked_and_listed_once() {
        let mut mic = candidate("Mic", Direction::Input, Kind::Microphone);
        mic.default = true;
        let listing = microphones(&[
            mic.clone(),
            mic,
            candidate("Other", Direction::Input, Kind::Unknown),
        ]);
        assert_eq!(listing.devices.len(), 2);
        assert!(listing.devices[0].default && !listing.devices[1].default);
    }

    // covers: REQ-123
    #[test]
    fn empty_rule_falls_back_to_all_inputs() {
        let listing = microphones(&[
            candidate("Monitor of speakers", Direction::Input, Kind::Other),
            candidate("Line", Direction::Duplex, Kind::Other),
        ]);
        assert_eq!(listing.devices.len(), 2);
        assert!(listing.note.is_some());
        assert_eq!(microphones(&[]), Listing::default());
    }

    // covers: REQ-123
    #[test]
    fn raw_alsa_entries_that_duplicate_a_named_card_are_hidden() {
        let mut raw_default = candidate("hw:CARD=PCH,DEV=0", Direction::Input, Kind::Unknown);
        raw_default.default = true;
        let all = [
            candidate("USB Microphone", Direction::Input, Kind::Microphone),
            candidate("hw:CARD=Mic,DEV=0", Direction::Input, Kind::Unknown),
            candidate("plughw:CARD=Mic,DEV=0", Direction::Input, Kind::Unknown),
            candidate("sysdefault:CARD=Mic", Direction::Input, Kind::Unknown),
            raw_default,
        ];
        let listing = microphones(&all);
        let names: Vec<&str> = listing.devices.iter().map(|d| d.name.as_str()).collect();
        // The default stays even if raw; the other raw routes are set aside.
        assert_eq!(names, ["USB Microphone", "hw:CARD=PCH,DEV=0"]);
        assert_eq!(listing.hidden.len(), 3);
        // With only raw entries nothing is hidden: there is no named card to prefer.
        let only_raw = microphones(&all[1..4]);
        assert_eq!(only_raw.devices.len(), 3);
        assert!(only_raw.hidden.is_empty());
    }

    #[test]
    fn a_missing_device_is_an_error_not_a_crash() {
        // Works with or without sound hardware.
        let _ = SoundCard.devices();
        let (sink, _source) = rtrb::RingBuffer::new(8);
        assert!(SoundCard.open("no such sound card 42", 0, sink).is_err());
    }
}
