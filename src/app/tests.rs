// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Whole flows through the application, with fakes for everything outside it.

use std::sync::Arc;

use tempfile::TempDir;
use uuid::Uuid;

use super::*;
use crate::engine::VoiceSpec;
use crate::episode::EpisodeChange;
use crate::generation::{LineState, Origin};
use crate::jobs::State;
use crate::recording::Subject;
use crate::testkit::{FakeEngines, Fakes, RemoteBehaviour, fake_parts, recorded_set};
use crate::text::Language;

fn setup() -> (TempDir, Arc<App>, Fakes) {
    setup_with(|_| {})
}

fn setup_with(change: impl FnOnce(&mut Parts)) -> (TempDir, Arc<App>, Fakes) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (mut parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    change(&mut parts);
    (tmp, App::new(data, parts).unwrap(), fakes)
}

fn described(app: &App, name: &str) -> Actor {
    app.add_actor(&ActorInput {
        name: name.into(),
        voice_id: None,
        description: Some("a calm adult".into()),
    })
    .unwrap()
}

fn episode_with(app: &App, text: &str) -> Uuid {
    let episode = app.create_episode("Pilot", Language::En).unwrap();
    app.save_episode(
        episode.id,
        &EpisodeChange {
            text: Some(text.into()),
            ..Default::default()
        },
    )
    .unwrap();
    episode.id
}

fn finish(app: &App, job: Job) -> Job {
    app.jobs.wait(job.id).unwrap()
}

fn done(app: &App, job: Job) -> Job {
    let job = finish(app, job);
    assert_eq!(job.state, State::Done, "{} {:?}", job.message, job.log);
    job
}

const DIALOGUE: &str = "Anna: Hello and welcome. This is the first sentence.\nBruno: Thank you.\n";

// covers: REQ-062, REQ-065
#[test]
fn a_described_voice_is_designed_once_and_then_stays_the_same() {
    let (_tmp, app, fakes) = setup();
    let anna = described(&app, "Anna");
    done(&app, app.preview_actor(anna.id).unwrap());
    done(&app, app.preview_actor(anna.id).unwrap());
    assert!(app.preview_file(anna.id).is_file());
    let designs = fakes
        .engines
        .voices()
        .iter()
        .filter(|v| matches!(v, VoiceSpec::Design { .. }))
        .count();
    assert_eq!(designs, 1);
    // No voice model is made for a described voice.
    assert!(crate::voices::list(&app.data).unwrap().is_empty());
    app.remove_actor(anna.id).unwrap();
    assert!(!app.data.actor(anna.id).exists());
    assert!(app.config.get().actors.0.is_empty());
}

// covers: REQ-070, REQ-080, REQ-078, REQ-033, REQ-052
#[test]
fn an_episode_is_encoded_on_the_laptop_by_default() {
    let (_tmp, app, fakes) = setup();
    described(&app, "Anna");
    described(&app, "Bruno");
    let id = episode_with(&app, DIALOGUE);
    let options = app.encode_options(id).unwrap();
    assert!(options.errors.is_empty());
    assert!(options.audio_seconds > 0.0 && options.cloud_max_cost_usd > 0.0);
    assert_eq!(options.local_cost_usd, 0.0);
    assert!(app.export_file(id, "mp3").is_err());
    assert!(app.lines(id).unwrap().is_none());

    done(&app, app.encode_local(id).unwrap());
    let lines = app.lines(id).unwrap().unwrap().lines;
    assert_eq!(lines.len(), 3);
    assert!(lines.iter().all(|l| l.state == LineState::Done));
    for kind in ["wav", "mp3", "notes"] {
        assert!(app.export_file(id, kind).unwrap().is_file());
    }
    assert!(app.export_file(id, "exe").is_err());
    assert!(app.line_audio(id, 0).unwrap().is_file());
    assert!(app.line_audio(id, 99).is_err());
    // Nothing was rented and nothing was trained.
    assert_eq!(fakes.cloud.created(), 0);
    assert!(app.jobs.list().iter().all(|j| j.kind != Kind::Training));

    // Redo makes one line again.
    let before = fakes.engines.rendered().len();
    done(&app, app.redo_line(id, 1).unwrap());
    assert_eq!(fakes.engines.rendered().len(), before + 1);
    assert!(app.redo_line(id, 99).is_err());
}

