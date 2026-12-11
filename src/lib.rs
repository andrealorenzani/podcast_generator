// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Voice Podcast: turns a written dialogue into a podcast with a cloned voice or voices
//! described in words, in Italian and English. See `docs/code.md`.

#![forbid(unsafe_code)]

pub mod actors;
pub mod app;
pub mod audio;
pub mod choices;
pub mod cloud_render;
pub mod cost;
pub mod engine;
pub mod episode;
pub mod error;
pub mod generation;
pub mod imports;
pub mod jobs;
pub mod launch;
pub mod models;
pub mod providers;
pub mod python_env;
pub mod recording;
pub mod rental;
pub mod secrets;
pub mod settings;
pub mod ssh;
pub mod store;
pub mod system;
pub mod text;
pub mod training;
pub mod ui;
pub mod vast;
pub mod voices;

#[cfg(test)]
mod testkit;
