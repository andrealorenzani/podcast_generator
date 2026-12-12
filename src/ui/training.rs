// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The training tab (the questions, the check of the recordings, the offers and the
//! price) and the tab where the owner listens to the results and chooses.

use serde_json::{Value, json};
use uuid::Uuid;

use super::Studio;
use super::rent::{self, Action, Panel};
use super::util::{items, num, text};
use crate::training::TrainingInput;

/// Said when the owner hovers the speech model.
pub const MODEL_HOVER: &str = "The size of the speech model. 1.7B sounds better and takes more \
time and money (more GPU memory and a longer training); 0.6B is faster and cheaper. The voice keeps \
this size: it cannot be changed after the training.";
/// Said when the owner hovers the batch size.
pub const BATCH_HOVER: &str = "How many clips are learned together. A larger batch is a little \
faster, so it lowers time and cost slightly, but needs more GPU memory: too large and the job fails.";
/// Said when the owner hovers the learning rate.
pub const RATE_HOVER: &str = "How much each step changes the model. A higher value learns faster \
but can spoil the voice; a lower one is safer but needs more passes, so more time and cost. Keep \
the default unless you know why.";
/// The batch sizes and learning rates offered; empty is the default.
const BATCHES: [&str; 5] = ["1", "2", "4", "8", "16"];
const RATES: [&str; 4] = ["0.000001", "0.000002", "0.000005", "0.00001"];

pub struct State {
    /// Where the line of options (passes, languages, trial) was drawn, and the line of
    /// the model and the advanced options, in the last frame.
    pub options_line: Option<egui::Rect>,
    pub model_line: Option<egui::Rect>,
    pub detail: String,
    pub italian: bool,
    pub english: bool,
    pub trial: bool,
    pub checkpoints: String,
    pub model: String,
    pub batch: String,
    pub rate: String,
    pub panel: Panel,
    pub report: Option<Value>,
    pub candidates: Option<Value>,
    pub actor: Option<Uuid>,
}

impl Default for State {
    fn default() -> Self {
        State {
            options_line: None,
            model_line: None,
            detail: "standard".into(),
            italian: true,
            english: true,
            trial: false,
            checkpoints: String::new(),
            model: String::new(),
            batch: String::new(),
            rate: String::new(),
            panel: Panel::default(),
            report: None,
            candidates: None,
            actor: None,
        }
    }
}

impl State {
    pub fn clear_offers(&mut self) {
        self.panel.clear();
        self.report = None;
    }

    pub fn languages(&self) -> Vec<&'static str> {
        let mut list = Vec::new();
        if self.italian {
            list.push("it");
        }
        if self.english {
            list.push("en");
        }
        list
    }

    /// The answers as the application reads them.
    pub fn input(&self, with_offer: bool) -> crate::error::Result<TrainingInput> {
        use super::util::parse_number;
        let whole = |label: &str, text: &str| -> crate::error::Result<Option<u32>> {
            match parse_number(label, text)? {
                Some(n) if n.fract() == 0.0 && (0.0..=1e6).contains(&n) => Ok(Some(n as u32)),
                Some(_) => Err(crate::error::invalid(format!(
                    "{label} must be a whole number"
                ))),
                None => Ok(None),
            }
        };
        let mut value = self.panel.input(with_offer)?;
        let extra = json!({
            "detail": self.detail,
            "languages": self.languages(),
            "trial": self.trial,
            "checkpoints": whole("Checkpoints", &self.checkpoints)?,
            "model_size": (!self.model.is_empty()).then_some(self.model.clone()),
            "batch_size": whole("Batch size", &self.batch)?,
            "learning_rate": parse_number("Learning rate", &self.rate)?,
        });
        if let (Value::Object(base), Value::Object(more)) = (&mut value, extra) {
            base.extend(more);
        }
        Ok(serde_json::from_value(value)?)
    }
}

impl Studio {
    /// The check of the recordings; `true` when they are enough to train.
    pub fn check_recordings(&mut self) -> bool {
        let Some(set) = self.voices.voice else {
            self.say("Create or choose a voice first.");
            return false;
        };
        let languages: Result<Vec<_>, _> = self
            .training
            .languages()
            .into_iter()
            .map(|l| {
                if l == "en" {
                    crate::text::Language::En
                } else {
                    crate::text::Language::It
                }
            })
            .map(Ok::<_, crate::error::Error>)
            .collect();
        let checked = languages
            .and_then(|l| crate::training::chosen_languages(Some(&l)))
            .and_then(|l| crate::training::check(&self.app.data, set, &l));
        let Some(report) = self.attempt(checked) else {
            return false;
        };
        let passed = report.readiness.passed;
        self.training.report = serde_json::to_value(report).ok();
        passed
    }

