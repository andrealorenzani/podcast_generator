// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The machines that are rented now: catching up with the jobs of an earlier run,
//! noticing the ones that waste money, destroying them, and what everything cost.

use std::sync::Arc;

use serde::Serialize;
use uuid::Uuid;

use super::App;
use crate::cloud_render::CloudRender;
use crate::cost::Entry;
use crate::error::{Error, Result, refused};
use crate::generation::Manifest;
use crate::jobs::{Job, Monitor};
use crate::providers::ProviderKind;
use crate::rental::{Record, Task, destroy_and_confirm, ours, record};
use crate::training::TrainingRun;
use crate::vast::{Charge, Instance};

/// The owner is warned this long before a machine with results destroys itself.
const WARN_SECONDS: u64 = 30 * 60;
/// A working machine that sends no news for this long is considered idle.
const IDLE_SECONDS: u64 = 15 * 60;
/// How many rentals the cost list shows.
const SHOWN_RENTALS: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InstanceState {
    /// A job of this app is using it.
    Working,
    /// It costs money and does nothing.
    Idle,
}

/// A rented machine as shown to the owner.
#[derive(Debug, Serialize)]
pub struct RentedInstance {
    pub provider: ProviderKind,
    pub id: u64,
    pub status: String,
    pub price_per_hour: f64,
    /// Estimate: price per hour times the time it has existed.
    pub cost_so_far: f64,
    /// What Vast.ai says it billed, once it says.
    pub billed: Option<f64>,
    pub state: InstanceState,
    pub reason: &'static str,
    pub job: Option<Uuid>,
    pub title: Option<String>,
    /// Until its own timer destroys it.
    pub minutes_left: Option<u64>,
    /// Its job can be taken up again.
    pub can_reconnect: bool,
}

/// What the rentals cost.
#[derive(Debug, Serialize)]
pub struct Costs {
    /// Newest first.
    pub rentals: Vec<Entry>,
    /// Sum of the amounts computed here from price and time.
    pub total_estimated: f64,
    /// Sum of what Vast.ai says it billed; `None` while it has said nothing.
    pub total_billed: Option<f64>,
    /// Billed where known, estimated otherwise.
    pub total: f64,
    /// Why there is no billed amount, if there is none.
    pub note: Option<String>,
}

fn billed(charges: &[Charge], instance: u64) -> Option<f64> {
    let mine: Vec<f64> = charges
        .iter()
        .filter(|c| c.instance == instance)
        .map(|c| c.usd)
        .collect();
    (!mine.is_empty()).then(|| mine.iter().sum())
}

fn belongs_to(record: &Record, instance: &Instance) -> bool {
    record.instance == Some(instance.id) || record.label() == instance.label
}

/// Whether a record is the one of this provider's instance.
fn belongs_to_on(kind: ProviderKind, record: &Record, instance: &Instance) -> bool {
    record.provider == kind && belongs_to(record, instance)
}

impl App {
    /// Every machine this app has rented that still exists. Without a key there can be
    /// none that the app is able to see.
    pub fn instances(&self) -> Result<Vec<RentedInstance>> {
        let providers = self.keyed_providers();
        let mut out = Vec::new();
        let (mut answered, mut last) = (0, None);
        for kind in &providers {
            match self.instances_of(*kind) {
                Ok(found) => {
                    answered += 1;
                    out.extend(found);
                }
                Err(error) => {
                    tracing::warn!("cannot list the machines of {}: {error}", kind.name());
                    last = Some(error);
                }
            }
        }
        match last {
            Some(error) if answered == 0 => Err(error),
            _ => Ok(out),
        }
    }

