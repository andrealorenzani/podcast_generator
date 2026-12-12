// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Error type shared by the whole library.

/// Every failure the app can report. The message is written for the owner.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The input is wrong; the message says how to fix it.
    #[error("{0}")]
    Invalid(String),
    /// Something that was asked for does not exist.
    #[error("{0}")]
    NotFound(String),
    /// The action is not possible right now (busy, limit reached, not confirmed).
    #[error("{0}")]
    Refused(String),
    /// Vast.ai or the rented machine failed.
    #[error("{0}")]
    Cloud(String),
    /// The provider asked to slow down (HTTP 429).
    #[error("rate limited by {name}, try again in {seconds} s")]
    RateLimited { name: String, seconds: u64 },
    /// A step of a job failed.
    #[error("{0}")]
    Failed(String),
    #[error("cancelled")]
    Cancelled,
    #[error("file error: {0}")]
    Io(#[from] std::io::Error),
    #[error("data error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("audio file error: {0}")]
    Wav(#[from] hound::Error),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Shorthand for [`Error::Invalid`].
pub fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}

/// Shorthand for [`Error::Refused`].
pub fn refused(message: impl Into<String>) -> Error {
    Error::Refused(message.into())
}

/// Shorthand for [`Error::Failed`].
pub fn failed(message: impl Into<String>) -> Error {
    Error::Failed(message.into())
}
