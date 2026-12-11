// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The recording step, the training data folder and Save text, through the application.

use super::*;
use crate::testkit::{fake_parts, recorded_set};
use crate::text::Language;

fn setup() -> (tempfile::TempDir, Arc<App>) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (parts, _fakes) = fake_parts(&data, &tmp.path().join("apps"));
    (tmp, App::new(data, parts).unwrap())
}

// covers: REQ-020, REQ-124, REQ-125, REQ-126
#[test]
fn recording_step_reports_bar_and_panel() {
    let (_tmp, app) = setup();
    let set = recorded_set(&app.data, 3);
    let step = app.recording_step(set.id, Language::It, None).unwrap();
    // Resume: the first sentence without a take.
    assert_eq!(step.next, Some(3));
    assert_eq!(step.completion.bar.recorded, 3);
    let styles = &step.completion.styles;
    assert_eq!(styles.len(), crate::recording::scripts::styles().len());
    assert!(styles.iter().all(|s| s.total > 0));
    // A style that holds none of the recorded sentences starts at its own first sentence.
    let other = styles.iter().find(|s| s.recorded == 0).unwrap();
    let in_style = app
        .recording_step(set.id, Language::It, Some(&other.style))
        .unwrap();
    let all = crate::recording::script_doc::sentences(&app.data, set.id, Language::It);
    assert_eq!(all[in_style.next.unwrap()].style, other.style);
    // The histogram of a take: bins that count its frames, and its peak.
    let first = &all[0].id;
    let histogram = app.take_histogram(set.id, Language::It, first).unwrap();
    assert!(histogram.bins.iter().sum::<u32>() > 0);
    assert!(histogram.peak_dbfs < 0.0);
    assert!(
        app.take_histogram(set.id, Language::It, &all[5].id)
            .is_err()
    );
    // The other language has nothing yet.
    let english = app.recording_step(set.id, Language::En, None).unwrap();
    assert_eq!(
        (english.completion.bar.recorded, english.next),
        (0, Some(0))
    );
}

// covers: REQ-122
#[test]
fn rename_through_app_service() {
    let (_tmp, app) = setup();
    let set = recorded_set(&app.data, 2);
    let other = app.create_recording("Bea", true, None).unwrap();
    assert!(app.rename_voice(set.id, "bea").is_err());
    let renamed = app.rename_voice(set.id, "Andrea_2").unwrap();
    assert_eq!(renamed.name, "Andrea_2");
    let views = app.recordings().unwrap();
    assert!(views.iter().any(|v| v.set.name == "Andrea_2"));
    assert_eq!(
        app.recording_step(set.id, Language::It, None).unwrap().next,
        Some(2)
    );
    assert!(
        app.sentences(other.id, Language::It).unwrap()[0]
            .take
            .is_none()
    );
}

// covers: REQ-122
#[test]
fn deleted_voice_is_listed_as_takes_without_a_voice() {
    let (_tmp, app) = setup();
    let set = recorded_set(&app.data, 2);
    assert!(app.delete_takes(set.id).is_err());
    app.delete_recording_voice(set.id).unwrap();
    assert!(app.recordings().unwrap().is_empty());
    let view = app.training_data_view();
    assert_eq!((view.orphans.len(), view.orphans[0].takes), (1, 2));
    assert!(view.troubles.is_empty());
    app.delete_takes(set.id).unwrap();
    assert!(app.training_data_view().orphans.is_empty());
}

// covers: REQ-119, REQ-121
#[test]
fn script_edits_outside_the_app_count() {
    let (_tmp, app) = setup();
    let set = app.create_recording("Me", true, None).unwrap();
    let before = app.recording_step(set.id, Language::It, None).unwrap();
    let file = crate::recording::script_doc::path(&app.data, set.id);
    std::fs::write(
        &file,
        "## Italiano\n\n# Neutral: calm\n\n- Una frase mia.\n- Un'altra frase.\n\n## English\n",
    )
    .unwrap();
    let after = app.recording_step(set.id, Language::It, None).unwrap();
    assert_ne!(before.completion.bar.total, after.completion.bar.total);
    assert!(
        app.sentences(set.id, Language::It)
            .unwrap()
            .iter()
            .any(|s| s.text == "Una frase mia.")
    );
    // What cannot be read is listed with the script, not guessed.
    std::fs::write(&file, "## Italiano\n\n# Nowhere: x\n\n- Una frase.\n").unwrap();
    assert!(!app.voice_script(set.id).unwrap().errors.is_empty());
}

// covers: REQ-121
#[test]
fn old_takes_folders_move_at_start_and_no_take_is_lost() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let set = recorded_set(&data, 5);
    // The 0.4.0 layout: recordings/<id>/.
    std::fs::create_dir_all(data.legacy_recordings()).unwrap();
    std::fs::rename(
        data.training_data().join("Andrea"),
        data.legacy_recordings().join(set.id.to_string()),
    )
    .unwrap();
    std::fs::remove_file(data.training_data().join(".index.json")).unwrap();
    let count = |folder: &std::path::Path| walk(folder);
    fn walk(folder: &std::path::Path) -> usize {
        std::fs::read_dir(folder)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| {
                        let p = e.path();
                        if p.is_dir() {
                            walk(&p)
                        } else {
                            usize::from(p.extension().is_some_and(|x| x == "wav"))
                        }
                    })
                    .sum()
            })
            .unwrap_or(0)
    }
    assert_eq!(count(&data.legacy_recordings()), 5);
    let (parts, _fakes) = fake_parts(&data, &tmp.path().join("apps"));
    let app = App::new(data.clone(), parts).unwrap();
    assert_eq!(count(&data.legacy_recordings()), 0);
    assert_eq!(count(&data.training_data()), 5);
    assert_eq!(
        crate::recording::takes(&app.data, set.id, Language::It)
            .unwrap()
            .len(),
        5
    );
    assert!(app.training_data_view().problems.is_empty());
    assert_eq!(app.recordings().unwrap()[0].set.name, "Andrea");
}

// covers: REQ-133
#[test]
fn save_is_atomic() {
    let (tmp, app) = setup();
    let target = tmp.path().join("out").join("episode.txt");
    assert_eq!(
        app.save_text_file(&target, "Andrea: Hello.\n").unwrap(),
        target
    );
    assert_eq!(
        std::fs::read_to_string(&target).unwrap(),
        "Andrea: Hello.\n"
    );
    // A second save replaces the whole file; no temporary file is left.
    app.save_text_file(&target, "Beatrice: Hi.\n").unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "Beatrice: Hi.\n");
    let names: Vec<_> = std::fs::read_dir(target.parent().unwrap())
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, ["episode.txt"]);
    // No file name, a folder, or a text that is too long: refused, nothing written.
    assert!(app.save_text_file(std::path::Path::new("/"), "x").is_err());
    assert!(app.save_text_file(target.parent().unwrap(), "x").is_err());
    let big = "a".repeat(crate::text::MAX_TEXT_BYTES + 1);
    assert!(app.save_text_file(&target, &big).is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "Beatrice: Hi.\n");
}
