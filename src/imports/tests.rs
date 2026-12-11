// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;
use crate::recording::RecordingSet;
use crate::testkit::{FakeEngines, TestMonitor, speech};
use crate::training::{readiness, select_clips};

const IT: Language = Language::It;

fn setup() -> (tempfile::TempDir, DataDir, RecordingSet) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let set = recording::create_set(&data, "Andrea", true, None, 1).unwrap();
    (tmp, data, set)
}

/// A WAV file with this many sentences of six seconds, a second apart.
fn wav_bytes(sentences: usize) -> Vec<u8> {
    let tmp = tempfile::tempdir().unwrap();
    let mut samples = Vec::new();
    for _ in 0..sentences {
        samples.extend(speech(6.0, 0.35, 8_000).samples);
        samples.resize(samples.len() + 8_000, 0.0);
    }
    let path = tmp.path().join("a.wav");
    write_wav(
        &path,
        &Audio {
            samples,
            rate: 8_000,
        },
        16,
    )
    .unwrap();
    fs::read(path).unwrap()
}

fn upload(data: &DataDir, set: &RecordingSet, name: &str, bytes: &[u8]) -> Result<Item> {
    let mut upload = Upload::begin(data, set.id, IT)?;
    // In small pieces, as it comes from the network.
    for chunk in bytes.chunks(7) {
        upload.write(chunk)?;
    }
    upload.finish(name)
}

fn process(data: &DataDir, set: &RecordingSet, engines: &FakeEngines, id: Uuid) -> Result<String> {
    Import {
        data,
        set: set.id,
        language: IT,
        engines,
    }
    .run(id, &TestMonitor::default())
}

fn sentence(id: &str) -> String {
    scripts::sentences(IT)
        .into_iter()
        .find(|s| s.id == id)
        .unwrap()
        .text
}

fn files(data: &DataDir, set: &RecordingSet) -> usize {
    fs::read_dir(folder(data, set.id, IT))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().file_name() != "imports.json")
        .count()
}

// covers: REQ-099
#[test]
fn import_rejects_oversize_and_non_audio() {
    let (_tmp, data, set) = setup();
    let mut big = Upload::begin(&data, set.id, IT).unwrap();
    assert_eq!(big.limit, MAX_UPLOAD_BYTES);
    // The same limit, made small enough to reach.
    big.limit = 1000;
    big.write(&[0; 1000]).unwrap();
    let error = big.write(&[0]).unwrap_err().to_string();
    assert!(error.contains("512 MB"), "{error}");
    drop(big);
    for bytes in [&b"#!/bin/sh\necho no"[..], b"", b"RIFF"] {
        let error = upload(&data, &set, "voice.wav", bytes).unwrap_err();
        assert!(error.to_string().contains("not a WAV or MP3"), "{error}");
    }
    assert_eq!(files(&data, &set), 0);
    assert!(items(&data, set.id, IT).unwrap().is_empty());
    assert!(Upload::begin(&data, Uuid::new_v4(), IT).is_err());
}

// covers: REQ-099
#[test]
fn import_stores_under_uuid_name() {
    let (_tmp, data, set) = setup();
    // The name says MP3 and tries to leave the folder; the content is a WAV.
    let item = upload(&data, &set, "../../escape\n.mp3", &wav_bytes(1)).unwrap();
    assert_eq!(item.name, "../../escape.mp3");
    assert_eq!(item.status, Status::Waiting);
    let stored = audio_file(&data, set.id, IT, item.id).unwrap();
    assert_eq!(
        stored,
        folder(&data, set.id, IT).join(format!("{}.wav", item.id))
    );
    assert!(stored.is_file());
    let (found_set, language, found) = find(&data, item.id).unwrap();
    assert_eq!((found_set, language, found.id), (set.id, IT, item.id));
    assert!(find(&data, Uuid::new_v4()).is_err());
}

// covers: REQ-099, REQ-038
#[test]
fn non_owner_import_needs_consent() {
    let (_tmp, data, mut set) = setup();
    set.owner = false;
    recording::save_set(&data, &set).unwrap();
    let error = upload(&data, &set, "a.wav", &wav_bytes(1)).unwrap_err();
    assert!(error.to_string().contains("written consent"), "{error}");
    set.consent = Some(crate::voices::Consent {
        person: "Beatrice".into(),
        date: "2026-12-01".into(),
    });
    recording::save_set(&data, &set).unwrap();
    upload(&data, &set, "a.wav", &wav_bytes(1)).unwrap();
}