// covers: REQ-073
#[test]
fn an_interrupted_episode_resumes_with_only_the_missing_lines() {
    let (_tmp, app, _) = setup_with(|p| p.engines = Arc::new(FakeEngines::failing_after(3)));
    described(&app, "Anna");
    described(&app, "Bruno");
    let id = episode_with(&app, DIALOGUE);
    // Two voices are designed, then one line is spoken before the crash.
    let job = finish(&app, app.encode_local(id).unwrap());
    assert_eq!(job.state, State::Failed);
    let manifest = app.lines(id).unwrap().unwrap();
    assert_eq!(manifest.pending(), 2);
    let again = app.resume_job(job.id).unwrap();
    assert_eq!(finish(&app, again).state, State::Failed);
    assert_eq!(app.lines(id).unwrap().unwrap().pending(), 2);
}

#[test]
fn a_text_with_errors_or_no_text_is_not_encoded() {
    let (_tmp, app, _) = setup();
    described(&app, "Anna");
    let empty = episode_with(&app, "");
    assert!(app.encode_local(empty).is_err());
    let wrong = episode_with(&app, "<discussion><Zed>hi</Zed></discussion>");
    let error = app.encode_local(wrong).unwrap_err().to_string();
    assert!(error.contains("Line 1"), "{error}");
    assert!(!app.encode_options(wrong).unwrap().errors.is_empty());
    assert!(app.encode_local(Uuid::new_v4()).is_err());
    assert!(app.line_audio(wrong, 0).is_err());
}

#[test]
fn jobs_are_not_started_on_a_full_disk() {
    let (_tmp, app, _) = setup_with(|p| {
        p.system = Arc::new(crate::testkit::FakeSystem::with_free_disk(1_000));
    });
    described(&app, "Anna");
    let id = episode_with(&app, "Anna: Hi there.");
    assert!(
        app.encode_local(id)
            .unwrap_err()
            .to_string()
            .contains("disk")
    );
    assert!(!app.disk().enough);
}

// covers: REQ-005, REQ-003
#[test]
fn the_speed_check_measures_with_any_available_voice() {
    let (_tmp, app, _) = setup();
    assert!(app.speed_check().is_err());
    recorded_set(&app.data, 1);
    let job = done(&app, app.speed_check().unwrap());
    assert!(job.message.contains("hours on this laptop"));
    let speed = app.speed();
    assert!(speed.ratio.is_some());
    assert_eq!(speed.peak_memory_mb, Some(4096));
    let id = episode_with(&app, "");
    assert!(app.encode_options(id).unwrap().local_seconds.is_some());
    // The settings the popup shows.
    let view = app.settings_view();
    assert!(!view.installed && view.launcher_supported);
    assert_eq!(view.key, KeyLocation::NotSet);
    assert!(app.disk().enough);
    let overview = app.overview().unwrap();
    assert_eq!(overview.recordings.len(), 1);
}

#[test]
fn a_failed_installation_is_reported_and_can_be_resumed() {
    let (_tmp, app, _) = setup();
    let job = finish(&app, app.install().unwrap());
    assert_eq!(job.state, State::Failed);
    let again = app.resume_job(job.id).unwrap();
    assert_eq!(again.kind, Kind::Install);
    finish(&app, again);
}

// covers: REQ-001
#[test]
fn the_launcher_opens_the_program_without_a_terminal() {
    let (_tmp, app, _) = setup();
    let path = app
        .create_launcher(std::path::Path::new("/opt/my apps/pod$cast%"))
        .unwrap();
    let entry = std::fs::read_to_string(path).unwrap();
    assert!(
        entry.contains("Exec=\"/opt/my apps/pod\\$cast%%\"\n"),
        "{entry}"
    );
    assert!(entry.contains("Terminal=false"));
    assert!(app.create_launcher(std::path::Path::new("a\nb")).is_err());
    let (_tmp, without, _) = setup_with(|p| p.launcher_dir = None);
    assert!(without.create_launcher(std::path::Path::new("/x")).is_err());
}

