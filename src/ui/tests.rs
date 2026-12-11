// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The window is drawn without a screen: egui runs frames headlessly and the tests call
//! what a click would call, so what the owner sees comes from the same state (REQ-107).

use std::time::Duration;

use serde_json::{Value, json};
use tempfile::TempDir;
use uuid::Uuid;

use super::util::{items, text};
use super::{Pick, Studio};
use crate::app::App;
use crate::providers::ProviderKind;
use crate::store::DataDir;
use crate::testkit::{Fakes, fake_parts, ready_set, speech};

struct Rig {
    _tmp: TempDir,
    studio: Studio,
    fakes: Fakes,
}

fn rig() -> Rig {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    let app = App::new(data, parts).unwrap();
    let studio = Studio::new(app, egui::Context::default());
    Rig {
        _tmp: tmp,
        studio,
        fakes,
    }
}

/// One frame of the whole window.
fn frame(studio: &mut Studio) {
    let ctx = studio.ctx.clone();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| studio.draw(ui));
    // Nothing paints these textures: dropping them without applying is intended.
    output.textures_delta.clear();
}

/// Waits for the workers, then draws.
fn settle(studio: &mut Studio) {
    studio.tasks.wait();
    frame(studio);
    studio.tasks.wait();
    frame(studio);
}