    fn instances_of(&self, kind: ProviderKind) -> Result<Vec<RentedInstance>> {
        let api = self.cloud_api_for(kind)?;
        let found = ours(api.as_ref())?;
        if found.is_empty() {
            return Ok(Vec::new());
        }
        let records = record::all(&self.data)?;
        let jobs = self.jobs.list();
        let entries = self.ledger.entries()?;
        let since = entries.iter().map(|e| e.started).min().unwrap_or(0);
        // The bill is extra information: the list must show without it.
        let charges = api.charges(since).unwrap_or_default();
        let now = self.system.now();
        Ok(found
            .into_iter()
            .map(|instance| {
                let record = records.iter().find(|r| belongs_to_on(kind, r, &instance));
                let job = jobs
                    .iter()
                    .find(|j| instance.label == format!("{}{}", crate::rental::LABEL_PREFIX, j.id));
                let started = instance.started.or(record.map(|r| r.started));
                let hours = started.map_or(0.0, |s| now.saturating_sub(s) as f64 / 3600.0);
                let active = job.filter(|j| j.state.is_active());
                let (state, reason) = match (active, record) {
                    (Some(job), _)
                        if job
                            .activity_at
                            .is_some_and(|at| now.saturating_sub(at) >= IDLE_SECONDS) =>
                    {
                        (
                            InstanceState::Idle,
                            "its job has had no news from it for 15 minutes",
                        )
                    }
                    (Some(_), _) => (InstanceState::Working, "a job is using it"),
                    (None, Some(r)) if r.finished => (
                        InstanceState::Idle,
                        "its results are already on this computer, but it could not be destroyed",
                    ),
                    (None, Some(r)) if r.ready_at.is_some() => (
                        InstanceState::Idle,
                        "its results wait to be downloaded: reconnect to fetch them before its \
                         time ends",
                    ),
                    (None, Some(r)) if r.uploaded => (
                        InstanceState::Idle,
                        "its job is not being followed: reconnect to fetch the results, which \
                         are lost if you destroy it",
                    ),
                    _ => (InstanceState::Idle, "no job of this app is using it"),
                };
                RentedInstance {
                    provider: kind,
                    cost_so_far: hours * instance.price_per_hour,
                    billed: billed(&charges, instance.id),
                    state,
                    reason,
                    job: job.map(|j| j.id),
                    title: job.map(|j| j.title.clone()),
                    minutes_left: record.map(|r| r.latest_end().saturating_sub(now) / 60),
                    can_reconnect: active.is_none()
                        && record.is_some_and(|r| r.uploaded && !r.finished),
                    id: instance.id,
                    status: instance.status,
                    price_per_hour: instance.price_per_hour,
                }
            })
            .collect())
    }

    /// Tells the owner, once per rental, that a machine which may still hold results is
    /// about to destroy itself.
    pub fn warn_expiring(&self) -> Result<()> {
        let now = self.system.now();
        for record in record::all(&self.data)? {
            // Past the time limit, a machine that has not been heard from is either
            // gone or waiting.
            let end = if now < record.deadline() {
                record.deadline()
            } else {
                record.latest_end()
            };
            let left = end.saturating_sub(now);
            let due = record.uploaded && !record.finished && (1..=WARN_SECONDS).contains(&left);
            if due
                && self
                    .warned
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    // Once for the time limit, once more for the wait after the job.
                    .insert((record.job, record.ready_at.is_some()))
            {
                self.system.notify(
                    "A rented machine is about to end",
                    &format!(
                        "It destroys itself in {} minutes: results not downloaded by then are \
                         lost.",
                        left.div_ceil(60)
                    ),
                );
            }
        }
        Ok(())
    }

    /// The rentals whose results were lost with their machine, until dismissed.
    pub fn lost_results(&self) -> Result<Vec<Entry>> {
        Ok(self
            .ledger
            .entries()?
            .into_iter()
            .filter(|e| e.lost)
            .collect())
    }

    pub fn dismiss_lost(&self, job: Uuid) -> Result<()> {
        self.ledger.set_lost(job, false)
    }

