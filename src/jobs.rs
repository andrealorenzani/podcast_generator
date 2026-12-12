// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Long tasks: queued, run in their own thread, saved to disk, cancellable.

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Error, Result, refused};
use crate::store::{DataDir, read_json, write_json};
use crate::system::System;

const MAX_LOG_LINES: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    /// An episode rendered on this laptop.
    Generation,
    /// An episode rendered on a rented machine.
    CloudRender,
    Training,
    /// Recordings made outside the app, turned into takes.
    Import,
    /// The cleaned and levelled copies of saved takes.
    Clean,
    Install,
    SpeedCheck,
    Preview,
}

impl Kind {
    /// Jobs sharing the laptop run one after the other; cloud rendering has its own queue.
    fn queue(self) -> Queue {
        match self {
            Kind::CloudRender => Queue::Cloud,
            _ => Queue::Laptop,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Queue {
    Laptop,
    Cloud,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Queued,
    Running,
    Done,
    Failed,
    Cancelled,
    /// The app stopped while the job was queued or running.
    Interrupted,
}

impl State {
    pub fn is_active(self) -> bool {
        matches!(self, State::Queued | State::Running)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Job {
    pub id: Uuid,
    pub kind: Kind,
    pub state: State,
    /// Episode, voice or actor the job works on.
    pub target: Option<Uuid>,
    pub title: String,
    /// 0 to 1.
    pub progress: f32,
    pub stage: String,
    /// Final result or error, for the owner.
    pub message: String,
    pub log: Vec<String>,
    /// Cost so far of the rented machine.
    pub cost_usd: Option<f64>,
    pub instance_id: Option<u64>,
    pub created: u64,
    /// When the rented machine last sent news.
    #[serde(default)]
    pub activity_at: Option<u64>,
    /// The cost shown before renting, and what Vast.ai billed.
    #[serde(default)]
    pub estimate_usd: Option<f64>,
    #[serde(default)]
    pub billed_usd: Option<f64>,
}

/// What a running task reports to.
pub trait Monitor {
    fn progress(&self, fraction: f32, stage: &str);
    fn log(&self, line: &str);
    fn is_cancelled(&self) -> bool;
    fn set_cost(&self, _usd: f64) {}
    fn set_instance(&self, _id: Option<u64>) {}
    fn set_activity(&self, _at: u64) {}
    fn set_amounts(&self, _estimate: f64, _billed: Option<f64>) {}

    fn check_cancelled(&self) -> Result<()> {
        if self.is_cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    }
}

/// The work of a job; the returned text is its final message.
pub type Work = Box<dyn FnOnce(&JobHandle) -> Result<String> + Send>;

#[derive(Default)]
struct Inner {
    jobs: HashMap<Uuid, Job>,
    waiting: HashMap<Queue, VecDeque<(Uuid, Work)>>,
    busy: HashMap<Queue, Uuid>,
    cancel: HashMap<Uuid, Arc<AtomicBool>>,
}

pub struct JobManager {
    data: DataDir,
    system: Arc<dyn System>,
    inner: Mutex<Inner>,
    finished: Condvar,
}

/// The view a running job has of itself.
pub struct JobHandle {
    pub id: Uuid,
    manager: Arc<JobManager>,
    cancel: Arc<AtomicBool>,
}

impl Monitor for JobHandle {
    fn progress(&self, fraction: f32, stage: &str) {
        self.manager.change(self.id, |job| {
            job.progress = fraction.clamp(0.0, 1.0);
            job.stage = stage.to_string();
        });
    }
    fn log(&self, line: &str) {
        self.manager.change(self.id, |job| {
            job.log.push(line.to_string());
            let extra = job.log.len().saturating_sub(MAX_LOG_LINES);
            job.log.drain(..extra);
        });
    }
    fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::SeqCst)
    }
    fn set_cost(&self, usd: f64) {
        self.manager.change(self.id, |job| job.cost_usd = Some(usd));
    }
    fn set_instance(&self, id: Option<u64>) {
        self.manager.change(self.id, |job| job.instance_id = id);
    }
    fn set_activity(&self, at: u64) {
        self.manager
            .change(self.id, |job| job.activity_at = Some(at));
    }
    fn set_amounts(&self, estimate: f64, billed: Option<f64>) {
        self.manager.change(self.id, |job| {
            job.estimate_usd = Some(estimate);
            job.billed_usd = billed;
        });
    }
}

impl JobManager {
    /// Loads the saved jobs; the ones that were not finished become interrupted.
    pub fn open(data: DataDir, system: Arc<dyn System>) -> Result<Arc<Self>> {
        let mut inner = Inner::default();
        for entry in std::fs::read_dir(data.jobs())? {
            let path = entry?.path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            // A damaged job file must not stop the app from starting.
            let Ok(mut job) = read_json::<Job>(&path) else {
                tracing::warn!("ignoring unreadable job file");
                continue;
            };
            if job.state.is_active() {
                job.state = State::Interrupted;
                job.message = "The app stopped before this job finished.".into();
                write_json(&path, &job)?;
            }
            inner.jobs.insert(job.id, job);
        }
        Ok(Arc::new(JobManager {
            data,
            system,
            inner: Mutex::new(inner),
            finished: Condvar::new(),
        }))
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, job: &Job) {
        if let Err(error) = write_json(&self.data.job_file(job.id), job) {
            tracing::error!("cannot save job {}: {error}", job.id);
        }
    }

    fn change(&self, id: Uuid, change: impl FnOnce(&mut Job)) {
        let mut inner = self.lock();
        if let Some(job) = inner.jobs.get_mut(&id) {
            change(job);
            self.save(job);
        }
    }

    /// Queues a job. The same task cannot be queued twice.
    pub fn submit(
        self: &Arc<Self>,
        kind: Kind,
        target: Option<Uuid>,
        title: impl Into<String>,
        work: Work,
    ) -> Result<Job> {
        let job = Job {
            id: Uuid::new_v4(),
            kind,
            state: State::Queued,
            target,
            title: title.into(),
            progress: 0.0,
            stage: "waiting".into(),
            message: String::new(),
            log: Vec::new(),
            cost_usd: None,
            instance_id: None,
            created: self.system.now(),
            activity_at: None,
            estimate_usd: None,
            billed_usd: None,
        };
        let mut inner = self.lock();
        if inner
            .jobs
            .values()
            .any(|j| j.state.is_active() && j.kind == kind && j.target == target)
        {
            return Err(refused("this job is already queued or running"));
        }
        self.enqueue(&mut inner, job.clone(), work);
        Ok(job)
    }

    fn enqueue(self: &Arc<Self>, inner: &mut Inner, job: Job, work: Work) {
        let (id, queue) = (job.id, job.kind.queue());
        self.save(&job);
        inner.jobs.insert(id, job);
        inner.cancel.insert(id, Arc::new(AtomicBool::new(false)));
        inner
            .waiting
            .entry(queue)
            .or_default()
            .push_back((id, work));
        self.start_next(inner, queue);
    }

    /// Puts an ended job back in its queue, to carry on what it was doing.
    pub fn revive(self: &Arc<Self>, id: Uuid, work: Work) -> Result<Job> {
        let mut inner = self.lock();
        let mut job = inner
            .jobs
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::NotFound("no such job".into()))?;
        if job.state.is_active() {
            return Err(refused("this job is already queued or running"));
        }
        job.state = State::Queued;
        job.stage = "reconnecting".into();
        job.message = String::new();
        job.activity_at = None;
        self.enqueue(&mut inner, job.clone(), work);
        Ok(job)
    }

    /// Replaces the message of an ended job.
    pub fn explain(&self, id: Uuid, message: &str) {
        self.change(id, |job| {
            if !job.state.is_active() {
                job.message = message.to_string();
            }
        });
    }

    fn start_next(self: &Arc<Self>, inner: &mut Inner, queue: Queue) {
        if inner.busy.contains_key(&queue) {
            return;
        }
        let Some((id, work)) = inner.waiting.get_mut(&queue).and_then(VecDeque::pop_front) else {
            return;
        };
        inner.busy.insert(queue, id);
        let cancel = inner.cancel.get(&id).cloned().unwrap_or_default();
        if let Some(job) = inner.jobs.get_mut(&id) {
            job.state = State::Running;
            job.stage = "starting".into();
            self.save(job);
        }
        let handle = JobHandle {
            id,
            manager: Arc::clone(self),
            cancel,
        };
        std::thread::spawn(move || handle.run(queue, work));
    }

    pub fn get(&self, id: Uuid) -> Result<Job> {
        self.lock()
            .jobs
            .get(&id)
            .cloned()
            .ok_or_else(|| Error::NotFound("no such job".into()))
    }

    /// All jobs, newest first.
    pub fn list(&self) -> Vec<Job> {
        let mut jobs: Vec<Job> = self.lock().jobs.values().cloned().collect();
        jobs.sort_by_key(|j| (std::cmp::Reverse(j.created), j.id));
        jobs
    }

    pub fn is_active(&self, target: Uuid) -> bool {
        self.lock()
            .jobs
            .values()
            .any(|j| j.state.is_active() && j.target == Some(target))
    }

    pub fn cancel(self: &Arc<Self>, id: Uuid) -> Result<()> {
        let mut inner = self.lock();
        let job = inner
            .jobs
            .get(&id)
            .ok_or_else(|| Error::NotFound("no such job".into()))?;
        let (state, queue) = (job.state, job.kind.queue());
        if !state.is_active() {
            return Err(refused("this job has already ended"));
        }
        if let Some(flag) = inner.cancel.get(&id) {
            flag.store(true, Ordering::SeqCst);
        }
        // A waiting job ends at once; a running one stops at its next step.
        if state == State::Queued {
            if let Some(waiting) = inner.waiting.get_mut(&queue) {
                waiting.retain(|(other, _)| *other != id);
            }
            if let Some(job) = inner.jobs.get_mut(&id) {
                job.state = State::Cancelled;
                job.message = "Cancelled.".into();
                self.save(job);
            }
            self.finished.notify_all();
        }
        Ok(())
    }

    /// Blocks until the job has ended.
    pub fn wait(&self, id: Uuid) -> Result<Job> {
        let mut inner = self.lock();
        loop {
            match inner.jobs.get(&id) {
                None => return Err(Error::NotFound("no such job".into())),
                Some(job) if !job.state.is_active() => return Ok(job.clone()),
                Some(_) => {
                    inner = self.finished.wait(inner).unwrap_or_else(|e| e.into_inner());
                }
            }
        }
    }
}

impl JobHandle {
    fn run(self, queue: Queue, work: Work) {
        let manager = Arc::clone(&self.manager);
        let (kind, title) = manager
            .get(self.id)
            .map(|j| (j.kind, j.title))
            .unwrap_or((Kind::Preview, String::new()));
        let awake = manager.system.keep_awake(&title).map_err(|why| {
            self.log(&format!(
                "This computer could not be stopped from going to sleep ({why}): keep it awake \
                 yourself until the job ends."
            ));
        });
        let outcome = catch_unwind(AssertUnwindSafe(|| work(&self)))
            .unwrap_or_else(|_| Err(crate::error::failed("internal error in this job")));
        drop(awake);
        let (state, message) = match outcome {
            Ok(message) => (State::Done, message),
            Err(Error::Cancelled) => (State::Cancelled, "Cancelled.".to_string()),
            Err(error) => (State::Failed, error.to_string()),
        };
        // A preview is heard at once; it needs no notification.
        if kind != Kind::Preview {
            let word = match state {
                State::Done => "done",
                State::Cancelled => "cancelled",
                _ => "failed",
            };
            manager.system.notify(&format!("{title}: {word}"), &message);
        }
        let mut inner = manager.lock();
        if let Some(job) = inner.jobs.get_mut(&self.id) {
            job.state = state;
            job.message = message;
            if state == State::Done {
                job.progress = 1.0;
                job.stage = "done".into();
            }
            manager.save(job);
        }
        inner.cancel.remove(&self.id);
        inner.busy.remove(&queue);
        manager.start_next(&mut inner, queue);
        drop(inner);
        manager.finished.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::failed;
    use crate::testkit::FakeSystem;
    use std::sync::mpsc;

    fn manager() -> (tempfile::TempDir, Arc<FakeSystem>, Arc<JobManager>) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let system = Arc::new(FakeSystem::default());
        let jobs = JobManager::open(data, system.clone()).unwrap();
        (tmp, system, jobs)
    }

    // covers: REQ-077
    #[test]
    fn sleep_is_blocked_while_running_and_the_owner_is_notified() {
        let (_tmp, system, jobs) = manager();
        let during = system.clone();
        let job = jobs
            .submit(
                Kind::Generation,
                None,
                "Episode",
                Box::new(move |handle| {
                    assert_eq!(during.awake(), 1);
                    handle.progress(0.5, "half");
                    handle.set_cost(1.5);
                    handle.set_instance(Some(7));
                    for i in 0..300 {
                        handle.log(&format!("line {i}"));
                    }
                    Ok("ready".into())
                }),
            )
            .unwrap();
        let done = jobs.wait(job.id).unwrap();
        assert_eq!(done.state, State::Done);
        assert_eq!(done.message, "ready");
        assert_eq!(done.log.len(), MAX_LOG_LINES);
        assert_eq!((done.cost_usd, done.instance_id), (Some(1.5), Some(7)));
        assert_eq!(system.awake(), 0);
        assert_eq!(system.notifications(), vec!["Episode: done"]);
    }

    // covers: REQ-077
    #[test]
    fn a_job_runs_and_says_so_when_sleep_cannot_be_blocked() {
        let (_tmp, system, jobs) = manager();
        system.no_sleep_lock.store(true, Ordering::SeqCst);
        let job = jobs
            .submit(Kind::Install, None, "x", Box::new(|_| Ok("done".into())))
            .unwrap();
        let done = jobs.wait(job.id).unwrap();
        assert_eq!(done.state, State::Done);
        assert!(done.log.iter().any(|l| l.contains("going to sleep")));
    }

    // covers: REQ-031
    #[test]
    fn import_job_never_overlaps_generation() {
        let (_tmp, _system, jobs) = manager();
        let (release, wait) = mpsc::channel::<()>();
        let generation = jobs
            .submit(
                Kind::Generation,
                None,
                "episode",
                Box::new(move |_| {
                    wait.recv().unwrap();
                    Ok(String::new())
                }),
            )
            .unwrap();
        let import = jobs
            .submit(Kind::Import, None, "file", Box::new(|_| Ok(String::new())))
            .unwrap();
        assert_eq!(jobs.get(import.id).unwrap().state, State::Queued);
        release.send(()).unwrap();
        assert_eq!(jobs.wait(generation.id).unwrap().state, State::Done);
        assert_eq!(jobs.wait(import.id).unwrap().state, State::Done);
    }

    // covers: REQ-078
    #[test]
    fn jobs_on_the_laptop_are_queued_and_can_be_cancelled() {
        let (_tmp, _system, jobs) = manager();
        let (release, wait) = mpsc::channel::<()>();
        let (started, running) = mpsc::channel::<()>();
        let first = jobs
            .submit(
                Kind::Generation,
                None,
                "first",
                Box::new(move |handle| {
                    started.send(()).unwrap();
                    wait.recv().unwrap();
                    handle.check_cancelled()?;
                    Ok(String::new())
                }),
            )
            .unwrap();
        running.recv().unwrap();
        let second = jobs
            .submit(
                Kind::Training,
                None,
                "second",
                Box::new(|_| Ok("two".into())),
            )
            .unwrap();
        let third = jobs
            .submit(
                Kind::SpeedCheck,
                None,
                "third",
                Box::new(|_| Ok("3".into())),
            )
            .unwrap();
        // The cloud queue is independent of the laptop.
        let cloud = jobs
            .submit(
                Kind::CloudRender,
                None,
                "cloud",
                Box::new(|_| Err(failed("boom"))),
            )
            .unwrap();
        assert_eq!(jobs.wait(cloud.id).unwrap().state, State::Failed);
        assert_eq!(jobs.get(second.id).unwrap().state, State::Queued);
        assert!(
            jobs.submit(
                Kind::Training,
                None,
                "again",
                Box::new(|_| Ok(String::new()))
            )
            .is_err()
        );
        jobs.cancel(third.id).unwrap();
        assert_eq!(jobs.wait(third.id).unwrap().state, State::Cancelled);
        jobs.cancel(first.id).unwrap();
        release.send(()).unwrap();
        assert_eq!(jobs.wait(first.id).unwrap().state, State::Cancelled);
        assert_eq!(jobs.wait(second.id).unwrap().message, "two");
        assert!(jobs.cancel(first.id).is_err());
        assert!(jobs.cancel(Uuid::new_v4()).is_err());
        assert!(jobs.wait(Uuid::new_v4()).is_err());
        assert_eq!(jobs.list().len(), 4);
    }

    // covers: REQ-073
    #[test]
    fn unfinished_jobs_are_marked_interrupted_at_start() {
        let (tmp, system, jobs) = manager();
        let job = jobs
            .submit(Kind::Generation, None, "x", Box::new(|_| Ok(String::new())))
            .unwrap();
        let mut saved = jobs.wait(job.id).unwrap();
        saved.state = State::Running;
        let data = DataDir::open(tmp.path()).unwrap();
        write_json(&data.job_file(saved.id), &saved).unwrap();
        std::fs::write(data.jobs().join("broken.json"), b"{").unwrap();
        let reopened = JobManager::open(data, system).unwrap();
        assert_eq!(reopened.get(job.id).unwrap().state, State::Interrupted);
        assert_eq!(reopened.list().len(), 1);
    }

    #[test]
    fn a_panic_does_not_block_the_queue() {
        let (_tmp, _system, jobs) = manager();
        let bad = jobs
            .submit(
                Kind::Preview,
                None,
                "bad",
                Box::new(|_| panic!("expected in this test")),
            )
            .unwrap();
        assert_eq!(jobs.wait(bad.id).unwrap().state, State::Failed);
        let good = jobs
            .submit(Kind::Preview, None, "good", Box::new(|_| Ok("ok".into())))
            .unwrap();
        assert_eq!(jobs.wait(good.id).unwrap().state, State::Done);
        assert!(!jobs.is_active(good.id));
    }
}
