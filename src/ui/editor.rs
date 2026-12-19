// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The dialogue editor: a text box whose lines are coloured by actor, with the lines the
//! reader complains about underlined, the format and length of what it understood, and
//! find and replace. The text is read again 300 ms after the last key and saved 700 ms
//! after it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId, Stroke, TextBuffer};
use serde_json::{Value, json};
use uuid::Uuid;

use super::edit_actions::{self, EditAction};
use super::util::{actor_colour, duration, items, num, text};
use super::{Pick, Studio};
use crate::app::App;
use crate::episode::EpisodeChange;
use crate::text::{Format, Language};

const PARSE_AFTER: Duration = Duration::from_millis(300);
const SAVE_AFTER: Duration = Duration::from_millis(700);

/// How a line is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LineStyle {
    pub colour: Option<Color32>,
    /// `Some(true)` for an error, `Some(false)` for a warning.
    pub problem: Option<bool>,
}

#[derive(Default)]
pub struct Edit {
    pub id: Option<Uuid>,
    pub title: String,
    pub language: String,
    /// `auto`, `plain`, `yaml` or `xml`.
    pub format: String,
    pub text: String,
    changed: Option<Instant>,
    unsaved: bool,
    pub parsed: Option<Value>,
    pub lines: Vec<LineStyle>,
    saved: bool,
    pub search: String,
    pub replacement: String,
    pub find_open: bool,
    /// Where to put the cursor after the text was changed by the program (UTF-16 units
    /// are converted to characters).
    pub cursor: Option<usize>,
    /// Chosen in the right-click menu, run before the text box is drawn next.
    pub action: Option<EditAction>,
    /// What was selected when the menu was opened: the text box forgets it while the
    /// focus is in the menu.
    menu_selection: Option<egui::text::CCursorRange>,
}

fn language_code(language: &str) -> Language {
    if language == "en" {
        Language::En
    } else {
        Language::It
    }
}

pub fn format_choice(format: &str) -> Option<Format> {
    match format {
        "plain" => Some(Format::Plain),
        "yaml" => Some(Format::Yaml),
        "xml" => Some(Format::Xml),
        _ => None,
    }
}

/// Characters before the UTF-16 offset `units`.
fn chars_for_utf16(text: &str, units: usize) -> usize {
    let mut seen = 0;
    for (i, c) in text.chars().enumerate() {
        if seen >= units {
            return i;
        }
        seen += c.len_utf16();
    }
    text.chars().count()
}

impl Edit {
    pub fn touch(&mut self) {
        self.unsaved = true;
        self.saved = false;
        self.changed = Some(Instant::now());
    }

    /// Text waiting to be read or saved.
    pub fn pending(&self) -> bool {
        self.unsaved || self.changed.is_some()
    }

    pub fn is_open(&self) -> bool {
        self.id.is_some()
    }

    /// Reads and saves what is due.
    pub fn tick(&mut self, app: &App) {
        let Some(at) = self.changed else { return };
        if at.elapsed() >= PARSE_AFTER && self.parsed_stale() {
            self.read(app);
        }
        if at.elapsed() >= SAVE_AFTER {
            self.save(app);
            self.changed = None;
        }
    }

    fn parsed_stale(&self) -> bool {
        self.parsed
            .as_ref()
            .is_none_or(|p| p["text_hash"] != json!(hash(&self.text, &self.format)))
    }

    pub fn save(&mut self, app: &App) {
        let Some(id) = self.id.filter(|_| self.unsaved) else {
            return;
        };
        let change: Result<EpisodeChange, _> = serde_json::from_value(json!({
            "title": self.title, "language": self.language,
            "format": self.format, "text": self.text,
        }));
        if let Ok(change) = change
            && app.save_episode(id, &change).is_ok()
        {
            self.unsaved = false;
            self.saved = true;
        }
    }

