// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::cost::{Limits, Needs, Purpose, QuoteBook, QuoteRequest, RentalInput};
use crate::settings::ModelSize;
use crate::testkit::{FakeCloud, FakeShells, FakeSystem, RemoteBehaviour, TestMonitor, offer};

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
    fn left_behind(&self) -> Record {
        let job = Uuid::new_v4();
        let mut record = Record {
            job,
            instance: None,
            price_per_hour: 0.5,
            started: self.system.now(),
            max_hours: 6.0,
            estimate: 1.0,
            window_hours: 3.0,
            ready_at: None,
            uploaded: true,
            finished: false,
            task: task(),
            provider: Default::default(),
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
    let record = broken.left_behind();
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
    let record = good.left_behind();
    good.rental()
        .resume(record, &good.folder(), &TestMonitor::default(), |_| Ok(()))
        .unwrap();
    assert!(good.cloud.running().is_empty());
    assert!(good.spent().is_some());

    // The owner presses Stop and destroy.
    let cancelled = world();
    let record = cancelled.left_behind();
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
    let record = late.left_behind();
    late.system.advance(7 * 3600);
    let result = late
        .rental()
        .resume(record, &late.folder(), &TestMonitor::default(), |session| {
            session.check()
        });
    assert!(result.is_err());
    assert!(late.cloud.running().is_empty());
}

// covers: REQ-090, REQ-103, REQ-102, REQ-081
#[test]
fn machine_destroyed_after_verified_download() {
    let world = world();
    let bundle = world.bundle();
    let here = world.tmp.path().join("here");
    world
        .run(&TestMonitor::default(), |session| {
            session.start(&bundle)?;
            session.follow()?;
            session.download("/workspace/job/out", &here)?;
            // Still there while the files were being checked.
            assert_eq!(world.cloud.running().len(), 1);
            Ok(())
        })
        .unwrap();
    assert!(here.join("status.json").is_file());
    assert!(world.cloud.running().is_empty());
    assert!(Record::load(&world.folder()).is_err());
    assert!(!world.ledger.entries().unwrap()[0].lost);
}

// covers: REQ-012, REQ-103, REQ-102, REQ-104
#[test]
fn machine_kept_when_download_check_fails_until_window() {
    let world = world();
    world.shells.set(RemoteBehaviour {
        damaged_downloads: usize::MAX,
        ..Default::default()
    });
    let bundle = world.bundle();
    let here = world.tmp.path().join("here");
    let download = |session: &Session| {
        session.follow()?;
        session.download("/workspace/job/out", &here)
    };
    let error = world
        .run(&TestMonitor::default(), |session| {
            session.start(&bundle)?;
            download(session)
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("still rented"), "{error}");
    assert!(error.contains("180 more minutes at most"), "{error}");
    assert_eq!(world.cloud.running().len(), 1);
    // Trying again within the wait changes nothing.
    world.system.advance(3600);
    let record = Record::load(&world.folder()).unwrap();
    let error = world
        .rental()
        .resume(record, &world.folder(), &TestMonitor::default(), download)
        .unwrap_err()
        .to_string();
    assert!(error.contains("120 more minutes at most"), "{error}");
    assert_eq!(world.cloud.running().len(), 1);
    // Once the wait is over the machine goes, and the owner is told.
    world.system.advance(2 * 3600 + 1);
    let record = Record::load(&world.folder()).unwrap();
    let error = world
        .rental()
        .resume(record, &world.folder(), &TestMonitor::default(), download)
        .unwrap_err()
        .to_string();
    assert!(error.contains("results are lost"), "{error}");
    assert!(world.cloud.running().is_empty());
    assert!(world.ledger.entries().unwrap()[0].lost);
}

// covers: REQ-104, REQ-106
#[test]
fn download_cut_at_window_end_is_reported() {
    let world = world();
    let error = fails_after_the_job(&world, &TestMonitor::default(), || {
        world.system.advance(4 * 3600);
        failed("connection reset")
    })
    .to_string();
    assert!(error.contains("connection reset"), "{error}");
    assert!(error.contains("download stopped"), "{error}");
    assert!(world.cloud.running().is_empty());
    let entry = world.ledger.entries().unwrap().remove(0);
    assert!(entry.lost);
    // Three hours of waiting at 0.5 USD: nothing is paid after the machine ended.
    assert!(
        (entry.spent.unwrap() - 1.5).abs() < 0.01,
        "{:?}",
        entry.spent
    );
}

// covers: REQ-104, REQ-092
#[test]
fn the_wait_counts_from_when_the_job_ended_not_from_when_it_is_seen() {
    let world = world();
    // The laptop was off for the first hour and a half after the job ended.
    world.shells.set(RemoteBehaviour {
        ready_age: 5400,
        ..Default::default()
    });
    world.system.advance(10);
    let mut record = world.left_behind();
    record.started -= 2 * 3600;
    record.save(&world.folder()).unwrap();
    world.shells.finish_status();
    let error = world
        .rental()
        .resume(
            record,
            &world.folder(),
            &TestMonitor::default(),
            |session| {
                session.follow()?;
                Err::<(), _>(failed("connection reset"))
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("90 more minutes at most"), "{error}");
    let record = Record::load(&world.folder()).unwrap();
    assert_eq!(record.deadline(), world.system.now() + 5400);
    // The whole wait is given even when it ends after the time limit.
    let mut near = record.clone();
    near.max_hours = 2.5;
    assert_eq!(near.deadline(), world.system.now() + 5400);
    assert!(near.deadline() > near.started + 9000);
}

// covers: REQ-104, REQ-012, REQ-092
#[test]
fn a_finished_machine_waits_the_whole_time_beyond_the_time_limit() {
    let world = world();
    // The job ended just before the six hours; the app is opened an hour later.
    world.shells.set(RemoteBehaviour {
        ready_age: 3600,
        ..Default::default()
    });
    let record = world.left_behind();
    world.system.advance(7 * 3600);
    // Not yet heard from: it cannot be given up.
    let error = world
        .rental()
        .resume(record, &world.folder(), &TestMonitor::default(), |_| {
            Err::<(), _>(failed("connection reset"))
        })
        .unwrap_err()
        .to_string();
    assert!(error.contains("120 more minutes at most"), "{error}");
    assert_eq!(world.cloud.running().len(), 1);
    // Heard from: two of the three hours are left, though the time limit has passed.
    world.shells.finish_status();
    let record = Record::load(&world.folder()).unwrap();
    let error = world
        .rental()
        .resume(
            record,
            &world.folder(),
            &TestMonitor::default(),
            |session| {
                session.follow()?;
                session.check()?;
                Err::<(), _>(failed("connection reset"))
            },
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("120 more minutes at most"), "{error}");
    assert_eq!(world.cloud.running().len(), 1);
    // And it can still be downloaded.
    let record = Record::load(&world.folder()).unwrap();
    world
        .rental()
        .resume(record, &world.folder(), &TestMonitor::default(), |_| Ok(()))
        .unwrap();
    assert!(world.cloud.running().is_empty());
    // Paid up to now, beyond the time limit.
    assert!((world.spent().unwrap() - 3.5).abs() < 0.01);
}

// covers: REQ-011, REQ-013
#[test]
fn a_job_still_running_at_the_time_limit_is_stopped() {
    let world = world();
    world.shells.set(RemoteBehaviour {
        stall: true,
        ..Default::default()
    });
    let bundle = world.bundle();
    let error = world
        .run(&TestMonitor::default(), |session| {
            session.start(&bundle)?;
            world.system.advance(6 * 3600);
            session.follow().map(|_| ())
        })
        .unwrap_err();
    assert!(error.to_string().contains("maximum run time"), "{error}");
    assert!(world.cloud.running().is_empty());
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
    assert!(world.cloud.last_onstart().contains("+ 21600))"));
    // And the wait for the download, three hours unless the owner says otherwise.
    assert!(world.cloud.last_onstart().contains("ready + 10800"));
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
    let script = onstart(
        crate::providers::ProviderKind::Vast,
        "ssh-ed25519 AAAAC3Nza+/x= voice-podcast",
        3600,
        7200,
    )
    .unwrap();
    assert!(script.contains("authorized_keys"));
    assert!(script.contains("+ 3600))") && script.contains("ready + 7200"));
    // The timer uses the key of the instance, never the account key.
    assert!(script.contains("CONTAINER_API_KEY"));
    for bad in ["ssh-ed25519 x'; rm -rf /", "not a key", "ssh-rsa $(x)"] {
        assert!(
            onstart(crate::providers::ProviderKind::Vast, bad, 1, 1).is_err(),
            "{bad}"
        );
    }
    assert!(IMAGE.contains("@sha256:"));
}

// covers: REQ-013, REQ-002
#[cfg(unix)]
#[test]
fn the_start_script_of_the_instance_is_valid_shell_without_our_key() {
    let script = onstart(
        crate::providers::ProviderKind::Vast,
        "ssh-ed25519 AAAAC3Nza+/= voice-podcast",
        21_600,
        10_800,
    )
    .unwrap();
    let check = std::process::Command::new("sh")
        .args(["-n", "-c", &script])
        .status()
        .unwrap();
    assert!(check.success(), "{script}");
    assert!(script.contains("+ 21600))") && script.contains("CONTAINER_API_KEY"));
    assert!(
        onstart(
            crate::providers::ProviderKind::Vast,
            "ssh-ed25519 AAA'; rm -rf / #",
            1,
            1
        )
        .is_err()
    );
    assert!(onstart(crate::providers::ProviderKind::Vast, "not a key", 1, 1).is_err());
}

/// Runs the timer of the instance with a clock that only `sleep` moves, from second
/// 1000. When the clock reaches `ready.0`, the file of the job gets `ready.1`.
/// Returns the time at which the instance asked to be destroyed.
#[cfg(unix)]
fn timer_destroys_at(max: u64, wait: u64, ready: Option<(u64, &str)>) -> u64 {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    std::fs::write(dir.join("clock"), "1000").unwrap();
    for (name, body) in [
        ("date", "cat \"$T/clock\""),
        (
            "sleep",
            "n=$(($(cat \"$T/clock\") + $1)); echo $n > \"$T/clock\"\n\
             if [ $n -ge \"$READY_AT\" ]; then printf %s \"$READY_TEXT\" > \"$T/ready\"; fi\n\
             if [ $n -gt 100000 ]; then kill $PPID; fi",
        ),
        // The call to Vast.ai; the timer is stopped once it is made.
        (
            "python3",
            "echo \"$2\" > \"$T/call\"; cp \"$T/clock\" \"$T/destroyed\"; kill $PPID",
        ),
    ] {
        let path = dir.join(name);
        std::fs::write(&path, format!("#!/bin/sh\nPATH=/usr/bin:/bin\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o700)).unwrap();
    }
    let script = timer_script(max, wait, &dir.join("ready").to_string_lossy());
    let (at, text) = ready.unwrap_or((1_000_000_000, ""));
    std::process::Command::new("/bin/sh")
        .args(["-c", &script])
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("T", dir)
        .env("READY_AT", at.to_string())
        .env("READY_TEXT", text)
        .status()
        .unwrap();
    let call = std::fs::read_to_string(dir.join("call")).unwrap();
    assert!(call.contains("method=\"DELETE\"") && call.contains("CONTAINER_API_KEY"));
    std::fs::read_to_string(dir.join("destroyed"))
        .unwrap()
        .trim()
        .parse()
        .unwrap()
}

// covers: REQ-102, REQ-104, REQ-013, REQ-012
#[cfg(unix)]
#[test]
fn window_end_destroys_unattended_result() {
    // Nobody downloads: the machine goes when the wait after the job is over.
    let at = timer_destroys_at(3600, 600, Some((1300, "1300")));
    assert!((1900..=1930).contains(&at), "{at}");
    // The job never ends: the time limit.
    let at = timer_destroys_at(3600, 600, None);
    assert!((4600..=4630).contains(&at), "{at}");
    // The job ends close to the time limit: the whole wait is still given.
    let at = timer_destroys_at(3600, 600, Some((4300, "4300")));
    assert!((4900..=4930).contains(&at), "{at}");
    // Even when it ends between the last look and the limit.
    let at = timer_destroys_at(3600, 600, Some((4600, "4595")));
    assert!((5195..=5230).contains(&at), "{at}");
    // A file that does not hold a time changes nothing.
    let at = timer_destroys_at(900, 60, Some((1030, "soon")));
    assert!((1900..=1930).contains(&at), "{at}");
}

impl World {
    /// A job ready to be uploaded.
    fn bundle(&self) -> std::path::PathBuf {
        let bundle = self.tmp.path().join("bundle");
        std::fs::create_dir_all(&bundle).unwrap();
        std::fs::write(bundle.join("job.json"), r#"{"mode":"render","lines":[]}"#).unwrap();
        bundle
    }
}

/// A job that finishes on the machine, after which `then` fails to bring it home.
fn fails_after_the_job(
    world: &World,
    monitor: &TestMonitor,
    then: impl FnOnce() -> Error,
) -> Error {
    let bundle = world.bundle();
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
    // The default wait for the download.
    assert!(error.contains("180 more minutes at most"), "{error}");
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
