// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Check costs, the forecast, the best default of the form and the speed per GPU. The
//! fake providers count what is created: Check costs must never create anything.

use std::sync::Arc;

use super::*;
use crate::cost::{Basis, RentalInput};
use crate::settings::{LastRental, TrainingSpeed};
use crate::testkit::{Fakes, fake_parts, ready_set};
use crate::text::Language;
use crate::training::{Done, TrainingInput};

fn setup() -> (tempfile::TempDir, Arc<App>, Fakes) {
    let tmp = tempfile::tempdir().unwrap();
    let data = DataDir::open(tmp.path().join("data")).unwrap();
    let (parts, fakes) = fake_parts(&data, &tmp.path().join("apps"));
    let app = App::new(data, parts).unwrap();
    app.keys.set("good-key").unwrap();
    (tmp, app, fakes)
}

fn italian() -> TrainingInput {
    TrainingInput {
        languages: Some(vec![Language::It]),
        ..Default::default()
    }
}

// covers: REQ-131, REQ-010
#[test]
fn check_costs_creates_nothing() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    let check = app.check_costs_training(set.id, &italian()).unwrap();
    assert_eq!(fakes.cloud.created(), 0);
    assert!(fakes.cloud.running().is_empty());
    assert!(check.forecast.hours > 0.0 && check.forecast.cost > 0.0);
    assert!(check.forecast.low_hours < check.forecast.hours);
    assert!(check.forecast.high_hours > check.forecast.hours);
    // Nothing was quoted either: a quote must still be asked for, and confirmed.
    assert!(app.start_training(Uuid::new_v4(), true, false).is_err());
    assert_eq!(fakes.cloud.created(), 0);
}

// covers: REQ-131
#[test]
fn assumed_speed_label_for_unmeasured_gpu() {
    let (_tmp, app, _fakes) = setup();
    let set = ready_set(&app.data);
    let check = app.check_costs_training(set.id, &italian()).unwrap();
    assert_eq!(check.forecast.basis, Basis::Assumed);
    assert!(
        check
            .notes
            .iter()
            .any(|n| n.contains("assumed for this GPU"))
    );
    // The offers say the same: nothing measured.
    let offers = app.training_offers(set.id, &italian()).unwrap();
    assert!(!offers.speed_measured);
}

// covers: REQ-131
#[test]
fn measured_speed_used_only_for_same_gpu() {
    let (_tmp, app, _fakes) = setup();
    let set = ready_set(&app.data);
    // The fake offers are RTX 3090 machines.
    let set_speed = |gpu: &str, hours: f64| {
        app.config
            .update(|c| {
                c.training_speed = Some(TrainingSpeed {
                    gpu: gpu.into(),
                    hours_per_epoch: hours,
                });
                Ok(())
            })
            .unwrap();
    };
    let assumed = app.check_costs_training(set.id, &italian()).unwrap();
    set_speed("rtx 3090", 0.05);
    let same = app.check_costs_training(set.id, &italian()).unwrap();
    assert_eq!(same.forecast.basis, Basis::Measured);
    assert!(same.forecast.parts.work < assumed.forecast.parts.work);
    assert!(
        app.training_offers(set.id, &italian())
            .unwrap()
            .speed_measured
    );
    set_speed("RTX 4090", 0.05);
    let other = app.check_costs_training(set.id, &italian()).unwrap();
    assert_eq!(other.forecast.basis, Basis::Assumed);
    assert_eq!(other.forecast.parts.work, assumed.forecast.parts.work);
}

// covers: REQ-131
#[test]
fn the_old_speed_key_is_read_once_and_replaced() {
    let (_tmp, app, _fakes) = setup();
    let set = ready_set(&app.data);
    app.config
        .update(|c| {
            c.training_hours_per_epoch = Some(0.05);
            Ok(())
        })
        .unwrap();
    let old = app.check_costs_training(set.id, &italian()).unwrap();
    assert_eq!(old.forecast.basis, Basis::Measured);
    // A finished training writes the new key (with its GPU) and drops the old one.
    app.remember_speed(
        Done {
            message: "done".into(),
            hours_per_epoch: Some(0.08),
        },
        "RTX 3090",
    )
    .unwrap();
    let config = app.config.get();
    assert_eq!(config.training_hours_per_epoch, None);
    assert_eq!(
        config.training_speed,
        Some(TrainingSpeed {
            gpu: "RTX 3090".into(),
            hours_per_epoch: 0.08
        })
    );
    let on_disk = std::fs::read_to_string(app.data.config_file()).unwrap();
    assert!(on_disk.contains("training_speed") && !on_disk.contains("training_hours_per_epoch"));
    // Nothing is written without a measure.
    app.remember_speed(
        Done {
            message: "x".into(),
            hours_per_epoch: None,
        },
        "Other",
    )
    .unwrap();
    assert_eq!(app.config.get().training_speed.unwrap().gpu, "RTX 3090");
}

// covers: REQ-130
#[test]
fn rental_uses_quoted_values_only() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    let mut input = italian();
    input.trial = true;
    input.rental = RentalInput {
        offer_id: Some(11),
        wait_hours: Some(2.0),
        max_hours: Some(4.0),
        ..Default::default()
    };
    let quote = app.training_quote(set.id, &input).unwrap();
    assert_eq!(
        (quote.offer.id, quote.max_hours, quote.waiting_hours),
        (11, 4.0, 2.0)
    );
    // The offers change after the price was shown: the rental still uses the quote.
    fakes.cloud.set_offers(vec![crate::testkit::offer(77, 0.2)]);
    let job = app.start_training(quote.id, true, false).unwrap();
    let job = app.jobs.wait(job.id).unwrap();
    assert!(!job.state.is_active(), "{}", job.message);
    assert_eq!(fakes.cloud.created(), 1);
    // What was rented is remembered as the form's next starting point.
    let last = app.config.get().last_rental.unwrap();
    assert_eq!(last.wait_hours, 2.0);
    assert_eq!(last.max_hours, 4.0);
    assert_eq!(last.gpu_name, quote.offer.gpu_name);
}

// covers: REQ-130
#[test]
fn offers_start_from_the_last_rental_and_fill_the_dropdowns() {
    let (_tmp, app, fakes) = setup();
    let set = ready_set(&app.data);
    let mut dear = crate::testkit::offer(20, 0.9);
    dear.gpu_name = "RTX 4090".into();
    let cheap = crate::testkit::offer(21, 0.3);
    fakes.cloud.set_offers(vec![cheap, dear.clone()]);
    app.config
        .update(|c| {
            c.limits.max_price_per_hour = 1.0;
            c.limits.spending_limit = 30.0;
            Ok(())
        })
        .unwrap();
    let first = app.training_offers(set.id, &italian()).unwrap();
    assert_eq!(first.selected.as_ref().map(|o| o.id), Some(21));
    assert_eq!(first.choices.gpu_name.options, ["RTX 3090", "RTX 4090"]);
    // The owner rented the dearer GPU last time: it is the starting point while it fits.
    app.config
        .update(|c| {
            c.last_rental = Some(LastRental {
                provider: dear.provider,
                gpu_name: "RTX 4090".into(),
                disk_gb: 80,
                max_hours: 6.0,
                wait_hours: 3.0,
            });
            Ok(())
        })
        .unwrap();
    let next = app.training_offers(set.id, &italian()).unwrap();
    assert_eq!(next.selected.as_ref().map(|o| o.id), Some(20));
    let quote = app.training_quote(set.id, &italian()).unwrap();
    assert_eq!(quote.offer.id, 20);
}
