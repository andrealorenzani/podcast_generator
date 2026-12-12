// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Whole flows through the application, with fakes for everything outside it.

use std::sync::Arc;

use tempfile::TempDir;
use uuid::Uuid;

use super::*;
use crate::cost::RentalInput;
use crate::engine::VoiceSpec;
use crate::episode::EpisodeChange;
use crate::generation::{LineState, Origin};
use crate::jobs::State;
use crate::providers::ProviderKind;
use crate::recording::Subject;
use crate::rental::Record;
use crate::testkit::{FakeEngines, Fakes, RemoteBehaviour, fake_parts, ready_set, recorded_set};
use crate::text::Language;
use crate::training::TrainingInput;

fn italian(trial: bool) -> TrainingInput {
    TrainingInput {
        trial,
        languages: Some(vec![Language::It]),
        ..Default::default()
    }
}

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
    assert_eq!(app.devices().unwrap().devices[0].name, "USB card");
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

fn record_one(app: &Arc<App>, fakes: &Fakes, set: Uuid, index: usize) -> crate::recording::Take {
    let sentence = app.sentences(set, Language::It).unwrap().remove(index);
    let subject = Subject {
        set,
        language: Language::It,
        sentence: sentence.id,
    };
    app.start_recording("USB card", 1, subject).unwrap();
    fakes.capture.wait_until_sent();
    app.stop_recording().unwrap()
}

fn clean_jobs(app: &App) -> Vec<crate::jobs::Job> {
    app.jobs
        .list()
        .into_iter()
        .filter(|j| j.kind == crate::jobs::Kind::Clean)
        .collect()
}

// covers: REQ-135, REQ-136
#[test]
fn take_saved_starts_one_clean_job_and_recording_is_not_delayed() {
    let (_tmp, app, fakes) = setup();
    let set = app.create_recording("Me", true, None).unwrap();
    let take = record_one(&app, &fakes, set.id, 0);
    // The take comes back as recorded; the copy is made after.
    assert!(take.clean.is_none());
    for job in clean_jobs(&app) {
        app.jobs.wait(job.id).unwrap();
    }
    assert_eq!(clean_jobs(&app).len(), 1);
    let saved = crate::recording::takes(&app.data, set.id, Language::It).unwrap();
    let record = saved[0].clean.as_ref().expect("cleaned");
    let copy = crate::recording::take_path(&app.data, set.id, Language::It, &saved[0])
        .with_file_name(record.file.as_ref().unwrap());
    assert!(copy.is_file());
    assert!(crate::recording::take_path(&app.data, set.id, Language::It, &saved[0]).is_file());
}

// covers: REQ-136
#[test]
fn switch_off_makes_no_copy() {
    let (_tmp, app, fakes) = setup();
    app.change_settings(crate::settings::SettingsChange {
        limits: None,
        model_size: None,
        pronunciations: None,
        clean_takes: Some(false),
    })
    .unwrap();
    let set = app.create_recording("Me", true, None).unwrap();
    record_one(&app, &fakes, set.id, 0);
    assert!(clean_jobs(&app).is_empty());
    let saved = crate::recording::takes(&app.data, set.id, Language::It).unwrap();
    assert!(saved[0].clean.is_none());
    let names: Vec<String> = std::fs::read_dir(crate::recording::language_dir(
        &app.data,
        set.id,
        Language::It,
    ))
    .unwrap()
    .flatten()
    .map(|e| e.file_name().to_string_lossy().into_owned())
    .collect();
    assert!(names.iter().all(|n| !n.contains(".clean.")), "{names:?}");
}