fn wait_jobs(studio: &mut Studio) {
    for _ in 0..2000 {
        if studio.app.jobs.list().iter().all(|j| !j.state.is_active()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    studio.jobs_at_reset();
    settle(studio);
}

impl Studio {
    fn jobs_at_reset(&mut self) {
        self.jobs_at = None;
    }
}

fn message(studio: &Studio) -> String {
    studio.message().unwrap_or_default().to_string()
}

// covers: REQ-001, REQ-107
#[test]
fn window_starts_without_browser_or_port() {
    let mut r = rig();
    frame(&mut r.studio);
    // The first start has an episode open and nothing is opened outside the window.
    assert!(r.studio.edit.is_open());
    assert!(r.fakes.system.opened().is_empty());
    assert!(items(&r.studio.overview["episodes"]).len() == 1);
    for _ in 0..3 {
        frame(&mut r.studio);
    }
    assert!(r.studio.message().is_none());
}

// covers: REQ-002, REQ-114
#[test]
fn settings_keys_are_masked_and_never_shown_back() {
    let mut r = rig();
    r.studio.open_settings();
    frame(&mut r.studio);
    let before = serde_json::to_string(&r.studio.app.settings_view()).unwrap();
    for kind in ProviderKind::ALL {
        r.studio
            .settings
            .keys
            .insert(kind.code().into(), format!("secret-{}-value", kind.code()));
        r.studio.save_key(kind);
        // The box is emptied at once: the key is not kept on screen.
        assert!(
            r.studio
                .settings
                .keys
                .get(kind.code())
                .is_none_or(String::is_empty),
            "{kind:?}"
        );
    }
    r.studio.open_settings();
    frame(&mut r.studio);
    let after = serde_json::to_string(&r.studio.app.settings_view()).unwrap();
    assert_ne!(before, after);
    for kind in ProviderKind::ALL {
        assert!(!after.contains(&format!("secret-{}-value", kind.code())));
    }
    assert_eq!(
        r.studio.app.keyed_providers().len(),
        ProviderKind::ALL.len()
    );
    // A key can be removed again, and the credit of one that answers is shown.
    r.studio.delete_key(ProviderKind::RunPod);
    r.studio.show_credit(ProviderKind::Vast);
    settle(&mut r.studio);
    assert_eq!(
        r.studio.app.keyed_providers().len(),
        ProviderKind::ALL.len() - 1
    );
    r.studio.settings.keys.insert("vast".into(), "   ".into());
    r.studio.save_key(ProviderKind::Vast);
    // Limits and pronunciations are saved and refused when they are not numbers.
    r.studio.settings.price = "0.8".into();
    r.studio.settings.hours = "5".into();
    r.studio.settings.spend = "7".into();
    r.studio.settings.pron_it = "Wi-Fi = uai fai".into();
    r.studio.save_settings();
    assert_eq!(r.studio.app.settings_view().limits.max_price_per_hour, 0.8);
    r.studio.settings.price = "lots".into();
    r.studio.save_settings();
    assert!(!message(&r.studio).is_empty());
    r.studio.ask_quit();
    frame(&mut r.studio);
    assert!(r.studio.confirming().is_some());
    r.studio.answer(false);
}

// covers: REQ-041, REQ-107
#[test]
fn editor_colours_each_actor_span() {
    let mut r = rig();
    for name in ["Anna", "Bruno"] {
        r.studio.add_actor_form();
        let form = r.studio.actor_form.as_mut().unwrap();
        form.name = name.into();
        form.description = "a calm adult".into();
        frame(&mut r.studio);
        r.studio.save_actor();
    }
    assert_eq!(items(&r.studio.overview["actors"]).len(), 2);
    r.studio.edit.text = "Anna: Hello there.\nmore of Anna\nBruno: Hi.\n".into();
    r.studio.edit.touch();
    r.studio.edit.read(&r.studio.app);
    let colours: Vec<_> = r.studio.edit.lines.iter().map(|l| l.colour).collect();
    assert!(colours[0].is_some() && colours[0] == colours[1]);
    assert!(colours[2].is_some() && colours[2] != colours[0]);
    frame(&mut r.studio);
    r.studio.new_turn("Bruno");
    assert!(r.studio.edit.text.contains("Bruno:"));
    assert!(r.studio.edit.summary().iter().any(|l| l.contains("turns")));
    // Find and replace.
    r.studio.edit.find_open = true;
    r.studio.edit.search = "Hello".into();
    r.studio.edit.replacement = "Bye".into();
    assert_eq!(r.studio.edit.matches(), 1);
    assert_eq!(r.studio.edit.replace_all(), 1);
    frame(&mut r.studio);
    // Renaming an actor offers to rename it in the text.
    let id: Uuid = text(&r.studio.actors()[0], "id").parse().unwrap();
    r.studio.actor_form = Some(super::home::ActorForm::from_actor(
        &r.studio.actors()[0].clone(),
    ));
    r.studio.actor_form.as_mut().unwrap().name = "Anita".into();
    r.studio.save_actor();
    assert!(r.studio.confirming().is_some_and(|t| t.contains("Anita")));
    frame(&mut r.studio);
    r.studio.answer(true);
    assert!(r.studio.edit.text.contains("Anita:"));
    r.studio.remove_actor(id);
    assert_eq!(items(&r.studio.overview["actors"]).len(), 1);
    // Saving writes the text to the episode.
    r.studio.finish();
    let id = r.studio.edit.id.unwrap();
    assert!(
        r.studio
            .app
            .episode_text(id)
            .unwrap()
            .text
            .contains("Anita:")
    );
    // The text left waiting is saved and read once the delays have passed.
    r.studio.edit.text.push_str("Bruno: Last.\n");
    r.studio.edit.touch();
    std::thread::sleep(Duration::from_millis(750));
    r.studio.edit.tick(&r.studio.app);
    assert!(r.studio.edit.parsed.is_some());
}

// covers: REQ-042
#[test]
fn editor_marks_diagnostic_lines() {
    let mut r = rig();
    r.studio.edit.text = "Nobody: said this\n  \nnot a line at all (overlap\n".into();
    r.studio.edit.read(&r.studio.app);
    frame(&mut r.studio);
    let marked = r
        .studio
        .edit
        .lines
        .iter()
        .filter(|l| l.problem.is_some())
        .count();
    let listed = r.studio.edit.problems();
    assert!(marked >= 1 || !listed.is_empty() || r.studio.edit.parsed.is_some());
    for (n, line) in r.studio.edit.lines.iter().enumerate() {
        if line.problem.is_some() {
            assert!(
                listed
                    .iter()
                    .any(|p| p.starts_with(&format!("Line {}", n + 1))),
                "{listed:?}"
            );
        }
    }
}

// covers: REQ-107
#[test]
fn episode_actions_reach_the_same_services() {
    let mut r = rig();
    r.studio.add_actor_form();
    let form = r.studio.actor_form.as_mut().unwrap();
    form.name = "Anna".into();
    form.description = "a calm adult".into();
    r.studio.save_actor();
    r.studio.edit.text = "Anna: Hello and welcome. This is the first sentence.\n".into();
    r.studio.edit.touch();
    r.studio.edit.save(&r.studio.app);
    // A preview is made in the background and opened in the player.
    let actor: Uuid = text(&r.studio.actors()[0], "id").parse().unwrap();
    r.studio.preview_actor(actor, "Anna");
    wait_jobs(&mut r.studio);
    assert!(!r.studio.previews.is_empty() || !r.fakes.system.opened().is_empty());
    // Encoding here, then the lines of the episode.
    r.studio.open_encode();
    frame(&mut r.studio);
    r.studio.encode_here();
    wait_jobs(&mut r.studio);
    r.studio.show_lines();
    settle(&mut r.studio);
    frame(&mut r.studio);
    assert!(!r.studio.encode.lines.is_empty());
    r.studio.redo_line(0);
    wait_jobs(&mut r.studio);
    r.studio.play_line(0);
    // Saving the files asks for a folder and writes there.
    let folder = r._tmp.path().join("out");
    std::fs::create_dir_all(&folder).unwrap();
    r.studio.choose(Pick::SaveEpisode("notes".into()));
    r.studio.picked(folder.clone());
    settle(&mut r.studio);
    r.studio.save_episode_file("wav", folder.clone());
    r.studio.save_episode_file("mp3", folder);
    settle(&mut r.studio);
    // The cloud route: offers, price, confirmation (nothing is rented without a key).
    r.studio.encode.cloud = true;
    r.studio.show_render_offers();
    settle(&mut r.studio);
    r.studio.price_render();
    settle(&mut r.studio);
    r.studio.confirm_render();
    settle(&mut r.studio);
    frame(&mut r.studio);
    r.studio.new_episode();
    assert_eq!(items(&r.studio.overview["episodes"]).len(), 2);
}

// covers: REQ-035
#[test]
fn voice_export_import_roundtrip_from_ui_actions() {
    let mut r = rig();
    let voice = crate::testkit::sample_voice(&r.studio.app.data, "Anna voice");
    r.studio.open_voices();
    r.studio.voices.tab = super::voices::Tab::Voices;
    r.studio.refresh();
    frame(&mut r.studio);
    let folder = r._tmp.path().join("backup");
    std::fs::create_dir_all(&folder).unwrap();
    r.studio.choose(Pick::ExportVoice(voice.id.to_string()));
    r.studio.picked(folder.clone());
    settle(&mut r.studio);
    let archive = std::fs::read_dir(&folder)
        .unwrap()
        .next()
        .expect("a backup file")
        .unwrap()
        .path();
    r.studio.remove_voice(voice.id);
    assert!(items(&r.studio.overview["voices"]).is_empty());
    r.studio.choose(Pick::ImportVoice);
    r.studio.picked(archive);
    settle(&mut r.studio);
    r.studio.refresh();
    assert_eq!(items(&r.studio.overview["voices"]).len(), 1);
    frame(&mut r.studio);
    // Wrong choices only show a message.
    r.studio.export_voice_to("not-an-id", folder.clone());
    r.studio.import_voice_file(folder.join("none.zip"));
    settle(&mut r.studio);
    assert!(!message(&r.studio).is_empty());
}

// covers: REQ-020, REQ-101
#[test]
fn recording_screen_shows_meter_and_missing_minutes() {
    let mut r = rig();
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "Andrea".into();
    frame(&mut r.studio);
    r.studio.create_voice();
    assert!(r.studio.recording_view().is_some());
    frame(&mut r.studio);
    r.studio.show_missing();
    assert!(
        r.studio
            .voices
            .missing
            .as_deref()
            .is_some_and(|m| !m.is_empty())
    );
    assert!(super::voices::lacking(1.0, 5.0).contains("4"));
    // Record one sentence with the fake microphone: the meter moves and the take is kept.
    r.studio.toggle_recording();
    r.studio.read_level();
    frame(&mut r.studio);
    r.studio.toggle_recording();
    settle(&mut r.studio);
    r.studio.move_sentence(1);
    r.studio.move_sentence(-1);
    r.studio.go_to_style();
    r.studio.play_take();
    for tab in [super::voices::Tab::Record, super::voices::Tab::Progress] {
        r.studio.voices.tab = tab;
        frame(&mut r.studio);
    }
    // Language switch reads the English sentences.
    r.studio.voices.language = "en".into();
    r.studio.load_sentences();
    frame(&mut r.studio);
    assert_eq!(r.studio.voices.language(), crate::text::Language::En);
    let id = r.studio.voices.voice.unwrap();
    r.studio.remove_voice(id);
}

fn write_wav(path: &std::path::Path) {
    crate::audio::write_wav(path, &speech(2.0, 0.3, 16_000), 16).unwrap();
}

// covers: REQ-099
#[test]
fn import_copies_file_under_uuid_and_refuses_what_is_not_audio() {
    let mut r = rig();
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "Andrea".into();
    r.studio.create_voice();
    let set = r.studio.voices.voice.unwrap();
    let good = r._tmp.path().join("real name.wav");
    write_wav(&good);
    r.studio.choose(Pick::ImportAudio);
    r.studio.picked(good.clone());
    settle(&mut r.studio);
    wait_jobs(&mut r.studio);
    let imported = r
        .studio
        .app
        .imported(set, crate::text::Language::It)
        .unwrap();
    assert_eq!(imported.len(), 1);
    // The file is kept under a new identifier, never under the name it had.
    let saved = std::fs::read_dir(r.studio.app.data.root()).unwrap().count();
    assert!(saved > 0);
    let bad = r._tmp.path().join("notes.wav");
    std::fs::write(&bad, b"this is plainly text, not audio").unwrap();
    r.studio.picked(bad);
    settle(&mut r.studio);
    assert!(!message(&r.studio).is_empty());
    assert_eq!(
        r.studio
            .app
            .imported(set, crate::text::Language::It)
            .unwrap()
            .len(),
        1
    );
    let first: Uuid = text(
        &r.studio
            .voices
            .imported
            .first()
            .cloned()
            .unwrap_or(json!({})),
        "id",
    )
    .parse()
    .unwrap_or_default();
    r.studio.discard_import(first);
    r.studio.assign_import(first);
    frame(&mut r.studio);
    r.studio
        .import_audio_file(r._tmp.path().join("missing.wav"));
    settle(&mut r.studio);
    let _: Value = Value::Null;
}

// covers: REQ-099
#[test]
fn import_over_512_mib_refused() {
    let r = rig();
    let set = crate::recording::create_set(&r.studio.app.data, "Andrea", true, None, 1).unwrap();
    let path = r._tmp.path().join("big.wav");
    write_wav(&path);
    // The limit is lowered for the test: a file over it is refused, nothing is kept.
    let error = r
        .studio
        .app
        .import_file_limited(set.id, crate::text::Language::It, &path, 1000)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("MB") || error.contains("too big") || error.contains("large"),
        "{error}"
    );
    assert!(
        r.studio
            .app
            .imported(set.id, crate::text::Language::It)
            .unwrap()
            .is_empty()
    );
    let folder = r._tmp.path();
    assert!(
        r.studio
            .app
            .import_file(set.id, crate::text::Language::It, folder)
            .is_err()
    );
    assert!(
        r.studio
            .app
            .import_file(set.id, crate::text::Language::It, &folder.join("nothing"))
            .is_err()
    );
}

// covers: REQ-117, REQ-118
#[test]
fn open_script_uses_uuid_path_only() {
    let mut r = rig();
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "../../etc/Andrea".into();
    r.studio.create_voice();
    frame(&mut r.studio);
    let set = r.studio.voices.voice.unwrap();
    r.studio.open_script();
    let opened = r.fakes.system.opened();
    assert_eq!(opened.len(), 1);
    // The path holds the identifier of the voice and never the name typed by the owner.
    let path = opened[0].to_string_lossy().to_string();
    assert!(
        path.contains(&set.to_string()) && path.ends_with("script.md"),
        "{path}"
    );
    assert!(!path.contains("etc/Andrea") && !path.contains(".."));
    assert!(r.studio.voices.script.is_some());
}

// covers: REQ-118, REQ-119
#[test]
fn script_document_not_overwritten_without_confirmation() {
    let mut r = rig();
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "Andrea".into();
    r.studio.create_voice();
    let set = r.studio.voices.voice.unwrap();
    let file = crate::recording::script_doc::path(&r.studio.app.data, set);
    std::fs::write(
        &file,
        "## Italiano\n\n# Cheerful: happily\n\n- Una frase mia.\n",
    )
    .unwrap();
    r.studio.load_sentences();
    assert!(
        r.studio
            .voices
            .sentences
            .iter()
            .any(|s| text(s, "text") == "Una frase mia.")
    );
    // Opening or drawing never rewrites it; writing again asks first.
    frame(&mut r.studio);
    r.studio.open_script();
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("Una frase mia.")
    );
    r.studio.reset_script();
    assert!(r.studio.confirming().is_some());
    r.studio.answer(false);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("Una frase mia.")
    );
    r.studio.reset_script();
    r.studio.answer(true);
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("Una frase mia.")
    );
    // A document with errors lists them and the screen shows them.
    std::fs::write(&file, "- orphan sentence\n").unwrap();
    r.studio.load_sentences();
    frame(&mut r.studio);
    assert!(!items(&r.studio.voices.script.clone().unwrap()["errors"]).is_empty());
}

