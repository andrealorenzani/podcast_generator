// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::cost::{Limits, Needs, Purpose, QuoteBook, QuoteRequest, RentalInput};
use crate::settings::ModelSize;
use crate::testkit::{FakeCloud, FakeShells, FakeSystem, TestMonitor, offer};

struct World {
    tmp: tempfile::TempDir,
    cloud: FakeCloud,
    shells: FakeShells,
    system: FakeSystem,
    ledger: Ledger,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let ledger = Ledger::new(tmp.path().join("ledger.json"));
    let shells = FakeShells::new(&tmp.path().join("remote"));
    World {
        cloud: FakeCloud::default(),
        shells,
        system: FakeSystem::default(),
        ledger,
        tmp,
    }
}

fn quote() -> Quote {
    let limits = Limits::default();
    let needs = Needs {
        gpu_ram_gb: 12,
        min_gpu_ram_gb: 12,
        disk_gb: 40,
        min_disk_gb: 30,
    };
    QuoteBook::default()
        .issue(
            QuoteRequest {
                purpose: Purpose::Render {
                    episode: Uuid::new_v4(),
                },
                offer: offer(10, 0.5),
                rental: RentalInput::default().resolve(needs, &limits).unwrap(),
                estimated_hours: 1.0,
                model_gb: 6.0,
                limits,
                model_size: ModelSize::Large,
                training: None,
                notices: vec![],
            },
            0,
        )
        .unwrap()
}

fn task() -> Task {
    Task::Render {
        episode: Uuid::new_v4(),
        title: "Show".into(),
    }
}

fn timing() -> Timing {
    Timing {
        poll: Duration::ZERO,
        destroy_attempts: 3,
    }
}

impl World {
    fn rental(&self) -> Rental<'_> {
        Rental {
            api: &self.cloud,
            shells: &self.shells,
            ledger: &self.ledger,
            system: &self.system,
            timing: timing(),
        }
    }

    fn folder(&self) -> std::path::PathBuf {
        self.tmp.path().join("job")
    }

    fn run<T>(&self, monitor: &TestMonitor, work: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        self.rental().run(
            &quote(),
            Uuid::new_v4(),
            &self.folder(),
            task(),
            monitor,
            work,
        )
    }

    /// A machine rented by an earlier run of the app.
    fn left_behind(&self, destroy_when_done: bool) -> Record {
        let job = Uuid::new_v4();
        let mut record = Record {
            job,
            instance: None,
            price_per_hour: 0.5,
            started: self.system.now(),
            max_hours: 6.0,
            estimate: 1.0,
            destroy_when_done,
            uploaded: true,
            finished: false,
            task: task(),
        };
        record.instance = Some(self.cloud.add_instance(&record.label()));
        record.save(&self.folder()).unwrap();
        self.ledger.reserve(Entry::new(job, 3.0), 5.0).unwrap();
        record
    }

    fn spent(&self) -> Option<f64> {
        self.ledger.entries().unwrap().last().unwrap().spent
    }
}

// covers: REQ-012
#[test]
fn the_instance_is_destroyed_after_success() {
    let world = world();
    let monitor = TestMonitor::default();
    let answer = world
        .run(&monitor, |session| {
            world.system.advance(1800);
            session.check()?;
            Ok(7)
        })
        .unwrap();
    assert_eq!(answer, 7);
    assert!(world.cloud.running().is_empty());
    assert_eq!(world.cloud.destroyed(), 1);
    // Half an hour at 0.5 USD.
    assert!((world.spent().unwrap() - 0.25).abs() < 0.01);
    assert!(monitor.logs().iter().any(|l| l.contains("confirmed gone")));
    assert!(monitor.logs().iter().any(|l| l.contains("(estimate")));
    // Nothing is left on disk about a closed rental.
    assert!(Record::load(&world.folder()).is_err());
}

// covers: REQ-094
#[test]
fn what_vast_billed_is_shown_next_to_the_estimate() {
    let world = world();
    let monitor = TestMonitor::default();
    world
        .run(&monitor, |_| {
            // The first instance of the fake cloud has number 1.
            world.cloud.bill(1, 0.31);
            Ok(())
        })
        .unwrap();
    let entry = world.ledger.entries().unwrap().remove(0);
    assert_eq!(entry.billed, Some(0.31));
    assert!(entry.estimate > 0.0);
    assert!(
        monitor
            .logs()
            .iter()
            .any(|l| l.contains("billed by Vast.ai 0.31 USD"))
    );
}