// covers: REQ-010, REQ-015, REQ-016, REQ-027, REQ-090, REQ-091, REQ-095
#[test]
fn nothing_is_rented_before_the_owner_confirms_a_price() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    let error = app
        .training_quote(set.id, &italian(true))
        .unwrap_err()
        .to_string();
    assert!(error.contains("API key"), "{error}");
    assert!(app.credit().is_err());
    assert!(app.instances().unwrap().is_empty());
    assert!(app.catch_up().unwrap().is_empty());
    app.keys.set("good-key").unwrap();
    let credit = app.credit().unwrap();
    assert_eq!(credit.usd, 7.25);
    assert!(credit.reminder.contains("auto top-up off"));

    let offers = app.training_offers(set.id, &italian(false)).unwrap();
    assert_eq!(offers.selected.map(|o| o.id), Some(10));
    assert_eq!(offers.offers.len(), 2);
    assert!(offers.offers[0].estimated_total < offers.offers[1].estimated_total);
    // Every detail level says what it takes, more detail costing more.
    assert_eq!(offers.presets.len(), 4);
    assert!(offers.presets[3].cost > offers.presets[0].cost);
    assert!(!offers.speed_measured);

    let quote = app.training_quote(set.id, &italian(false)).unwrap();
    // The cheapest offer that fits, with the cost shown.
    assert_eq!(quote.offer.price_per_hour, 0.4);
    assert_eq!(fakes.cloud.last_filter().min_gpu_ram_gb, 24);
    assert!(quote.estimated_cost > 0.0 && quote.worst_case_cost >= quote.estimated_cost);
    assert!(quote.notices.iter().any(|n| n.contains("third party")));
    assert!(quote.notices.iter().any(|n| n.contains("timer")));
    assert!(quote.notices.iter().any(|n| n.contains("short trial")));
    assert_eq!(fakes.cloud.created(), 0);

    // The owner may pick another offer; one that is no longer there is not replaced.
    let mut chosen = italian(true);
    chosen.rental.offer_id = Some(11);
    chosen.rental.wait_hours = Some(2.0);
    let other = app.training_quote(set.id, &chosen).unwrap();
    assert_eq!(other.offer.id, 11);
    assert_eq!(other.waiting_hours, 2.0);
    assert!(other.notices.iter().any(|n| n.contains("waits 2 hours")));
    chosen.rental.offer_id = Some(999);
    let gone = app.training_quote(set.id, &chosen).unwrap_err().to_string();
    assert!(gone.contains("gone"), "{gone}");

    // The first time, the upload notice must be accepted.
    let error = app
        .start_training(quote.id, false, false)
        .unwrap_err()
        .to_string();
    assert!(error.contains("copied"), "{error}");
    assert_eq!(fakes.cloud.created(), 0);
    assert!(app.start_training(Uuid::new_v4(), true, false).is_err());
    assert!(app.cloud_encode(quote.id, true, false).is_err());
    assert_eq!(fakes.cloud.created(), 0);

    // The offers changed at the provider; the owner clicked Send to a provider again.
    fakes.cloud.set_offers(vec![]);
    app.renew_training_offers(&italian(true)).unwrap();
    while app.provider_lines().iter().any(|l| l.updating) {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let none = app
        .training_quote(set.id, &italian(true))
        .unwrap_err()
        .to_string();
    assert!(none.contains("USD per hour"), "{none}");
}

// covers: REQ-087, REQ-088
#[test]
fn incomplete_recordings_are_never_offered_a_training() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let set = recorded_set(&app.data, 12);
    for input in [italian(true), italian(false), TrainingInput::default()] {
        let error = app.training_offers(set.id, &input).unwrap_err().to_string();
        assert!(error.contains("not complete"), "{error}");
        assert!(app.training_quote(set.id, &input).is_err());
    }
    assert_eq!(fakes.cloud.created(), 0);
}

// covers: REQ-037, REQ-032, REQ-031, REQ-028, REQ-033, REQ-036
#[test]
fn a_trial_training_ends_with_a_voice_chosen_by_ear() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let anna = described(&app, "Anna");
    let set = ready_set(&app.data);
    let trial = app.training_quote(set.id, &italian(true)).unwrap();
    done(&app, app.start_training(trial.id, true, false).unwrap());
    assert!(!app.recordings().unwrap()[0].has_candidates);
    fakes.shells.set(RemoteBehaviour {
        checkpoints: 2,
        misreads: vec!["clips/it-0001.wav was misread".into()],
        ..Default::default()
    });
    let quote = app.training_quote(set.id, &italian(false)).unwrap();
    assert!(!quote.notices.iter().any(|n| n.contains("short trial")));
    // The upload notice was accepted before the first rental.
    let job = done(&app, app.start_training(quote.id, false, false).unwrap());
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
    assert_eq!(recording_count(&app, set.id), 122);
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

