// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The side panel (actors and the buttons that open the other windows) and the form
//! that creates or changes an actor.

use serde_json::Value;
use uuid::Uuid;

use super::Studio;
use super::util::{actor_colour, items, num, text};
use crate::actors::{ActorInput, MAX_ACTORS};

#[derive(Debug, Clone, Default)]
pub struct ActorForm {
    /// `None` for a new actor.
    pub editing: Option<Uuid>,
    pub name: String,
    pub use_model: bool,
    pub description: String,
    pub voice: Option<Uuid>,
}

impl ActorForm {
    pub fn from_actor(actor: &Value) -> ActorForm {
        let model = text(&actor["voice"], "kind") == "model";
        ActorForm {
            editing: text(actor, "id").parse().ok(),
            name: text(actor, "name").to_string(),
            use_model: model,
            description: text(&actor["voice"], "description").to_string(),
            voice: text(&actor["voice"], "voice_id").parse().ok(),
        }
    }

    pub fn input(&self) -> ActorInput {
        ActorInput {
            name: self.name.trim().to_string(),
            voice_id: self.use_model.then_some(self.voice).flatten(),
            description: (!self.use_model).then(|| self.description.clone()),
        }
    }
}

impl Studio {
    pub fn add_actor_form(&mut self) {
        self.actor_form = Some(ActorForm::default());
    }

    /// Saves the form. A renamed actor offers to rename it in the text too.
    pub fn save_actor(&mut self) {
        let Some(form) = self.actor_form.clone() else {
            return;
        };
        let input = form.input();
        if form.use_model && form.voice.is_none() {
            self.say("Choose a voice model, or describe the voice.");
            return;
        }
        let result = match form.editing {
            Some(id) => self.app.update_actor(id, &input),
            None => self.app.add_actor(&input).map(|_| None),
        };
        let Some(renamed) = self.attempt(result) else {
            return;
        };
        self.actor_form = None;
        self.refresh();
        if let Some(old) = renamed {
            let new = input.name.clone();
            self.ask(
                format!("Also change \"{old}\" to \"{new}\" in the text?"),
                move |s| s.rename_in_text(&old, &new),
            );
        }
    }

    pub fn rename_in_text(&mut self, old: &str, new: &str) {
        let format = self.edit.format_or_detected();
        let renamed = crate::actors::validate_name(new)
            .and_then(|()| crate::actors::validate_name(old))
            .map(|()| crate::text::rename_in_text(&self.edit.text, format, old, new));
        if let Some((changed, _)) = self.attempt(renamed) {
            self.edit.replace_text(changed, None);
        }
    }

    pub fn remove_actor(&mut self, id: Uuid) {
        let done = self.app.remove_actor(id);
        self.attempt(done);
        self.refresh();
    }

    /// Prepares a sample of the actor; it is played when ready.
    pub fn preview_actor(&mut self, id: Uuid, name: &str) {
        self.say(format!("Preparing a sample of {name}..."));
        if let Some(job) = self.attempt(self.app.preview_actor(id)) {
            self.previews.push((job.id, id));
        }
    }

    /// Plays the samples whose job has ended.
    pub(crate) fn play_ready_previews(&mut self) {
        let ready: Vec<(Uuid, Uuid, bool, String)> = self
            .previews
            .iter()
            .filter_map(|(job, actor)| {
                let found = self
                    .jobs
                    .iter()
                    .find(|j| text(j, "id") == job.to_string())?;
                (!matches!(text(found, "state"), "running" | "queued")).then(|| {
                    (
                        *job,
                        *actor,
                        text(found, "state") == "done",
                        text(found, "message").to_string(),
                    )
                })
            })
            .collect();
        for (job, actor, done, message) in ready {
            self.previews.retain(|(j, _)| *j != job);
            if done {
                let path = self.app.preview_file(actor);
                self.play(path);
            } else {
                self.say(message);
            }
        }
    }

    /// Opens a sound file in the owner's player.
    pub fn play(&mut self, path: std::path::PathBuf) {
        let played = self.app.open_file(&path);
        self.attempt(played);
    }

