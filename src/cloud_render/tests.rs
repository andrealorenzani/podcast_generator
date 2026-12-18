// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::cost::{Ledger, Limits, Purpose, QuoteBook, QuoteRequest, RentalInput};
use crate::generation::{plan, render_pending};
use crate::rental::Timing;
use crate::store::{DataDir, read_json};
use crate::testkit::{
    FakeCloud, FakeEngines, FakeShells, FakeSystem, RemoteBehaviour, TestMonitor, offer,
    sample_voice,
};
use crate::text::Language;
use crate::text::split::Segment;

struct World {
    _tmp: tempfile::TempDir,
    data: DataDir,
    cloud: FakeCloud,
    shells: FakeShells,
    system: FakeSystem,
    voices: Vec<ResolvedVoice>,
}

fn world() -> World {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let trained = sample_voice(&data, "Andrea");
    let reference = tmp.path().join("ref.wav");
    fs::write(&reference, b"reference").unwrap();
    let voices = vec![
        ResolvedVoice {
            actor_id: Uuid::new_v4(),
            name: "Andrea".into(),
            fingerprint: "a".into(),
            styles: None,
            spec: VoiceSpec::Trained {
                model_dir: crate::voices::model_dir(&data, trained.id),
                speaker: "owner".into(),
            },
        },
        ResolvedVoice {
            actor_id: Uuid::new_v4(),
            name: "Beatrice".into(),
            fingerprint: "b".into(),
            styles: None,
            spec: VoiceSpec::Cloned {
                model: "base".into(),
                reference,
                reference_text: "hello".into(),
            },
        },
    ];
    World {
        shells: FakeShells::new(&tmp.path().join("remote")),
        cloud: FakeCloud::default(),
        system: FakeSystem::default(),
        voices,
        data,
        _tmp: tmp,
    }
}

fn segments() -> Vec<Segment> {
    ["Andrea", "Beatrice", "Andrea"]
        .iter()
        .enumerate()
        .map(|(i, actor)| Segment {
            actor: actor.to_string(),
            text: format!("This is sentence number {i} of the show."),
            pause_ms: 100,
            turn_start: None,
            emotion: None,
        })
        .collect()
}

impl World {
    fn folder(&self) -> std::path::PathBuf {
        self.data.root().join("episode")
    }

    fn manifest(&self) -> Manifest {
        let previous = Manifest::load(&self.folder()).unwrap();
        plan(
            &segments(),
            &self.voices,
            Language::En,
            previous.as_ref(),
            &self.folder(),
        )
        .unwrap()
    }

    fn render(&self, manifest: &mut Manifest, monitor: &TestMonitor) -> Result<String> {
        let ledger = Ledger::new(self.data.ledger_file());
        let limits = Limits::default();
        let quote = QuoteBook::default().issue(
            QuoteRequest {
                purpose: Purpose::Render {
                    episode: Uuid::new_v4(),
                },
                offer: offer(10, 0.3),
                rental: RentalInput::default().resolve(needs(ModelSize::Large), &limits)?,
                estimated_hours: 0.5,
                model_gb: model_gb(ModelSize::Large),
                limits,
                model_size: ModelSize::Large,
                training: None,
                notices: vec![],
            },
            0,
        )?;
        CloudRender {
            rental: Rental {
                api: &self.cloud,
                shells: &self.shells,
                ledger: &ledger,
                system: &self.system,
                timing: Timing {
                    poll: std::time::Duration::ZERO,
                    destroy_attempts: 2,
                },
            },
            episode_id: Uuid::new_v4(),
            episode: &self.folder(),
            work: &self.data.root().join("work"),
            title: "Show",
        }
        .run(&quote, manifest, &self.voices, Uuid::new_v4(), monitor)
    }
}

// covers: REQ-081, REQ-039, REQ-012
#[test]
fn voices_and_text_go_up_audio_comes_down_and_the_machine_is_destroyed() {
    let world = world();
    let mut manifest = world.manifest();
    let message = world
        .render(&mut manifest, &TestMonitor::default())
        .unwrap();
    assert!(message.contains("3 lines"), "{message}");
    assert!(world.cloud.running().is_empty());
    assert_eq!(manifest.done_by(Origin::Cloud), 3);
    assert!(world.folder().join("out/episode.mp3").is_file());
    let uploaded = world.shells.uploaded_files();
    assert!(uploaded.contains(&"voices/0/checkpoint/model.safetensors".to_string()));
    assert!(uploaded.contains(&"voices/1/reference.wav".to_string()));
    // Nothing for training goes up.
    assert!(
        !uploaded
            .iter()
            .any(|f| f.ends_with("train_raw.jsonl") || f.starts_with("clips/"))
    );
    let job: Value = world.shells.uploaded_json("job.json");
    assert_eq!(job["mode"], "render");
    // Nothing is left to rent.
    assert!(
        world
            .render(&mut manifest, &TestMonitor::default())
            .is_err()
    );
}