// covers: REQ-081, REQ-082, REQ-083, REQ-080, REQ-084, REQ-095, REQ-131, REQ-132
#[test]
fn a_half_done_episode_can_be_finished_in_the_cloud() {
    let (_tmp, app, fakes) = setup_with(|p| p.engines = Arc::new(FakeEngines::failing_after(3)));
    app.keys.set("good-key").unwrap();
    let anna = described(&app, "Anna");
    described(&app, "Bruno");
    let id = episode_with(&app, DIALOGUE);
    // Before the voices exist there is nothing to upload.
    assert!(
        app.cloud_quote(id, &RentalInput::default())
            .unwrap_err()
            .to_string()
            .contains("Preview")
    );
    assert_eq!(
        finish(&app, app.encode_local(id).unwrap()).state,
        State::Failed
    );
    assert!(app.config.get().actors.get(anna.id).is_ok());

    // The offers come with the time and the total, the cheapest one preselected.
    let offers = app.render_offers(id, &RentalInput::default()).unwrap();
    assert_eq!(offers.selected.map(|o| o.id), Some(10));
    assert!(offers.estimated_hours > 0.0 && offers.offers[0].estimated_total > 0.0);
    assert_eq!(fakes.cloud.created(), 0);
    // Check costs for the render gives the same dropdowns and a forecast, and rents nothing.
    let check = app.check_costs_render(id, &RentalInput::default()).unwrap();
    assert_eq!(fakes.cloud.created(), 0);
    assert!(check.forecast.parts.setup > 0.0 && check.forecast.parts.upload > 0.0);
    assert_eq!(check.forecast.parts.download, 0.0);
    assert_eq!(check.choices.gpu_name.options, ["RTX 3090"]);
    assert_eq!(offers.choices, check.choices);
    let choice = RentalInput {
        offer_id: Some(11),
        disk_gb: Some(60),
        max_hours: Some(2.0),
        ..Default::default()
    };
    let other = app.cloud_quote(id, &choice).unwrap();
    assert_eq!(
        (other.offer.id, other.disk_gb, other.max_hours),
        (11, 60, 2.0)
    );

    let quote = app.cloud_quote(id, &RentalInput::default()).unwrap();
    assert_eq!(quote.offer.id, 10);
    assert!(
        quote
            .notices
            .iter()
            .any(|n| n == crate::cloud_render::MIXED_WARNING)
    );
    done(&app, app.cloud_encode(quote.id, true, false).unwrap());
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
        app.cloud_quote(id, &RentalInput::default())
            .unwrap_err()
            .to_string()
            .contains("already")
    );
}

// covers: REQ-014
#[test]
fn forgotten_machines_are_listed_as_idle_and_destroyed_only_when_asked() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let ours = fakes.cloud.add_instance("voice-podcast-old");
    let other = fakes.cloud.add_instance("somebody-else");
    // Looking, also at start-up, destroys nothing.
    assert!(app.catch_up().unwrap().is_empty());
    let list = app.instances().unwrap();
    assert_eq!(list.iter().map(|i| i.id).collect::<Vec<_>>(), vec![ours]);
    assert_eq!(list[0].state, InstanceState::Idle);
    assert!(!list[0].can_reconnect);
    assert_eq!(fakes.cloud.running().len(), 2);
    assert!(
        app.destroy_instance(crate::providers::ProviderKind::Vast, other)
            .is_err()
    );
    app.destroy_instance(crate::providers::ProviderKind::Vast, ours)
        .unwrap();
    assert!(app.instances().unwrap().is_empty());
    assert_eq!(fakes.cloud.running().len(), 1);
}