    pub(crate) fn draw_side(&mut self, ui: &mut egui::Ui) {
        let shown = egui::Panel::right("side")
            .default_size(260.0)
            .show(ui, |ui| {
                let actors: Vec<Value> = self.actors().to_vec();
                ui.heading(format!("Actors ({} of {MAX_ACTORS})", actors.len()));
                let mut remove = None;
                let mut preview = None;
                let mut export = None;
                for a in &actors {
                    let model = text(&a["voice"], "kind") == "model";
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(text(a, "name"))
                                .strong()
                                .color(actor_colour(num(a, "colour") as u64)),
                        );
                        ui.weak(if model { "model" } else { "described" });
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui.small_button("Preview").clicked() {
                            preview = Some(a.clone());
                        }
                        if ui.small_button("Edit").clicked() {
                            self.actor_form = Some(ActorForm::from_actor(a));
                        }
                        if model && ui.small_button("Export model").clicked() {
                            export = Some(text(&a["voice"], "voice_id").to_string());
                        }
                        if ui.small_button("Remove").clicked() {
                            remove = Some(a.clone());
                        }
                    });
                }
                if let Some(a) = preview
                    && let Ok(id) = text(&a, "id").parse()
                {
                    self.preview_actor(id, text(&a, "name"));
                }
                if let Some(id) = export {
                    self.choose(super::Pick::ExportVoice(id));
                }
                if let Some(a) = remove {
                    let name = text(&a, "name").to_string();
                    if let Ok(id) = text(&a, "id").parse::<Uuid>() {
                        self.ask(format!("Remove {name}?"), move |s| s.remove_actor(id));
                    }
                }
                ui.add_enabled_ui(actors.len() < MAX_ACTORS, |ui| {
                    if ui.button("+ Add actor").clicked() {
                        self.add_actor_form();
                    }
                });
                ui.separator();
                if ui.button("Settings").clicked() {
                    self.open_settings();
                }
                let training = self.running("training");
                let label = training.map_or("Train a voice model".to_string(), |p| {
                    format!("Training {}%", (p * 100.0).round())
                });
                if ui.button(label).clicked() {
                    // The offers of the providers are searched while the owner records.
                    self.app.start_training_search();
                    self.open_voices();
                }
                ui.add_space(12.0);
                let encoding = self
                    .running("generation")
                    .or_else(|| self.running("cloud_render"));
                let label = encoding.map_or("Encode episode".to_string(), |p| {
                    format!("Encoding {}%", (p * 100.0).round())
                });
                if ui
                    .add(egui::Button::new(label).fill(egui::Color32::from_rgb(0x2f, 0x6f, 0xd0)))
                    .clicked()
                {
                    self.open_encode();
                }
            });
        self.areas.side = shown.response.rect;
    }

    /// The progress (0 to 1) of a running job of this kind.
    pub fn running(&self, kind: &str) -> Option<f64> {
        self.jobs
            .iter()
            .find(|j| text(j, "kind") == kind && text(j, "state") == "running")
            .map(|j| num(j, "progress"))
    }

    pub(crate) fn draw_actor_form(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut save = false;
        let voices: Vec<Value> = items(&self.overview["voices"]).to_vec();
        egui::Window::new("Actor")
            .open(&mut open)
            .collapsible(false)
            .show(ctx, |ui| {
                let Some(form) = self.actor_form.as_mut() else {
                    return;
                };
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(&mut form.name).char_limit(40));
                });
                ui.radio_value(&mut form.use_model, false, "Describe the voice");
                ui.add_enabled(
                    !form.use_model,
                    egui::TextEdit::multiline(&mut form.description)
                        .hint_text("A warm adult woman, calm, speaks slowly")
                        .char_limit(500)
                        .desired_rows(3),
                );
                ui.radio_value(&mut form.use_model, true, "Use a voice model");
                let shown = voices
                    .iter()
                    .find(|v| text(v, "id").parse().ok() == form.voice)
                    .map_or("none".to_string(), |v| text(v, "name").to_string());
                ui.add_enabled_ui(form.use_model, |ui| {
                    egui::ComboBox::from_id_salt("actor-voice")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for v in &voices {
                                let id: Option<Uuid> = text(v, "id").parse().ok();
                                ui.selectable_value(&mut form.voice, id, text(v, "name"));
                            }
                        });
                });
                if ui.button("Save").clicked() {
                    save = true;
                }
            });
        if save {
            self.save_actor();
        } else if !open {
            self.actor_form = None;
        }
    }
}
