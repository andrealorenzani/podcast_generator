// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The Encode window: where to encode (this laptop or a rented machine), the lines of
//! the episode (play, redo) and the finished files.

use serde_json::{Value, json};
use uuid::Uuid;

use super::rent::{self, Action, Panel};
use super::util::{duration, items, num, text};
use super::{Pick, Studio};

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub options: Option<Value>,
    pub cloud: bool,
    pub panel: Panel,
    pub lines: Vec<Value>,
}

impl Studio {
    pub fn open_encode(&mut self) {
        let Some(id) = self.edit.id else { return };
        self.edit.save(&self.app);
        let Some(options) = self.attempt(self.app.encode_options(id)) else {
            return;
        };
        self.encode.options = serde_json::to_value(options).ok();
        self.encode.cloud = false;
        self.encode.panel.clear();
        self.encode.open = true;
        self.look_at_machines();
        self.show_lines();
    }

    /// Reads the lines of the open episode.
    pub fn show_lines(&mut self) {
        let Some(id) = self.edit.id else { return };
        if !self.encode.open {
            return;
        }
        self.encode.lines = match self.app.lines(id) {
            Ok(Some(manifest)) => {
                items(&serde_json::to_value(manifest).unwrap_or_default()["lines"]).to_vec()
            }
            _ => Vec::new(),
        };
    }

    pub fn encode_here(&mut self) {
        let Some(id) = self.edit.id else { return };
        self.edit.save(&self.app);
        let done = self.app.encode_local(id);
        self.attempt(done);
    }