    pub fn show_training_offers(&mut self) {
        self.training.panel.clear();
        if !self.check_recordings() {
            return;
        }
        let Some(set) = self.voices.voice else { return };
        let Some(input) = self.attempt(self.training.input(false)) else {
            return;
        };
        // Every click renews the offers in the background; the last list stays shown.
        let renewed = self.app.renew_training_offers(&input);
        self.attempt(renewed);
        self.spawn(move |app| {
            let offers = serde_json::to_value(app.training_offers(set, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.training.panel.set_offers(offers)
            }))
        });
    }

    /// Reads the shown list again after the board changed: nothing is renewed, and the
    /// owner's pick stays.
    pub fn reread_training_offers(&mut self) {
        let Some(set) = self.voices.voice else { return };
        let Ok(input) = self.training.input(false) else {
            return;
        };
        self.spawn(move |app| {
            let offers = serde_json::to_value(app.training_offers(set, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.training.panel.refresh_offers(offers)
            }))
        });
    }

    /// Check costs: the time and cost of the job on the offer the form starts from. It
    /// asks the providers for their offers and rents nothing.
    pub fn check_costs_for_training(&mut self) {
        self.training.panel.check = None;
        if !self.check_recordings() {
            return;
        }
        let Some(set) = self.voices.voice else { return };
        let Some(input) = self.attempt(self.training.input(false)) else {
            return;
        };
        self.spawn(move |app| {
            let check = serde_json::to_value(app.check_costs_training(set, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.training.panel.set_check(check)
            }))
        });
    }

    pub fn price_training(&mut self) {
        let Some(set) = self.voices.voice else { return };
        let Some(input) = self.attempt(self.training.input(true)) else {
            return;
        };
        self.spawn(move |app| {
            let quote = serde_json::to_value(app.training_quote(set, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.training.panel.quote = Some(quote)
            }))
        });
    }

    pub fn confirm_training(&mut self) {
        let Some(id) = self
            .training
            .panel
            .quote
            .as_ref()
            .and_then(|q| text(q, "id").parse::<Uuid>().ok())
        else {
            return;
        };
        let (upload, risk) = (
            self.training.panel.accept_upload,
            self.training.panel.accept_risk,
        );
        if self
            .attempt(self.app.start_training(id, upload, risk))
            .is_some()
        {
            self.training.panel.clear();
            self.voices.tab = super::voices::Tab::Progress;
            self.refresh();
        }
    }

    pub fn load_candidates(&mut self) {
        self.training.candidates = None;
        let Some(set) = self.voices.voice else { return };
        let found = items(&self.overview["recordings"])
            .iter()
            .any(|r| text(r, "id") == set.to_string() && r["has_candidates"] == json!(true));
        if found
            && let Some(c) = self.attempt(crate::training::load_candidates(&self.app.data, set))
        {
            self.training.candidates = serde_json::to_value(c).ok();
        }
    }

    pub fn play_sample(&mut self, checkpoint: &str, n: usize) {
        let Some(set) = self.voices.voice else { return };
        let path = crate::training::sample_path(&self.app.data, set, checkpoint, n);
        if let Some(path) = self.attempt(path) {
            self.play(path);
        }
    }

    pub fn choose_checkpoint(&mut self, checkpoint: &str) {
        let Some(set) = self.voices.voice else { return };
        let chosen = self.app.choose_voice(set, checkpoint, self.training.actor);
        if self.attempt(chosen).is_some() {
            self.say("The voice is saved.");
            self.refresh();
            self.load_candidates();
        }
    }

    pub(crate) fn draw_send(&mut self, ui: &mut egui::Ui) {
        let t = &mut self.training;
        let mut changed = false;
        ui.group(|ui| {
            ui.strong("The training");
            // One line: the passes, the languages and the short trial, each with its default.
            let line = ui.horizontal(|ui| {
                ui.label("Passes");
                egui::ComboBox::from_id_salt("train-detail")
                    .selected_text(match t.detail.as_str() {
                        "quick" => "Quick (3 passes)",
                        "detailed" => "Detailed (10 passes)",
                        "maximum" => "Maximum (15 passes)",
                        _ => "Standard (6 passes)",
                    })
                    .show_ui(ui, |ui| {
                        for (v, l) in [
                            ("quick", "Quick (3 passes)"),
                            ("standard", "Standard (6 passes)"),
                            ("detailed", "Detailed (10 passes)"),
                            ("maximum", "Maximum (15 passes)"),
                        ] {
                            changed |= ui.selectable_value(&mut t.detail, v.into(), l).changed();
                        }
                    })
                    .response
                    .on_hover_text("More passes can sound closer to your voice, and take longer and cost more.");
                ui.separator();
                changed |= ui.checkbox(&mut t.italian, "Italian").changed();
                changed |= ui.checkbox(&mut t.english, "English").changed();
                ui.separator();
                changed |= ui
                    .checkbox(&mut t.trial, "Short trial run")
                    .on_hover_text("A few clips and one pass: it costs little and checks the whole chain, up to the voice speaking on this laptop. It does not give a voice to keep.")
                    .changed();
            });
            t.options_line = Some(line.response.rect);
            ui.weak("Only the chosen languages are uploaded and trained: fewer recordings mean a shorter, cheaper training.");
            // One line: the speech model and the two advanced options, each with a hover text.
            let line = ui.horizontal(|ui| {
                ui.label("Speech model");
                egui::ComboBox::from_id_salt("train-model")
                    .selected_text(match t.model.as_str() {
                        "1.7B" => "1.7B (better, needs more time)",
                        "0.6B" => "0.6B (faster and cheaper)",
                        _ => "As in Settings",
                    })
                    .show_ui(ui, |ui| {
                        for (v, l) in [("", "As in Settings"), ("1.7B", "1.7B (better, needs more time)"), ("0.6B", "0.6B (faster and cheaper)")] {
                            changed |= ui.selectable_value(&mut t.model, v.into(), l).changed();
                        }
                    })
                    .response
                    .on_hover_text(MODEL_HOVER);
                ui.label("Batch size");
                changed |= small_choice(ui, "train-batch", &mut t.batch, &BATCHES, "2").on_hover_text(BATCH_HOVER).changed();
                ui.label("Learning rate");
                changed |= small_choice(ui, "train-rate", &mut t.rate, &RATES, "0.000002").on_hover_text(RATE_HOVER).changed();
            });
            t.model_line = Some(line.response.rect);
            ui.horizontal(|ui| {
                ui.label("Checkpoints to compare by ear");
                changed |= ui.add(egui::TextEdit::singleline(&mut t.checkpoints).hint_text("2").desired_width(50.0)).changed();
                ui.weak("From 1 to 5. More give you more to choose from and a longer download.");
            });
        });
        ui.group(|ui| {
            ui.strong("The rented machine");
            changed |= rent::draw_form(ui, &mut t.panel);
        });
        if changed {
            // A price shown for other answers is no longer the right one.
            t.panel.offers = None;
            t.panel.quote = None;
        }
        ui.horizontal(|ui| {
            if ui.button("Check the recordings").clicked() {
                self.check_recordings();
            }
            if ui
                .button("Check costs")
                .on_hover_text("The time and cost to expect, before anything is rented.")
                .clicked()
            {
                self.check_costs_for_training();
            }
            if ui.button("Show offers and cost").clicked() {
                self.show_training_offers();
            }
        });
        rent::draw_check(ui, &self.training.panel);
        if let Some(report) = self.training.report.clone() {
            ui.label(format!(
                "{} good clips, {:.1} minutes, {} kept for comparison.",
                report["clips"],
                num(&report, "minutes"),
                report["held_out"]
            ));
            let ready = &report["readiness"];
            ui.strong(if ready["passed"] == json!(true) {
                "The recordings are complete: you can train."
            } else {
                "The training is offered once these are recorded:"
            });
            for m in items(&ready["missing"])
                .iter()
                .chain(items(&report["problems"]))
            {
                ui.label(format!("- {}", m.as_str().unwrap_or_default()));
            }
        }
        if rent::draw_offers(ui, &mut self.training.panel) == Action::Price {
            self.price_training();
        }
        let accepted = self.overview["settings"]["upload_notice_accepted"] == json!(true);
        if rent::draw_quote(ui, &mut self.training.panel, accepted) == Action::Confirm {
            self.confirm_training();
        }
        ui.separator();
        self.draw_costs(ui);
    }

    pub(crate) fn draw_choose(&mut self, ui: &mut egui::Ui) {
        let Some(candidates) = self.training.candidates.clone() else {
            ui.label("Nothing to listen to yet.");
            return;
        };
        let actors = self.actors().to_vec();
        ui.horizontal(|ui| {
            ui.label("Give the voice to");
            let shown = actors
                .iter()
                .find(|a| text(a, "id").parse().ok() == self.training.actor)
                .map_or("no actor".to_string(), |a| text(a, "name").to_string());
            egui::ComboBox::from_id_salt("candidate-actor")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.training.actor, None, "no actor");
                    for a in &actors {
                        ui.selectable_value(
                            &mut self.training.actor,
                            text(a, "id").parse().ok(),
                            text(a, "name"),
                        );
                    }
                });
        });
        let mut play = None;
        let mut choose = None;
        for c in items(&candidates["checkpoints"]) {
            ui.group(|ui| {
                ui.strong(text(c, "name"));
                for (i, _) in items(&c["samples"]).iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button("Play").clicked() {
                            play = Some((text(c, "name").to_string(), i));
                        }
                        ui.label(candidates["sentences"][i].as_str().unwrap_or_default());
                    });
                }
                if ui.button("Choose this one").clicked() {
                    choose = Some(text(c, "name").to_string());
                }
            });
        }
        if let Some((name, i)) = play {
            self.play_sample(&name, i);
        }
        if let Some(name) = choose {
            self.choose_checkpoint(&name);
        }
    }
}

/// A dropdown of fixed values; empty is the default, shown as a hint.
fn small_choice(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut String,
    options: &[&str],
    default: &str,
) -> egui::Response {
    let shown = if value.is_empty() {
        format!("default ({default})")
    } else {
        value.clone()
    };
    let mut changed = false;
    let mut response = egui::ComboBox::from_id_salt(id)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            changed |= ui
                .selectable_value(value, String::new(), format!("default ({default})"))
                .changed();
            for o in options {
                changed |= ui.selectable_value(value, (*o).to_string(), *o).changed();
            }
        })
        .response;
    if changed {
        response.mark_changed();
    }
    response
}
