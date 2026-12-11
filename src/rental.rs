// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The life of a rented machine, shared by training and cloud rendering.
//!
//! Whatever happens after the instance is created (success, error, cancel, time limit,
//! even a panic), it is destroyed and the app confirms that it is gone.

use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use uuid::Uuid;

use crate::cost::{Ledger, Quote};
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

/// Instances created by this app that no running job is using.
pub fn leftovers(api: &dyn CloudApi, in_use: &[u64]) -> Result<Vec<Instance>> {
    Ok(api
        .list_instances()?
        .into_iter()
        .filter(|i| i.label.starts_with(LABEL_PREFIX) && !in_use.contains(&i.id))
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

/// A rented machine that is ready.
pub struct Session<'a> {
    pub shell: Box<dyn RemoteShell>,
    system: &'a dyn System,
    monitor: &'a dyn Monitor,
    timing: Timing,
    started: u64,
    max_hours: f64,
    price: f64,
}

impl Session<'_> {
    fn spent(&self) -> f64 {
        self.system.now().saturating_sub(self.started) as f64 / 3600.0 * self.price
    }

    /// Stops on cancel or at the time limit, and refreshes the cost so far.
    pub fn check(&self) -> Result<()> {
        self.monitor.set_cost(self.spent());
        self.monitor.check_cancelled()?;
        if self.system.now().saturating_sub(self.started) as f64 >= self.max_hours * 3600.0 {
            return Err(failed("the maximum run time was reached"));
        }
        Ok(())
    }

    /// Uploads `bundle`, starts its `run.sh` in the background and follows its status
    /// file until it is done.
    pub fn run_bundle(&self, bundle: &Path) -> Result<RemoteStatus> {
        self.check()?;
        self.monitor.progress(0.1, "uploading");
        self.shell
            .run("mkdir -p /workspace && rm -rf /workspace/job")?;
        self.shell.upload(bundle, REMOTE_DIR)?;
        self.shell.run(
            "cd /workspace/job && mkdir -p out && nohup bash run.sh > out/log.txt 2>&1 < /dev/null &",
        )?;
        let mut shown = String::new();
        loop {
            self.check()?;
            // A lost connection is tried again; the time limit still applies.
            let answer = self
                .shell
                .run("cat /workspace/job/out/status.json 2>/dev/null || true");
            let status: Option<RemoteStatus> = answer
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok());
            if let Some(status) = status {
                if status.stage != shown {
                    self.monitor
                        .log(&format!("rented machine: {}", status.stage));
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
                    return Err(failed(format!("the rented machine reported: {error}")));
                }
                if status.done {
                    return Ok(status);
                }
            }
            std::thread::sleep(self.timing.poll);
        }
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
    /// Rents the machine of a confirmed quote, runs `work` on it, and destroys it.
    /// `folder` receives the one-off key and the known-hosts file of this job.
    pub fn run<T>(
        &self,
        quote: &Quote,
        job: Uuid,
        folder: &Path,
        disk_gb: u32,
        monitor: &dyn Monitor,
        work: impl FnOnce(&Session) -> Result<T>,
    ) -> Result<T> {
        monitor.check_cancelled()?;
        self.ledger
            .reserve(job, quote.worst_case_cost, quote.limits.spending_limit)?;
        let label = format!("{LABEL_PREFIX}{job}");
        let created = (|| {
            let (key, public) = self.shells.create_key(folder)?;
            let spec = CreateSpec {
                image: IMAGE.to_string(),
                disk_gb,
                onstart: onstart(&public, (quote.max_hours * 3600.0) as u64)?,
                label: label.clone(),
            };
            monitor.progress(0.02, "renting the machine");
            let id = self.api.create_instance(quote.offer.id, &spec)?;
            Ok((id, key))
        })();
        let (id, key) = match created {
            Ok(created) => created,
            Err(error) => {
                // The answer may have been lost after the instance was made.
                let mut clean = true;
                if let Ok(list) = self.api.list_instances() {
                    for instance in list.iter().filter(|i| i.label == label) {
                        clean &= destroy_and_confirm(self.api, instance.id, self.timing).is_ok();
                    }
                }
                if clean {
                    self.ledger.settle(job, 0.0)?;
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
        let started = self.system.now();
        monitor.set_instance(Some(id));
        monitor.log(&format!(
            "rented instance {id} at {:.2} USD per hour",
            quote.offer.price_per_hour
        ));
        let outcome = (|| {
            self.ledger.attach(job, id)?;
            let target = self.wait_until_reachable(id, key, folder, monitor)?;
            let session = Session {
                shell: self.shells.connect(target),
                system: self.system,
                monitor,
                timing: self.timing,
                started,
                max_hours: quote.max_hours,
                price: quote.offer.price_per_hour,
            };
            self.wait_for_shell(&session)?;
            work(&session)
        })();
        monitor.progress(0.95, "destroying the rented machine");
        guard.armed = false;
        let destroyed = destroy_and_confirm(self.api, id, self.timing);
        let cost =
            self.system.now().saturating_sub(started) as f64 / 3600.0 * quote.offer.price_per_hour;
        monitor.set_cost(cost);
        match destroyed {
            Ok(()) => {
                self.ledger.settle(job, cost)?;
                monitor.set_instance(None);
                monitor.log(&format!("instance {id} destroyed and confirmed gone"));
                outcome
            }
            Err(error) => {
                monitor.log(&error.to_string());
                Err(error)
            }
        }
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
            session.check()?;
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
