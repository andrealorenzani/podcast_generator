// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! What is written to disk about a rented machine, so that a later start of the app can
//! find it again, follow its job and fetch the results.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::LABEL_PREFIX;
use crate::error::Result;
use crate::providers::ProviderKind;
use crate::store::{DataDir, read_json, write_json};
use crate::training::TrainingTask;

const FILE: &str = "rental.json";

/// What the machine was rented for, with what is needed to finish the job later.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Task {
    Training(TrainingTask),
    Render { episode: Uuid, title: String },
}

fn seconds(hours: f64) -> u64 {
    (hours * 3600.0) as u64
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Record {
    pub job: Uuid,
    /// Unknown if the app stopped while the machine was being rented.
    pub instance: Option<u64>,
    pub price_per_hour: f64,
    pub started: u64,
    pub max_hours: f64,
    /// The cost shown before renting.
    pub estimate: f64,
    /// How long the finished machine waits for the download; 0 in the records of
    /// version 0.2.0, which had no such wait.
    #[serde(default)]
    pub window_hours: f64,
    /// When the job finished on the machine, once this computer has seen it.
    #[serde(default)]
    pub ready_at: Option<u64>,
    /// The files are on the machine and its job has been started.
    pub uploaded: bool,
    /// The results are on this computer: the machine has nothing left to give.
    pub finished: bool,
    pub task: Task,
    /// Where the machine is rented; Vast.ai in the records made before 0.4.0.
    #[serde(default)]
    pub provider: ProviderKind,
}

impl Record {
    /// The name the instance has at the provider.
    pub fn label(&self) -> String {
        format!("{LABEL_PREFIX}{}", self.job)
    }

    /// When the machine destroys itself, as far as this computer knows: once the job
    /// has finished, after the whole wait for the download, even beyond the time limit;
    /// until then, at the time limit, which bounds the job.
    pub fn deadline(&self) -> u64 {
        match self.ready_at {
            Some(ready) if self.window_hours > 0.0 => ready + seconds(self.window_hours),
            _ => self.started + seconds(self.max_hours),
        }
    }

    /// The latest the machine can still exist. A job whose end this computer has not
    /// seen may have finished just before the time limit, and then its machine waits.
    pub fn latest_end(&self) -> u64 {
        if self.ready_at.is_none() && self.uploaded {
            self.deadline() + seconds(self.window_hours)
        } else {
            self.deadline()
        }
    }

    /// Hours of rental until `now`, never beyond the time the machine can exist.
    pub fn hours(&self, now: u64) -> f64 {
        now.min(self.latest_end()).saturating_sub(self.started) as f64 / 3600.0
    }

    pub fn save(&self, folder: &Path) -> Result<()> {
        write_json(&folder.join(FILE), self)
    }

    pub fn load(folder: &Path) -> Result<Record> {
        read_json(&folder.join(FILE))
    }

    pub fn remove(folder: &Path) {
        let _ = fs::remove_file(folder.join(FILE));
    }
}

/// The records of every rental not yet closed.
pub fn all(data: &DataDir) -> Result<Vec<Record>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(data.jobs())? {
        let path = entry?.path();
        if path.is_dir() && path.join(FILE).is_file() {
            match Record::load(&path) {
                // The folder is built from the job id, so both must agree.
                Ok(record) if data.job_work(record.job) == path => out.push(record),
                _ => tracing::warn!("ignoring an unreadable rental record"),
            }
        }
    }
    out.sort_by_key(|r| (r.started, r.job));
    Ok(out)
}
