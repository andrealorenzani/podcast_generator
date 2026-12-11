// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording: voices, devices, the sentence on screen, the level meter, recordings made
//! outside the app, the script as a markdown file, and the saved voices. Training and
//! the choice among its results are in [`super::training`].

use serde_json::{Value, json};
use uuid::Uuid;

use super::util::{items, text};
use super::{Pick, Studio};
use crate::recording::Subject;
use crate::text::Language;
use crate::voices::Consent;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Record,
    Send,
    Progress,
    Choose,
    Voices,
}

#[derive(Default)]
pub struct NewVoice {
    pub name: String,
    pub owner: bool,
    pub person: String,
    pub date: String,
}

#[derive(Default)]
pub struct State {
    pub open: bool,
    pub tab: Tab,
    pub voice: Option<Uuid>,
    pub language: String,
    /// The style to read, or empty for all in order.
    pub style: String,
    pub sentences: Vec<Value>,
    pub position: usize,
    pub recording: bool,
    pub level: f64,
    pub devices: Vec<Value>,
    pub device: String,
    pub channel: u16,
    pub new_voice: NewVoice,
    pub new_voice_open: bool,
    pub imported: Vec<Value>,
    pub missing: Option<String>,
    pub script: Option<Value>,
    /// The bar, the style row and the first missing sentence of the language.
    pub step: Option<Value>,
    /// How the level of the take on screen is spread.
    pub histogram: Option<Value>,
    pub rename: String,
    pub device_note: Option<String>,
    pub reload: bool,
    pub import_person: String,
    pub import_date: String,
}

impl State {
    pub fn language(&self) -> Language {
        if self.language == "en" {
            Language::En
        } else {
            Language::It
        }
    }

    pub fn sentence(&self) -> Option<&Value> {
        self.sentences.get(self.position)
    }
}

impl Studio {
    pub fn open_voices(&mut self) {
        self.refresh();
        let running = self.running("training").is_some();
        let v = &mut self.voices;
        v.open = true;
        v.tab = if running { Tab::Progress } else { Tab::Record };
        v.new_voice.owner = true;
        if v.language.is_empty() {
            v.language = "it".into();
        }
        if v.channel == 0 && v.device.is_empty() {
            v.channel = 1;
        }
        let devices = self.app.devices();
        if let Some(listing) = self.attempt(devices) {
            self.voices.device_note = listing.note;
            // A hidden raw entry stays if it is the one the owner had chosen.
            let kept: Vec<_> = listing
                .hidden
                .into_iter()
                .filter(|d| d.name == self.voices.device)
                .collect();
            self.voices.devices = listing
                .devices
                .into_iter()
                .chain(kept)
                .filter_map(|d| serde_json::to_value(d).ok())
                .collect();
            if !self
                .voices
                .devices
                .iter()
                .any(|d| text(d, "name") == self.voices.device)
            {
                // The device the system records from, else the first microphone.
                let chosen = self
                    .voices
                    .devices
                    .iter()
                    .find(|d| d["default"] == json!(true))
                    .or_else(|| self.voices.devices.first());
                self.voices.device = chosen.map_or(String::new(), |d| text(d, "name").to_string());
            }
        }
        self.voices.new_voice_open = items(&self.overview["recordings"]).is_empty();
        if self.voices.voice.is_none() {
            self.voices.voice = items(&self.overview["recordings"])
                .first()
                .and_then(|r| text(r, "id").parse().ok());
        }
        self.look_at_machines();
        // Opening the step resumes at the first sentence without a take.
        self.voices.sentences.clear();
        self.load_sentences();
    }

    pub fn recording_view(&self) -> Option<&Value> {
        let id = self.voices.voice?.to_string();
        items(&self.overview["recordings"])
            .iter()
            .find(|r| text(r, "id") == id)
    }