    pub fn show_render_offers(&mut self) {
        let Some(id) = self.edit.id else { return };
        self.edit.save(&self.app);
        self.encode.panel.quote = None;
        let Some(input) = self.attempt(self.encode.panel.input(false)) else {
            return;
        };
        let Ok(input) = serde_json::from_value(input) else {
            return;
        };
        let renewed = self.app.renew_render_offers(id, &input);
        self.attempt(renewed);
        self.spawn(move |app| {
            let offers = serde_json::to_value(app.render_offers(id, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.encode.panel.set_offers(offers)
            }))
        });
    }

    /// Reads the shown list again after the board changed; nothing is renewed.
    pub fn reread_render_offers(&mut self) {
        let Some(id) = self.edit.id else { return };
        let Ok(input) = self.encode.panel.input(false) else {
            return;
        };
        let Ok(input) = serde_json::from_value(input) else {
            return;
        };
        self.spawn(move |app| {
            let offers = serde_json::to_value(app.render_offers(id, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.encode.panel.refresh_offers(offers)
            }))
        });
    }

    /// Check costs for rendering: the time and cost on the offer the form starts from.
    pub fn check_costs_for_render(&mut self) {
        let Some(id) = self.edit.id else { return };
        self.edit.save(&self.app);
        self.encode.panel.check = None;
        let Some(input) = self.attempt(self.encode.panel.input(false)) else {
            return;
        };
        let Ok(input) = serde_json::from_value(input) else {
            return;
        };
        self.spawn(move |app| {
            let check = serde_json::to_value(app.check_costs_render(id, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.encode.panel.set_check(check)
            }))
        });
    }

    pub fn price_render(&mut self) {
        let Some(id) = self.edit.id else { return };
        let Some(input) = self.attempt(self.encode.panel.input(true)) else {
            return;
        };
        let Ok(input) = serde_json::from_value(input) else {
            return;
        };
        self.spawn(move |app| {
            let quote = serde_json::to_value(app.cloud_quote(id, &input)?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.encode.panel.quote = Some(quote)
            }))
        });
    }

    pub fn confirm_render(&mut self) {
        let Some(id) = self
            .encode
            .panel
            .quote
            .as_ref()
            .and_then(|q| text(q, "id").parse::<Uuid>().ok())
        else {
            return;
        };
        let (upload, risk) = (
            self.encode.panel.accept_upload,
            self.encode.panel.accept_risk,
        );
        if self
            .attempt(self.app.cloud_encode(id, upload, risk))
            .is_some()
        {
            self.encode.panel.clear();
            self.refresh();
        }
    }

    pub fn redo_line(&mut self, n: usize) {
        let Some(id) = self.edit.id else { return };
        let done = self.app.redo_line(id, n);
        self.attempt(done);
    }

    pub fn play_line(&mut self, n: usize) {
        let Some(id) = self.edit.id else { return };
        let path = self.app.line_audio(id, n);
        if let Some(path) = self.attempt(path) {
            self.play(path);
        }
    }

    /// Copies a finished file (`mp3`, `wav` or `notes`) into the folder the owner chose.
    pub fn save_episode_file(&mut self, kind: &str, folder: std::path::PathBuf) {
        let Some(id) = self.edit.id else { return };
        let (kind, title) = (kind.to_string(), self.edit.title.clone());
        self.spawn(move |app| {
            let from = app.export_file(id, &kind)?;
            let ext = from
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or("dat")
                .to_string();
            let name: String = title
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == ' ' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            let name = if name.trim().is_empty() {
                "episode".to_string()
            } else {
                name.trim().to_string()
            };
            let to = folder.join(format!("{name}.{ext}"));
            std::fs::copy(&from, &to)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.say(format!("Saved: {}", to.display()))
            }))
        });
    }

    pub(crate) fn draw_encode(&mut self, ui: &mut egui::Ui) {
        let Some(options) = self.encode.options.clone() else {
            ui.label("No episode is open.");
            return;
        };
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let extra: Vec<&str> = [text(&options, "warning"), text(&options, "speed_advice")]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect();
                ui.label(format!(
                    "About {} of audio. {}",
                    duration(num(&options, "audio_seconds")),
                    extra.join(" ")
                ));
                let errors = items(&options["errors"]);
                for e in errors {
                    ui.colored_label(
                        egui::Color32::from_rgb(0xe5, 0x48, 0x4d),
                        e.as_str().unwrap_or_default(),
                    );
                }
                let local = if options["local_seconds"].is_null() {
                    "free; time unknown until you measure the speed in Settings".to_string()
                } else {
                    format!("free, about {}", duration(num(&options, "local_seconds")))
                };
                ui.radio_value(
                    &mut self.encode.cloud,
                    false,
                    format!("Encode on this laptop ({local})"),
                );
                ui.radio_value(
                    &mut self.encode.cloud,
                    true,
                    format!(
                        "Send to a GPU provider (about {}, at most about {:.2} USD)",
                        duration(num(&options, "cloud_hours") * 3600.0),
                        num(&options, "cloud_max_cost_usd")
                    ),
                );
                if self.encode.cloud {
                    ui.group(|ui| {
                        ui.strong("The rented machine");
                        if rent::draw_form(ui, &mut self.encode.panel) {
                            self.encode.panel.quote = None;
                        }
                    });
                    ui.weak("The speech model is the one your voices were made with: it cannot be changed here.");
                    if ui
                        .button("Check costs")
                        .on_hover_text("The time and cost to expect, before anything is rented.")
                        .clicked()
                    {
                        self.check_costs_for_render();
                    }
                    rent::draw_check(ui, &self.encode.panel);
                }
                let label = if self.encode.cloud {
                    "Show offers and cost"
                } else {
                    "Start"
                };
                if ui
                    .add_enabled(errors.is_empty(), egui::Button::new(label))
                    .clicked()
                {
                    if self.encode.cloud {
                        self.show_render_offers();
                    } else {
                        self.encode_here();
                    }
                }
                if self.encode.cloud {
                    if rent::draw_offers(ui, &mut self.encode.panel) == Action::Price {
                        self.price_render();
                    }
                    let accepted =
                        self.overview["settings"]["upload_notice_accepted"] == json!(true);
                    if rent::draw_quote(ui, &mut self.encode.panel, accepted) == Action::Confirm {
                        self.confirm_render();
                    }
                }
                ui.separator();
                self.draw_costs(ui);
                self.draw_jobs(ui, "encode");
                self.draw_lines(ui);
            });
    }

    fn draw_lines(&mut self, ui: &mut egui::Ui) {
        let lines = self.encode.lines.clone();
        let ready = !lines.is_empty() && lines.iter().all(|l| text(l, "state") != "pending");
        if ready {
            ui.horizontal(|ui| {
                for (kind, label) in [
                    ("mp3", "Save the MP3"),
                    ("wav", "Save the WAV"),
                    ("notes", "Save the note"),
                ] {
                    if ui.button(label).clicked() {
                        self.choose(Pick::SaveEpisode(kind.to_string()));
                    }
                }
                if ui.button("Play the episode").clicked()
                    && let Some(id) = self.edit.id
                {
                    let path = self
                        .app
                        .export_file(id, "mp3")
                        .or_else(|_| self.app.export_file(id, "wav"));
                    if let Some(path) = self.attempt(path) {
                        self.play(path);
                    }
                }
            });
        }
        let mut play = None;
        let mut redo = None;
        for (i, line) in lines.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("{}:", text(line, "actor")));
                ui.label(text(line, "text"));
                let flags: Vec<&str> = items(&line["flags"])
                    .iter()
                    .filter_map(Value::as_str)
                    .collect();
                if !flags.is_empty() {
                    ui.weak(format!("({})", flags.join(", ")));
                }
                if text(line, "state") != "pending" {
                    if ui.small_button("Play").clicked() {
                        play = Some(i);
                    }
                    if ui.small_button("Redo").clicked() {
                        redo = Some(i);
                    }
                }
            });
        }
        if let Some(i) = play {
            self.play_line(i);
        }
        if let Some(i) = redo {
            self.redo_line(i);
        }
    }
}