/// Waits for something another thread is about to do.
fn until(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..6000 {
        if ready() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("never happened: {what}");
}

/// The app as it is found after being closed while a rented machine was working:
/// a copy of the data folder taken at that moment, with its own fake cloud.
struct Reopened {
    _tmp: TempDir,
    app: Arc<App>,
    fakes: Fakes,
    job: Uuid,
}

fn close_during(
    start: impl FnOnce(&Arc<App>) -> Job,
    prepare: impl FnOnce(&Arc<App>),
    instance_survives: bool,
) -> Reopened {
    let (_tmp, app, fakes) = setup_with(|p| p.timing.poll = std::time::Duration::from_millis(30));
    app.keys.set("good-key").unwrap();
    prepare(&app);
    fakes.shells.set(RemoteBehaviour {
        stall: true,
        ..Default::default()
    });
    let job = start(&app).id;
    until("the upload", || {
        let now = app.jobs.get(job).unwrap();
        assert!(now.state.is_active(), "{} {:?}", now.message, now.log);
        Record::load(&app.data.job_work(job)).is_ok_and(|r| r.uploaded)
    });
    until("the first news", || {
        app.jobs.get(job).unwrap().activity_at.is_some()
    });
    let tmp = tempfile::tempdir().unwrap();
    let copy = tmp.path().join("data");
    until("a quiet moment to copy", || {
        let _ = std::fs::remove_dir_all(&copy);
        crate::store::copy_tree(app.data.root(), &copy).is_ok()
    });
    // The first app is gone; stopping its job only touches its own fake cloud.
    app.jobs.cancel(job).unwrap();
    app.jobs.wait(job).unwrap();

    let data = DataDir::open(copy).unwrap();
    let (mut parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    parts.timing.poll = std::time::Duration::from_millis(5);
    let label = Record::load(&data.job_work(job)).unwrap().label();
    if instance_survives {
        fakes.cloud.add_instance(&label);
    }
    let app = App::new(data, parts).unwrap();
    app.keys.set("good-key").unwrap();
    assert_eq!(app.jobs.get(job).unwrap().state, State::Interrupted);
    Reopened {
        _tmp: tmp,
        app,
        fakes,
        job,
    }
}

fn close_during_training(instance_survives: bool) -> (Reopened, Uuid) {
    let mut voice = None;
    let reopened = close_during(
        |app| {
            let set = ready_set(&app.data);
            voice = Some(set.id);
            let quote = app.training_quote(set.id, &italian(false)).unwrap();
            app.start_training(quote.id, true, false).unwrap()
        },
        |_| {},
        instance_survives,
    );
    (reopened, voice.unwrap())
}

// covers: REQ-092, REQ-014, REQ-094
#[test]
fn a_training_running_when_the_app_was_closed_is_followed_and_downloaded() {
    let (r, voice) = close_during_training(true);
    let listed = r.app.instances().unwrap();
    assert_eq!(listed[0].state, InstanceState::Idle);
    assert!(listed[0].can_reconnect, "{}", listed[0].reason);
    assert!(listed[0].minutes_left.is_some_and(|m| m > 300));

    let taken_up = r.app.catch_up().unwrap();
    assert_eq!(taken_up.iter().map(|j| j.id).collect::<Vec<_>>(), [r.job]);
    // Asking twice does not follow it twice.
    assert!(r.app.catch_up().unwrap().is_empty());
    until("news from the machine", || {
        r.app.jobs.get(r.job).unwrap().activity_at.is_some()
    });
    let working = r.app.instances().unwrap().remove(0);
    assert_eq!(working.state, InstanceState::Working);
    assert_eq!(working.job, Some(r.job));
    assert!(
        r.app
            .destroy_instance(crate::providers::ProviderKind::Vast, working.id)
            .is_err()
    );

    // A quarter of an hour without news: it is wasting money.
    r.fakes.system.advance(16 * 60);
    let stuck = r.app.instances().unwrap().remove(0);
    assert_eq!(stuck.state, InstanceState::Idle);
    assert!(stuck.cost_so_far > 0.1);

    r.fakes.shells.finish_job();
    let job = r.app.jobs.wait(r.job).unwrap();
    assert_eq!(job.state, State::Done, "{} {:?}", job.message, job.log);
    assert!(r.app.recordings().unwrap().iter().any(|v| v.has_candidates));
    assert!(crate::training::load_candidates(&r.app.data, voice).is_ok());
    assert!(r.fakes.cloud.running().is_empty());
    assert!(Record::load(&r.app.data.job_work(r.job)).is_err());

    // The amount is an estimate until Vast.ai gives the bill.
    let costs = r.app.costs().unwrap();
    assert_eq!(costs.total_billed, None);
    assert!(costs.total_estimated > 0.0);
    assert_eq!(costs.total, costs.total_estimated);
    r.fakes.cloud.bill(1, 0.42);
    let costs = r.app.costs().unwrap();
    assert_eq!(costs.total_billed, Some(0.42));
    assert_eq!(costs.total, 0.42);
    assert_eq!(costs.rentals[0].billed, Some(0.42));
    assert!(costs.rentals[0].estimate > 0.0);
}

// covers: REQ-092, REQ-014
#[test]
fn a_machine_that_vanished_while_the_app_was_closed_is_written_off() {
    let (r, _) = close_during_training(false);
    assert!(r.app.catch_up().unwrap().is_empty());
    let job = r.app.jobs.get(r.job).unwrap();
    assert!(job.message.contains("no longer exists"), "{}", job.message);
    assert!(Record::load(&r.app.data.job_work(r.job)).is_err());
    assert!(r.app.costs().unwrap().rentals[0].spent.is_some());
}

// covers: REQ-104, REQ-092
#[test]
fn expired_result_listed_at_start_with_cost() {
    let (r, _) = close_during_training(false);
    // Two hours later the app is opened again.
    r.fakes.system.advance(2 * 3600);
    assert!(r.app.lost_results().unwrap().is_empty());
    r.app.catch_up().unwrap();
    let lost = r.app.lost_results().unwrap();
    assert_eq!(lost.len(), 1);
    assert_eq!(lost[0].job, r.job);
    assert!(lost[0].spent.unwrap() > 0.7, "{:?}", lost[0].spent);
    assert!(r.app.jobs.get(r.job).unwrap().message.contains("are lost"));
    // It stays until the owner has seen it.
    r.app.catch_up().unwrap();
    assert_eq!(r.app.lost_results().unwrap().len(), 1);
    r.app.dismiss_lost(r.job).unwrap();
    assert!(r.app.lost_results().unwrap().is_empty());
}

// covers: REQ-104, REQ-012, REQ-092
#[test]
fn warning_30_minutes_before_window_end() {
    let (r, _) = close_during_training(true);
    let folder = r.app.data.job_work(r.job);
    let mut record = Record::load(&folder).unwrap();
    // The job ended on the machine a moment ago: three hours are left to fetch it.
    record.ready_at = Some(r.fakes.system.now());
    record.window_hours = 3.0;
    record.started = r.fakes.system.now();
    record.save(&folder).unwrap();
    let listed = r.app.instances().unwrap().remove(0);
    assert_eq!(listed.minutes_left, Some(180));
    assert!(
        listed.reason.contains("wait to be downloaded"),
        "{}",
        listed.reason
    );
    assert!(listed.price_per_hour > 0.0);
    r.app.warn_expiring().unwrap();
    r.fakes.system.advance(149 * 60);
    r.app.warn_expiring().unwrap();
    assert!(r.fakes.system.notifications().is_empty());
    r.fakes.system.advance(2 * 60);
    r.app.warn_expiring().unwrap();
    r.app.warn_expiring().unwrap();
    assert_eq!(
        r.fakes.system.notifications(),
        ["A rented machine is about to end"]
    );
}

// covers: REQ-103, REQ-012
#[test]
fn a_machine_that_could_not_be_destroyed_after_the_download_is_destroyed_later() {
    let (r, _) = close_during_training(true);
    let folder = r.app.data.job_work(r.job);
    let mut record = Record::load(&folder).unwrap();
    record.finished = true;
    record.save(&folder).unwrap();
    r.fakes.cloud.refuse_destroy(true);
    r.app.catch_up().unwrap();
    assert_eq!(r.fakes.cloud.running().len(), 1);
    assert!(
        r.app.instances().unwrap()[0]
            .reason
            .contains("could not be destroyed")
    );
    r.fakes.cloud.refuse_destroy(false);
    r.app.catch_up().unwrap();
    assert!(r.fakes.cloud.running().is_empty());
    assert!(Record::load(&folder).is_err());
    assert!(r.app.lost_results().unwrap().is_empty());
}

// covers: REQ-105, REQ-015, REQ-039, REQ-102
#[test]
fn rented_machine_gets_only_instance_key() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let set = ready_set(&app.data);
    let quote = app.training_quote(set.id, &italian(false)).unwrap();
    // The owner is told what leaves this computer, and that it waits for him there.
    let notices = quote.notices.join(" ");
    assert!(notices.contains("training your voice model"), "{notices}");
    assert!(notices.contains("until this computer has downloaded it"));
    done(&app, app.start_training(quote.id, true, false).unwrap());
    let onstart = fakes.cloud.last_onstart();
    assert!(!onstart.contains("good-key"));
    // The only credential there is the one Vast.ai gives the instance itself.
    assert!(onstart.contains("CONTAINER_API_KEY"));
    let mut folders = vec![fakes.shells.local("/workspace")];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.path().is_dir() {
                folders.push(entry.path());
            } else {
                let bytes = std::fs::read(entry.path()).unwrap();
                assert!(!bytes.windows(8).any(|w| w == b"good-key"), "{entry:?}");
            }
        }
    }
    assert!(fakes.cloud.running().is_empty());
}

