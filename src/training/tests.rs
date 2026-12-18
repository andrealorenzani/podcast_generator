// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use std::collections::HashSet;

use serde_json::json;

use super::*;
use crate::cost::{Ledger, Limits, Purpose, QuoteBook, QuoteRequest};
use crate::rental::Timing;
use crate::testkit::{
    FakeCloud, FakeEngines, FakeShells, FakeSystem, RemoteBehaviour, TestMonitor, offer, ready_set,
    recorded_set,
};

const ITALIAN: [Language; 1] = [Language::It];

fn italian(trial: bool) -> TrainingInput {
    TrainingInput {
        trial,
        languages: Some(ITALIAN.to_vec()),
        ..Default::default()
    }
}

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
        let limits = Limits::default();
        let (plan, model_size, rental) = italian(trial).resolve(ModelSize::Large, &limits)?;
        let quote = QuoteBook::default().issue(
            QuoteRequest {
                purpose: Purpose::Training { voice, trial },
                offer: offer(10, 0.4),
                rental,
                estimated_hours: 1.0,
                model_gb: 10.0,
                limits,
                model_size,
                training: Some(plan),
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
        .run(&quote, voice, Uuid::new_v4(), monitor)
        .map(|done| done.message)
    }
}

// covers: REQ-026, REQ-024, REQ-088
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
    let report = check(&world.data, set.id, &ITALIAN).unwrap();
    assert_eq!(report.clips, 3);
    assert!(
        report
            .problems
            .iter()
            .any(|p| p.contains("it-0100") && p.contains("short"))
    );
    assert!(!report.readiness.passed);
    // Neither a trial nor a full training uploads or rents anything yet.
    for trial in [true, false] {
        let error = world
            .train(set.id, trial, &TestMonitor::default())
            .unwrap_err();
        assert!(error.to_string().contains("not complete"), "{error}");
    }
    assert_eq!(world.cloud.created(), 0);
    assert!(world.shells.uploaded_files().is_empty());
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
        check(&world.data, set.id, &ITALIAN)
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
        style: "neutral".into(),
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

// covers: REQ-024, REQ-029, REQ-030, REQ-086, REQ-089, REQ-090
#[test]
fn the_bundle_has_every_clip_with_transcript_and_style_and_the_chosen_settings() {
    let world = world();
    let set = recorded_set(&world.data, 24);
    let folder = world.data.root().join("bundle");
    let input = TrainingInput {
        detail: Some(Detail::Detailed),
        checkpoints: Some(3),
        batch_size: Some(4),
        ..italian(false)
    };
    let (plan, _, _) = input.resolve(ModelSize::Large, &Limits::default()).unwrap();
    let bundle = build_bundle(&world.data, &set, &plan, ModelSize::Small, &folder).unwrap();
    assert!(!bundle.reference_text.is_empty());
    assert!((bundle.audio_hours - 24.0 * 5.0 / 3600.0).abs() < 1e-6);
    let train = fs::read_to_string(folder.join("train_raw.jsonl")).unwrap();
    let held = fs::read_to_string(folder.join("holdout.jsonl")).unwrap();
    assert_eq!((train.lines().count(), held.lines().count()), (23, 1));
    for line in train.lines() {
        let entry: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(entry["ref_audio"], "ref.wav");
        assert_eq!(entry["style"], "neutral");
        assert!(!entry["text"].as_str().unwrap().is_empty());
        let audio = read_wav(&folder.join(entry["audio"].as_str().unwrap())).unwrap();
        assert_eq!(audio.rate, MODEL_SAMPLE_RATE);
    }
    let job: serde_json::Value = read_json(&folder.join("job.json")).unwrap();
    assert_eq!(job["base_model"], "Qwen/Qwen3-TTS-12Hz-0.6B-Base");
    assert_eq!(
        (&job["epochs"], &job["keep_checkpoints"], &job["batch_size"]),
        (&json!(10), &json!(3), &json!(4))
    );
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
    // A trial takes a handful of clips only.
    let (trial, _, _) = italian(true)
        .resolve(ModelSize::Large, &Limits::default())
        .unwrap();
    let small = world.data.root().join("trial");
    build_bundle(&world.data, &set, &trial, ModelSize::Large, &small).unwrap();
    let lines = fs::read_to_string(small.join("train_raw.jsonl")).unwrap();
    assert_eq!(lines.lines().count(), 11);
}