// covers: REQ-100, REQ-099
#[test]
fn import_matched_by_transcript() {
    let (_tmp, data, set) = setup();
    let item = upload(&data, &set, "three.wav", &wav_bytes(3)).unwrap();
    let engines = FakeEngines::default();
    let ids = ["it-sad-001", "it-sad-002", "it-angry-001"];
    // The recogniser writes without capitals or punctuation, and slips on a letter.
    let mut heard: Vec<String> = ids
        .iter()
        .map(|id| {
            sentence(id)
                .to_lowercase()
                .replace(['.', ',', '!', '?'], "")
        })
        .collect();
    heard[0].pop();
    engines.will_hear(&heard.iter().map(String::as_str).collect::<Vec<_>>());
    let message = process(&data, &set, &engines, item.id).unwrap();
    assert!(message.contains("3 of 3"), "{message}");
    let mut takes = recording::latest_takes(&data, set.id, IT).unwrap();
    takes.sort_by_key(|t| ids.iter().position(|id| *id == t.sentence));
    assert_eq!(takes.len(), 3);
    for (take, id) in takes.iter().zip(ids) {
        assert_eq!((take.sentence.as_str(), &take.text), (id, &sentence(id)));
        // The same checks as a take recorded in the app, on a 48 kHz 24-bit file.
        assert!(take.usable(), "{:?}", take.warnings);
        assert!((3.0..=15.0).contains(&take.seconds), "{}", take.seconds);
        let path = recording::take_path(&data, set.id, IT, take);
        let spec = hound::WavReader::open(path).unwrap().spec();
        assert_eq!((spec.sample_rate, spec.bits_per_sample), (48_000, 24));
    }
    // Nothing else is left of the upload, and training sees the clips.
    assert!(items(&data, set.id, IT).unwrap().is_empty());
    assert_eq!(files(&data, &set), 0);
    let selection = select_clips(&data, &set, &[IT]).unwrap();
    assert_eq!(selection.clips.len(), 3);
    assert!(!readiness(&selection.clips, &[], &[IT]).passed);
    assert!(process(&data, &set, &engines, item.id).is_err());
}

// covers: REQ-100
#[test]
fn unmatched_import_listed() {
    let (_tmp, data, set) = setup();
    let engines = FakeEngines::default();
    let item = upload(&data, &set, "mine.wav", &wav_bytes(3)).unwrap();
    engines.will_hear(&[
        "something nobody wrote in the script",
        &sentence("it-sad-001"),
        "",
    ]);
    let message = process(&data, &set, &engines, item.id).unwrap();
    assert!(
        message.contains("1 of 3") && message.contains("2 wait"),
        "{message}"
    );
    let listed = items(&data, set.id, IT).unwrap();
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|i| i.status == Status::Unmatched));
    assert_eq!(listed[0].name, "mine.wav (clip 1)");
    assert_eq!(listed[0].heard, "something nobody wrote in the script");
    assert!(
        audio_file(&data, set.id, IT, listed[0].id)
            .unwrap()
            .is_file()
    );
    // The owner says which sentence the first one is, and throws the other away.
    assert!(assign(&data, set.id, IT, listed[0].id, "../x").is_err());
    let take = assign(&data, set.id, IT, listed[0].id, "it-angry-001").unwrap();
    assert_eq!(take.sentence, "it-angry-001");
    discard(&data, set.id, IT, listed[1].id).unwrap();
    assert!(items(&data, set.id, IT).unwrap().is_empty());
    assert_eq!(files(&data, &set), 0);
    assert_eq!(recording::latest_takes(&data, set.id, IT).unwrap().len(), 2);
}

// covers: REQ-100
#[test]
fn file_without_pause_is_listed() {
    let (_tmp, data, set) = setup();
    let engines = FakeEngines::default();
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.wav");
    write_wav(&path, &crate::testkit::tone(20.0, 0.3, 8_000), 16).unwrap();
    let item = upload(&data, &set, "long.wav", &fs::read(path).unwrap()).unwrap();
    let message = process(&data, &set, &engines, item.id).unwrap();
    assert!(message.contains("could not be cut"), "{message}");
    let listed = items(&data, set.id, IT).unwrap();
    assert_eq!(listed[0].status, Status::Uncut);
    assert!(assign(&data, set.id, IT, item.id, "it-sad-001").is_err());
    discard(&data, set.id, IT, item.id).unwrap();
    assert_eq!(files(&data, &set), 0);
}

