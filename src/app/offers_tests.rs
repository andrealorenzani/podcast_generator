// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The offer board through the application: background searches, renewals, a failing
//! provider and the keyless providers. Only fake providers are asked.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::testkit::{Fakes, fake_parts, ready_set};
use crate::text::Language;
use crate::training::TrainingInput;

fn setup(keyed: &[ProviderKind]) -> (tempfile::TempDir, Arc<App>, Fakes) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    let app = App::new(data, parts).unwrap();
    for kind in keyed {
        app.set_provider_key(*kind, "good-key").unwrap();
    }
    (tmp, app, fakes)
}

fn italian() -> TrainingInput {
    TrainingInput {
        languages: Some(vec![Language::It]),
        ..Default::default()
    }
}

/// Waits until no provider is searching (a bounded wait).
fn settled(app: &App) {
    let start = Instant::now();
    while app
        .provider_lines()
        .iter()
        .any(|l| l.state == "searching" || l.updating)
    {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "searches do not end"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

// covers: REQ-138
#[test]
fn train_click_starts_search_in_background() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast, ProviderKind::GpuAi]);
    fakes.cloud.set_search_delay(Duration::from_millis(300));
    let started = Instant::now();
    app.start_training_search();
    assert!(
        started.elapsed() < Duration::from_millis(100),
        "{:?}",
        started.elapsed()
    );
    assert!(app.provider_lines().iter().all(|l| l.state == "searching"));
    settled(&app);
    let lines = app.provider_lines();
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| l.state == "ready" && l.offers > 0));
    assert_eq!(fakes.cloud.searches(), 2);
}

// covers: REQ-138, REQ-010
#[test]
fn search_creates_nothing() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast]);
    app.start_training_search();
    settled(&app);
    assert_eq!(fakes.cloud.created(), 0);
    assert!(fakes.cloud.running().is_empty());
}

// covers: REQ-108, REQ-140
#[test]
fn no_key_no_search() {
    let (_tmp, app, fakes) = setup(&[]);
    app.start_training_search();
    assert!(app.provider_lines().is_empty());
    assert_eq!(fakes.cloud.searches(), 0);
    // Only the providers with a key are listed.
    app.set_provider_key(ProviderKind::RunPod, "good-key")
        .unwrap();
    let lines = app.provider_lines();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].code, "runpod");
}

// covers: REQ-139
#[test]
fn send_renews_and_keeps_quote_valid() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast]);
    let set = ready_set(&app.data);
    app.start_training_search();
    settled(&app);
    let before = fakes.cloud.searches();
    // The renewal is slow; the form still has the last list, and a quote can be asked.
    fakes.cloud.set_search_delay(Duration::from_millis(4000));
    app.renew_training_offers(&italian()).unwrap();
    assert!(app.provider_lines()[0].updating);
    let shown = app.training_offers(set.id, &italian()).unwrap();
    assert!(!shown.offers.is_empty());
    assert!(shown.providers[0].updating);
    let quote = app.training_quote(set.id, &italian()).unwrap();
    assert!(quote.offer.price_per_hour > 0.0);
    settled(&app);
    assert!(fakes.cloud.searches() > before);
    assert_eq!(fakes.cloud.created(), 0);
}

// covers: REQ-139
#[test]
fn vanished_offer_gives_gone_message() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast]);
    let set = ready_set(&app.data);
    app.start_training_search();
    settled(&app);
    let input = TrainingInput {
        rental: crate::cost::RentalInput {
            offer_id: Some(999),
            ..Default::default()
        },
        ..italian()
    };
    let error = app.training_quote(set.id, &input).unwrap_err();
    assert!(error.to_string().contains("gone"), "{error}");
    assert_eq!(fakes.cloud.created(), 0);
}

// covers: REQ-140
#[test]
fn failing_provider_shows_own_error_others_listed() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast, ProviderKind::GpuAi]);
    fakes.cloud.fail_search_of(ProviderKind::GpuAi);
    let set = ready_set(&app.data);
    let offers = app.training_offers(set.id, &italian()).unwrap();
    assert!(
        offers
            .offers
            .iter()
            .all(|o| o.offer.provider == ProviderKind::Vast)
    );
    assert!(
        offers.notes.iter().any(|n| n.starts_with("GPU.ai")),
        "{:?}",
        offers.notes
    );
    let by = |code: &str| offers.providers.iter().find(|l| l.code == code).unwrap();
    assert_eq!(by("vast").state, "ready");
    assert_eq!(by("gpuai").state, "failed");
    assert!(by("gpuai").message.contains("GPU.ai is not answering"));
    assert!(!by("gpuai").message.contains("good-key"));
}

// covers: REQ-138
#[test]
fn a_search_with_the_same_choices_is_not_repeated() {
    let (_tmp, app, fakes) = setup(&[ProviderKind::Vast]);
    let set = ready_set(&app.data);
    app.start_training_search();
    settled(&app);
    app.training_offers(set.id, &TrainingInput::default()).ok();
    let after_board = fakes.cloud.searches();
    app.training_offers(set.id, &TrainingInput::default()).ok();
    assert_eq!(fakes.cloud.searches(), after_board);
}