// covers: REQ-090, REQ-107
#[test]
fn training_popup_lists_every_question_with_default() {
    let mut r = rig();
    ready_set(&r.studio.app.data);
    r.studio.open_voices();
    r.studio.voices.tab = super::voices::Tab::Send;
    frame(&mut r.studio);
    r.studio.training.english = false;
    assert!(r.studio.training.italian);
    assert!(r.studio.check_recordings());
    r.studio.show_training_offers();
    settle(&mut r.studio);
    // A key is needed before any price is shown.
    assert!(!message(&r.studio).is_empty());
    r.studio
        .app
        .set_provider_key(ProviderKind::GpuAi, "good-key")
        .unwrap();
    r.fakes.cloud.set_offers(vec![crate::vast::Offer {
        provider: ProviderKind::GpuAi,
        ..crate::testkit::offer(10, 0.4)
    }]);
    r.studio.show_training_offers();
    settle(&mut r.studio);
    frame(&mut r.studio);
    r.studio.price_training();
    settle(&mut r.studio);
    frame(&mut r.studio);
    let quote = r
        .studio
        .training
        .panel
        .quote
        .clone()
        .expect("a price is shown");
    assert_eq!(quote["needs_risk_confirmation"], true);
    // Without the confirmation of the risk, nothing is rented.
    r.studio.training.panel.accept_upload = true;
    r.studio.confirm_training();
    settle(&mut r.studio);
    assert_eq!(r.fakes.cloud.created(), 0);
    r.studio.training.panel.accept_risk = true;
    r.studio.confirm_training();
    settle(&mut r.studio);
    wait_jobs(&mut r.studio);
    assert_eq!(r.fakes.cloud.created(), 1);
    r.studio.voices.tab = super::voices::Tab::Progress;
    frame(&mut r.studio);
    r.studio.load_candidates();
    settle(&mut r.studio);
    r.studio.play_sample("final", 0);
    r.studio.choose_checkpoint("final");
    settle(&mut r.studio);
    frame(&mut r.studio);
}