    /// Reads the text with the chosen format.
    pub fn read(&mut self, app: &App) {
        let parsed = app.parse(&self.text, format_choice(&self.format));
        let mut value = serde_json::to_value(&parsed).unwrap_or(Value::Null);
        value["estimated_seconds"] = json!(parsed.estimated_seconds());
        value["overlaps"] = json!(parsed.count(crate::text::Link::Overlap));
        value["interruptions"] = json!(parsed.count(crate::text::Link::Interrupt));
        value["text_hash"] = json!(hash(&self.text, &self.format));
        self.parsed = Some(value);
        let actors = serde_json::to_value(app.config.get().actors).unwrap_or(Value::Null);
        self.restyle(&actors);
    }

    /// Picks a format. A text that is read in another format is rewritten into the new one
    /// in one step (the editor's undo takes it back); if it cannot be read, nothing is
    /// changed and the problems are returned. `auto` never rewrites.
    pub fn change_format(&mut self, app: &App, to: &str) -> Result<bool, Vec<String>> {
        let Some(new) = format_choice(to) else {
            self.format = to.to_string();
            return Ok(false);
        };
        if self.parsed_stale() {
            self.read(app);
        }
        let from = self.format_or_detected();
        if from == new || self.text.trim().is_empty() {
            self.format = to.to_string();
            return Ok(false);
        }
        match app.reformat_text(&self.text, from, new) {
            Ok(text) => {
                self.text = text;
                self.format = to.to_string();
                Ok(true)
            }
            Err(problems) => Err(problems
                .into_iter()
                .map(|d| format!("Line {}: {}", d.line, d.message))
                .collect()),
        }
    }

    /// Works out the colour and the marks of every line.
    pub fn restyle(&mut self, actors: &Value) {
        let Some(parsed) = &self.parsed else {
            self.lines.clear();
            return;
        };
        let count = self.text.split('\n').count();
        let mut lines = vec![LineStyle::default(); count];
        let turns = items(&parsed["turns"]);
        for (i, turn) in turns.iter().enumerate() {
            let actor = items(actors)
                .iter()
                .find(|a| text(a, "name").to_lowercase() == text(turn, "actor").to_lowercase());
            let Some(actor) = actor else { continue };
            let from = turn["line"].as_u64().unwrap_or(1).max(1) as usize;
            let to = turns.get(i + 1).map_or(count, |n| {
                (n["line"].as_u64().unwrap_or(1) as usize).saturating_sub(1)
            });
            for line in lines.iter_mut().take(to.min(count)).skip(from - 1) {
                line.colour = Some(actor_colour(num(actor, "colour") as u64));
            }
        }
        for d in items(&parsed["diagnostics"]) {
            let n = (d["line"].as_u64().unwrap_or(1).max(1) as usize).min(count);
            let error = text(d, "severity") == "error";
            let line = &mut lines[n - 1];
            line.problem = Some(line.problem.unwrap_or(false) || error);
        }
        self.lines = lines;
    }

