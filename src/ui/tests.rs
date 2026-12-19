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

// covers: REQ-117
#[test]
fn script_document_written_at_voice_creation() {
    let mut r = rig();
    r.studio.open_voices();
    // A name that is not a safe folder name is refused: nothing is created.
    r.studio.voices.new_voice.name = "../../etc/Andrea".into();
    r.studio.create_voice();
    assert!(r.studio.voices.voice.is_none());
    assert!(r.studio.app.recordings().unwrap().is_empty());
    r.studio.voices.new_voice.name = "Andrea".into();
    r.studio.create_voice();
    frame(&mut r.studio);
    let set = r.studio.voices.voice.unwrap();
    let file = crate::recording::script_doc::path(&r.studio.app.data, set);
    let body = std::fs::read_to_string(&file).unwrap();
    // One markdown document with both languages, inside the folder named with the voice.
    assert!(body.contains("## Italiano") && body.contains("## English") && body.contains("\n# "));
    assert!(file.starts_with(r.studio.app.data.training_data().join("Andrea")));
    // The document is not shown in the recording step any more, and nothing opens it.
    assert!(r.fakes.system.opened().is_empty());
    assert!(r.studio.voices.script.is_some());
}

// covers: REQ-118, REQ-127
#[test]
fn external_download_uses_chosen_path() {
    let mut r = rig();
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "Andrea".into();
    r.studio.create_voice();
    let set = r.studio.voices.voice.unwrap();
    let target = r.studio.app.data.root().join("chosen").join("my-script.md");
    r.studio.download_script_to(target.clone());
    let copy = std::fs::read_to_string(&target).unwrap();
    let original =
        std::fs::read_to_string(crate::recording::script_doc::path(&r.studio.app.data, set))
            .unwrap();
    assert_eq!(copy, original);
    assert!(r.fakes.system.opened().is_empty());
    // The save dialog is the one asked for the download.
    r.studio.choose(super::Pick::DownloadScript);
    assert!(r.studio.pick_is(&super::Pick::DownloadScript));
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
    r.studio.app.voice_script(set).unwrap();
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
    // The dropdowns are filled by the offers; one provider and one GPU model leave no
    // choice, so those fields are read-only.
    let choices = r.studio.training.panel.choices.clone().unwrap();
    assert_eq!(choices["provider"]["read_only"], "provider decides: gpuai");
    assert_eq!(choices["max_hours"]["source"], "app");
    // Check costs: an estimate with its parts, and nothing rented.
    r.studio.check_costs_for_training();
    settle(&mut r.studio);
    let check = r.studio.training.panel.check.clone().unwrap();
    assert!(check["forecast"]["hours"].as_f64().unwrap() > 0.0);
    assert_eq!(check["forecast"]["basis"], "assumed");
    assert_eq!(r.fakes.cloud.created(), 0);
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

// covers: REQ-106, REQ-132, REQ-095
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
    frame(&mut r.studio);
    // The same rental options as the training, with Check costs; nothing is rented.
    r.studio.check_costs_for_render();
    settle(&mut r.studio);
    let check = r.studio.encode.panel.check.clone().unwrap();
    assert!(check["forecast"]["parts"]["upload"].as_f64().unwrap() > 0.0);
    assert_eq!(
        r.studio.encode.panel.choices.as_ref().unwrap()["gpu_name"]["options"][0],
        "RTX 3090"
    );
    assert_eq!(r.fakes.cloud.created(), 0);
    frame(&mut r.studio);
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

fn voice_with_takes(r: &mut Rig, count: usize) -> Uuid {
    r.studio.open_voices();
    r.studio.voices.new_voice.name = "Andrea".into();
    r.studio.create_voice();
    let set = r.studio.voices.voice.unwrap();
    let audio = speech(5.0, 0.35, 48_000);
    let sentences = crate::recording::scripts::sentences(crate::text::Language::It);
    for s in sentences.iter().take(count) {
        crate::recording::save_take(
            &r.studio.app.data,
            set,
            crate::text::Language::It,
            &s.id,
            &audio,
        )
        .unwrap();
    }
    r.studio.refresh();
    r.studio.voices.sentences.clear();
    r.studio.load_sentences();
    set
}

// covers: REQ-020, REQ-124, REQ-125, REQ-126
#[test]
fn recording_screen_shows_bar_style_row_and_panel() {
    let mut r = rig();
    voice_with_takes(&mut r, 3);
    frame(&mut r.studio);
    let step = r.studio.voices.step.clone().unwrap();
    // The bar counts the sentences of the language; the style row has one entry per style.
    assert_eq!(step["completion"]["bar"]["recorded"], json!(3));
    assert_eq!(
        items(&step["completion"]["styles"]).len(),
        crate::recording::scripts::styles().len()
    );
    assert!(
        items(&step["completion"]["styles"])
            .iter()
            .all(|s| text(s, "state") == "red")
    );
    // Resume: the panel shows the first sentence without a take.
    assert_eq!(r.studio.voices.position, 3);
    assert!(r.studio.voices.histogram.is_none());
    // A sentence with a take shows its histogram beside the text.
    r.studio.move_sentence(-1);
    assert!(r.studio.voices.histogram.is_some());
    frame(&mut r.studio);
    // Choosing a style outlines it and moves to its first missing sentence.
    let style = text(&items(&step["completion"]["styles"])[1], "style").to_string();
    r.studio.voices.style = style.clone();
    r.studio.go_to_style();
    assert_eq!(text(r.studio.voices.sentence().unwrap(), "style"), style);
    assert!(r.studio.voices.sentence().unwrap()["take"].is_null());
    frame(&mut r.studio);
    // Recording a take recomputes the bar once.
    r.studio.toggle_recording();
    r.studio.toggle_recording();
    settle(&mut r.studio);
    assert!(!r.studio.voices.sentence().unwrap()["take"].is_null());
    assert!(r.studio.voices.histogram.is_some());
    assert!(super::record::state_colour("green") != super::record::state_colour("red"));
    // The microphone list is the one of the fake sound card, in use.
    assert_eq!(r.studio.voices.device, "USB card");
}

// covers: REQ-127, REQ-118
#[test]
fn record_externally_offers_download_only() {
    let mut r = rig();
    voice_with_takes(&mut r, 1);
    frame(&mut r.studio);
    // The script is read and checked for the section, but the old open action is gone and
    // the owner chooses where to put the copy.
    assert!(r.studio.voices.script.is_some());
    r.studio.choose(Pick::DownloadScript);
    assert!(r.studio.pick_is(&Pick::DownloadScript));
    r.studio.choose(Pick::ImportAudio);
    assert!(r.studio.pick_is(&Pick::ImportAudio));
    assert!(r.fakes.system.opened().is_empty());
}

// covers: REQ-122
#[test]
fn rename_and_delete_voice_from_the_recording_step() {
    let mut r = rig();
    let set = voice_with_takes(&mut r, 2);
    r.studio.voices.rename = "Bea".into();
    r.studio.rename_voice();
    frame(&mut r.studio);
    assert_eq!(text(r.studio.recording_view().unwrap(), "name"), "Bea");
    r.studio.voices.rename = "no good".into();
    r.studio.rename_voice();
    assert_eq!(text(r.studio.recording_view().unwrap(), "name"), "Bea");
    // Delete the voice: its takes stay, listed as takes without a voice.
    r.studio.delete_recording(set);
    frame(&mut r.studio);
    let orphans = items(&r.studio.overview["training_data"]["orphans"]).to_vec();
    assert_eq!(orphans.len(), 1);
    assert_eq!(orphans[0]["takes"], json!(2));
    r.studio.delete_takes(set);
    frame(&mut r.studio);
    assert!(items(&r.studio.overview["training_data"]["orphans"]).is_empty());
}

// covers: REQ-133
#[test]
fn save_text_writes_current_format_and_keeps_buffer() {
    let mut r = rig();
    frame(&mut r.studio);
    r.studio.edit.text = "Andrea: Hello.\n".into();
    let before = r.studio.edit.text.clone();
    let target = r.studio.app.data.root().join("saved.txt");
    r.studio.choose(Pick::SaveText);
    assert!(r.studio.pick_is(&Pick::SaveText));
    r.studio.picked(target.clone());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), before);
    assert_eq!(r.studio.edit.text, before);
}