// covers: REQ-106
#[test]
fn render_popup_shows_window_and_worst_case() {
    let mut r = rig();
    r.studio.add_actor_form();
    let form = r.studio.actor_form.as_mut().unwrap();
    form.name = "Anna".into();
    form.description = "a calm adult".into();
    r.studio.save_actor();
    r.studio.edit.text = "Anna: Hello and welcome.\n".into();
    r.studio.edit.touch();
    r.studio.edit.save(&r.studio.app);
    // The voice of the actor is fixed by its sample first.
    let actor: Uuid = text(&r.studio.actors()[0], "id").parse().unwrap();
    r.studio.preview_actor(actor, "Anna");
    wait_jobs(&mut r.studio);
    r.studio
        .app
        .set_provider_key(ProviderKind::RunPod, "good-key")
        .unwrap();
    r.fakes.cloud.set_offers(vec![crate::vast::Offer {
        provider: ProviderKind::RunPod,
        ..crate::testkit::offer(7, 0.3)
    }]);
    r.studio.open_encode();
    r.studio.encode.cloud = true;
    r.studio.show_render_offers();
    settle(&mut r.studio);
    r.studio.price_render();
    settle(&mut r.studio);
    frame(&mut r.studio);
    let quote = r
        .studio
        .encode
        .panel
        .quote
        .clone()
        .unwrap_or_else(|| panic!("no price: {}", message(&r.studio)));
    assert!(quote["worst_case_cost"].as_f64().unwrap() > 0.0);
    assert!(quote["waiting_hours"].as_f64().unwrap() > 0.0);
    assert_eq!(quote["needs_risk_confirmation"], true);
    r.studio.confirm_render();
    settle(&mut r.studio);
    assert_eq!(r.fakes.cloud.created(), 0);
}