    /// Reads the sentences, the imported files and the script of the chosen voice.
    pub fn load_sentences(&mut self) {
        self.voices.reload = false;
        self.voices.missing = None;
        self.training.clear_offers();
        let Some(set) = self.voices.voice else {
            self.voices.sentences.clear();
            self.voices.imported.clear();
            self.voices.script = None;
            return;
        };
        let current = self.voices.sentence().map(|s| text(s, "id").to_string());
        let language = self.voices.language();
        if let Some(list) = self.attempt(self.app.sentences(set, language)) {
            self.voices.sentences = list
                .into_iter()
                .filter_map(|s| serde_json::to_value(s).ok())
                .collect();
        }
        self.reload_step();
        let again = current.and_then(|id| {
            self.voices
                .sentences
                .iter()
                .position(|s| text(s, "id") == id)
        });
        match again {
            Some(i) => self.voices.position = i,
            None => self.go_to_style(),
        }
        self.show_histogram();
        self.voices.rename = self
            .recording_view()
            .map_or(String::new(), |r| text(r, "name").to_string());
        self.show_imports();
        self.voices.script = self
            .attempt(self.app.voice_script(set))
            .and_then(|s| serde_json::to_value(s).ok());
    }

    /// Computes the bar and the style row again: only when a take is added, redone or
    /// deleted, never on every frame.
    pub fn reload_step(&mut self) {
        let Some(set) = self.voices.voice else {
            self.voices.step = None;
            return;
        };
        let style = (!self.voices.style.is_empty()).then(|| self.voices.style.clone());
        let step = self
            .app
            .recording_step(set, self.voices.language(), style.as_deref());
        self.voices.step = self
            .attempt(step)
            .and_then(|s| serde_json::to_value(s).ok());
    }

    /// The histogram of the take of the sentence on screen, if it has one.
    pub fn show_histogram(&mut self) {
        self.voices.histogram = None;
        let (Some(set), Some(sentence)) = (
            self.voices.voice,
            self.voices.sentence().filter(|s| !s["take"].is_null()),
        ) else {
            return;
        };
        let id = text(sentence, "id").to_string();
        self.voices.histogram = self
            .app
            .take_histogram(set, self.voices.language(), &id)
            .ok()
            .and_then(|h| serde_json::to_value(h).ok());
    }

    pub fn show_imports(&mut self) {
        let Some(set) = self.voices.voice else { return };
        let language = self.voices.language();
        if let Some(list) = self.attempt(self.app.imported(set, language)) {
            self.voices.imported = list
                .into_iter()
                .filter_map(|i| serde_json::to_value(i).ok())
                .collect();
        }
    }

    /// Jumps to the first sentence still to record in the chosen style (the first of the
    /// style when all are recorded).
    pub fn go_to_style(&mut self) {
        if self.voices.recording {
            return;
        }
        self.reload_step();
        let style = self.voices.style.clone();
        let list = &self.voices.sentences;
        let next = self
            .voices
            .step
            .as_ref()
            .and_then(|s| s["next"].as_u64())
            .map(|n| n as usize)
            .or_else(|| {
                list.iter()
                    .position(|s| style.is_empty() || text(s, "style") == style)
            });
        self.voices.position = next.unwrap_or(0);
        self.show_histogram();
    }

    pub fn move_sentence(&mut self, step: isize) {
        let n = self.voices.sentences.len() as isize;
        if self.voices.recording || n == 0 {
            return;
        }
        self.voices.position = (self.voices.position as isize + step).rem_euclid(n) as usize;
        self.show_histogram();
    }

    pub fn toggle_recording(&mut self) {
        let Some(set) = self.voices.voice else {
            self.say("Create or choose a voice first.");
            return;
        };
        let Some(sentence) = self.voices.sentence().map(|s| text(s, "id").to_string()) else {
            self.say("Create or choose a voice first.");
            return;
        };
        if !self.voices.recording {
            let subject = Subject {
                set,
                language: self.voices.language(),
                sentence,
            };
            let (device, channel) = (self.voices.device.clone(), self.voices.channel.max(1) - 1);
            if self
                .attempt(self.app.start_recording(&device, channel, subject))
                .is_some()
            {
                self.voices.recording = true;
            }
        } else {
            self.voices.recording = false;
            self.voices.level = -60.0;
            if let Some(take) = self.attempt(self.app.stop_recording()) {
                let at = self.voices.position;
                if let (Some(s), Ok(take)) = (
                    self.voices.sentences.get_mut(at),
                    serde_json::to_value(take),
                ) {
                    s["take"] = take;
                }
            }
            self.reload_step();
            self.show_histogram();
            self.refresh();
        }
    }

    /// Reads the meter while recording.
    pub fn read_level(&mut self) {
        if self.voices.recording {
            self.voices.level = self
                .app
                .recorder
                .level()
                .map_or(-60.0, |l| l.peak_dbfs.max(-60.0));
        }
    }