// covers: REQ-020, REQ-021
#[test]
fn sentences_are_recorded_one_at_a_time_from_the_chosen_channel() {
    let (_tmp, app, fakes) = setup();
    assert_eq!(app.devices().unwrap()[0].name, "USB card");
    let set = app.create_recording("Me", true, None).unwrap();
    let first = app.sentences(set.id, Language::It).unwrap().remove(0);
    assert!(first.take.is_none());
    assert!(app.take_audio(set.id, Language::It, &first.id).is_err());
    let subject = Subject {
        set: set.id,
        language: Language::It,
        sentence: first.id.clone(),
    };
    app.start_recording("USB card", 1, subject).unwrap();
    fakes.capture.wait_until_sent();
    let take = app.stop_recording().unwrap();
    assert_eq!(take.sentence, first.id);
    assert_eq!(fakes.capture.opened(), vec![("USB card".to_string(), 1)]);
    assert!(
        app.take_audio(set.id, Language::It, &first.id)
            .unwrap()
            .is_file()
    );
    assert!(
        app.sentences(set.id, Language::It).unwrap()[0]
            .take
            .is_some()
    );
    assert!(app.stop_recording().is_err());
}

// covers: REQ-010, REQ-015, REQ-016, REQ-084
#[test]
fn nothing_is_rented_before_the_owner_confirms_a_price() {
    let (_tmp, app, fakes) = setup();
    let set = recorded_set(&app.data, 12);
    let error = app.training_quote(set.id, true).unwrap_err().to_string();
    assert!(error.contains("API key"), "{error}");
    assert!(app.credit().is_err());
    assert!(app.leftovers().unwrap().is_empty());
    app.keys.set("good-key").unwrap();
    let credit = app.credit().unwrap();
    assert_eq!(credit.usd, 7.25);
    assert!(credit.reminder.contains("auto top-up off"));

    let quote = app.training_quote(set.id, true).unwrap();
    // The cheapest offer that fits, with the cost shown.
    assert_eq!(quote.offer.price_per_hour, 0.4);
    assert_eq!(fakes.cloud.last_filter().min_gpu_ram_gb, 24);
    assert!(quote.estimated_cost > 0.0 && quote.worst_case_cost >= quote.estimated_cost);
    assert!(quote.notices.iter().any(|n| n.contains("third party")));
    assert!(quote.notices.iter().any(|n| n.contains("timer")));
    assert_eq!(fakes.cloud.created(), 0);

    // The first time, the upload notice must be accepted.
    let error = app.start_training(quote.id, false).unwrap_err().to_string();
    assert!(error.contains("copied"), "{error}");
    assert_eq!(fakes.cloud.created(), 0);
    assert!(app.start_training(Uuid::new_v4(), true).is_err());
    assert!(app.cloud_encode(quote.id, true).is_err());
    assert_eq!(fakes.cloud.created(), 0);

    fakes.cloud.set_offers(vec![]);
    let none = app.training_quote(set.id, true).unwrap_err().to_string();
    assert!(none.contains("USD per hour"), "{none}");
}