// covers: REQ-082, REQ-083
#[test]
fn only_the_missing_lines_are_sent_and_mixing_is_warned() {
    let world = world();
    let mut manifest = world.manifest();
    // The laptop made one line and then stopped.
    let engines = FakeEngines::failing_after(1);
    let monitor = TestMonitor::default();
    assert!(
        render_pending(
            &mut manifest,
            &world.folder(),
            &world.voices,
            &engines,
            &monitor
        )
        .is_err()
    );
    assert_eq!(manifest.pending(), 2);
    let mut resumed = world.manifest();
    world.render(&mut resumed, &monitor).unwrap();
    let job: Value = world.shells.uploaded_json("job.json");
    assert_eq!(job["lines"].as_array().unwrap().len(), 2);
    assert_eq!(
        (
            resumed.done_by(Origin::Local),
            resumed.done_by(Origin::Cloud)
        ),
        (1, 2)
    );
    assert!(monitor.logs().iter().any(|l| l == MIXED_WARNING));
}

// covers: REQ-081, REQ-012
#[test]
fn missing_clips_are_an_error_and_the_machine_is_still_destroyed() {
    let world = world();
    world.shells.set(RemoteBehaviour {
        skip_clips: 1,
        ..Default::default()
    });
    let mut manifest = world.manifest();
    let error = world
        .render(&mut manifest, &TestMonitor::default())
        .unwrap_err();
    assert!(error.to_string().contains("only 2 of 3"), "{error}");
    assert_eq!(manifest.pending(), 1);
    assert!(world.cloud.running().is_empty());
}

#[test]
fn an_undesigned_voice_cannot_be_sent() {
    let mut world = world();
    world.voices[1].spec = VoiceSpec::Design {
        description: "x".into(),
    };
    let manifest = world.manifest();
    let error = build_bundle(&manifest, &world.voices, &world.data.root().join("b")).unwrap_err();
    assert!(error.to_string().contains("Preview"));
    assert!(read_json::<Value>(&world.data.root().join("b/job.json")).is_err());
}

// covers: REQ-144, REQ-039
#[test]
fn tagged_lines_carry_their_emotion_and_style_clip_to_the_rented_machine() {
    let mut world = world();
    let clip = world.data.root().join("cheerful.wav");
    fs::write(&clip, b"a cheerful clip").unwrap();
    let info = crate::voices::ClipInfo {
        language: Language::En,
        style: "cheerful".into(),
        file: "references/en/cheerful.wav".into(),
        text: "What a lovely day.".into(),
        seconds: 6.0,
        take: "t1".into(),
    };
    world.voices[0].styles = Some(crate::voices::StyleSet {
        model: "base-model".into(),
        clips: vec![(info, clip)],
    });
    let mut segments = segments();
    for segment in &mut segments {
        segment.emotion = Some("cheerful".into());
    }
    segments.push(Segment {
        emotion: None,
        text: "A plain line, with no tag at all.".into(),
        ..segments[0].clone()
    });
    let manifest = plan(
        &segments,
        &world.voices,
        Language::En,
        None,
        &world.data.root().join("episode"),
    )
    .unwrap();
    let bundle = world.data.root().join("bundle");
    build_bundle(&manifest, &world.voices, &bundle).unwrap();
    let job: Value = read_json(&bundle.join("job.json")).unwrap();
    let lines = job["lines"].as_array().unwrap();
    // Andrea's tagged line has the clip, Beatrice (cloned, no clips) only the name.
    assert_eq!(lines[0]["emotion"], "cheerful");
    assert_eq!(lines[0]["reference"], "voices/0/references/en/cheerful.wav");
    assert_eq!(lines[0]["reference_text"], "What a lovely day.");
    assert_eq!(lines[0]["reference_model"], "base-model");
    assert!(bundle.join("voices/0/references/en/cheerful.wav").is_file());
    assert_eq!(lines[1]["emotion"], "cheerful");
    assert!(lines[1].get("reference").is_none());
    assert!(lines[3].get("emotion").is_none());
}

// covers: REQ-084, REQ-095
#[test]
fn the_estimate_grows_with_the_audio_and_depends_on_the_model() {
    let hour = estimated_hours(3600.0, ModelSize::Large);
    assert!(hour > estimated_hours(60.0, ModelSize::Large));
    assert!(estimated_hours(3600.0, ModelSize::Small) < hour);
    assert!(gpu_ram_gb(ModelSize::Large) > gpu_ram_gb(ModelSize::Small));
    // The memory the model needs cannot be lowered by the owner.
    let too_small = RentalInput {
        min_gpu_ram_gb: Some(gpu_ram_gb(ModelSize::Large) - 1),
        ..Default::default()
    };
    assert!(
        too_small
            .resolve(needs(ModelSize::Large), &Limits::default())
            .is_err()
    );
}
