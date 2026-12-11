// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The life of a rented machine, shared by training and cloud rendering.
//!
//! Once the instance is created it is destroyed, and the app confirms that it is gone,
//! after success, error, cancel, the time limit, even a panic. Two exceptions: the
//! owner chose to keep it after the download, or the remote job finished and its
//! results could not be brought here. Then the machine stays, billed, until the owner
//! retries, destroys it, or its time limit.
//!
//! The rental is written to disk ([`record`]), so that [`Rental::resume`] can follow
//! the job again and fetch its results, after a failed download or after the app was
//! closed. A resumed rental that cannot reach the machine keeps it too.

pub mod record;
pub mod transfer;

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use uuid::Uuid;

pub use record::{Record, Task};

use crate::cost::{Entry, Ledger, Quote};
use crate::error::{Error, Result, failed, invalid};
use crate::jobs::Monitor;
use crate::ssh::{RemoteShell, ShellProvider, Target, validate_host};
use crate::system::System;
use crate::vast::{CloudApi, CreateSpec, Instance};

/// The container image, pinned by digest (pytorch 2.8.0, CUDA 12.8, runtime).
pub const IMAGE: &str =
    "pytorch/pytorch@sha256:417bd75df6365104c283ea4c1651fb3530d9eb5a4c2fafa51943cff2a94e6385";
/// Marks the instances this app created.
pub const LABEL_PREFIX: &str = "voice-podcast-";
/// Folder of the job on the rented machine.
pub const REMOTE_DIR: &str = "/workspace/job";
/// A machine that is not reachable after this long is given up.
const READY_SECONDS: u64 = 20 * 60;

/// How patient to be; tests use zero delays.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub poll: Duration,
    pub destroy_attempts: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Timing {
            poll: Duration::from_secs(10),
            destroy_attempts: 12,
        }
    }
}

/// Start script of the instance: installs the one-off public key and starts a timer
/// that destroys the instance with its own key at the time limit, even if this laptop
/// is asleep or offline.
pub fn onstart(public_key: &str, max_seconds: u64) -> Result<String> {
    let safe = public_key.starts_with("ssh-")
        && public_key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " +/=@.-_".contains(c));
    if !safe {
        return Err(invalid("invalid public key"));
    }
    Ok(format!(
        "mkdir -p /root/.ssh && echo '{public_key}' >> /root/.ssh/authorized_keys\n\
         chmod 700 /root/.ssh && chmod 600 /root/.ssh/authorized_keys\n\
         nohup sh -c 'sleep {max_seconds}; while true; do python3 -c \"import os,urllib.request as u; \
         u.urlopen(u.Request(\\\"https://console.vast.ai/api/v0/instances/\\\"+os.environ[\\\"CONTAINER_ID\\\"]+\\\"/\\\", \
         method=\\\"DELETE\\\", headers={{\\\"Authorization\\\": \\\"Bearer \\\"+os.environ[\\\"CONTAINER_API_KEY\\\"]}}))\"; \
         sleep 60; done' >/var/log/voice-podcast-timer.log 2>&1 &\n"
    ))
}

/// Destroys an instance and reads the list until it is no longer there.
pub fn destroy_and_confirm(api: &dyn CloudApi, id: u64, timing: Timing) -> Result<()> {
    let mut last = String::from("it is still listed");
    for attempt in 0..timing.destroy_attempts {
        if attempt > 0 {
            std::thread::sleep(timing.poll);
        }
        if let Err(error) = api.destroy_instance(id) {
            last = error.to_string();
        }
        match api.list_instances() {
            Ok(list) if list.iter().all(|i| i.id != id) => return Ok(()),
            Ok(_) => {}
            Err(error) => last = error.to_string(),
        }
    }
    Err(Error::Cloud(format!(
        "COULD NOT CONFIRM that instance {id} is destroyed ({last}). Destroy it from the list \
         shown at start-up or on the Vast.ai website, or it keeps costing money."
    )))
}