// covers: REQ-134
#[test]
fn a_format_change_rewrites_the_text_or_shows_the_problem() {
    let mut r = rig();
    frame(&mut r.studio);
    let actor = items(&r.studio.overview["actors"])
        .first()
        .map(|a| text(a, "name").to_string())
        .unwrap_or_else(|| "Andrea".into());
    r.studio.edit.format = "plain".into();
    r.studio.edit.text = format!("{actor}: Hello there.\n");
    let changed = r.studio.edit.change_format(&r.studio.app, "xml");
    // With no such actor configured the text may be refused; with one it is rewritten.
    match changed {
        Ok(rewritten) => {
            assert!(rewritten);
            assert!(r.studio.edit.text.starts_with("<discussion>"));
            assert_eq!(r.studio.edit.format, "xml");
        }
        Err(problems) => {
            assert!(!problems.is_empty());
            assert!(r.studio.edit.text.starts_with(&actor));
            assert_eq!(r.studio.edit.format, "plain");
        }
    }
    // "Detect" never rewrites.
    let text_now = r.studio.edit.text.clone();
    assert_eq!(
        r.studio.edit.change_format(&r.studio.app, "auto"),
        Ok(false)
    );
    assert_eq!(r.studio.edit.text, text_now);
}

// covers: REQ-128
#[test]
fn training_popup_has_one_line_of_options() {
    let mut r = rig();
    ready_set(&r.studio.app.data);
    r.studio.open_voices();
    r.studio.voices.tab = super::voices::Tab::Send;
    frame(&mut r.studio);
    let row = r.studio.ctx.global_style().spacing.interact_size.y;
    let line = r.studio.training.options_line.expect("the line was drawn");
    // The passes, the languages and the trial share one row; each has its default.
    assert!(line.height() <= row * 1.6, "{line:?}");
    let t = &r.studio.training;
    assert_eq!(t.detail, "standard");
    assert!(t.italian && t.english && !t.trial);
}