    pub fn play_take(&mut self) {
        let (Some(set), Some(sentence)) = (
            self.voices.voice,
            self.voices.sentence().map(|s| text(s, "id").to_string()),
        ) else {
            return;
        };
        let path = self.app.take_audio(set, self.voices.language(), &sentence);
        if let Some(path) = self.attempt(path) {
            self.play(path);
        }
    }

    pub fn create_voice(&mut self) {
        let n = &self.voices.new_voice;
        let consent = (!n.owner).then(|| Consent {
            person: n.person.clone(),
            date: n.date.clone(),
        });
        let made = self.app.create_recording(&n.name, n.owner, consent);
        if let Some(set) = self.attempt(made) {
            self.voices.voice = Some(set.id);
            self.voices.new_voice = super::voices::NewVoice {
                owner: true,
                ..Default::default()
            };
            self.voices.new_voice_open = false;
            self.refresh();
            self.load_sentences();
        }
    }

    /// The imported file chosen in the file dialog: copied and processed in the background.
    pub fn import_audio_file(&mut self, path: std::path::PathBuf) {
        let Some(set) = self.voices.voice else {
            self.say("Create or choose a voice first.");
            return;
        };
        let language = self.voices.language();
        self.say(format!("Reading {}...", path.display()));
        self.spawn(move |app| {
            app.import_file(set, language, &path)?;
            Ok(Box::new(|s: &mut Studio| s.show_imports()))
        });
    }

    pub fn assign_import(&mut self, item: Uuid) {
        let (Some(set), Some(sentence)) = (
            self.voices.voice,
            self.voices.sentence().map(|s| text(s, "id").to_string()),
        ) else {
            return;
        };
        let done = self
            .app
            .assign_import(set, self.voices.language(), item, &sentence);
        self.attempt(done);
        self.refresh();
        self.load_sentences();
    }

    pub fn discard_import(&mut self, item: Uuid) {
        let Some(set) = self.voices.voice else { return };
        let done = self.app.discard_import(set, self.voices.language(), item);
        self.attempt(done);
        self.show_imports();
    }

    pub fn show_missing(&mut self) {
        let Some(set) = self.voices.voice else {
            self.say("Create or choose a voice first.");
            return;
        };
        let list = self.app.missing_list(set);
        self.voices.missing = self.attempt(list);
    }

    /// The script document copied to the place chosen in the save dialog.
    pub fn download_script_to(&mut self, path: std::path::PathBuf) {
        let Some(set) = self.voices.voice else { return };
        let done = self.app.download_script(set, &path);
        if let Some(path) = self.attempt(done) {
            self.say(format!("Saved: {}", path.display()));
        }
    }

    pub fn rename_voice(&mut self) {
        let Some(set) = self.voices.voice else { return };
        let name = self.voices.rename.clone();
        let done = self.app.rename_voice(set, &name);
        if self.attempt(done).is_some() {
            self.refresh();
            self.load_sentences();
            self.say("The voice and its takes folder have the new name.");
        }
    }

    /// Deletes the voice; its takes stay as takes without a voice.
    pub fn delete_recording(&mut self, id: Uuid) {
        let done = self.app.delete_recording_voice(id);
        if self.attempt(done).is_some() {
            self.voices.voice = None;
            self.refresh();
            self.voices.voice = items(&self.overview["recordings"])
                .first()
                .and_then(|r| text(r, "id").parse().ok());
            self.load_sentences();
        }
    }

    pub fn delete_takes(&mut self, id: Uuid) {
        let done = self.app.delete_takes(id);
        self.attempt(done);
        self.refresh();
    }

    pub fn start_again(&mut self, id: Uuid) {
        let done = self.app.start_again(id);
        self.attempt(done);
        self.refresh();
        self.load_sentences();
    }

    /// Writes the script again; asked first, because the file may hold the owner's edits.
    pub fn reset_script(&mut self) {
        let Some(set) = self.voices.voice else { return };
        self.ask(
            "Write the script again? Your changes in the script file are lost.",
            move |s| {
                let done = s.app.reset_script(set);
                s.attempt(done);
                s.load_sentences();
            },
        );
    }

    pub fn export_voice_to(&mut self, id: &str, folder: std::path::PathBuf) {
        let Ok(id) = id.parse::<Uuid>() else { return };
        self.say("Exporting...");
        self.spawn(move |app| {
            let path = app.export_voice(id, &folder.to_string_lossy())?;
            Ok(Box::new(move |s: &mut Studio| {
                s.say(format!("Saved: {}", path.display()))
            }))
        });
    }

