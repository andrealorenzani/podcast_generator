// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The life of a rented machine, shared by training and cloud rendering.
//!
//! Once the instance is created it is destroyed, and the app confirms that it is gone,
//! after success, error, cancel, the time limit, even a panic. One exception: the
//! remote job finished and its results could not be brought here. Then the machine
//! stays, billed, until the owner retries or destroys it, or until the wait for the
//! download he chose ends. The time limit bounds the job: a machine whose job has not
//! finished by then is destroyed, while one with results waits the whole time, even
//! beyond it. A timer on the machine enforces both, so they hold when this computer is
//! off.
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
use crate::providers::{Deadline, ProviderKind};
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

/// Written by the job on the rented machine when it ends: the Unix time.
const READY_FILE: &str = "/workspace/job/ready";

/// The timer that runs on the instance. It destroys the instance with the key of the
/// instance itself: `wait_seconds` after the job has written into `ready` the time it
/// ended, or `max_seconds` after the start if the job has not ended by then.
fn timer_script(max_seconds: u64, wait_seconds: u64, ready: &str) -> String {
    format!(
        r#"{}while true; do
  python3 -c 'import os,urllib.request as u; u.urlopen(u.Request("https://console.vast.ai/api/v0/instances/"+os.environ["CONTAINER_ID"]+"/", method="DELETE", headers={{"Authorization": "Bearer "+os.environ["CONTAINER_API_KEY"]}}))'
  sleep 60
done
"#,
        wait_loop(max_seconds, wait_seconds, ready)
    )
}

/// Waits until the job has ended and its wait for the download is over, or the time
/// limit has passed: the same rule for every provider.
fn wait_loop(max_seconds: u64, wait_seconds: u64, ready: &str) -> String {
    format!(
        r#"limit=$(($(date +%s) + {max_seconds}))
while true; do
  end=$limit
  ready=$(cat {ready} 2>/dev/null)
  case "$ready" in
    ''|*[!0-9]*) ;;
    *) if [ "$ready" -le "$limit" ]; then end=$((ready + {wait_seconds})); fi ;;
  esac
  [ "$(date +%s)" -lt "$end" ] || break
  sleep 30
done
"#
    )
}

fn checked_key(public_key: &str) -> Result<()> {
    let safe = public_key.starts_with("ssh-")
        && public_key
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || " +/=@.-_".contains(c));
    if safe {
        Ok(())
    } else {
        Err(invalid("invalid public key"))
    }
}

/// Makes a machine of an ordinary container image reachable over SSH with the key.
fn ssh_setup(public_key: &str) -> String {
    format!(
        "command -v sshd >/dev/null 2>&1 || (apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq openssh-server)\n\
         mkdir -p /run/sshd /root/.ssh && echo '{public_key}' >> /root/.ssh/authorized_keys\n\
         chmod 700 /root/.ssh && chmod 600 /root/.ssh/authorized_keys\n\
         /usr/sbin/sshd\n"
    )
}