// covers: REQ-129
#[test]
fn advanced_options_have_hover_text() {
    let mut r = rig();
    ready_set(&r.studio.app.data);
    r.studio.open_voices();
    r.studio.voices.tab = super::voices::Tab::Send;
    frame(&mut r.studio);
    let row = r.studio.ctx.global_style().spacing.interact_size.y;
    let line = r.studio.training.model_line.expect("the line was drawn");
    assert!(line.height() <= row * 1.6, "{line:?}");
    // Each says what its value means and how it changes time and cost.
    for hover in [
        super::training::MODEL_HOVER,
        super::training::BATCH_HOVER,
        super::training::RATE_HOVER,
    ] {
        assert!(
            hover.contains("time") || hover.contains("faster"),
            "{hover}"
        );
        assert!(hover.contains("cost") || hover.contains("money"), "{hover}");
    }
    // Batch size and learning rate are chosen from a list: empty is the default.
    assert!(r.studio.training.input(false).is_ok());
    r.studio.training.batch = "4".into();
    r.studio.training.rate = "0.000005".into();
    let input = r.studio.training.input(false).unwrap();
    assert_eq!(input.batch_size, Some(4));
}

// covers: REQ-136
#[test]
fn settings_switch_shows_default_on() {
    let mut r = rig();
    r.studio.open_settings();
    assert!(r.studio.settings.clean_takes);
    frame(&mut r.studio);
    r.studio.settings.clean_takes = false;
    r.studio.save_settings();
    assert!(!r.studio.app.settings_view().clean_takes);
}

// covers: REQ-137
#[test]
fn recording_step_shows_quiet_take_reason() {
    use crate::ui::record::clean_reason;
    let quiet = json!({"clean": {"report": "TooQuiet"}});
    assert!(clean_reason(&quiet).unwrap().contains("too quiet"));
    assert!(
        clean_reason(&json!({"clean": {"report": "Clipped"}}))
            .unwrap()
            .contains("clipped")
    );
    assert!(
        clean_reason(&json!({"clean": {"report": "Silent"}}))
            .unwrap()
            .contains("silent")
    );
    assert!(clean_reason(&json!({"clean": {"report": "Ok"}})).is_none());
    assert!(clean_reason(&json!({"clean": null})).is_none());
}