// covers: REQ-037, REQ-029, REQ-027, REQ-032, REQ-034, REQ-036, REQ-012, REQ-089
#[test]
fn trial_then_full_training_then_choice() {
    let world = world();
    let set = ready_set(&world.data);
    let monitor = TestMonitor::default();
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
    assert!(
        monitor
            .logs()
            .iter()
            .any(|l| l.contains("checksums verified"))
    );
    // Every clip went up.
    let clips = world
        .shells
        .uploaded_files()
        .iter()
        .filter(|f| f.starts_with("clips/"))
        .count();
    assert_eq!(clips, 122);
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
    // covers: REQ-144, REQ-146
    // The takes are 14.9 s long, more than a reference clip may be: no clip, so tagged lines
    // use the default reference; the note is written all the same.
    let styles = voices::style_set(&world.data, voice.id, &voice);
    assert!(styles.clips.is_empty());
    assert!(voice.files.iter().any(|f| f.path == "how-to-load.txt"));
    assert!(load_candidates(&world.data, set.id).is_err());
    // The recordings are still there for a future training.
    assert_eq!(
        recording::latest_takes(&world.data, set.id, Language::It)
            .unwrap()
            .len(),
        122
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
    ];
    let world = world();
    let set = ready_set(&world.data);
    for behaviour in broken {
        world.shells.set(behaviour);
        assert!(world.train(set.id, true, &TestMonitor::default()).is_err());
        assert!(world.cloud.running().is_empty());
    }
    assert_eq!(world.cloud.created(), 2);
    assert_eq!(world.cloud.destroyed(), 2);
    assert!(
        !recording::load_set(&world.data, set.id)
            .unwrap()
            .trial_passed
    );
}

// covers: REQ-029, REQ-092
#[test]
fn a_model_that_does_not_arrive_intact_stays_on_the_rented_machine() {
    let broken = [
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
    let set = ready_set(&world.data);
    for (count, behaviour) in broken.into_iter().enumerate() {
        world.shells.set(behaviour);
        // Each kept machine holds its worst-case cost against the spending limit.
        let ledger = world.data.ledger_file();
        let _ = fs::remove_file(ledger);
        let error = world
            .train(set.id, true, &TestMonitor::default())
            .unwrap_err()
            .to_string();
        assert!(error.contains("still rented"), "{error}");
        assert_eq!(world.cloud.running().len(), count + 1);
    }
    assert_eq!(world.cloud.destroyed(), 0);
    assert!(load_candidates(&world.data, set.id).is_err());
}

#[test]
fn a_full_disk_stops_the_job_before_renting() {
    let mut world = world();
    world.system = FakeSystem::with_free_disk(1_000_000_000);
    let set = ready_set(&world.data);
    let error = world
        .train(set.id, true, &TestMonitor::default())
        .unwrap_err();
    assert!(error.to_string().contains("15 GB"));
    assert_eq!(world.cloud.created(), 0);
}

// covers: REQ-135, REQ-088
#[test]
fn training_uses_clean_copy_when_present() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path()).unwrap();
    let set = recording::create_set(&data, "Andrea", true, None, 1).unwrap();
    let sentence = recording::scripts::sentences(Language::It)[0].id.clone();
    let audio = crate::testkit::speech(5.0, 0.2, 48_000);
    let take = recording::save_take(&data, set.id, Language::It, &sentence, &audio).unwrap();
    let before = select_clips(&data, &set, &ITALIAN).unwrap();
    assert!(before.clips[0].path.ends_with(&take.file));
    let record = recording::clean_take(&data, set.id, Language::It, &take.file, None).unwrap();
    assert_eq!(
        record.file.as_deref(),
        Some(recording::clean_name(&take.file).as_str())
    );
    let after = select_clips(&data, &set, &ITALIAN).unwrap();
    assert!(
        after.clips[0]
            .path
            .to_str()
            .unwrap()
            .ends_with(".clean.wav")
    );
    // The raw take stays, and it is not counted twice.
    assert!(recording::take_path(&data, set.id, Language::It, &take).exists());
    assert_eq!(
        recording::takes(&data, set.id, Language::It).unwrap().len(),
        1
    );
    assert_eq!(after.clips.len(), 1);
}

// covers: REQ-136
#[test]
fn old_take_without_clean_record_loads() {
    let old = r#"[{"sentence":"it-0001","file":"it-0001-t1.wav","text":"Ciao","seconds":4.0,"warnings":[]}]"#;
    let takes: Vec<recording::Take> = serde_json::from_str(old).unwrap();
    assert!(takes[0].clean.is_none());
    assert_eq!(takes[0].style, recording::scripts::NEUTRAL);
}

// covers: REQ-137
#[test]
fn a_clip_trimmed_under_three_seconds_is_a_problem_not_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path()).unwrap();
    let set = recording::create_set(&data, "Andrea", true, None, 1).unwrap();
    let sentence = recording::scripts::sentences(Language::It)[0].id.clone();
    // 1.2 s of sound inside 3.2 s: the cleaned copy keeps about 1.5 s.
    let mut audio = crate::testkit::tone(1.2, 0.2, 48_000);
    audio.samples.splice(0..0, vec![0.0; 48_000]);
    audio.samples.extend(vec![0.0; 48_000]);
    let take = recording::save_take(&data, set.id, Language::It, &sentence, &audio).unwrap();
    assert!(take.usable());
    recording::clean_take(&data, set.id, Language::It, &take.file, None).unwrap();
    let selection = select_clips(&data, &set, &ITALIAN).unwrap();
    assert!(selection.clips.is_empty());
    assert!(
        selection.problems.iter().any(|p| p.contains("short")),
        "{:?}",
        selection.problems
    );
}