    pub fn import_voice_file(&mut self, file: std::path::PathBuf) {
        let person = self.voices.import_person.trim().to_string();
        let consent = (!person.is_empty()).then(|| Consent {
            person,
            date: self.voices.import_date.clone(),
        });
        self.say("Importing...");
        self.spawn(move |app| {
            app.import_voice(&file.to_string_lossy(), consent)?;
            Ok(Box::new(|s: &mut Studio| {
                s.say("The voice is imported.");
                s.refresh();
            }))
        });
    }

    pub fn remove_voice(&mut self, id: Uuid) {
        let done = self.app.remove_voice(id);
        self.attempt(done);
        self.refresh();
    }

    pub(crate) fn draw_voices(&mut self, ui: &mut egui::Ui) {
        if self.voices.reload && !self.voices.recording {
            self.load_sentences();
        }
        self.read_level();
        ui.horizontal(|ui| {
            for (tab, label) in [
                (Tab::Record, "1. Record"),
                (Tab::Send, "2. Send to a provider"),
                (Tab::Progress, "3. Progress"),
                (Tab::Choose, "4. Listen and choose"),
                (Tab::Voices, "Saved voices"),
            ] {
                if ui.selectable_label(self.voices.tab == tab, label).clicked() {
                    self.voices.tab = tab;
                    if tab == Tab::Choose {
                        self.load_candidates();
                    }
                }
            }
        });
        ui.separator();
        self.draw_voice_picker(ui);
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| match self.voices.tab {
                Tab::Record => self.draw_record(ui),
                Tab::Send => self.draw_send(ui),
                Tab::Progress => self.draw_jobs(ui, "training"),
                Tab::Choose => self.draw_choose(ui),
                Tab::Voices => self.draw_saved_voices(ui),
            });
    }

    fn draw_voice_picker(&mut self, ui: &mut egui::Ui) {
        let recordings = items(&self.overview["recordings"]).to_vec();
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label("Voice");
            let shown = recordings
                .iter()
                .find(|r| text(r, "id").parse().ok() == self.voices.voice)
                .map_or("none".to_string(), |r| text(r, "name").to_string());
            egui::ComboBox::from_id_salt("recording-list")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for r in &recordings {
                        let id: Option<Uuid> = text(r, "id").parse().ok();
                        if ui
                            .selectable_label(id == self.voices.voice, text(r, "name"))
                            .clicked()
                        {
                            chosen = id;
                        }
                    }
                });
        });
        if let Some(id) = chosen.filter(|id| Some(*id) != self.voices.voice) {
            self.voices.voice = Some(id);
            self.load_sentences();
        }
    }

    fn draw_saved_voices(&mut self, ui: &mut egui::Ui) {
        let voices = items(&self.overview["voices"]).to_vec();
        let mut export = None;
        let mut delete = None;
        for v in &voices {
            ui.horizontal(|ui| {
                ui.strong(text(v, "name"));
                if !v["consent"].is_null() {
                    ui.label(format!(
                        "(consent of {}, {})",
                        text(&v["consent"], "person"),
                        text(&v["consent"], "date")
                    ));
                }
                if ui.button("Export").clicked() {
                    export = Some(text(v, "id").to_string());
                }
                if ui.button("Delete").clicked() {
                    delete = Some((
                        text(v, "id").parse::<Uuid>().ok(),
                        text(v, "name").to_string(),
                    ));
                }
            });
        }
        if let Some(id) = export {
            self.choose(Pick::ExportVoice(id));
        }
        if let Some((Some(id), name)) = delete {
            self.ask(
                format!("Delete the voice model {name}? Export it first if you may need it."),
                move |s| s.remove_voice(id),
            );
        }
        ui.separator();
        ui.heading("Import a backup");
        ui.weak("For a voice of another person without a consent record, fill both:");
        ui.horizontal(|ui| {
            ui.label("Person's name");
            ui.text_edit_singleline(&mut self.voices.import_person);
            ui.label("Date of the consent (YYYY-MM-DD)");
            ui.add(egui::TextEdit::singleline(&mut self.voices.import_date).desired_width(100.0));
        });
        if ui.button("Choose the backup file...").clicked() {
            self.choose(Pick::ImportVoice);
        }
    }
}