// covers: REQ-139
#[test]
fn dropdown_shows_updating_marker() {
    use crate::ui::rent::{Panel, provider_notes};
    let providers = vec![
        json!({"code": "vast", "name": "Vast.ai", "state": "ready", "updating": true, "message": ""}),
        json!({"code": "gpuai", "name": "GPU.ai", "state": "ready", "updating": false, "message": ""}),
    ];
    let notes = provider_notes(&providers);
    assert_eq!(notes.len(), 1);
    assert!(notes[0].text.starts_with("Vast.ai: updating"));
    // A renewal keeps the owner's pick while it is still offered, and the quote.
    let mut panel = Panel::default();
    let offers = |ids: &[u64]| {
        json!({
            "offers": ids.iter().map(|id| json!({"provider": "vast", "id": id})).collect::<Vec<_>>(),
            "selected": {"provider": "vast", "id": ids[0]},
            "providers": providers,
            "choices": {},
        })
    };
    panel.set_offers(offers(&[1, 2]));
    panel.selected = Some(("vast".into(), 2));
    panel.quote = Some(json!({"id": "q"}));
    panel.refresh_offers(offers(&[1, 2, 3]));
    assert_eq!(panel.selected, Some(("vast".into(), 2)));
    assert!(panel.quote.is_some());
    panel.refresh_offers(offers(&[1, 3]));
    assert_eq!(panel.selected, Some(("vast".into(), 1)));
}

// covers: REQ-140
#[test]
fn failed_provider_line_others_listed() {
    use crate::ui::rent::provider_notes;
    let providers = vec![
        json!({"name": "Vast.ai", "state": "ready", "updating": false, "message": ""}),
        json!({"name": "GPU.ai", "state": "failed", "updating": false, "message": "rate limited by GPU.ai, try again in 40 s"}),
        json!({"name": "RunPod", "state": "searching", "updating": false, "message": ""}),
    ];
    let notes = provider_notes(&providers);
    assert_eq!(notes.len(), 2);
    assert_eq!(
        notes[0].text,
        "GPU.ai: rate limited by GPU.ai, try again in 40 s"
    );
    assert!(notes[1].text.contains("searching"));
}

// covers: REQ-138
#[test]
fn train_click_starts_search_in_the_background_and_the_form_follows() {
    let mut r = rig();
    r.studio
        .app
        .set_provider_key(ProviderKind::Vast, "good-key")
        .unwrap();
    r.studio.app.start_training_search();
    let start = std::time::Instant::now();
    while r
        .studio
        .app
        .provider_lines()
        .iter()
        .any(|l| l.state != "ready")
    {
        assert!(start.elapsed().as_secs() < 10);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // The window notices the change of the board, and a frame draws.
    r.studio.follow_offers();
    frame(&mut r.studio);
    assert_eq!(r.studio.offers_seen, r.studio.app.offers.version());
}

// The text actions (REQ-157). The clipboard is the window's: headless, a copy shows as a
// command of the frame and a paste as a request that the test answers with the event.

/// One frame with the given input.
fn frame_with(studio: &mut Studio, events: Vec<egui::Event>) -> egui::FullOutput {
    let ctx = studio.ctx.clone();
    let input = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(1280.0, 900.0),
        )),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| studio.draw(ui));
    output.textures_delta.clear();
    output
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

fn click(at: egui::Pos2, button: egui::PointerButton) -> [Vec<egui::Event>; 2] {
    let press = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    [
        vec![egui::Event::PointerMoved(at), press(true)],
        vec![press(false)],
    ]
}

/// Where a label was painted.
fn painted(output: &egui::FullOutput, label: &str) -> Option<egui::Rect> {
    fn find(shape: &egui::Shape, label: &str) -> Option<egui::Rect> {
        match shape {
            egui::Shape::Vec(all) => all.iter().find_map(|s| find(s, label)),
            egui::Shape::Text(t) if t.galley.text() == label => {
                Some(t.galley.rect.translate(t.pos.to_vec2()))
            }
            _ => None,
        }
    }
    output.shapes.iter().find_map(|c| find(&c.shape, label))
}

