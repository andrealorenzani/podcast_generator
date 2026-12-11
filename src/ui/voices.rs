// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Recording: voices, devices, the sentence on screen, the level meter, recordings made
//! outside the app, the script as a markdown file, and the saved voices. Training and
//! the choice among its results are in [`super::training`].

use egui::{Color32, RichText};
use serde_json::{Value, json};
use uuid::Uuid;

use super::util::{items, num, text};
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
        if let Some(devices) = self.attempt(devices) {
            self.voices.devices = devices
                .into_iter()
                .filter_map(|d| serde_json::to_value(d).ok())
                .collect();
            if !self
                .voices
                .devices
                .iter()
                .any(|d| text(d, "name") == self.voices.device)
            {
                self.voices.device = self
                    .voices
                    .devices
                    .first()
                    .map_or(String::new(), |d| text(d, "name").to_string());
            }
        }
        self.voices.new_voice_open = items(&self.overview["recordings"]).is_empty();
        if self.voices.voice.is_none() {
            self.voices.voice = items(&self.overview["recordings"])
                .first()
                .and_then(|r| text(r, "id").parse().ok());
        }
        self.look_at_machines();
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
        self.show_imports();
        self.voices.script = self
            .attempt(self.app.voice_script(set))
            .and_then(|s| serde_json::to_value(s).ok());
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

    /// Jumps to the first sentence still to record in the chosen style.
    pub fn go_to_style(&mut self) {
        if self.voices.recording {
            return;
        }
        let style = self.voices.style.clone();
        let fits = |s: &Value| style.is_empty() || text(s, "style") == style;
        let list = &self.voices.sentences;
        let next = list
            .iter()
            .position(|s| fits(s) && s["take"].is_null())
            .or_else(|| list.iter().position(fits));
        self.voices.position = next.unwrap_or(0);
    }

    pub fn move_sentence(&mut self, step: isize) {
        let n = self.voices.sentences.len() as isize;
        if self.voices.recording || n == 0 {
            return;
        }
        self.voices.position = (self.voices.position as isize + step).rem_euclid(n) as usize;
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

    pub fn open_script(&mut self) {
        let Some(set) = self.voices.voice else { return };
        let done = self.app.open_script(set);
        self.attempt(done);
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

    fn draw_record(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("New voice", |ui| {
            let n = &mut self.voices.new_voice;
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut n.name).char_limit(60));
            });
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
        let found = self.recording_view().cloned();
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
            ui.label("Audio input");
            egui::ComboBox::from_id_salt("device")
                .selected_text(self.voices.device.clone())
                .show_ui(ui, |ui| {
                    for d in &self.voices.devices {
                        ui.selectable_value(
                            &mut self.voices.device,
                            text(d, "name").to_string(),
                            text(d, "name"),
                        );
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
        match &found {
            Some(r) => {
                let lines: Vec<String> = items(&r["progress"])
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
            }
            None => {
                ui.label("Create a voice to start recording.");
            }
        }
        self.draw_script_section(ui);
        self.draw_styles(ui, found.as_ref());
        self.draw_sentence(ui, found.as_ref());
        self.draw_import_section(ui);
    }

    fn draw_script_section(&mut self, ui: &mut egui::Ui) {
        let Some(script) = self.voices.script.clone() else {
            return;
        };
        ui.group(|ui| {
            ui.strong("The script as a document");
            ui.label(
                "All the sentences, in Italian and English, are in one markdown file: a # heading \
                 per emotional style that says what to read and in which tone, and the sentences \
                 below it. Open it in your markdown application to read or record outside the app, \
                 then import the takes. You may change the sentences.",
            );
            ui.weak(text(&script, "path"));
            ui.horizontal(|ui| {
                if ui.button("Open the script").clicked() {
                    self.open_script();
                }
                if ui.button("Write the script again").clicked() {
                    self.reset_script();
                }
                if ui.button("Read the script again").clicked() {
                    self.load_sentences();
                }
            });
            for e in items(&script["errors"]) {
                ui.colored_label(
                    Color32::from_rgb(0xe5, 0x48, 0x4d),
                    e.as_str().unwrap_or_default(),
                );
            }
        });
    }

    fn draw_styles(&mut self, ui: &mut egui::Ui, found: Option<&Value>) {
        let progress = found.and_then(|r| {
            items(&r["progress"])
                .iter()
                .find(|p| text(p, "language") == self.voices.language)
                .cloned()
        });
        let Some(progress) = progress else { return };
        ui.collapsing("Minutes per style, and what is still missing", |ui| {
            ui.weak("There is no maximum: every extra sentence helps the training.");
            egui::Grid::new("styles").striped(true).show(ui, |ui| {
                let mut rows = vec![{
                    let mut all = progress.clone();
                    all["name"] = json!("All styles together");
                    all
                }];
                rows.extend(items(&progress["styles"]).iter().cloned());
                for s in rows {
                    let done = num(&s, "minutes") >= num(&s, "target_minutes") - 0.001;
                    let colour = if done {
                        ui.visuals().text_color()
                    } else {
                        Color32::from_rgb(0xe0, 0xa0, 0x20)
                    };
                    ui.colored_label(colour, text(&s, "name"));
                    ui.label(format!(
                        "{:.1} of {} min",
                        num(&s, "minutes"),
                        num(&s, "target_minutes")
                    ));
                    ui.label(lacking(num(&s, "minutes"), num(&s, "target_minutes")));
                    ui.label(format!(
                        "{} of {} sentences",
                        s["sentences_done"], s["sentences_total"]
                    ));
                    ui.end_row();
                }
            });
        });
        let styles = items(&progress["styles"]).to_vec();
        ui.horizontal(|ui| {
            ui.label("Style to read");
            let before = self.voices.style.clone();
            let shown = styles
                .iter()
                .find(|s| text(s, "style") == self.voices.style)
                .map_or("All, in order".to_string(), |s| text(s, "name").to_string());
            egui::ComboBox::from_id_salt("record-style")
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.voices.style, String::new(), "All, in order");
                    for s in &styles {
                        let label = format!(
                            "{} ({})",
                            text(s, "name"),
                            lacking(num(s, "minutes"), num(s, "target_minutes"))
                        );
                        ui.selectable_value(
                            &mut self.voices.style,
                            text(s, "style").to_string(),
                            label,
                        );
                    }
                });
            if before != self.voices.style {
                self.go_to_style();
            }
        });
    }

    fn draw_sentence(&mut self, ui: &mut egui::Ui, found: Option<&Value>) {
        let Some(sentence) = self.voices.sentence().cloned() else {
            return;
        };
        let total = self.voices.sentences.len();
        ui.weak(format!("Sentence {} of {total}", self.voices.position + 1));
        let style = found
            .and_then(|r| {
                items(&r["progress"])
                    .iter()
                    .find(|p| text(p, "language") == self.voices.language)
            })
            .and_then(|p| {
                items(&p["styles"])
                    .iter()
                    .find(|s| text(s, "style") == text(&sentence, "style"))
            });
        if let Some(style) = style {
            ui.horizontal_wrapped(|ui| {
                ui.strong(format!("Read it: {}.", text(style, "name")));
                ui.weak(text(style, "direction"));
            });
        }
        ui.label(RichText::new(text(&sentence, "text")).size(20.0));
        ui.add(
            egui::ProgressBar::new(((self.voices.level + 60.0) / 60.0).clamp(0.0, 1.0) as f32)
                .desired_width(260.0),
        );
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
            ui.colored_label(Color32::from_rgb(0xe0, 0xa0, 0x20), text(w, "message"));
        }
        ui.weak("Use the same microphone, gain, room and distance every time. Peaks around -12 to -6 dBFS.");
    }

    fn draw_import_section(&mut self, ui: &mut egui::Ui) {
        ui.collapsing("Use recordings made outside the app", |ui| {
            ui.weak(
                "WAV or MP3, up to 512 MB and two hours each, read in the language chosen above. Best is \
                 one sentence per file; in a longer file leave a second of silence between sentences. \
                 The app listens to each file, finds the sentence it reads and keeps it as a take.",
            );
            ui.horizontal(|ui| {
                if ui.button("What is still to record").clicked() {
                    self.show_missing();
                }
                if ui.button("Choose audio files...").clicked() {
                    self.choose(Pick::ImportAudio);
                }
            });
            if let Some(list) = &self.voices.missing {
                ui.add(egui::TextEdit::multiline(&mut list.as_str()).desired_width(f32::INFINITY).desired_rows(6));
            }
            self.draw_jobs(ui, "import");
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
                    if text(item, "status") == "unmatched" && ui.small_button("It is the sentence on screen").clicked() {
                        assign = id;
                    }
                    if matches!(text(item, "status"), "waiting" | "failed") && ui.small_button("Process").clicked() {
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
                let sentence = self.voices.sentence().map(|s| text(s, "text").to_string()).unwrap_or_default();
                self.ask(format!("Use this clip for: \"{sentence}\"?"), move |s| s.assign_import(item));
            }
            if let Some(item) = process {
                let done = self.app.process_import(item);
                self.attempt(done);
            }
            if let Some(item) = discard {
                self.discard_import(item);
            }
        });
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

/// What a minimum still lacks, in words.
pub fn lacking(minutes: f64, target: f64) -> String {
    if minutes >= target - 0.001 {
        "complete".into()
    } else {
        format!("{:.1} min missing", target - minutes)
    }
}