// covers: REQ-037, REQ-032, REQ-031, REQ-028, REQ-033, REQ-036
#[test]
fn a_trial_training_ends_with_a_voice_chosen_by_ear() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let anna = described(&app, "Anna");
    let set = recorded_set(&app.data, 130);
    assert!(app.training_quote(set.id, false).is_err());
    let trial = app.training_quote(set.id, true).unwrap();
    done(&app, app.start_training(trial.id, true).unwrap());
    assert!(!app.recordings().unwrap()[0].has_candidates);
    fakes.shells.set(RemoteBehaviour {
        checkpoints: 2,
        misreads: vec!["clips/it-0001.wav was misread".into()],
        ..Default::default()
    });
    let quote = app.training_quote(set.id, false).unwrap();
    // The upload notice was accepted before the first rental.
    let job = done(&app, app.start_training(quote.id, false).unwrap());
    // The popup has the log and the cost.
    assert!(job.cost_usd.is_some());
    assert!(
        job.log.iter().any(|l| l.contains("misread")),
        "{:?}",
        job.log
    );
    assert!(job.log.iter().any(|l| l.contains("destroyed")));
    assert!(fakes.cloud.running().is_empty());
    assert!(app.config.get().upload_notice_accepted);
    assert!(app.recordings().unwrap()[0].has_candidates);
    assert!(app.resume_job(job.id).is_err());

    let candidates = crate::training::load_candidates(&app.data, set.id).unwrap();
    assert_eq!(candidates.checkpoints.len(), 2);
    let name = candidates.checkpoints[1].name.clone();
    assert!(
        crate::training::sample_path(&app.data, set.id, &name, 0)
            .unwrap()
            .is_file()
    );
    assert!(app.choose_voice(set.id, "nope", None).is_err());
    assert!(
        app.choose_voice(set.id, &name, Some(Uuid::new_v4()))
            .is_err()
    );
    let voice = app.choose_voice(set.id, &name, Some(anna.id)).unwrap();
    assert_eq!(
        app.config.get().actors.get(anna.id).unwrap().voice,
        Voice::Model { voice_id: voice.id }
    );
    // The recordings stay.
    assert_eq!(recording_count(&app, set.id), 130);
    // A voice in use cannot be deleted.
    assert!(
        app.remove_voice(voice.id)
            .unwrap_err()
            .to_string()
            .contains("Anna")
    );

    // It speaks, and no new training happens.
    let id = episode_with(&app, "Anna: Hello from the trained voice.");
    done(&app, app.encode_local(id).unwrap());
    assert!(matches!(
        fakes.engines.voices().last(),
        Some(VoiceSpec::Trained { .. })
    ));
    assert_eq!(fakes.cloud.created(), 2);

    // Backup and restore.
    let backup = tempfile::tempdir().unwrap();
    let folder = format!(" {} ", backup.path().display());
    let archive = app.export_voice(voice.id, &folder).unwrap();
    app.remove_actor(anna.id).unwrap();
    app.remove_voice(voice.id).unwrap();
    let back = app.import_voice(archive.to_str().unwrap(), None).unwrap();
    assert_eq!(back.name, voice.name);
    let with_model = app.add_actor(&ActorInput {
        name: "Me".into(),
        voice_id: Some(back.id),
        description: None,
    });
    assert!(with_model.is_ok());
    let missing = app.add_actor(&ActorInput {
        name: "Nobody".into(),
        voice_id: Some(Uuid::new_v4()),
        description: None,
    });
    assert!(missing.is_err());
}

fn recording_count(app: &App, set: Uuid) -> usize {
    app.sentences(set, Language::It)
        .unwrap()
        .iter()
        .filter(|s| s.take.is_some())
        .count()
}

// covers: REQ-081, REQ-082, REQ-083, REQ-080
#[test]
fn a_half_done_episode_can_be_finished_in_the_cloud() {
    let (_tmp, app, fakes) = setup_with(|p| p.engines = Arc::new(FakeEngines::failing_after(3)));
    app.keys.set("good-key").unwrap();
    let anna = described(&app, "Anna");
    described(&app, "Bruno");
    let id = episode_with(&app, DIALOGUE);
    // Before the voices exist there is nothing to upload.
    assert!(
        app.cloud_quote(id)
            .unwrap_err()
            .to_string()
            .contains("Preview")
    );
    assert_eq!(
        finish(&app, app.encode_local(id).unwrap()).state,
        State::Failed
    );
    assert!(app.config.get().actors.get(anna.id).is_ok());

    let quote = app.cloud_quote(id).unwrap();
    assert!(
        quote
            .notices
            .iter()
            .any(|n| n == crate::cloud_render::MIXED_WARNING)
    );
    done(&app, app.cloud_encode(quote.id, true).unwrap());
    let manifest = app.lines(id).unwrap().unwrap();
    assert_eq!(manifest.pending(), 0);
    assert_eq!(manifest.done_by(Origin::Local), 1);
    assert_eq!(manifest.done_by(Origin::Cloud), 2);
    assert_eq!(
        fakes.shells.uploaded_json("job.json")["lines"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_eq!(fakes.shells.uploaded_json("job.json")["mode"], "render");
    assert!(fakes.cloud.running().is_empty());
    assert!(app.export_file(id, "mp3").unwrap().is_file());
    assert!(app.encode_options(id).unwrap().warning.is_some());
    assert!(
        app.cloud_quote(id)
            .unwrap_err()
            .to_string()
            .contains("already")
    );
}

// covers: REQ-014
#[test]
fn leftover_machines_are_listed_and_destroyed() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let ours = fakes.cloud.add_instance("voice-podcast-old");
    let other = fakes.cloud.add_instance("somebody-else");
    let list = app.leftovers().unwrap();
    assert_eq!(list.iter().map(|i| i.id).collect::<Vec<_>>(), vec![ours]);
    assert!(app.destroy_leftover(other).is_err());
    app.destroy_leftover(ours).unwrap();
    assert!(app.leftovers().unwrap().is_empty());
    assert_eq!(fakes.cloud.running().len(), 1);
}