// covers: REQ-092, REQ-014
#[test]
fn an_unfinished_upload_is_left_for_the_owner_to_destroy() {
    let (r, _) = close_during_training(true);
    let folder = r.app.data.job_work(r.job);
    let mut record = Record::load(&folder).unwrap();
    record.uploaded = false;
    record.instance = None;
    record.save(&folder).unwrap();
    assert!(r.app.catch_up().unwrap().is_empty());
    // Found again by its label.
    assert_eq!(Record::load(&folder).unwrap().instance, Some(1));
    assert!(r.app.jobs.get(r.job).unwrap().message.contains("upload"));
    assert_eq!(r.fakes.cloud.running().len(), 1);
    r.app
        .destroy_instance(crate::providers::ProviderKind::Vast, 1)
        .unwrap();
    assert!(r.fakes.cloud.running().is_empty());
    assert!(Record::load(&folder).is_err());
    assert!(r.app.jobs.get(r.job).unwrap().message.contains("destroyed"));
}

// covers: REQ-092, REQ-081
#[test]
fn an_encoding_running_when_the_app_was_closed_is_finished() {
    let episode = std::cell::Cell::new(None);
    let r = close_during(
        |app| {
            let id = episode.get().unwrap();
            let quote = app.cloud_quote(id, &RentalInput::default()).unwrap();
            app.cloud_encode(quote.id, true, false).unwrap()
        },
        |app| {
            let anna = described(app, "Anna");
            done(app, app.preview_actor(anna.id).unwrap());
            episode.set(Some(episode_with(app, "Anna: Hello from far away.")));
        },
        true,
    );
    assert_eq!(r.app.catch_up().unwrap().len(), 1);
    r.fakes.shells.finish_job();
    let job = r.app.jobs.wait(r.job).unwrap();
    assert_eq!(job.state, State::Done, "{} {:?}", job.message, job.log);
    let id = r.app.jobs.get(r.job).unwrap().target.unwrap();
    assert_eq!(r.app.lines(id).unwrap().unwrap().pending(), 0);
    assert!(r.app.export_file(id, "mp3").unwrap().is_file());
    assert!(r.fakes.cloud.running().is_empty());
}