    /// Destroys a machine the owner chose in the list. A working one is stopped from its
    /// job instead.
    pub fn destroy_instance(&self, provider: ProviderKind, id: u64) -> Result<()> {
        let listed = self.instances()?;
        let instance = listed
            .iter()
            .find(|i| i.id == id && i.provider == provider)
            .ok_or_else(|| refused("this is not a rented machine of this app"))?;
        if instance.state == InstanceState::Working {
            return Err(refused(
                "this machine is working: use Stop and destroy on its job",
            ));
        }
        if let Some(job) = instance.job
            && self.jobs.get(job)?.state.is_active()
        {
            // It may end by itself between the two calls.
            let _ = self.jobs.cancel(job);
        }
        let api = self.cloud_api_for(provider)?;
        destroy_and_confirm(api.as_ref(), id, self.timing)?;
        let record = record::all(&self.data)?.into_iter().find(|r| {
            r.provider == provider && (r.instance == Some(id) || Some(r.job) == instance.job)
        });
        match record {
            Some(record) => {
                let cost = record.hours(self.system.now()) * record.price_per_hour;
                self.ledger.settle(record.job, cost)?;
                Record::remove(&self.data.job_work(record.job));
                self.jobs
                    .explain(record.job, "The rented machine was destroyed.");
            }
            None => self.ledger.settle_instance(id)?,
        }
        Ok(())
    }

    /// Looks for the rentals of an earlier run: follows again the jobs whose machine is
    /// still there, and closes the ones whose machine is gone. Returns the jobs taken up.
    /// The only machine destroyed here is one whose results are already on this
    /// computer and that could not be destroyed at the time.
    pub fn catch_up(self: &Arc<Self>) -> Result<Vec<Job>> {
        let records: Vec<Record> = record::all(&self.data)?
            .into_iter()
            .filter(|r| !self.jobs.get(r.job).is_ok_and(|j| j.state.is_active()))
            .collect();
        let mut taken_up = Vec::new();
        let mut last = None;
        for kind in self.keyed_providers() {
            let mine: Vec<Record> = records
                .iter()
                .filter(|r| r.provider == kind)
                .cloned()
                .collect();
            if mine.is_empty() {
                continue;
            }
            match self.catch_up_provider(kind, mine) {
                Ok(jobs) => taken_up.extend(jobs),
                Err(error) => {
                    tracing::warn!("cannot look at the machines of {}: {error}", kind.name());
                    last = Some(error);
                }
            }
        }
        match last {
            Some(error) if taken_up.is_empty() => Err(error),
            _ => Ok(taken_up),
        }
    }

    fn catch_up_provider(
        self: &Arc<Self>,
        kind: ProviderKind,
        records: Vec<Record>,
    ) -> Result<Vec<Job>> {
        let api = self.cloud_api_for(kind)?;
        let instances = api.list_instances()?;
        let mut taken_up = Vec::new();
        for mut record in records {
            let folder = self.data.job_work(record.job);
            let Some(instance) = instances.iter().find(|i| belongs_to(&record, i)) else {
                // Destroyed by its timer, by hand, or never created: anything the
                // provider still keeps for it (a one-off key) is removed.
                if let Err(error) = api.forget(&record.label()) {
                    tracing::warn!("{error}");
                }
                let cost = if record.instance.is_some() {
                    record.hours(self.system.now()) * record.price_per_hour
                } else {
                    0.0
                };
                self.ledger.settle(record.job, cost)?;
                Record::remove(&folder);
                if !record.finished {
                    let lost = if record.uploaded {
                        self.ledger.set_lost(record.job, true)?;
                        " Results that were not downloaded are lost."
                    } else {
                        ""
                    };
                    self.jobs.explain(
                        record.job,
                        &format!(
                            "The rented machine no longer exists (the wait for the download or \
                             the time limit ended, or it was destroyed elsewhere).{lost} It cost \
                             about {cost:.2} USD and nothing more is being paid for it; start the \
                             job again."
                        ),
                    );
                }
                continue;
            };
            if record.instance.is_none() {
                record.instance = Some(instance.id);
                record.save(&folder)?;
                self.ledger.attach(record.job, instance.id)?;
            }
            if record.finished {
                // A machine of version 0.2.0 may have been kept by choice.
                if record.window_hours > 0.0 {
                    match destroy_and_confirm(api.as_ref(), instance.id, self.timing) {
                        Ok(()) => {
                            let _ = api.forget(&record.label());
                            let cost = record.hours(self.system.now()) * record.price_per_hour;
                            self.ledger.settle(record.job, cost)?;
                            Record::remove(&folder);
                        }
                        Err(error) => tracing::warn!("{error}"),
                    }
                }
                continue;
            }
            if !record.uploaded {
                self.jobs.explain(
                    record.job,
                    "The app was closed before the upload finished. Destroy the machine from the \
                     list of rented machines and start again.",
                );
                continue;
            }
            match self.take_up(&record) {
                Ok(job) => taken_up.push(job),
                // Another request has just taken it up.
                Err(Error::Refused(_)) => {}
                Err(error) => tracing::warn!("cannot take up a rented job: {error}"),
            }
        }
        Ok(taken_up)
    }

