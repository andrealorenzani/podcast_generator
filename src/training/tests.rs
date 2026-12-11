// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use std::collections::HashSet;

use super::*;
use crate::cost::{Ledger, Limits, Purpose, QuoteBook, QuoteRequest};
use crate::rental::Timing;
use crate::testkit::{
    FakeCloud, FakeEngines, FakeShells, FakeSystem, RemoteBehaviour, TestMonitor, offer,
    recorded_set,
};

struct World {
    _tmp: tempfile::TempDir,
    data: DataDir,
    cloud: FakeCloud,
    shells: FakeShells,
    system: FakeSystem,
    ledger: Ledger,
    engines: FakeEngines,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let ledger = Ledger::new(data.ledger_file());
    World {
        shells: FakeShells::new(&tmp.path().join("remote")),
        cloud: FakeCloud::default(),
        system: FakeSystem::default(),
        engines: FakeEngines::default(),
        data,
        ledger,
        _tmp: tmp,
    }
}

impl World {
    fn train(&self, voice: Uuid, trial: bool, monitor: &TestMonitor) -> Result<String> {
        let quote = QuoteBook::default().issue(
            QuoteRequest {
                purpose: Purpose::Training { voice, trial },
                offer: offer(10, 0.4),
                estimated_hours: estimated_hours(trial),
                limits: Limits::default(),
                model_size: ModelSize::Large,
                notices: vec![],
            },
            0,
        )?;
        TrainingRun {
            data: &self.data,
            rental: Rental {
                api: &self.cloud,
                shells: &self.shells,
                ledger: &self.ledger,
                system: &self.system,
                timing: Timing {
                    poll: std::time::Duration::ZERO,
                    destroy_attempts: 2,
                },
            },
            engines: &self.engines,
        }
        .run(&quote, voice, trial, Uuid::new_v4(), monitor)
    }
}

// covers: REQ-026, REQ-024
#[test]
fn local_problems_are_listed_before_any_rental() {
    let world = world();
    let set = recorded_set(&world.data, 3);
    recording::save_take(
        &world.data,
        set.id,
        Language::It,
        "it-0100",
        &crate::testkit::speech(1.0, 0.3, 48_000),
    )
    .unwrap();
    let report = check(&world.data, set.id).unwrap();
    assert_eq!(report.clips, 3);
    assert!(
        report
            .problems
            .iter()
            .any(|p| p.contains("it-0100") && p.contains("short"))
    );
    assert!(!report.ready_for_trial);
    let error = world
        .train(set.id, true, &TestMonitor::default())
        .unwrap_err();
    assert!(error.to_string().contains("at least 5"));
    assert_eq!(world.cloud.created(), 0);
    // A deleted file is also found.
    let take = &recording::latest_takes(&world.data, set.id, Language::It).unwrap()[0];
    fs::remove_file(recording::take_path(
        &world.data,
        set.id,
        Language::It,
        take,
    ))
    .unwrap();
    assert!(
        check(&world.data, set.id)
            .unwrap()
            .problems
            .iter()
            .any(|p| p.contains("damaged"))
    );
}

fn clip(i: usize) -> Clip {
    Clip {
        path: format!("{i}").into(),
        text: "t".into(),
        language: Language::It,
        seconds: 5.0,
    }
}

// covers: REQ-030
#[test]
fn five_percent_of_the_clips_are_held_out() {
    for (total, expected) in [(1, 0), (2, 1), (20, 1), (100, 5), (330, 17)] {
        let (train, held) = split_holdout((0..total).map(clip).collect());
        assert_eq!(held.len(), expected, "{total}");
        assert_eq!(train.len() + held.len(), total);
        let seen: HashSet<_> = train.iter().chain(&held).map(|c| c.path.clone()).collect();
        assert_eq!(seen.len(), total);
    }
}