/// The instances of the account that this app created.
pub fn ours(api: &dyn CloudApi) -> Result<Vec<Instance>> {
    Ok(api
        .list_instances()?
        .into_iter()
        .filter(|i| i.label.starts_with(LABEL_PREFIX))
        .collect())
}

/// Destroys the instance when dropped, unless that was already done.
struct Guard<'a> {
    api: &'a dyn CloudApi,
    id: u64,
    timing: Timing,
    armed: bool,
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if self.armed
            && let Err(error) = destroy_and_confirm(self.api, self.id, self.timing)
        {
            tracing::error!("{error}");
        }
    }
}

/// The progress file written by the scripts on the rented machine.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RemoteStatus {
    pub stage: String,
    pub progress: f32,
    pub done: bool,
    pub error: Option<String>,
    /// Clips whose transcript does not match what the recogniser heard.
    pub misreads: Vec<String>,
}

/// What became of the remote job, which decides whether the machine may be destroyed
/// after an error.
#[derive(Default)]
struct Outlook {
    /// The machine cannot give any result any more.
    lost: Cell<bool>,
    /// The job finished: its results are on the machine.
    results_ready: Cell<bool>,
}

/// A rented machine that is ready.
pub struct Session<'a> {
    pub shell: Box<dyn RemoteShell>,
    system: &'a dyn System,
    monitor: &'a dyn Monitor,
    timing: Timing,
    folder: &'a Path,
    record: RefCell<Record>,
    outlook: &'a Outlook,
}

/// How a remote job ended.
#[derive(Debug, Default)]
pub struct Followed {
    pub status: RemoteStatus,
    /// Seconds spent in the stage called `training`, if it was seen from start to end.
    pub training_seconds: Option<u64>,
}

impl Session<'_> {
    fn spent(&self) -> f64 {
        let record = self.record.borrow();
        self.system.now().saturating_sub(record.started) as f64 / 3600.0 * record.price_per_hour
    }

    /// Stops on cancel or at the time limit, and refreshes the cost so far.
    pub fn check(&self) -> Result<()> {
        self.monitor.set_cost(self.spent());
        self.monitor.check_cancelled()?;
        let record = self.record.borrow();
        if self.system.now().saturating_sub(record.started) as f64 >= record.max_hours * 3600.0 {
            self.outlook.lost.set(true);
            return Err(failed("the maximum run time was reached"));
        }
        Ok(())
    }

    /// Uploads `bundle`, checks it there and starts its `run.sh` in the background.
    pub fn start(&self, bundle: &Path) -> Result<()> {
        self.check()?;
        self.monitor.progress(0.1, "uploading");
        transfer::upload_checked(
            self.shell.as_ref(),
            bundle,
            REMOTE_DIR,
            self.timing.poll,
            self.monitor,
        )?;
        self.shell.run(
            "cd /workspace/job && mkdir -p out && nohup bash run.sh > out/log.txt 2>&1 < /dev/null &",
        )?;
        let mut record = self.record.borrow_mut();
        record.uploaded = true;
        record.save(self.folder)
    }

    /// Follows the status file of the remote job until it is done.
    pub fn follow(&self) -> Result<Followed> {
        let mut shown = String::new();
        let mut last_answer = String::new();
        let mut training_since = None;
        let mut training_seconds = None;
        self.monitor.set_activity(self.system.now());
        loop {
            self.monitor.check_cancelled()?;
            // A lost connection is tried again; the time limit still applies.
            let answer = self
                .shell
                .run("cat /workspace/job/out/status.json 2>/dev/null || true")
                .unwrap_or_default();
            // A status that stops changing is how a stuck machine is noticed.
            if !answer.is_empty() && answer != last_answer {
                self.monitor.set_activity(self.system.now());
                last_answer.clone_from(&answer);
            }
            if let Ok(status) = serde_json::from_str::<RemoteStatus>(&answer) {
                if status.stage != shown {
                    self.monitor
                        .log(&format!("rented machine: {}", status.stage));
                    if status.stage == "training" {
                        training_since = Some(self.system.now());
                    } else if let Some(since) = training_since.take() {
                        training_seconds = Some(self.system.now().saturating_sub(since));
                    }
                    shown.clone_from(&status.stage);
                }
                self.monitor
                    .progress(0.1 + 0.75 * status.progress.clamp(0.0, 1.0), &status.stage);
                if let Some(error) = &status.error {
                    let tail = self
                        .shell
                        .run("tail -n 15 /workspace/job/out/log.txt")
                        .unwrap_or_default();
                    for line in tail.lines() {
                        self.monitor.log(line);
                    }
                    self.outlook.lost.set(true);
                    return Err(failed(format!("the rented machine reported: {error}")));
                }
                if status.done {
                    // Finished results are fetched even at the end of the time.
                    self.outlook.results_ready.set(true);
                    return Ok(Followed {
                        status,
                        training_seconds,
                    });
                }
            }
            self.check()?;
            std::thread::sleep(self.timing.poll);
        }
    }

    /// Copies a folder of the machine here, verifying every file.
    pub fn download(&self, remote: &str, local: &Path) -> Result<()> {
        self.monitor.set_cost(self.spent());
        transfer::download_checked(
            self.shell.as_ref(),
            remote,
            local,
            self.timing.poll,
            self.monitor,
        )
    }
}

