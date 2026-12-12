// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The recording step: the voice, the microphone, the completion bar, the style row, the
//! sentence panel with the histogram of the take, and Record externally.

use egui::{Color32, RichText};
use serde_json::Value;
use uuid::Uuid;

use super::util::{items, num, text};
use super::{Pick, Studio};

const RED: Color32 = Color32::from_rgb(0xe5, 0x48, 0x4d);
const YELLOW: Color32 = Color32::from_rgb(0xe0, 0xa0, 0x20);
const GREEN: Color32 = Color32::from_rgb(0x3c, 0xb0, 0x6a);
/// The outline of the chosen style.
const NEON: Color32 = Color32::from_rgb(0x00, 0xb8, 0xff);

/// The colour of a state as the application names it.
pub fn state_colour(state: &str) -> Color32 {
    match state {
        "green" => GREEN,
        "yellow" => YELLOW,
        _ => RED,
    }
}

impl Studio {
    pub(crate) fn draw_record(&mut self, ui: &mut egui::Ui) {
        self.draw_new_voice(ui);
        self.draw_troubles(ui);
        let found = self.recording_view().cloned();
        let Some(found) = found else {
            ui.label("Create a voice to start recording.");
            self.draw_orphans(ui);
            return;
        };
        self.draw_voice_header(ui, &found);
        self.draw_microphone(ui);
        self.draw_language(ui, &found);
        self.draw_bar(ui);
        self.draw_style_row(ui);
        self.draw_sentence_panel(ui);
        self.draw_external(ui);
        self.draw_orphans(ui);
    }