/// Start script of the instance: installs the one-off public key and starts what ends
/// the machine even if this laptop is asleep or offline. What that is depends on the
/// provider: Vast.ai's timer with the key of the instance; for RunPod, the end of this
/// script (the program of the container ending removes the pod); GPU.ai ends the machine
/// at its own deadline, so the script only waits; Packet.ai runs no script.
pub fn onstart(
    kind: ProviderKind,
    public_key: &str,
    max_seconds: u64,
    wait_seconds: u64,
) -> Result<String> {
    checked_key(public_key)?;
    Ok(match kind.capabilities().deadline {
        Deadline::InstanceKey => format!(
            "mkdir -p /root/.ssh && echo '{public_key}' >> /root/.ssh/authorized_keys\n\
             chmod 700 /root/.ssh && chmod 600 /root/.ssh/authorized_keys\n\
             cat > /root/voice-podcast-timer.sh <<'TIMER'\n\
             {}TIMER\n\
             nohup sh /root/voice-podcast-timer.sh >/var/log/voice-podcast-timer.log 2>&1 &\n",
            timer_script(max_seconds, wait_seconds, READY_FILE)
        ),
        Deadline::ScriptExit => format!(
            "{}{}exit 0\n",
            ssh_setup(public_key),
            wait_loop(max_seconds, wait_seconds, READY_FILE)
        ),
        Deadline::Server { .. } => {
            format!("{}while true; do sleep 3600; done\n", ssh_setup(public_key))
        }
        Deadline::Nothing => String::new(),
    })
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
         shown at start-up or on the website of the provider, or it keeps costing money."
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

    /// Notes when the job ended on the machine: the wait for the download counts from
    /// then, which may be long before this computer sees it.
    fn note_ready(&self) -> Result<()> {
        if self.record.borrow().ready_at.is_some() {
            return Ok(());
        }
        let Ok(answer) = self.shell.run(
            "if [ -f /workspace/job/ready ]; then echo $(($(date +%s) - $(cat /workspace/job/ready))); fi",
        ) else {
            return Ok(());
        };
        // The age is asked, not the time, so the two clocks need not agree.
        let age: u64 = answer.trim().parse().unwrap_or(0);
        let mut record = self.record.borrow_mut();
        record.ready_at = Some(self.system.now().saturating_sub(age));
        record.save(self.folder)
    }

    /// Stops on cancel or at the time limit, and refreshes the cost so far.
    pub fn check(&self) -> Result<()> {
        self.monitor.set_cost(self.spent());
        self.monitor.check_cancelled()?;
        let record = self.record.borrow();
        if self.system.now() >= record.deadline() {
            self.outlook.lost.set(true);
            return Err(failed(if record.ready_at.is_some() {
                "the time to download the results ended"
            } else {
                "the maximum run time was reached"
            }));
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
            let mut heard = false;
            if let Ok(status) = serde_json::from_str::<RemoteStatus>(&answer) {
                heard = true;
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
                    self.note_ready()?;
                    return Ok(Followed {
                        status,
                        training_seconds,
                    });
                }
            }
            // A machine that does not answer after the time limit may have finished
            // just before it, and be waiting: it is not given up until it cannot be.
            if heard || self.system.now() >= self.record.borrow().latest_end() {
                self.check()?;
            }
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
    /// unless the results are ready there, `work` failed to bring them here, and there
    /// is time left to try again.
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
            window_hours: quote.waiting_hours,
            ready_at: None,
            uploaded: false,
            finished: false,
            task,
            provider: quote.offer.provider,
        };
        let entry = Entry {
            provider: quote.offer.provider,
            estimate: quote.estimated_cost,
            started: record.started,
            title,
            ..Entry::new(job, quote.worst_case_cost)
        };
        self.ledger.reserve(entry, quote.limits.spending_limit)?;
        monitor.set_amounts(quote.estimated_cost, None);
        let created = (|| {
            let (key, public) = self.shells.create_key(folder)?;
            // A provider with a standing key of the owner is reached with that key.
            let key = self.api.standing_key().unwrap_or(key);
            let (max_seconds, wait_seconds) = (
                (quote.max_hours * 3600.0) as u64,
                (quote.waiting_hours * 3600.0) as u64,
            );
            let spec = CreateSpec {
                image: IMAGE.to_string(),
                disk_gb: quote.disk_gb,
                onstart: onstart(quote.offer.provider, &public, max_seconds, wait_seconds)?,
                label: record.label(),
                public_key: public,
                max_seconds,
                wait_seconds,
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
            // Results that were not downloaded are not thrown away without the owner,
            // while there is time. Stopping the job is his word.
            Err(error) if outlook.results_ready.get() && !matches!(error, Error::Cancelled) => {
                if self.system.now() < record.latest_end() {
                    Err(self.still_rented(&record, monitor, error))
                } else {
                    Err(self.expired(&record, folder, monitor, error))
                }
            }
            Err(error) => {
                self.close(&record, folder, monitor)?;
                Err(error)
            }
        }
    }

    /// Takes up a rental of an earlier run of the app: connects to the machine again and
    /// runs `work`. The machine is destroyed after success, on cancel, when it has
    /// nothing left to give, or when its time is over; after any other problem it is
    /// kept.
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
        let key = self
            .api
            .standing_key()
            .unwrap_or_else(|| folder.join("id_ed25519"));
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
            Err(error) if self.system.now() >= record.latest_end() => {
                Err(self.expired(&record, folder, monitor, error))
            }
            Err(error) => Err(self.still_rented(&record, monitor, error)),
        }
    }

    /// The results are here: the machine is destroyed at once.
    fn succeeded(&self, mut record: Record, folder: &Path, monitor: &dyn Monitor) -> Result<()> {
        // Written first: if the machine cannot be destroyed now, a later start knows
        // that nothing on it is needed.
        record.finished = true;
        record.save(folder)?;
        self.close(&record, folder, monitor)
    }

    /// The download did not succeed in time: the machine is destroyed and the results
    /// are lost. Returns the error to report.
    fn expired(
        &self,
        record: &Record,
        folder: &Path,
        monitor: &dyn Monitor,
        error: Error,
    ) -> Error {
        if let Err(not_destroyed) = self.close(record, folder, monitor) {
            return not_destroyed;
        }
        if let Err(not_noted) = self.ledger.set_lost(record.job, true) {
            return not_noted;
        }
        failed(format!(
            "{error}. The time to download ended before the results were all here: the download \
             stopped, the machine was destroyed and the results are lost"
        ))
    }

    /// The error of a job whose machine is kept: what it costs and what can be done.
    fn still_rented(&self, record: &Record, monitor: &dyn Monitor, error: Error) -> Error {
        let now = self.system.now();
        monitor.set_cost(record.hours(now) * record.price_per_hour);
        let minutes = (record.latest_end().saturating_sub(now) as f64 / 60.0).round();
        failed(format!(
            "{error}. Instance {} is still rented, so that nothing is lost: it keeps billing at \
             {:.2} USD per hour until the results are downloaded or you destroy it, for {minutes} \
             more minutes at most. Then it destroys itself and whatever was not downloaded is \
             lost. Press Reconnect to try again, or destroy it from the list of rented machines.",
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

    /// Destroys the machine, records what it cost and forgets the rental.
    fn close(&self, record: &Record, folder: &Path, monitor: &dyn Monitor) -> Result<()> {
        let Some(id) = record.instance else {
            return Ok(());
        };
        monitor.progress(0.95, "destroying the rented machine");
        let destroyed = destroy_and_confirm(self.api, id, self.timing);
        let cost = record.hours(self.system.now()) * record.price_per_hour;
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
                "cost: estimated {:.2} USD before renting, billed by {} {billed:.2} USD",
                record.estimate,
                record.provider.name()
            ),
            None => format!(
                "cost: about {cost:.2} USD (estimate; {} has not given the bill yet)",
                record.provider.name()
            ),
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
