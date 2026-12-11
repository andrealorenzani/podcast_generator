// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::cost::{Limits, Purpose, QuoteBook, QuoteRequest};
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
    QuoteBook::default()
        .issue(
            QuoteRequest {
                purpose: Purpose::Render {
                    episode: Uuid::new_v4(),
                },
                offer: offer(10, 0.5),
                estimated_hours: 1.0,
                limits: Limits::default(),
                model_size: ModelSize::Large,
                notices: vec![],
            },
            0,
        )
        .unwrap()
}

fn timing() -> Timing {
    Timing {
        poll: Duration::ZERO,
        destroy_attempts: 3,
    }
}

impl World {
    fn run<T>(&self, monitor: &TestMonitor, work: impl FnOnce(&Session) -> Result<T>) -> Result<T> {
        Rental {
            api: &self.cloud,
            shells: &self.shells,
            ledger: &self.ledger,
            system: &self.system,
            timing: timing(),
        }
        .run(
            &quote(),
            Uuid::new_v4(),
            &self.tmp.path().join("job"),
            40,
            monitor,
            work,
        )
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
    let left = leftovers(&world.cloud, &[]).unwrap();
    assert_eq!(left.len(), 1);
    assert!(leftovers(&world.cloud, &[left[0].id]).unwrap().is_empty());
    world.cloud.refuse_destroy(false);
    destroy_and_confirm(&world.cloud, left[0].id, timing()).unwrap();
    assert!(leftovers(&world.cloud, &[]).unwrap().is_empty());
}

// covers: REQ-014
#[test]
fn other_instances_of_the_account_are_not_offered_for_destruction() {
    let world = world();
    world.cloud.add_instance("my own server");
    world.cloud.add_instance("voice-podcast-old-job");
    let left = leftovers(&world.cloud, &[]).unwrap();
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