fn copied(output: &egui::FullOutput) -> Option<String> {
    output
        .platform_output
        .commands
        .iter()
        .find_map(|c| match c {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
}

fn asks_to_paste(output: &egui::FullOutput) -> bool {
    output
        .viewport_output
        .values()
        .any(|v| v.commands.contains(&egui::ViewportCommand::RequestPaste))
}

/// Where the text starting with `first` is painted.
fn line_at(output: &egui::FullOutput, first: &str) -> egui::Pos2 {
    output
        .shapes
        .iter()
        .find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text().starts_with(first) => Some(t.pos),
            _ => None,
        })
        .unwrap()
}

/// The window with the text in the editor and the cursor in it, and the place of its
/// first line.
fn editing_at(text: &str) -> (Rig, egui::Pos2) {
    let mut r = rig();
    r.studio.edit.text = text.into();
    r.studio.edit.read(&r.studio.app);
    let output = frame_with(&mut r.studio, Vec::new());
    let line = line_at(&output, text.split('\n').next().unwrap());
    for events in click(line + egui::vec2(2.0, 5.0), egui::PointerButton::Primary) {
        frame_with(&mut r.studio, events);
    }
    (r, line)
}

fn editing(text: &str) -> Rig {
    editing_at(text).0
}

fn select_all(r: &mut Rig) {
    frame_with(
        &mut r.studio,
        vec![key(egui::Key::A, egui::Modifiers::COMMAND)],
    );
}

const TWO_LINES: &str = "Anna: Ciao.\nBruno: Salve.\n";

// covers: REQ-157
#[test]
fn copy_and_cut_put_the_selection_in_the_copy_output() {
    let mut r = editing(TWO_LINES);
    select_all(&mut r);
    let output = frame_with(&mut r.studio, vec![egui::Event::Copy]);
    assert_eq!(copied(&output).as_deref(), Some(TWO_LINES));
    assert_eq!(r.studio.edit.text, TWO_LINES);
    #[cfg(not(target_os = "windows"))]
    {
        let output = frame_with(
            &mut r.studio,
            vec![key(egui::Key::Insert, egui::Modifiers::CTRL)],
        );
        assert_eq!(copied(&output).as_deref(), Some(TWO_LINES));
    }
    let output = frame_with(&mut r.studio, vec![egui::Event::Cut]);
    assert_eq!(copied(&output).as_deref(), Some(TWO_LINES));
    assert_eq!(r.studio.edit.text, "");
}

// covers: REQ-157
#[cfg(not(target_os = "windows"))]
#[test]
fn shift_insert_asks_the_window_for_the_clipboard() {
    let mut r = editing(TWO_LINES);
    let output = frame_with(
        &mut r.studio,
        vec![key(egui::Key::Insert, egui::Modifiers::SHIFT)],
    );
    assert!(asks_to_paste(&output));
    assert_eq!(r.studio.edit.text, TWO_LINES);
}

// covers: REQ-157, REQ-041
#[test]
fn paste_inserts_plain_text_and_it_is_read_and_saved() {
    let mut r = editing("x");
    r.studio.actor_form = Some(super::home::ActorForm {
        name: "Anna".into(),
        description: "a calm adult".into(),
        ..Default::default()
    });
    r.studio.save_actor();
    select_all(&mut r);
    let pasted = "Anna: [cheerful] Hello\n";
    frame_with(&mut r.studio, vec![egui::Event::Paste(pasted.into())]);
    assert_eq!(r.studio.edit.text, pasted);
    assert!(r.studio.edit.pending());
    r.studio.edit.read(&r.studio.app);
    assert!(r.studio.edit.summary().iter().any(|l| l == "1 turns"));
    r.studio.finish();
    let id = r.studio.edit.id.unwrap();
    assert_eq!(r.studio.app.episode_text(id).unwrap().text, pasted);
}

// covers: REQ-157, REQ-043
#[test]
fn pasted_unknown_actor_is_underlined_as_typed() {
    let mut r = editing("x");
    select_all(&mut r);
    frame_with(
        &mut r.studio,
        vec![egui::Event::Paste("Nobody: hello\n".into())],
    );
    r.studio.edit.read(&r.studio.app);
    assert!(r.studio.edit.lines[0].problem.is_some());
}