    fn draw_new_voice(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("New voice", |ui| {
            let n = &mut self.voices.new_voice;
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut n.name).char_limit(60));
            });
            ui.weak("A letter first, then letters, digits, '-' and '_': it is also the name of the takes folder.");
            ui.checkbox(&mut n.owner, "This is my own voice");
            if !n.owner {
                ui.label("You need the written consent of the person.");
                ui.horizontal(|ui| {
                    ui.label("Person's name");
                    ui.text_edit_singleline(&mut n.person);
                    ui.label("Date of the consent (YYYY-MM-DD)");
                    ui.add(egui::TextEdit::singleline(&mut n.date).desired_width(100.0));
                });
            }
            if ui.button("Create").clicked() {
                self.create_voice();
            }
        });
    }

    /// Takes folders that cannot be used, and what the move from 0.4.0 could not do.
    fn draw_troubles(&mut self, ui: &mut egui::Ui) {
        let view = self.overview["training_data"].clone();
        for p in items(&view["problems"]) {
            ui.colored_label(YELLOW, p.as_str().unwrap_or_default());
        }
        let mut again = None;
        for t in items(&view["troubles"]) {
            let id: Option<Uuid> = text(t, "id").parse().ok();
            ui.group(|ui| {
                if text(t, "problem") == "missing" {
                    ui.colored_label(
                        RED,
                        format!(
                            "{}: no takes folder (moved or deleted outside the app). Expected: {}",
                            text(t, "name"),
                            text(t, "expected")
                        ),
                    );
                    ui.weak("Recording waits until you put the folder back. Or start again without the old takes.");
                    if ui.button("Start again without the old takes").clicked() {
                        again = id;
                    }
                } else {
                    let folders: Vec<&str> = items(&t["folders"])
                        .iter()
                        .filter_map(Value::as_str)
                        .collect();
                    ui.colored_label(
                        RED,
                        format!(
                            "{}: these folders hold the same voice, and none is used until you remove one: {}",
                            text(t, "name"),
                            folders.join(", ")
                        ),
                    );
                }
            });
        }
        if let Some(id) = again {
            self.ask(
                "Start again with an empty takes folder? The old takes are not found now.",
                move |s| s.start_again(id),
            );
        }
    }

    /// "Takes without a voice": the takes of deleted voices.
    fn draw_orphans(&mut self, ui: &mut egui::Ui) {
        let orphans = items(&self.overview["training_data"]["orphans"]).to_vec();
        if orphans.is_empty() {
            return;
        }
        let mut delete = None;
        ui.collapsing("Takes without a voice", |ui| {
            for o in &orphans {
                ui.horizontal(|ui| {
                    ui.label(format!("{}: {} takes", text(o, "name"), o["takes"]));
                    if ui.button("Delete takes").clicked() {
                        delete = Some((
                            text(o, "id").parse::<Uuid>().ok(),
                            text(o, "name").to_string(),
                        ));
                    }
                });
            }
        });
        if let Some((Some(id), name)) = delete {
            self.ask(
                format!("Delete all the takes of {name}? This cannot be undone."),
                move |s| s.delete_takes(id),
            );
        }
    }

    fn draw_voice_header(&mut self, ui: &mut egui::Ui, found: &Value) {
        let id: Option<Uuid> = text(found, "id").parse().ok();
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.add(
                egui::TextEdit::singleline(&mut self.voices.rename)
                    .char_limit(60)
                    .desired_width(160.0),
            );
            let changed = self.voices.rename.trim() != text(found, "name");
            if ui
                .add_enabled(changed && !self.voices.recording, egui::Button::new("Rename"))
                .clicked()
            {
                self.rename_voice();
            }
            if ui.button("Delete voice").clicked()
                && let Some(id) = id
            {
                self.ask(
                    format!(
                        "Delete the voice {}? Its takes are kept and listed as takes without a voice.",
                        text(found, "name")
                    ),
                    move |s| s.delete_recording(id),
                );
            }
        });
        ui.weak("Every take is saved in the takes folder of the voice as soon as it is recorded.");
    }

    fn draw_microphone(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Microphone");
            let shown = self.voices.device.clone();
            egui::ComboBox::from_id_salt("device")
                .selected_text(if shown.is_empty() {
                    "none found".to_string()
                } else {
                    format!("{shown} (in use)")
                })
                .show_ui(ui, |ui| {
                    for d in &self.voices.devices {
                        let name = text(d, "name");
                        let label = if name == self.voices.device {
                            format!("{name} (in use)")
                        } else {
                            name.to_string()
                        };
                        ui.selectable_value(&mut self.voices.device, name.to_string(), label);
                    }
                });
            ui.label("Channel");
            let channels = self
                .voices
                .devices
                .iter()
                .find(|d| text(d, "name") == self.voices.device)
                .map_or(1, |d| num(d, "channels") as u16)
                .max(1);
            egui::ComboBox::from_id_salt("channel")
                .selected_text(self.voices.channel.to_string())
                .show_ui(ui, |ui| {
                    for c in 1..=channels {
                        ui.selectable_value(&mut self.voices.channel, c, c.to_string());
                    }
                });
        });
        if let Some(note) = &self.voices.device_note {
            ui.weak(note);
        }
    }

    fn draw_language(&mut self, ui: &mut egui::Ui, found: &Value) {
        ui.horizontal(|ui| {
            ui.label("Language");
            let before = self.voices.language.clone();
            egui::ComboBox::from_id_salt("record-language")
                .selected_text(if self.voices.language == "en" {
                    "English"
                } else {
                    "Italian"
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.voices.language, "it".into(), "Italian");
                    ui.selectable_value(&mut self.voices.language, "en".into(), "English");
                });
            if before != self.voices.language {
                self.load_sentences();
            }
            let lines: Vec<String> = items(&found["progress"])
                .iter()
                .map(|p| {
                    format!(
                        "{}: {:.1} minutes (at least {})",
                        if text(p, "language") == "it" {
                            "Italian"
                        } else {
                            "English"
                        },
                        num(p, "minutes"),
                        num(p, "target_minutes")
                    )
                })
                .collect();
            ui.label(lines.join("  ·  "));
        });
    }

    /// The completion bar: red, yellow and green sections by sentence count; hovering
    /// shows the sentences recorded over the total.
    fn draw_bar(&mut self, ui: &mut egui::Ui) {
        let Some(bar) = self
            .voices
            .step
            .as_ref()
            .map(|s| s["completion"]["bar"].clone())
        else {
            return;
        };
        let (red, yellow, green) = (num(&bar, "red"), num(&bar, "yellow"), num(&bar, "green"));
        let total = num(&bar, "total").max(1.0);
        let width = ui.available_width().min(700.0);
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, 18.0), egui::Sense::hover());
        let mut x = rect.left();
        for (part, colour) in [(red, RED), (yellow, YELLOW), (green, GREEN)] {
            let w = (part / total) as f32 * width;
            ui.painter().rect_filled(
                egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(w, rect.height())),
                0.0,
                colour,
            );
            x += w;
        }
        response.on_hover_text(format!(
            "{} of {} sentences recorded",
            num(&bar, "recorded"),
            num(&bar, "total")
        ));
    }

    /// One button per style: red below the minimum, yellow with the minimum, green when
    /// complete. The chosen one has a blue outline.
    fn draw_style_row(&mut self, ui: &mut egui::Ui) {
        let Some(styles) = self
            .voices
            .step
            .as_ref()
            .map(|s| items(&s["completion"]["styles"]).to_vec())
        else {
            return;
        };
        let mut clicked = None;
        ui.horizontal_wrapped(|ui| {
            for s in &styles {
                let chosen = self.voices.style == text(s, "style");
                let mut button = egui::Button::new(
                    RichText::new(format!(
                        "{} {}/{}",
                        text(s, "name"),
                        s["recorded"],
                        s["total"]
                    ))
                    .color(Color32::BLACK),
                )
                .fill(state_colour(text(s, "state")));
                if chosen {
                    button = button.stroke(egui::Stroke::new(3.0, NEON));
                }
                if ui.add(button).clicked() {
                    clicked = Some(text(s, "style").to_string());
                }
            }
            if ui
                .selectable_label(self.voices.style.is_empty(), "All, in order")
                .clicked()
            {
                clicked = Some(String::new());
            }
        });
        if let Some(style) = clicked {
            self.voices.style = style;
            self.go_to_style();
        }
    }

    fn draw_sentence_panel(&mut self, ui: &mut egui::Ui) {
        let Some(sentence) = self.voices.sentence().cloned() else {
            return;
        };
        let total = self.voices.sentences.len();
        ui.weak(format!("Sentence {} of {total}", self.voices.position + 1));
        let styles = self
            .voices
            .step
            .as_ref()
            .map(|s| items(&s["completion"]["styles"]).to_vec())
            .unwrap_or_default();
        if let Some(style) = styles
            .iter()
            .find(|s| text(s, "style") == text(&sentence, "style"))
        {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Read it: {}.", text(style, "name")));
            });
        }
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(text(&sentence, "text")).size(20.0));
                ui.add(
                    egui::ProgressBar::new(
                        ((self.voices.level + 60.0) / 60.0).clamp(0.0, 1.0) as f32
                    )
                    .desired_width(260.0),
                );
            });
            if let Some(h) = self.voices.histogram.clone() {
                draw_histogram(ui, &h);
            }
        });
        ui.horizontal(|ui| {
            if ui.button("Previous").clicked() {
                self.move_sentence(-1);
            }
            let taken = !sentence["take"].is_null();
            let label = if self.voices.recording {
                "Stop"
            } else if taken {
                "Redo"
            } else {
                "Record"
            };
            if ui.button(label).clicked() {
                self.toggle_recording();
            }
            if ui.add_enabled(taken, egui::Button::new("Play")).clicked() {
                self.play_take();
            }
            if ui.button("Next").clicked() {
                self.move_sentence(1);
            }
        });
        for w in items(&sentence["take"]["warnings"]) {
            ui.colored_label(YELLOW, text(w, "message"));
        }
        if let Some(why) = clean_reason(&sentence["take"]) {
            ui.colored_label(YELLOW, why);
        }
        ui.weak("Use the same microphone, gain, room and distance every time. Peaks around -12 to -6 dBFS.");
    }

    /// Recording outside the app: download the script, record it anywhere, upload the files.
    fn draw_external(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Record externally", |ui| {
            ui.weak(
                "Download the script, read it aloud with any recorder (one file, or several files \
                 with at most one file per style), then upload the files. The app listens to each \
                 file, finds the sentence it reads and keeps it as a take. WAV or MP3, up to 512 MB \
                 and two hours each, read in the language chosen above; leave a second of silence \
                 between sentences. You may change the sentences in the downloaded file: the changes \
                 count the next time the app reads the script.",
            );
            ui.horizontal(|ui| {
                if ui.button("Download script").clicked() {
                    self.choose(Pick::DownloadScript);
                }
                if ui.button("Upload recordings...").clicked() {
                    self.choose(Pick::ImportAudio);
                }
                if ui.button("What is still to record").clicked() {
                    self.show_missing();
                }
            });
            ui.horizontal(|ui| {
                if ui.small_button("Write the script again").clicked() {
                    self.reset_script();
                }
                if ui.small_button("Read the script again").clicked() {
                    self.load_sentences();
                }
            });
            if let Some(script) = self.voices.script.clone() {
                for e in items(&script["errors"]) {
                    ui.colored_label(RED, e.as_str().unwrap_or_default());
                }
            }
            if let Some(list) = &self.voices.missing {
                ui.add(
                    egui::TextEdit::multiline(&mut list.as_str())
                        .desired_width(f32::INFINITY)
                        .desired_rows(6),
                );
            }
            self.draw_jobs(ui, "import");
            self.draw_imported(ui);
        });
    }

    fn draw_imported(&mut self, ui: &mut egui::Ui) {
        let mut play = None;
        let mut assign = None;
        let mut process = None;
        let mut discard = None;
        for item in &self.voices.imported {
            let id: Option<Uuid> = text(item, "id").parse().ok();
            ui.horizontal_wrapped(|ui| {
                ui.strong(text(item, "name"));
                ui.label(format!("{}.", text(item, "reason")));
                if !text(item, "heard").is_empty() {
                    ui.weak(format!("Heard: \"{}\"", text(item, "heard")));
                }
                if ui.small_button("Play").clicked() {
                    play = id;
                }
                if text(item, "status") == "unmatched"
                    && ui.small_button("It is the sentence on screen").clicked()
                {
                    assign = id;
                }
                if matches!(text(item, "status"), "waiting" | "failed")
                    && ui.small_button("Process").clicked()
                {
                    process = id;
                }
                if ui.small_button("Discard").clicked() {
                    discard = id;
                }
            });
        }
        if let (Some(item), Some(set)) = (play, self.voices.voice) {
            let path = self.app.import_audio(set, self.voices.language(), item);
            if let Some(path) = self.attempt(path) {
                self.play(path);
            }
        }
        if let Some(item) = assign {
            let sentence = self
                .voices
                .sentence()
                .map(|s| text(s, "text").to_string())
                .unwrap_or_default();
            self.ask(format!("Use this clip for: \"{sentence}\"?"), move |s| {
                s.assign_import(item)
            });
        }
        if let Some(item) = process {
            let done = self.app.process_import(item);
            self.attempt(done);
        }
        if let Some(item) = discard {
            self.discard_import(item);
        }
    }
}