    /// The line of the text a diagnostic points at, for the list below the editor.
    pub fn problems(&self) -> Vec<String> {
        self.parsed
            .as_ref()
            .map(|p| {
                items(&p["diagnostics"])
                    .iter()
                    .map(|d| format!("Line {}: {}", d["line"], text(d, "message")))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The summary under the editor.
    pub fn summary(&self) -> Vec<String> {
        let Some(p) = &self.parsed else {
            return Vec::new();
        };
        let name = match text(p, "format") {
            "yaml" => "YAML",
            "xml" => "XML",
            _ => "plain text",
        };
        let how = if self.format == "auto" {
            "detected"
        } else {
            "chosen"
        };
        let turns = items(&p["turns"]).len();
        let mut out = vec![
            format!("Format: {name} ({how})"),
            format!("{turns} turns"),
            format!(
                "{} overlaps, {} interruptions",
                p["overlaps"], p["interruptions"]
            ),
            format!("about {} of audio", duration(num(p, "estimated_seconds"))),
        ];
        let problems = items(&p["diagnostics"]).len();
        if problems > 0 {
            out.push(format!("{problems} to check"));
        }
        if self.saved {
            out.push("Saved".into());
        }
        out
    }

    /// Replaces the whole text (a new turn, a renamed actor).
    pub fn replace_text(&mut self, new: String, cursor_utf16: Option<usize>) {
        self.cursor = cursor_utf16.map(|u| chars_for_utf16(&new, u));
        self.text = new;
        self.touch();
    }

    /// Replaces every occurrence; returns how many there were.
    pub fn replace_all(&mut self) -> usize {
        if self.search.is_empty() {
            return 0;
        }
        let count = self.text.matches(&self.search).count();
        if count > 0 {
            let new = self.text.replace(&self.search, &self.replacement);
            self.replace_text(new, None);
        }
        count
    }

    pub fn matches(&self) -> usize {
        if self.search.is_empty() {
            0
        } else {
            self.text.matches(&self.search).count()
        }
    }

    pub fn format_or_detected(&self) -> Format {
        format_choice(&self.format).unwrap_or_else(|| {
            match self.parsed.as_ref().map_or("plain", |p| text(p, "format")) {
                "yaml" => Format::Yaml,
                "xml" => Format::Xml,
                _ => Format::Plain,
            }
        })
    }

    pub fn language(&self) -> Language {
        language_code(&self.language)
    }
}

fn hash(text: &str, format: &str) -> String {
    crate::store::sha256_hex(format!("{format}\n{text}").as_bytes())
}

/// The text of the editor as laid out for drawing: one section per line.
pub fn layout(
    ui: &egui::Ui,
    lines: &[LineStyle],
    text: &str,
    wrap_width: f32,
) -> Arc<egui::Galley> {
    let font = FontId::monospace(14.0);
    let default = ui.visuals().text_color();
    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    if text.is_empty() {
        job.append("", 0.0, TextFormat::simple(font.clone(), default));
    }
    for (i, line) in text.split_inclusive('\n').enumerate() {
        let style = lines.get(i).copied().unwrap_or_default();
        let underline = match style.problem {
            Some(true) => Stroke::new(1.5, Color32::from_rgb(0xe5, 0x48, 0x4d)),
            Some(false) => Stroke::new(1.5, Color32::from_rgb(0xe0, 0xa0, 0x20)),
            None => Stroke::NONE,
        };
        job.append(
            line,
            0.0,
            TextFormat {
                font_id: font.clone(),
                color: style.colour.unwrap_or(default),
                underline,
                ..Default::default()
            },
        );
    }
    ui.fonts_mut(|f| f.layout_job(job))
}

impl Studio {
    /// Opens an episode, saving the one that was open.
    /// Writes the text in the editor, as it is (in the current format), to the file
    /// chosen in the save dialog. The editor is not changed.
    pub fn save_text_to(&mut self, path: std::path::PathBuf) {
        let done = self.app.save_text_file(&path, &self.edit.text);
        if let Some(path) = self.attempt(done) {
            self.say(format!("Saved: {}", path.display()));
        }
    }

    pub fn open_episode(&mut self, id: Uuid) {
        self.edit.save(&self.app);
        let Some(opened) = self.attempt(self.app.episode_text(id)) else {
            return;
        };
        let Ok(value) = serde_json::to_value(opened) else {
            return;
        };
        self.edit = Edit {
            id: Some(id),
            title: text(&value, "title").to_string(),
            language: text(&value, "language").to_string(),
            format: value["format"].as_str().unwrap_or("auto").to_string(),
            text: text(&value, "text").to_string(),
            ..Edit::default()
        };
        self.edit.read(&self.app);
        self.show_lines();
    }

    pub fn new_episode(&mut self) {
        self.edit.save(&self.app);
        let language = self.edit.language().to_owned();
        if let Some(created) = self.attempt(self.app.create_episode("New episode", language)) {
            self.refresh();
            self.open_episode(created.id);
        }
    }

    /// Opens the first episode, or makes one when there is none.
    pub fn open_last_episode(&mut self) {
        let first = items(&self.overview["episodes"])
            .first()
            .and_then(|e| e["id"].as_str())
            .and_then(|id| id.parse().ok());
        match first {
            Some(id) => self.open_episode(id),
            None => self.new_episode(),
        }
    }

    /// Starts a new turn of an actor at the end of the text.
    pub fn new_turn(&mut self, actor: &str) {
        let format = self.edit.format_or_detected();
        let (new, cursor) = crate::text::insert_turn(&self.edit.text, format, actor);
        self.edit.replace_text(new, Some(cursor));
    }

    pub(crate) fn draw_editor_screen(&mut self, ui: &mut egui::Ui) {
        if !self.edit.is_open() {
            ui.label("No episode is open.");
            return;
        }
        self.draw_actor_bar(ui);
        let (top, below) = (ui.min_rect().min, ui.next_widget_position());
        self.areas.bar = egui::Rect::from_min_max(top, egui::pos2(below.x.max(top.x), below.y));
        ui.horizontal(|ui| {
            ui.label("Episode");
            let current = self.edit.id;
            let mut chosen = None;
            let shown = items(&self.overview["episodes"])
                .iter()
                .find(|e| e["id"].as_str().and_then(|i| i.parse().ok()) == current)
                .map(|e| text(e, "title").to_string())
                .unwrap_or_default();
            egui::ComboBox::from_id_salt("episodes")
                .selected_text(if shown.is_empty() {
                    "Untitled".to_string()
                } else {
                    shown
                })
                .show_ui(ui, |ui| {
                    for e in items(&self.overview["episodes"]) {
                        let id: Option<Uuid> = e["id"].as_str().and_then(|i| i.parse().ok());
                        let title = if text(e, "title").is_empty() {
                            "Untitled"
                        } else {
                            text(e, "title")
                        };
                        if ui.selectable_label(id == current, title).clicked() {
                            chosen = id;
                        }
                    }
                });
            if let Some(id) = chosen.filter(|id| Some(*id) != current) {
                self.open_episode(id);
            }
            if ui.button("New").clicked() {
                self.new_episode();
            }
        });
        ui.horizontal(|ui| {
            ui.label("Title");
            if ui
                .add(
                    egui::TextEdit::singleline(&mut self.edit.title)
                        .desired_width(220.0)
                        .char_limit(200),
                )
                .changed()
            {
                self.edit.touch();
            }
            ui.label("Language");
            let mut changed = false;
            egui::ComboBox::from_id_salt("language")
                .selected_text(if self.edit.language == "en" {
                    "English"
                } else {
                    "Italian"
                })
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut self.edit.language, "it".into(), "Italian")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut self.edit.language, "en".into(), "English")
                        .changed();
                });
            ui.label("Format");
            let mut picked: Option<&str> = None;
            egui::ComboBox::from_id_salt("format")
                .selected_text(match self.edit.format.as_str() {
                    "plain" => "Plain text",
                    "yaml" => "YAML",
                    "xml" => "XML",
                    _ => "Detect",
                })
                .show_ui(ui, |ui| {
                    for (value, label) in [
                        ("auto", "Detect"),
                        ("plain", "Plain text"),
                        ("yaml", "YAML"),
                        ("xml", "XML"),
                    ] {
                        if ui
                            .selectable_label(self.edit.format == value, label)
                            .clicked()
                            && self.edit.format != value
                        {
                            picked = Some(value);
                        }
                    }
                });
            if let Some(value) = picked {
                match self.edit.change_format(&self.app, value) {
                    Ok(_) => changed = true,
                    Err(problems) => {
                        self.say(format!(
                            "The text was not changed. Fix this first: {}",
                            problems.join(" ")
                        ));
                    }
                }
            }
            if ui.button("Save text").clicked() {
                self.choose(Pick::SaveText);
            }
            if changed {
                self.edit.touch();
                self.edit.read(&self.app);
            }
            if ui.button("Find and replace").clicked() {
                self.edit.find_open = !self.edit.find_open;
            }
        });
        if self.edit.find_open {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.edit.search)
                        .hint_text("Find")
                        .desired_width(180.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.edit.replacement)
                        .hint_text("Replace with")
                        .desired_width(180.0),
                );
                ui.label(format!("{} found", self.edit.matches()));
                if ui.button("Replace all").clicked() {
                    let n = self.edit.replace_all();
                    self.say(format!("{n} replaced."));
                }
            });
        }
        let problems = self.edit.problems();
        let status = egui::Panel::bottom("status").show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for part in self.edit.summary() {
                    ui.label(part);
                    ui.separator();
                }
            });
            for p in &problems {
                ui.colored_label(Color32::from_rgb(0xe5, 0x48, 0x4d), p);
            }
        });
        self.areas.status = status.response.rect;
        self.draw_text_box(ui);
    }

    fn draw_text_box(&mut self, ui: &mut egui::Ui) {
        let id = ui.make_persistent_id("dialogue");
        let lines = self.edit.lines.clone();
        let mut layouter =
            |ui: &egui::Ui, buf: &dyn TextBuffer, wrap: f32| layout(ui, &lines, buf.as_str(), wrap);
        let cursor = self.edit.cursor.take();
        if ui.memory(|m| m.has_focus(id)) {
            edit_actions::handle_insert_keys(ui.ctx(), id);
        }
        if let Some(action) = self.edit.action.take() {
            if let Some(range) = self.edit.menu_selection
                && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
            {
                state.cursor.set_char_range(Some(range));
                state.store(ui.ctx(), id);
            }
            edit_actions::run(ui.ctx(), action, id);
        }
        // A right click would move the cursor and lose what was selected.
        let before = egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range());
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                let output = egui::TextEdit::multiline(&mut self.edit.text)
                    .id(id)
                    .desired_width(f32::INFINITY)
                    .desired_rows(24)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui);
                if output.response.changed() {
                    self.edit.touch();
                }
                let mut selection = output.cursor_range;
                if let Some(before) = before
                    && let Some(pointer) = output.response.interact_pointer_pos()
                    && ui.input(|i| {
                        i.pointer.button_down(egui::PointerButton::Secondary)
                            || i.pointer.button_released(egui::PointerButton::Secondary)
                    })
                {
                    let at = output.galley.cursor_from_pos(pointer - output.galley_pos);
                    // After an undo the cursor stays too: moving it would drop the redo.
                    let redo = output
                        .state
                        .undoer()
                        .has_redo(&(before, self.edit.text.clone()));
                    if redo || edit_actions::keeps_selection(before, at.index.0) {
                        let mut state = output.state.clone();
                        state.cursor.set_char_range(Some(before));
                        state.store(ui.ctx(), id);
                        selection = Some(before);
                    }
                }
                if output.response.secondary_clicked() {
                    self.edit.menu_selection = selection;
                }
                self.draw_text_menu(&output.response);
                if let Some(at) = cursor {
                    let mut state = output.state.clone();
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(at),
                        )));
                    state.store(ui.ctx(), id);
                    ui.memory_mut(|m| m.request_focus(id));
                }
            });
    }

    /// The right-click menu of the text box.
    fn draw_text_menu(&mut self, response: &egui::Response) {
        let selected = self.edit.menu_selection.is_some_and(|r| !r.is_empty());
        response.context_menu(|ui| {
            for action in EditAction::ALL {
                let button = egui::Button::new(action.label())
                    .shortcut_text(action.shortcut(cfg!(target_os = "macos")));
                if ui
                    .add_enabled(selected || !action.needs_selection(), button)
                    .clicked()
                {
                    self.edit.action = Some(action);
                    ui.ctx().request_repaint();
                    ui.close();
                }
            }
        });
    }

    fn draw_actor_bar(&mut self, ui: &mut egui::Ui) {
        let mut turn = None;
        ui.horizontal(|ui| {
            ui.label("New turn:");
            for a in self.actors() {
                let colour = actor_colour(num(a, "colour") as u64);
                let button =
                    egui::Button::new(egui::RichText::new(text(a, "name")).color(colour).strong());
                if ui.add(button).on_hover_text("Start a new turn").clicked() {
                    turn = Some(text(a, "name").to_string());
                }
            }
        });
        if let Some(name) = turn {
            self.new_turn(&name);
        }
    }
}