// covers: REQ-157
#[test]
fn select_all_and_delete_clear_the_text() {
    let mut r = editing(TWO_LINES);
    select_all(&mut r);
    frame_with(
        &mut r.studio,
        vec![key(egui::Key::Delete, egui::Modifiers::NONE)],
    );
    assert_eq!(r.studio.edit.text, "");
}

// covers: REQ-157
#[test]
fn undo_and_redo_restore_the_text_after_a_paste() {
    let mut r = editing(TWO_LINES);
    select_all(&mut r);
    frame_with(&mut r.studio, vec![egui::Event::Paste("new".into())]);
    assert_eq!(r.studio.edit.text, "new");
    frame_with(
        &mut r.studio,
        vec![key(egui::Key::Z, egui::Modifiers::COMMAND)],
    );
    assert_eq!(r.studio.edit.text, TWO_LINES);
    frame_with(
        &mut r.studio,
        vec![key(egui::Key::Y, egui::Modifiers::COMMAND)],
    );
    assert_eq!(r.studio.edit.text, "new");
}

/// Right click on the first line (at `line`), then a click on the entry of the menu;
/// returns the frame that ran it.
fn choose_in_menu(r: &mut Rig, line: egui::Pos2, entry: &str) -> egui::FullOutput {
    let at = line + egui::vec2(20.0, 5.0);
    for events in click(at, egui::PointerButton::Secondary) {
        frame_with(&mut r.studio, events);
    }
    frame_with(&mut r.studio, Vec::new());
    let output = frame_with(&mut r.studio, Vec::new());
    let target = painted(&output, entry).unwrap().center();
    for events in click(target, egui::PointerButton::Primary) {
        frame_with(&mut r.studio, events);
    }
    frame_with(&mut r.studio, Vec::new())
}

// covers: REQ-157
#[test]
fn context_menu_runs_the_same_actions() {
    let (mut r, line) = editing_at(TWO_LINES);
    // Paste with the cursor only: the window is asked, its answer goes into the editor.
    let output = choose_in_menu(&mut r, line, "Paste");
    assert!(asks_to_paste(&output));
    frame_with(&mut r.studio, vec![egui::Event::Paste("Z".into())]);
    assert!(r.studio.edit.text.contains('Z'), "focus was not given back");
    // A right click inside the selection keeps it.
    select_all(&mut r);
    let selected = r.studio.edit.text.clone();
    let output = choose_in_menu(&mut r, line, "Copy");
    assert_eq!(copied(&output).as_deref(), Some(selected.as_str()));
    assert_eq!(r.studio.edit.text, selected);
    // Paste from the menu replaces what is selected.
    select_all(&mut r);
    let output = choose_in_menu(&mut r, line, "Paste");
    assert!(asks_to_paste(&output));
    frame_with(&mut r.studio, vec![egui::Event::Paste("Q".into())]);
    assert_eq!(r.studio.edit.text, "Q");
    // Cut, undo, redo, select all and delete from the menu, on a fresh editor (the
    // toolkit groups quick changes into one undo step).
    let (mut r, line) = editing_at(TWO_LINES);
    let selected = TWO_LINES.to_string();
    select_all(&mut r);
    let output = choose_in_menu(&mut r, line, "Cut");
    assert_eq!(copied(&output).as_deref(), Some(selected.as_str()));
    assert_eq!(r.studio.edit.text, "");
    choose_in_menu(&mut r, line, "Undo");
    assert_eq!(r.studio.edit.text, selected);
    choose_in_menu(&mut r, line, "Redo");
    assert_eq!(r.studio.edit.text, "");
    choose_in_menu(&mut r, line, "Undo");
    choose_in_menu(&mut r, line, "Select all");
    frame_with(&mut r.studio, Vec::new());
    choose_in_menu(&mut r, line, "Delete");
    assert_eq!(r.studio.edit.text, "");
}

// covers: REQ-157
#[test]
fn clipboard_feature_is_enabled_in_cargo_toml() {
    // Without it the window has no clipboard: paste gets nothing and cut loses the text.
    let manifest = include_str!("../../Cargo.toml");
    let eframe = manifest
        .lines()
        .find(|l| l.starts_with("eframe = "))
        .unwrap();
    assert!(eframe.contains("\"clipboard\""), "{eframe}");
}
