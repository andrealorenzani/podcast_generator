// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The Settings window: provider keys, cost limits, speech model, pronunciations and
//! the maintenance of this computer.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::Studio;
use super::util::{flag, items, num, parse_number, text};
use crate::providers::ProviderKind;
use crate::settings::SettingsChange;

#[derive(Default)]
pub struct State {
    pub open: bool,
    /// What is typed in each key field; emptied as soon as it is saved.
    pub keys: BTreeMap<String, String>,
    pub credit: BTreeMap<String, String>,
    pub price: String,
    pub hours: String,
    pub spend: String,
    pub model_size: String,
    pub clean_takes: bool,
    pub pron_it: String,
    pub pron_en: String,
    pub disk: String,
}

fn pronunciation_text(list: &Value) -> String {
    items(list)
        .iter()
        .map(|p| format!("{} = {}", text(p, "word"), text(p, "say")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn pronunciation_list(label: &str, text: &str) -> crate::error::Result<Value> {
    let mut list = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (word, say) = line.split_once('=').ok_or_else(|| {
            crate::error::invalid(format!("{label}: write \"word = how to say it\": {line}"))
        })?;
        list.push(json!({"word": word.trim(), "say": say.trim()}));
    }
    Ok(Value::Array(list))
}

impl Studio {
    pub fn open_settings(&mut self) {
        self.refresh();
        let s = self.overview["settings"].clone();
        self.settings.price = num(&s["limits"], "max_price_per_hour").to_string();
        self.settings.hours = num(&s["limits"], "max_hours").to_string();
        self.settings.spend = num(&s["limits"], "spending_limit").to_string();
        self.settings.model_size = text(&s, "model_size").to_string();
        self.settings.clean_takes = flag(&s, "clean_takes");
        self.settings.pron_it = pronunciation_text(&s["pronunciations"]["it"]);
        self.settings.pron_en = pronunciation_text(&s["pronunciations"]["en"]);
        let disk = self.app.disk();
        let speed = self.app.speed();
        self.settings.disk = [
            format!(
                "Free disk space: {} (installing needs {} GB).",
                disk.free_gb
                    .map_or("unknown".to_string(), |g| format!("{g:.0} GB")),
                disk.required_gb
            ),
            if flag(&s, "installed") {
                "The speech software is installed.".into()
            } else {
                "The speech software is not installed.".into()
            },
            speed.ratio.map_or(String::new(), |r| {
                format!("Measured: {r:.1} hours per hour of audio.")
            }),
        ]
        .join(" ");
        self.settings.open = true;
        self.look_at_machines();
    }

    /// Saves limits, model size and pronunciations from the fields.
    pub fn save_settings(&mut self) {
        let s = &self.settings;
        let built = (|| -> crate::error::Result<SettingsChange> {
            let number = |label: &str, t: &str| {
                parse_number(label, t)?
                    .ok_or_else(|| crate::error::invalid(format!("{label} is empty")))
            };
            Ok(serde_json::from_value(json!({
                "limits": {
                    "max_price_per_hour": number("The maximum price", &s.price)?,
                    "max_hours": number("The maximum run time", &s.hours)?,
                    "spending_limit": number("The spending limit", &s.spend)?,
                },
                "model_size": s.model_size,
                "clean_takes": s.clean_takes,
                "pronunciations": {
                    "it": pronunciation_list("Italian", &s.pron_it)?,
                    "en": pronunciation_list("English", &s.pron_en)?,
                },
            }))?)
        })();
        if let Some(change) = self.attempt(built)
            && self.attempt(self.app.change_settings(change)).is_some()
        {
            self.say("Settings saved.");
            self.refresh();
        }
    }

    /// Saves the key typed for a provider; the field is emptied at once.
    pub fn save_key(&mut self, kind: ProviderKind) {
        let typed = self.settings.keys.remove(kind.code()).unwrap_or_default();
        if self
            .attempt(self.app.set_provider_key(kind, &typed))
            .is_some()
        {
            self.say(format!("The {} key is saved.", kind.name()));
            self.refresh();
            let done = self.app.catch_up();
            self.attempt(done);
            self.look_at_machines();
        }
    }

    pub fn delete_key(&mut self, kind: ProviderKind) {
        let done = self.app.delete_provider_key(kind);
        self.attempt(done);
        self.refresh();
    }

    pub fn show_credit(&mut self, kind: ProviderKind) {
        self.spawn(move |app| {
            let credit = app.credit_of(kind)?;
            let line = format!("{:.2} USD. {}", credit.usd, credit.reminder);
            Ok(Box::new(move |s: &mut Studio| {
                s.settings.credit.insert(kind.code().to_string(), line);
            }))
        });
    }

    pub(crate) fn draw_settings(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let providers = items(&self.overview["settings"]["providers"]).to_vec();
            ui.heading("GPU providers");
            ui.weak(
                "Each provider is used only when its key is saved. The key stays on this computer.",
            );
            for p in &providers {
                let Some(kind) = ProviderKind::from_code(text(p, "code")) else {
                    continue;
                };
                ui.group(|ui| {
                    ui.strong(kind.name());
                    ui.label(match text(p, "key") {
                        "keyring" => "A key is saved in the system keyring.",
                        "file" => "A key is saved in a private file (no keyring is available).",
                        _ => "No key saved.",
                    });
                    if let Some(note) = p["note"].as_str() {
                        ui.weak(note);
                    }
                    ui.horizontal(|ui| {
                        ui.label("API key");
                        let field = self
                            .settings
                            .keys
                            .entry(kind.code().to_string())
                            .or_default();
                        ui.add(
                            egui::TextEdit::singleline(field)
                                .password(true)
                                .desired_width(240.0),
                        );
                        if ui.button("Save key").clicked() {
                            self.save_key(kind);
                        }
                        if ui.button("Delete key").clicked() {
                            self.delete_key(kind);
                        }
                    });
                    if flag(p, "has_credit") {
                        ui.horizontal(|ui| {
                            if ui.button("Show credit").clicked() {
                                self.show_credit(kind);
                            }
                            if let Some(c) = self.settings.credit.get(kind.code()) {
                                ui.label(c);
                            }
                        });
                    }
                });
            }
            ui.separator();
            ui.heading("What the rented machines cost");
            self.draw_costs(ui);
            ui.separator();
            ui.heading("Cost limits");
            let s = &mut self.settings;
            egui::Grid::new("limits").show(ui, |ui| {
                ui.label("Maximum price per hour (USD)");
                ui.add(egui::TextEdit::singleline(&mut s.price).desired_width(80.0));
                ui.end_row();
                ui.label("Maximum run time (hours)");
                ui.add(egui::TextEdit::singleline(&mut s.hours).desired_width(80.0));
                ui.end_row();
                ui.label("Spending limit per job (USD)");
                ui.add(egui::TextEdit::singleline(&mut s.spend).desired_width(80.0));
                ui.end_row();
            });
            ui.separator();
            ui.heading("Speech model");
            egui::ComboBox::from_id_salt("model-size")
                .selected_text(if s.model_size == "0.6B" {
                    "Qwen3-TTS 0.6B (faster)"
                } else {
                    "Qwen3-TTS 1.7B (better)"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(
                        &mut s.model_size,
                        "1.7B".into(),
                        "Qwen3-TTS 1.7B (better)",
                    );
                    ui.selectable_value(
                        &mut s.model_size,
                        "0.6B".into(),
                        "Qwen3-TTS 0.6B (faster)",
                    );
                });
            ui.separator();
            ui.heading("Recordings");
            ui.checkbox(
                &mut s.clean_takes,
                "Clean and level every take (a copy; the take as recorded is kept)",
            );
            ui.weak("Used for training. Takes saved before this version are not changed.");
            ui.separator();
            ui.heading("Pronunciation list");
            ui.weak("One per line: word = how to say it");
            ui.label("Italian");
            ui.add(
                egui::TextEdit::multiline(&mut s.pron_it)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            ui.label("English");
            ui.add(
                egui::TextEdit::multiline(&mut s.pron_en)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY),
            );
            if ui.button("Save settings").clicked() {
                self.save_settings();
            }
            ui.separator();
            ui.heading("This computer");
            ui.label(self.settings.disk.clone());
            ui.horizontal_wrapped(|ui| {
                if ui.button("Install the speech software").clicked() {
                    let done = self.app.install();
                    self.attempt(done);
                }
                if ui.button("Measure the speed").clicked() {
                    let done = self.app.speed_check();
                    self.attempt(done);
                }
                if flag(&self.overview["settings"], "launcher_supported")
                    && ui.button("Add to the applications menu").clicked()
                {
                    let made = std::env::current_exe()
                        .map_err(Into::into)
                        .and_then(|p| self.app.create_launcher(&p));
                    if let Some(path) = self.attempt(made) {
                        self.say(format!("Added: {}", path.display()));
                    }
                }
                if ui.button("Quit Voice Podcast").clicked() {
                    self.ask_quit();
                }
            });
            self.draw_jobs(ui, "settings");
        });
    }

    pub fn ask_quit(&mut self) {
        self.ask(
            "Quit? Jobs on this laptop stop and can be resumed later. A rented machine goes on \
             working and costing money. Once it has finished it waits for your download, for the \
             time you chose, then destroys itself and the results are lost.",
            |s| {
                s.finish();
                s.closing = true;
                s.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            },
        );
    }
}
