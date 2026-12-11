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
    /// The owner's choice: destroy the machine as soon as the results are here.
    pub destroy_when_done: bool,
    /// The files are on the machine and its job has been started.
    pub uploaded: bool,
    /// The results are on this computer; the machine is only kept by choice.
    pub finished: bool,
    pub task: Task,
}

impl Record {
    /// The name the instance has at the provider.
    pub fn label(&self) -> String {
        format!("{LABEL_PREFIX}{}", self.job)
    }

    /// Hours of rental until `now`, never more than the time limit.
    pub fn hours(&self, now: u64) -> f64 {
        (now.saturating_sub(self.started) as f64 / 3600.0).min(self.max_hours)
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