/// Everything needed to rent a machine.
pub struct Rental<'a> {
    pub api: &'a dyn CloudApi,
    pub shells: &'a dyn ShellProvider,
    pub ledger: &'a Ledger,
    pub system: &'a dyn System,
    pub timing: Timing,
}

impl Rental<'_> {
    /// Rents the machine of a confirmed quote, runs `work` on it, and destroys it,
    /// unless the results are ready there and `work` failed to bring them here.
    /// `folder` receives the one-off key, the known-hosts file and the record.
    pub fn run<T>(
        &self,
        quote: &Quote,
        job: Uuid,
        folder: &Path,
        task: Task,
        monitor: &dyn Monitor,
        work: impl FnOnce(&Session) -> Result<T>,
    ) -> Result<T> {
        monitor.check_cancelled()?;
        let title = match &task {
            Task::Training(_) => "Training".to_string(),
            Task::Render { title, .. } => format!("Encoding of {title}"),
        };
        let mut record = Record {
            job,
            instance: None,
            price_per_hour: quote.offer.price_per_hour,
            started: self.system.now(),
            max_hours: quote.max_hours,
            estimate: quote.estimated_cost,
            destroy_when_done: quote
                .training
                .as_ref()
                .is_none_or(|t| t.destroy_after_download),
            uploaded: false,
            finished: false,
            task,
        };
        let entry = Entry {
            estimate: quote.estimated_cost,
            started: record.started,
            title,
            ..Entry::new(job, quote.worst_case_cost)
        };
        self.ledger.reserve(entry, quote.limits.spending_limit)?;
        monitor.set_amounts(quote.estimated_cost, None);
        let created = (|| {
            let (key, public) = self.shells.create_key(folder)?;
            let spec = CreateSpec {
                image: IMAGE.to_string(),
                disk_gb: quote.disk_gb,
                onstart: onstart(&public, (quote.max_hours * 3600.0) as u64)?,
                label: record.label(),
            };
            // Written first: if the answer is lost, the label leads back to this job.
            record.save(folder)?;
            monitor.progress(0.02, "renting the machine");
            let id = self.api.create_instance(quote.offer.id, &spec)?;
            Ok((id, key))
        })();
        let (id, key) = match created {
            Ok(created) => created,
            Err(error) => {
                // The answer may have been lost after the instance was made.
                let mut clean = true;
                match self.api.list_instances() {
                    Ok(list) => {
                        for instance in list.iter().filter(|i| i.label == record.label()) {
                            clean &=
                                destroy_and_confirm(self.api, instance.id, self.timing).is_ok();
                        }
                    }
                    // Not knowing is not clean: the record stays and is looked at later.
                    Err(_) => clean = false,
                }
                if clean {
                    self.ledger.settle(job, 0.0)?;
                    Record::remove(folder);
                }
                return Err(error);
            }
        };
        let mut guard = Guard {
            api: self.api,
            id,
            timing: self.timing,
            armed: true,
        };
        record.started = self.system.now();
        record.instance = Some(id);
        monitor.set_instance(Some(id));
        monitor.log(&format!(
            "rented instance {id} at {:.2} USD per hour",
            quote.offer.price_per_hour
        ));
        let outlook = Outlook::default();
        let outcome = (|| {
            record.save(folder)?;
            self.ledger.attach(job, id)?;
            self.work_on(record.clone(), key, folder, monitor, &outlook, work)
        })();
        guard.armed = false;
        let record = Record::load(folder).unwrap_or(record);
        match outcome {
            Ok(value) => {
                self.succeeded(record, folder, monitor)?;
                Ok(value)
            }
            // Results that were not downloaded are not thrown away without the owner.
            // Stopping the job is his word; past the time limit nothing is left.
            Err(error)
                if outlook.results_ready.get()
                    && !matches!(error, Error::Cancelled)
                    && record.hours(self.system.now()) < record.max_hours =>
            {
                Err(self.still_rented(&record, monitor, error))
            }
            Err(error) => {
                self.close(&record, folder, monitor)?;
                Err(error)
            }
        }
    }

    /// Takes up a rental of an earlier run of the app: connects to the machine again and
    /// runs `work`. The machine is destroyed after success (unless the owner chose to
    /// keep it), on cancel, or when it has nothing left to give; after any other problem
    /// it is kept.
    pub fn resume<T>(
        &self,
        record: Record,
        folder: &Path,
        monitor: &dyn Monitor,
        work: impl FnOnce(&Session) -> Result<T>,
    ) -> Result<T> {
        let id = record
            .instance
            .ok_or_else(|| failed("this rental never got a machine"))?;
        monitor.set_instance(Some(id));
        monitor.log(&format!("reconnecting to instance {id}"));
        let outlook = Outlook::default();
        let key = folder.join("id_ed25519");
        let outcome = self.work_on(record.clone(), key, folder, monitor, &outlook, work);
        let record = Record::load(folder).unwrap_or(record);
        match outcome {
            Ok(value) => {
                self.succeeded(record, folder, monitor)?;
                Ok(value)
            }
            Err(error) if matches!(error, Error::Cancelled) || outlook.lost.get() => {
                self.close(&record, folder, monitor)?;
                Err(error)
            }
            Err(error) => Err(self.still_rented(&record, monitor, error)),
        }
    }

    /// Destroys the machine, or keeps it if the owner chose so.
    fn succeeded(&self, record: Record, folder: &Path, monitor: &dyn Monitor) -> Result<()> {
        if record.destroy_when_done {
            self.close(&record, folder, monitor)
        } else {
            self.keep(record, folder, monitor)
        }
    }

    /// The error of a job whose machine is kept: what it costs and what can be done.
    fn still_rented(&self, record: &Record, monitor: &dyn Monitor, error: Error) -> Error {
        let hours = record.hours(self.system.now());
        monitor.set_cost(hours * record.price_per_hour);
        let minutes = ((record.max_hours - hours).max(0.0) * 60.0).round();
        failed(format!(
            "{error}. Instance {} is still rented, so that nothing is lost: it keeps billing at \
             {:.2} USD per hour until you destroy it, for {minutes} more minutes at most (its time \
             limit), when whatever was not downloaded is lost. Press Reconnect to try again, or \
             destroy it from the list of rented machines.",
            record.instance.unwrap_or_default(),
            record.price_per_hour,
        ))
    }

    fn work_on<T>(
        &self,
        record: Record,
        key: std::path::PathBuf,
        folder: &Path,
        monitor: &dyn Monitor,
        outlook: &Outlook,
        work: impl FnOnce(&Session) -> Result<T>,
    ) -> Result<T> {
        let id = record.instance.unwrap_or_default();
        let target = self.wait_until_reachable(id, key, folder, monitor)?;
        let session = Session {
            shell: self.shells.connect(target),
            system: self.system,
            monitor,
            timing: self.timing,
            folder,
            record: RefCell::new(record),
            outlook,
        };
        self.wait_for_shell(&session)?;
        work(&session)
    }

    /// The owner chose to keep the machine after the download.
    fn keep(&self, mut record: Record, folder: &Path, monitor: &dyn Monitor) -> Result<()> {
        record.finished = true;
        record.save(folder)?;
        monitor.log(
            "the machine is kept, as you chose: it costs money until you destroy it from the list \
             of rented machines, or until its time limit",
        );
        Ok(())
    }

    /// Destroys the machine, records what it cost and forgets the rental.
    fn close(&self, record: &Record, folder: &Path, monitor: &dyn Monitor) -> Result<()> {
        let Some(id) = record.instance else {
            return Ok(());
        };
        monitor.progress(0.95, "destroying the rented machine");
        let destroyed = destroy_and_confirm(self.api, id, self.timing);
        let cost = self.system.now().saturating_sub(record.started) as f64 / 3600.0
            * record.price_per_hour;
        monitor.set_cost(cost);
        if let Err(error) = destroyed {
            monitor.log(&error.to_string());
            return Err(error);
        }
        self.ledger.settle(record.job, cost)?;
        monitor.set_instance(None);
        monitor.log(&format!("instance {id} destroyed and confirmed gone"));
        Record::remove(folder);
        // The bill may not be ready yet; Settings asks again later.
        let billed = self.api.charges(record.started).ok().and_then(|charges| {
            let mine: Vec<f64> = charges
                .iter()
                .filter(|c| c.instance == id)
                .map(|c| c.usd)
                .collect();
            let _ = self.ledger.set_billed(&charges);
            (!mine.is_empty()).then(|| mine.iter().sum::<f64>())
        });
        monitor.set_amounts(record.estimate, billed);
        monitor.log(&match billed {
            Some(billed) => format!(
                "cost: estimated {:.2} USD before renting, billed by Vast.ai {billed:.2} USD",
                record.estimate
            ),
            None => {
                format!("cost: about {cost:.2} USD (estimate; Vast.ai has not given the bill yet)")
            }
        });
        Ok(())
    }

    fn wait_until_reachable(
        &self,
        id: u64,
        key: std::path::PathBuf,
        folder: &Path,
        monitor: &dyn Monitor,
    ) -> Result<Target> {
        let started = self.system.now();
        loop {
            monitor.check_cancelled()?;
            monitor.progress(0.05, "waiting for the machine to start");
            let found = self.api.list_instances()?.into_iter().find(|i| i.id == id);
            if let Some(Instance {
                status,
                ssh_host: Some(host),
                ssh_port: Some(port),
                ..
            }) = found
                && status == "running"
            {
                validate_host(&host)?;
                return Ok(Target {
                    host,
                    port,
                    key,
                    known_hosts: folder.join("known_hosts"),
                });
            }
            if self.system.now().saturating_sub(started) >= READY_SECONDS {
                return Err(failed("the rented machine did not start in time"));
            }
            std::thread::sleep(self.timing.poll);
        }
    }

    fn wait_for_shell(&self, session: &Session) -> Result<()> {
        let started = self.system.now();
        loop {
            session.monitor.check_cancelled()?;
            match session.shell.run("true") {
                Ok(_) => return Ok(()),
                Err(error) if self.system.now().saturating_sub(started) >= READY_SECONDS => {
                    return Err(error);
                }
                Err(_) => std::thread::sleep(self.timing.poll),
            }
        }
    }
}

#[cfg(test)]
mod tests;