// covers: REQ-092
#[test]
fn the_rental_is_on_disk_while_the_machine_exists() {
    let world = world();
    world
        .run(&TestMonitor::default(), |_| {
            let record = Record::load(&world.folder())?;
            assert_eq!(record.instance, Some(1));
            assert_eq!(world.cloud.running()[0].label, record.label());
            assert!(!record.uploaded && !record.finished);
            Ok(())
        })
        .unwrap();
}

// covers: REQ-092, REQ-014
#[test]
fn a_resumed_rental_destroys_the_machine_only_when_nothing_can_be_lost() {
    // The connection fails: the machine may hold the results, so it stays.
    let broken = world();
    let record = broken.left_behind(true);
    let result: Result<()> =
        broken
            .rental()
            .resume(record, &broken.folder(), &TestMonitor::default(), |_| {
                Err(failed("connection reset"))
            });
    let error = result.unwrap_err().to_string();
    assert!(error.contains("still rented"), "{error}");
    assert_eq!(broken.cloud.running().len(), 1);
    assert!(Record::load(&broken.folder()).is_ok());
    assert_eq!(broken.spent(), None);

    // Success: destroyed and settled.
    let good = world();
    let record = good.left_behind(true);
    good.rental()
        .resume(record, &good.folder(), &TestMonitor::default(), |_| Ok(()))
        .unwrap();
    assert!(good.cloud.running().is_empty());
    assert!(good.spent().is_some());

    // The owner presses Stop and destroy.
    let cancelled = world();
    let record = cancelled.left_behind(true);
    let result =
        cancelled
            .rental()
            .resume(record, &cancelled.folder(), &TestMonitor::default(), |_| {
                Err::<(), _>(Error::Cancelled)
            });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(cancelled.cloud.running().is_empty());

    // Past the time limit there is nothing to wait for.
    let late = world();
    let record = late.left_behind(true);
    late.system.advance(7 * 3600);
    let result = late
        .rental()
        .resume(record, &late.folder(), &TestMonitor::default(), |session| {
            session.check()
        });
    assert!(result.is_err());
    assert!(late.cloud.running().is_empty());
}

// covers: REQ-090, REQ-092
#[test]
fn the_machine_is_kept_after_success_only_if_the_owner_chose_so() {
    let world = world();
    let record = world.left_behind(false);
    let monitor = TestMonitor::default();
    world
        .rental()
        .resume(record, &world.folder(), &monitor, |_| Ok(()))
        .unwrap();
    assert_eq!(world.cloud.running().len(), 1);
    assert!(Record::load(&world.folder()).unwrap().finished);
    assert!(monitor.logs().iter().any(|l| l.contains("kept")));
}

// covers: REQ-012
#[test]
fn the_instance_is_destroyed_after_error_cancel_and_panic() {
    let failing = world();
    let result: Result<()> = failing.run(&TestMonitor::default(), |_| Err(failed("boom")));
    assert!(result.unwrap_err().to_string().contains("boom"));
    assert!(failing.cloud.running().is_empty());

    let cancelled = world();
    let monitor = TestMonitor::default();
    let result = cancelled.run(&monitor, |session| {
        monitor.cancel();
        session.check()
    });
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(cancelled.cloud.running().is_empty());

    let panicking = world();
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _: Result<()> =
            panicking.run(&TestMonitor::default(), |_| panic!("expected in this test"));
    }));
    assert!(outcome.is_err());
    assert!(panicking.cloud.running().is_empty());
}

// covers: REQ-011, REQ-013
#[test]
fn a_run_stops_at_the_time_limit() {
    let world = world();
    let result = world.run(&TestMonitor::default(), |session| {
        world.system.advance(6 * 3600);
        session.check()
    });
    assert!(result.unwrap_err().to_string().contains("maximum run time"));
    assert!(world.cloud.running().is_empty());
    // The same limit is given to the timer on the instance.
    assert!(world.cloud.last_onstart().contains("sleep 21600;"));
}

// covers: REQ-012, REQ-014
#[test]
fn a_destroy_that_cannot_be_confirmed_is_reported_and_stays_on_the_list() {
    let world = world();
    world.cloud.refuse_destroy(true);
    let result = world.run(&TestMonitor::default(), |_| Ok(()));
    assert!(
        result
            .unwrap_err()
            .to_string()
            .contains("COULD NOT CONFIRM")
    );
    assert_eq!(world.spent(), None);
    let left = ours(&world.cloud).unwrap();
    assert_eq!(left.len(), 1);
    assert!(Record::load(&world.folder()).is_ok());
    world.cloud.refuse_destroy(false);
    destroy_and_confirm(&world.cloud, left[0].id, timing()).unwrap();
    assert!(ours(&world.cloud).unwrap().is_empty());
}