/// Asserts that the machine of a job whose download failed is listed and can be retried.
fn kept_after_failed_download(app: &App, fakes: &Fakes, job: Job) -> RentedInstance {
    let job = finish(app, job);
    assert_eq!(job.state, State::Failed);
    assert!(job.message.contains("still rented"), "{}", job.message);
    assert!(job.instance_id.is_some());
    assert_eq!(fakes.cloud.running().len(), 1);
    let listed = app.instances().unwrap().remove(0);
    assert_eq!(listed.state, InstanceState::Idle);
    assert!(listed.can_reconnect, "{}", listed.reason);
    assert!(listed.minutes_left.is_some_and(|m| m > 0));
    listed
}

fn failing_download() -> RemoteBehaviour {
    RemoteBehaviour {
        fail_download: true,
        ..Default::default()
    }
}

// covers: REQ-092, REQ-014
#[test]
fn a_failed_download_of_a_training_can_be_retried() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let set = ready_set(&app.data);
    fakes.shells.set(failing_download());
    let quote = app.training_quote(set.id, &italian(false)).unwrap();
    let job = app.start_training(quote.id, true, false).unwrap();
    let id = job.id;
    kept_after_failed_download(&app, &fakes, job);

    fakes.shells.set(RemoteBehaviour::default());
    assert_eq!(app.catch_up().unwrap().len(), 1);
    let job = app.jobs.wait(id).unwrap();
    assert_eq!(job.state, State::Done, "{} {:?}", job.message, job.log);
    assert!(crate::training::load_candidates(&app.data, set.id).is_ok());
    assert!(fakes.cloud.running().is_empty());
    assert_eq!(fakes.cloud.created(), 1);
}