// covers: REQ-100
#[test]
fn a_file_that_fails_is_listed_with_the_reason_and_can_be_tried_again() {
    let (_tmp, data, set) = setup();
    let engines = FakeEngines::default();
    let item = upload(&data, &set, "two.wav", &wav_bytes(3)).unwrap();
    // The recogniser stops after the first clip.
    engines.will_hear(&["uno"]);
    assert!(process(&data, &set, &engines, item.id).is_err());
    let listed = items(&data, set.id, IT).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].status, Status::Failed);
    assert!(listed[0].reason.contains("crashed"), "{}", listed[0].reason);
    // Only the upload is left, no half-made clips.
    assert_eq!(files(&data, &set), 1);
    engines.will_hear(&["uno", "due", "tre"]);
    process(&data, &set, &engines, item.id).unwrap();
    assert_eq!(items(&data, set.id, IT).unwrap().len(), 3);
    // A damaged file and one with almost nothing in it.
    for bytes in [&b"ID3 but nothing else"[..], &wav_bytes(0)] {
        let item = upload(&data, &set, "bad", bytes).unwrap();
        assert!(process(&data, &set, &engines, item.id).is_err());
    }
}

// covers: REQ-101
#[test]
fn missing_list_counts_imports() {
    let (_tmp, data, set) = setup();
    let before = missing_list(&data, set.id).unwrap();
    assert!(before.contains("Italian: 0.0 of 30 minutes"), "{before}");
    assert!(before.contains("English: 0.0 of 20 minutes"));
    // Every style comes with how to read it, and its sentences.
    for style in scripts::styles() {
        assert!(before.contains(&style.name) && before.contains(&style.direction));
    }
    assert!(before.contains(&format!("[it-sad-001] {}", sentence("it-sad-001"))));

    let item = upload(&data, &set, "one.wav", &wav_bytes(1)).unwrap();
    let engines = FakeEngines::default();
    engines.will_hear(&[&sentence("it-sad-001")]);
    process(&data, &set, &engines, item.id).unwrap();
    let after = missing_list(&data, set.id).unwrap();
    assert!(after.contains("Italian: 0.1 of 30 minutes"), "{after}");
    assert!(!after.contains("[it-sad-001]") && after.contains("[it-sad-002]"));
    assert!(after.contains("Sad: 1.9 minutes still needed"), "{after}");
    assert!(missing_list(&data, Uuid::new_v4()).is_err());
}

// covers: REQ-101
#[test]
fn a_complete_language_has_nothing_left_to_record() {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let set = crate::testkit::ready_set(&data);
    let list = missing_list(&data, set.id).unwrap();
    let italian = list.split("== English").next().unwrap();
    assert!(italian.contains("every minimum is reached"), "{italian}");
}

// covers: REQ-100
#[test]
fn only_a_clear_match_counts() {
    let chars = |t: &str| t.chars().collect::<Vec<_>>();
    assert_eq!(likeness(&chars("ciao"), &chars("ciao")), 1.0);
    assert_eq!(likeness(&chars("ciao"), &chars("cia")), 0.75);
    assert_eq!(likeness(&chars(""), &chars("")), 0.0);
    let script = Script {
        language: IT,
        sentences: [
            ("a", "oggi piove molto"),
            ("b", "oggi piove tanto"),
            ("c", "il treno parte alle tre"),
            ("d", "oggi piove colto"),
        ]
        .iter()
        .map(|(id, text)| (id.to_string(), comparable(text, IT)))
        .collect(),
    };
    // Digits and words are the same thing.
    assert_eq!(script.matching("Il treno parte alle 3!"), Some("c"));
    assert_eq!(script.matching("Oggi piove molto."), Some("a"));
    // Two sentences equally close: the owner decides.
    assert_eq!(script.matching("oggi piove"), None);
    assert_eq!(script.matching("oggi piove volto"), None);
    assert_eq!(script.matching("qualcosa di completamente diverso"), None);
    // The sentences of the real script are found again.
    let real = Script::of(Language::En, scripts::sentences(Language::En));
    let english = scripts::sentences(Language::En);
    for sentence in english.iter().step_by(97) {
        assert_eq!(real.matching(&sentence.text), Some(sentence.id.as_str()));
    }
}