// covers: REQ-024, REQ-029, REQ-030
#[test]
fn the_bundle_has_transcripts_at_the_model_rate_and_the_pinned_model() {
    let world = world();
    let set = recorded_set(&world.data, 24);
    let folder = world.data.root().join("bundle");
    let reference = build_bundle(&world.data, &set, false, ModelSize::Large, &folder).unwrap();
    assert!(!reference.is_empty());
    let train = fs::read_to_string(folder.join("train_raw.jsonl")).unwrap();
    let held = fs::read_to_string(folder.join("holdout.jsonl")).unwrap();
    assert_eq!((train.lines().count(), held.lines().count()), (23, 1));
    for line in train.lines() {
        let entry: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(entry["ref_audio"], "ref.wav");
        assert!(!entry["text"].as_str().unwrap().is_empty());
        let audio = read_wav(&folder.join(entry["audio"].as_str().unwrap())).unwrap();
        assert_eq!(audio.rate, MODEL_SAMPLE_RATE);
    }
    let job: serde_json::Value = read_json(&folder.join("job.json")).unwrap();
    assert_eq!(job["base_model"], "Qwen/Qwen3-TTS-12Hz-1.7B-Base");
    assert_eq!(job["test_sentences"].as_array().unwrap().len(), 4);
    for file in [
        "run.sh",
        "models.json",
        "remote/run.sh",
        "remote/train.py",
        "finetuning/sft_12hz.py",
        "finetuning/LICENSE",
    ] {
        assert!(folder.join(file).is_file(), "{file}");
    }
}

// covers: REQ-037, REQ-029, REQ-027, REQ-032, REQ-034, REQ-036, REQ-012
#[test]
fn trial_then_full_training_then_choice() {
    let world = world();
    let set = recorded_set(&world.data, 130);
    let monitor = TestMonitor::default();
    // The full run is not possible before the trial has passed.
    let early = world.train(set.id, false, &monitor).unwrap_err();
    assert!(early.to_string().contains("trial"), "{early}");
    assert_eq!(world.cloud.created(), 0);

    let message = world.train(set.id, true, &monitor).unwrap();
    assert!(message.contains("trial worked"));
    assert!(
        recording::load_set(&world.data, set.id)
            .unwrap()
            .trial_passed
    );
    // The result was loaded on the laptop.
    assert_eq!(world.engines.loads(), 1);
    assert!(load_candidates(&world.data, set.id).is_err());

    world.shells.set(RemoteBehaviour {
        checkpoints: 2,
        misreads: vec!["clips/0003.wav".into()],
        ..Default::default()
    });
    let message = world.train(set.id, false, &monitor).unwrap();
    assert!(
        message.contains("choose") && message.contains("1 recordings"),
        "{message}"
    );
    assert!(monitor.logs().iter().any(|l| l.contains("clips/0003.wav")));
    assert!(world.cloud.running().is_empty());
    let candidates = load_candidates(&world.data, set.id).unwrap();
    assert_eq!(candidates.checkpoints.len(), 2);
    assert_eq!(candidates.sentences.len(), 4);
    let name = &candidates.checkpoints[1].name;
    assert!(sample_path(&world.data, set.id, name, 0).unwrap().is_file());
    assert!(sample_path(&world.data, set.id, name, 9).is_err());
    assert!(choose(&world.data, set.id, "checkpoint-epoch-9", 1).is_err());
    let voice = choose(&world.data, set.id, name, 1).unwrap();
    assert_eq!(voice.id, set.id);
    assert_eq!(&voice.checkpoint, name);
    voices::verify(&world.data, voice.id).unwrap();
    assert!(load_candidates(&world.data, set.id).is_err());
    // The recordings are still there for a future training.
    assert_eq!(
        recording::latest_takes(&world.data, set.id, Language::It)
            .unwrap()
            .len(),
        130
    );
}

// covers: REQ-012, REQ-029
#[test]
fn every_failure_destroys_the_instance() {
    let broken = [
        RemoteBehaviour {
            fail_upload: true,
            ..Default::default()
        },
        RemoteBehaviour {
            error: Some("CUDA out of memory".into()),
            ..Default::default()
        },
        RemoteBehaviour {
            corrupt_checksum: true,
            ..Default::default()
        },
        RemoteBehaviour {
            checkpoints: 0,
            ..Default::default()
        },
        RemoteBehaviour {
            fail_download: true,
            ..Default::default()
        },
    ];
    let world = world();
    let set = recorded_set(&world.data, 6);
    for behaviour in broken {
        world.shells.set(behaviour);
        assert!(world.train(set.id, true, &TestMonitor::default()).is_err());
        assert!(world.cloud.running().is_empty());
    }
    assert_eq!(world.cloud.created(), 5);
    assert_eq!(world.cloud.destroyed(), 5);
    assert!(
        !recording::load_set(&world.data, set.id)
            .unwrap()
            .trial_passed
    );
}

#[test]
fn a_full_disk_stops_the_job_before_renting() {
    let mut world = world();
    world.system = FakeSystem::with_free_disk(1_000_000_000);
    let set = recorded_set(&world.data, 6);
    let error = world
        .train(set.id, true, &TestMonitor::default())
        .unwrap_err();
    assert!(error.to_string().contains("15 GB"));
    assert_eq!(world.cloud.created(), 0);
}