/// Twelve bars, 5 dB each from -60 to 0 dBFS, with the peak.
fn draw_histogram(ui: &mut egui::Ui, histogram: &Value) {
    let bins: Vec<f64> = items(&histogram["bins"])
        .iter()
        .map(|b| b.as_f64().unwrap_or(0.0))
        .collect();
    let most = bins.iter().cloned().fold(1.0, f64::max);
    ui.vertical(|ui| {
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(120.0, 40.0), egui::Sense::hover());
        let w = rect.width() / bins.len().max(1) as f32;
        for (i, b) in bins.iter().enumerate() {
            let h = (b / most) as f32 * rect.height();
            ui.painter().rect_filled(
                egui::Rect::from_min_max(
                    egui::pos2(rect.left() + i as f32 * w + 1.0, rect.bottom() - h),
                    egui::pos2(rect.left() + (i + 1) as f32 * w - 1.0, rect.bottom()),
                ),
                0.0,
                NEON,
            );
        }
        response.on_hover_text(
            "How loud the take is: quiet on the left (-60 dBFS), loud on the right (0 dBFS)",
        );
        ui.weak(format!("Peak {:.1} dBFS", num(histogram, "peak_dbfs")));
    });
}

/// Why the cleaning of a take reported it, when it did (REQ-137).
pub fn clean_reason(take: &serde_json::Value) -> Option<&'static str> {
    serde_json::from_value::<crate::audio::clean::Verdict>(take["clean"]["report"].clone())
        .ok()?
        .reason()
}