    fn take_up(self: &Arc<Self>, record: &Record) -> Result<Job> {
        let api = self.cloud_api_for(record.provider)?;
        let app = self.clone();
        let record = record.clone();
        match record.task.clone() {
            Task::Training(_) => self.jobs.revive(
                record.job,
                Box::new(move |job| {
                    job.log("the app was restarted: following the training again");
                    let done = TrainingRun {
                        data: &app.data,
                        rental: app.rental(api.as_ref()),
                        engines: app.engines.as_ref(),
                    }
                    .resume(record, job)?;
                    // The record does not name the GPU: the last rental confirmed is this one.
                    let gpu = app
                        .config
                        .get()
                        .last_rental
                        .map_or_else(|| "unknown".to_string(), |l| l.gpu_name);
                    app.remember_speed(done, &gpu)
                }),
            ),
            Task::Render { episode, title } => self.jobs.revive(
                record.job,
                Box::new(move |job| {
                    job.log("the app was restarted: following the encoding again");
                    let folder = app.data.episode(episode);
                    let mut manifest = Manifest::load(&folder)?
                        .ok_or_else(|| Error::NotFound("the episode no longer exists".into()))?;
                    CloudRender {
                        rental: app.rental(api.as_ref()),
                        episode_id: episode,
                        episode: &folder,
                        work: &app.data.job_work(record.job),
                        title: &title,
                    }
                    .resume(record, &mut manifest, job)
                }),
            ),
        }
    }

    /// What the rentals cost, asking Vast.ai for its bill when there is a key.
    pub fn costs(&self) -> Result<Costs> {
        let mut note = None;
        let entries = self.ledger.entries()?;
        if !entries.is_empty() {
            let since = entries.iter().map(|e| e.started).min().unwrap_or(0);
            for kind in self.keyed_providers() {
                if !kind.capabilities().billing {
                    continue;
                }
                match self.cloud_api_for(kind).and_then(|api| api.charges(since)) {
                    Ok(charges) => self.ledger.set_billed(&charges)?,
                    Err(error) => {
                        note = Some(format!(
                            "{} did not give the billed amounts, so these are estimates ({error}).",
                            kind.name()
                        ));
                    }
                }
            }
        }
        let mut rentals = self.ledger.entries()?;
        let spent = |e: &Entry| e.spent.unwrap_or(0.0);
        let total_estimated = rentals.iter().map(spent).sum();
        let total = rentals
            .iter()
            .map(|e| e.billed.unwrap_or_else(|| spent(e)))
            .sum();
        let known: Vec<f64> = rentals.iter().filter_map(|e| e.billed).collect();
        let total_billed = (!known.is_empty()).then(|| known.iter().sum());
        rentals.reverse();
        rentals.truncate(SHOWN_RENTALS);
        Ok(Costs {
            rentals,
            total_estimated,
            total_billed,
            total,
            note,
        })
    }
}