// covers: REQ-014
#[test]
fn other_instances_of_the_account_are_not_offered_for_destruction() {
    let world = world();
    world.cloud.add_instance("my own server");
    world.cloud.add_instance("voice-podcast-old-job");
    let left = ours(&world.cloud).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].label, "voice-podcast-old-job");
}

// covers: REQ-012
#[test]
fn a_lost_answer_to_create_leaves_nothing_behind() {
    let world = world();
    world.cloud.lose_create_answer();
    assert!(world.run(&TestMonitor::default(), |_| Ok(())).is_err());
    assert!(world.cloud.running().is_empty());
    assert_eq!(world.spent(), Some(0.0));
}

#[test]
fn a_machine_that_never_starts_is_destroyed() {
    let world = world();
    world.cloud.never_ready(&world.system);
    let error = world.run(&TestMonitor::default(), |_| Ok(())).unwrap_err();
    assert!(error.to_string().contains("did not start"));
    assert!(world.cloud.running().is_empty());
}

// covers: REQ-027, REQ-013, REQ-002
#[test]
fn the_start_script_has_the_one_off_key_and_the_timer() {
    let script = onstart("ssh-ed25519 AAAAC3Nza+/x= voice-podcast", 3600).unwrap();
    assert!(script.contains("authorized_keys"));
    assert!(script.contains("sleep 3600;"));
    // The timer uses the key of the instance, never the account key.
    assert!(script.contains("CONTAINER_API_KEY"));
    for bad in ["ssh-ed25519 x'; rm -rf /", "not a key", "ssh-rsa $(x)"] {
        assert!(onstart(bad, 1).is_err(), "{bad}");
    }
    assert!(IMAGE.contains("@sha256:"));
}

// covers: REQ-013, REQ-002
#[cfg(unix)]
#[test]
fn the_start_script_of_the_instance_is_valid_shell_without_our_key() {
    let script = onstart("ssh-ed25519 AAAAC3Nza+/= voice-podcast", 21_600).unwrap();
    let check = std::process::Command::new("sh")
        .args(["-n", "-c", &script])
        .status()
        .unwrap();
    assert!(check.success(), "{script}");
    assert!(script.contains("sleep 21600") && script.contains("CONTAINER_API_KEY"));
    assert!(onstart("ssh-ed25519 AAA'; rm -rf / #", 1).is_err());
    assert!(onstart("not a key", 1).is_err());
}

/// A job that finishes on the machine, after which `then` fails to bring it home.
fn fails_after_the_job(
    world: &World,
    monitor: &TestMonitor,
    then: impl FnOnce() -> Error,
) -> Error {
    let bundle = world.tmp.path().join("bundle");
    std::fs::create_dir_all(&bundle).unwrap();
    std::fs::write(bundle.join("job.json"), r#"{"mode":"render","lines":[]}"#).unwrap();
    world
        .run(monitor, |session| {
            session.start(&bundle)?;
            session.follow()?;
            Err::<(), _>(then())
        })
        .unwrap_err()
}

// covers: REQ-092, REQ-014
#[test]
fn results_that_could_not_be_downloaded_keep_the_machine_until_the_owner_decides() {
    let world = world();
    let error = fails_after_the_job(&world, &TestMonitor::default(), || {
        failed("connection reset")
    })
    .to_string();
    assert!(error.contains("connection reset"), "{error}");
    // The owner is told that it bills, and for how long at most.
    assert!(error.contains("keeps billing at 0.50 USD"), "{error}");
    assert!(error.contains("360 more minutes at most"), "{error}");
    assert_eq!(world.cloud.running().len(), 1);
    assert_eq!(world.spent(), None);
    let record = Record::load(&world.folder()).unwrap();
    assert!(record.uploaded && !record.finished);
    // Trying again succeeds, and then it is destroyed.
    world
        .rental()
        .resume(
            record,
            &world.folder(),
            &TestMonitor::default(),
            |session| session.follow().map(|_| ()),
        )
        .unwrap();
    assert!(world.cloud.running().is_empty());
    assert!(world.spent().is_some());
}

// covers: REQ-012, REQ-013
#[test]
fn stopping_the_job_or_the_time_limit_still_destroys_a_machine_with_results() {
    let stopped = world();
    let error = fails_after_the_job(&stopped, &TestMonitor::default(), || Error::Cancelled);
    assert!(matches!(error, Error::Cancelled));
    assert!(stopped.cloud.running().is_empty());

    let late = world();
    fails_after_the_job(&late, &TestMonitor::default(), || {
        late.system.advance(7 * 3600);
        failed("connection reset")
    });
    assert!(late.cloud.running().is_empty());
}