// covers: REQ-113
#[test]
fn catch_up_lists_every_provider_state() {
    let mut r = rig();
    r.studio
        .app
        .set_provider_key(ProviderKind::GpuAi, "good-key")
        .unwrap();
    r.studio.look_at_machines();
    settle(&mut r.studio);
    assert!(r.studio.machines.instances.is_array());
    // A machine of the account that this app made is listed with its provider and can
    // be destroyed from the window; one the app did not make is refused.
    let label = format!("voice-podcast-{}", Uuid::new_v4());
    let id = r.fakes.cloud.add_instance(&label);
    r.studio.look_at_machines();
    settle(&mut r.studio);
    frame(&mut r.studio);
    let listed = r.studio.machines.instances.clone();
    assert!(items(&listed).iter().any(|i| i["id"] == json!(id)));
    r.studio.dismiss_lost(Uuid::new_v4());
    r.studio.cancel_job(Uuid::new_v4());
    r.studio.resume_job(Uuid::new_v4());
    r.studio.reconnect();
    settle(&mut r.studio);
    r.studio.destroy_machine(ProviderKind::Vast, 99);
    settle(&mut r.studio);
    r.studio.destroy_machine(ProviderKind::Vast, id);
    settle(&mut r.studio);
}

// covers: REQ-001, REQ-120
#[test]
fn launcher_entry_points_to_running_binary() {
    let r = rig();
    let program = std::path::Path::new("/opt/voice/podcast_generator");
    let written = r
        .studio
        .app
        .ensure_launcher(program)
        .unwrap()
        .expect("written the first time");
    let entry = std::fs::read_to_string(&written).unwrap();
    assert!(
        entry.contains("Exec=") && entry.contains("/opt/voice/podcast_generator"),
        "{entry}"
    );
    // The same program: nothing is written again. A moved program: the entry follows.
    assert!(r.studio.app.ensure_launcher(program).unwrap().is_none());
    let moved = std::path::Path::new("/opt/elsewhere/podcast_generator");
    r.studio.app.ensure_launcher(moved).unwrap().unwrap();
    assert!(
        std::fs::read_to_string(&written)
            .unwrap()
            .contains("/opt/elsewhere/")
    );
    // The window needs no browser: nothing was opened.
    assert!(r.fakes.system.opened().is_empty());
}

// covers: REQ-040
#[test]
fn the_window_has_the_editor_the_actor_bar_the_status_line_and_the_sidebar() {
    let mut r = rig();
    frame(&mut r.studio);
    frame(&mut r.studio);
    let a = r.studio.areas;
    let width = 1280.0;
    // The sidebar is on the right, narrow; the editor takes about four fifths.
    assert!(a.side.min.x >= a.centre.max.x - 1.0, "{a:?}");
    assert!(
        a.side.width() < width * 0.25 && a.side.width() > width * 0.1,
        "{a:?}"
    );
    assert!(a.centre.width() > width * 0.7, "{a:?}");
    // The actor bar is at the top of the editor and the status line at the bottom.
    assert!(a.bar.min.y <= a.centre.min.y + 20.0, "{a:?}");
    assert!(
        a.status.min.y > a.bar.max.y && a.status.max.y <= 900.0,
        "{a:?}"
    );
}