// covers: REQ-092, REQ-081, REQ-014
#[test]
fn a_failed_download_of_an_encoding_can_be_retried_or_given_up() {
    let (_tmp, app, fakes) = setup();
    app.keys.set("good-key").unwrap();
    let anna = described(&app, "Anna");
    done(&app, app.preview_actor(anna.id).unwrap());
    let start = |text: &str| {
        let id = episode_with(&app, text);
        fakes.shells.set(failing_download());
        let quote = app.cloud_quote(id, &RentalInput::default()).unwrap();
        (id, app.cloud_encode(quote.id, true, false).unwrap())
    };

    let (episode, job) = start("Anna: Hello from far away.");
    let job_id = job.id;
    kept_after_failed_download(&app, &fakes, job);
    fakes.shells.set(RemoteBehaviour::default());
    assert_eq!(app.catch_up().unwrap().len(), 1);
    assert_eq!(app.jobs.wait(job_id).unwrap().state, State::Done);
    assert_eq!(app.lines(episode).unwrap().unwrap().pending(), 0);
    assert!(fakes.cloud.running().is_empty());

    // The owner gives up instead: only his word destroys it.
    let (_, job) = start("Anna: Another one.");
    let job_id = job.id;
    let listed = kept_after_failed_download(&app, &fakes, job);
    app.destroy_instance(crate::providers::ProviderKind::Vast, listed.id)
        .unwrap();
    assert!(fakes.cloud.running().is_empty());
    assert!(app.jobs.get(job_id).unwrap().message.contains("destroyed"));
}

// covers: REQ-099, REQ-100, REQ-031
#[test]
fn an_imported_file_is_processed_in_the_background_and_can_be_resumed() {
    let (_tmp, app, fakes) = setup();
    let set = app.create_recording("Andrea", true, None).unwrap();
    let clip = app.data.root().join("clip.wav");
    crate::audio::write_wav(&clip, &crate::testkit::speech(6.0, 0.35, 8_000), 16).unwrap();
    let mut upload = app.begin_import(set.id, Language::It).unwrap();
    upload.write(&std::fs::read(&clip).unwrap()).unwrap();
    let item = upload.finish("clip.wav").unwrap();
    // The recogniser fails the first time.
    let job = finish(&app, app.process_import(item.id).unwrap());
    assert_eq!(job.state, State::Failed);
    fakes.engines.will_hear(&["nothing like the script"]);
    done(&app, app.resume_job(job.id).unwrap());
    let listed = app.imported(set.id, Language::It).unwrap();
    assert_eq!(listed.len(), 1);
    assert!(
        app.import_audio(set.id, Language::It, listed[0].id)
            .unwrap()
            .is_file()
    );
    app.assign_import(set.id, Language::It, listed[0].id, "it-sad-001")
        .unwrap();
    assert!(!app.missing_list(set.id).unwrap().contains("[it-sad-001]"));
    app.discard_import(set.id, Language::It, Uuid::new_v4())
        .unwrap_err();
    // No room on the disk: nothing is received.
    let (_tmp, full, _) = setup_with(|parts| {
        parts.system = Arc::new(crate::testkit::FakeSystem::with_free_disk(1));
    });
    let set = full.create_recording("Andrea", true, None).unwrap();
    assert!(full.begin_import(set.id, Language::It).is_err());
}

fn gpuai_offer(id: u64, price: f64) -> crate::vast::Offer {
    crate::vast::Offer {
        provider: ProviderKind::GpuAi,
        ..crate::testkit::offer(id, price)
    }
}

// covers: REQ-108, REQ-112, REQ-011
#[test]
fn a_provider_is_used_only_with_its_key_and_a_risky_one_needs_the_owners_confirmation() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    // No key at all: nothing is asked of any provider.
    assert!(app.keyed_providers().is_empty());
    assert!(app.training_offers(set.id, &italian(false)).is_err());
    assert_eq!(fakes.cloud.created(), 0);

    // A key for GPU.ai only: its offers are listed, Vast.ai is not asked.
    app.set_provider_key(ProviderKind::GpuAi, "good-key")
        .unwrap();
    assert_eq!(app.keyed_providers(), vec![ProviderKind::GpuAi]);
    fakes.cloud.set_offers(vec![gpuai_offer(10, 0.4)]);
    let offers = app.training_offers(set.id, &italian(false)).unwrap();
    let chosen = offers.selected.unwrap();
    assert_eq!((chosen.provider, chosen.id), (ProviderKind::GpuAi, 10));

    let quote = app.training_quote(set.id, &italian(false)).unwrap();
    assert!(quote.needs_risk_confirmation && quote.deadline_hours.is_some());
    // Upload notice accepted, risk not: nothing is rented and the quote is still good.
    let error = app
        .start_training(quote.id, true, false)
        .unwrap_err()
        .to_string();
    assert!(error.contains("confirmation of the risk"), "{error}");
    assert_eq!(fakes.cloud.created(), 0);
    let job = done(&app, app.start_training(quote.id, true, true).unwrap());
    assert!(job.state == State::Done);
    assert_eq!(fakes.cloud.created(), 1);
    // Each rental asks again.
    let again = app.training_quote(set.id, &italian(false)).unwrap();
    assert!(app.start_training(again.id, true, false).is_err());

    // The key can be removed again.
    app.delete_provider_key(ProviderKind::GpuAi).unwrap();
    assert!(app.keyed_providers().is_empty());
}

// covers: REQ-108
#[test]
fn offers_of_every_keyed_provider_are_listed_and_the_cheapest_is_preselected() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    app.keys.set("good-key").unwrap();
    app.set_provider_key(ProviderKind::GpuAi, "good-key")
        .unwrap();
    // The fake answers the same list for each provider: both are asked.
    fakes
        .cloud
        .set_offers(vec![crate::testkit::offer(10, 0.5), gpuai_offer(11, 0.3)]);
    let offers = app.training_offers(set.id, &italian(false)).unwrap();
    assert!(offers.offers.len() >= 2);
    let prices: Vec<f64> = offers.offers.iter().map(|o| o.estimated_total).collect();
    assert!(prices.windows(2).all(|w| w[0] <= w[1]));
    assert!(offers.selected.is_some());
    // Vast.ai keeps the 0.3.0 behaviour: no extra confirmation.
    let mut vast_only = italian(true);
    vast_only.rental.provider = Some(ProviderKind::Vast);
    vast_only.rental.offer_id = Some(10);
    let quote = app.training_quote(set.id, &vast_only).unwrap();
    assert!(!quote.needs_risk_confirmation);
}

// covers: REQ-113
#[test]
fn catch_up_asks_each_provider_with_a_key_and_forgets_what_a_gone_machine_left() {
    let (_tmp, app, _fakes) = setup();
    app.set_provider_key(ProviderKind::GpuAi, "good-key")
        .unwrap();
    app.set_provider_key(ProviderKind::RunPod, "good-key")
        .unwrap();
    assert!(app.catch_up().unwrap().is_empty());
    assert!(app.instances().unwrap().is_empty());
    assert!(app.costs().unwrap().rentals.is_empty());
}
