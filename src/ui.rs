// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The native window (egui). No web page, no browser and no local server: every screen
//! is a Rust function that draws the state of [`Studio`] and calls the [`App`].
//!
//! Quick local work (reading the text, saving) is done in the frame; anything that may
//! wait for the network or a big file runs through [`task::Tasks`].

mod edit_actions;
mod editor;
mod encode;
mod home;
mod jobs;
mod record;
mod rent;
mod settings;
mod task;
mod training;
mod util;
mod voices;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui_file_dialog::FileDialog;
use serde_json::Value;

use crate::app::App;
use crate::error::Result;
use task::{Apply, Done, Tasks};

/// How long a message stays on screen.
const NOTICE_SECONDS: u64 = 8;
/// Rented machines are looked at again this often.
const MACHINES_EVERY: Duration = Duration::from_secs(30);

/// A question that must be answered before an action goes on.
pub struct Confirm {
    pub text: String,
    pub action: Box<dyn FnOnce(&mut Studio) + Send>,
}

/// What a file chosen in the file dialog is for.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    ImportAudio,
    ExportVoice(String),
    ImportVoice,
    /// A finished file of the open episode: `mp3`, `wav` or `notes`.
    SaveEpisode(String),
    /// The script document of the voice on screen, as a file the owner names.
    DownloadScript,
    /// The episode text, in the current format.
    SaveText,
}

/// The places of the main parts of the window, from the last frame.
#[derive(Debug, Clone, Copy)]
pub struct Areas {
    pub side: egui::Rect,
    pub centre: egui::Rect,
    pub bar: egui::Rect,
    pub status: egui::Rect,
}

impl Default for Areas {
    fn default() -> Self {
        Areas {
            side: egui::Rect::NOTHING,
            centre: egui::Rect::NOTHING,
            bar: egui::Rect::NOTHING,
            status: egui::Rect::NOTHING,
        }
    }
}

/// The state of the window.
pub struct Studio {
    pub(crate) app: Arc<App>,
    pub(crate) tasks: Tasks,
    notice: Option<(String, Instant)>,
    /// Everything the main window shows (`App::overview`).
    pub(crate) overview: Value,
    pub(crate) jobs: Vec<Value>,
    jobs_at: Option<Instant>,
    /// The version of the offer board the lists on the screen were read at.
    offers_seen: u64,
    active_jobs: String,
    pub(crate) edit: editor::Edit,
    pub(crate) actor_form: Option<home::ActorForm>,
    /// Samples being made: (job, actor); played when the job ends.
    pub(crate) previews: Vec<(uuid::Uuid, uuid::Uuid)>,
    pub(crate) settings: settings::State,
    pub(crate) voices: voices::State,
    pub(crate) training: training::State,
    pub(crate) encode: encode::State,
    pub(crate) machines: jobs::Machines,
    confirm: Option<Confirm>,
    dialog: FileDialog,
    pick: Option<Pick>,
    pub(crate) closing: bool,
    /// Where the main parts were drawn in the last frame.
    pub(crate) areas: Areas,
    pub(crate) ctx: egui::Context,
}

impl Studio {
    pub fn new(app: Arc<App>, ctx: egui::Context) -> Studio {
        let mut studio = Studio {
            tasks: Tasks::new(ctx.clone()),
            app,
            notice: None,
            overview: Value::Null,
            jobs: Vec::new(),
            jobs_at: None,
            offers_seen: 0,
            active_jobs: String::new(),
            edit: editor::Edit::default(),
            actor_form: None,
            previews: Vec::new(),
            settings: settings::State::default(),
            voices: voices::State::default(),
            training: training::State::default(),
            encode: encode::State::default(),
            machines: jobs::Machines::default(),
            confirm: None,
            dialog: FileDialog::new(),
            pick: None,
            closing: false,
            areas: Areas::default(),
            ctx,
        };
        studio.refresh();
        studio.open_last_episode();
        studio.look_at_machines();
        studio
    }

    /// Shows a message to the owner.
    pub fn say(&mut self, text: impl Into<String>) {
        self.notice = Some((text.into(), Instant::now()));
    }

    pub fn fail(&mut self, error: impl std::fmt::Display) {
        self.say(error.to_string());
    }

    /// Runs a quick call of the application and shows its error, if any.
    pub(crate) fn attempt<T>(&mut self, result: Result<T>) -> Option<T> {
        match result {
            Ok(value) => Some(value),
            Err(error) => {
                self.fail(error);
                None
            }
        }
    }

    pub(crate) fn spawn(&self, work: impl FnOnce(&Arc<App>) -> Result<Apply> + Send + 'static) {
        self.tasks.spawn(&self.app, work);
    }

    pub(crate) fn ask(
        &mut self,
        text: impl Into<String>,
        action: impl FnOnce(&mut Studio) + Send + 'static,
    ) {
        self.confirm = Some(Confirm {
            text: text.into(),
            action: Box::new(action),
        });
    }

    /// Whether the file dialog is open for this purpose.
    pub fn pick_is(&self, pick: &Pick) -> bool {
        self.pick.as_ref() == Some(pick)
    }

    pub fn confirming(&self) -> Option<&str> {
        self.confirm.as_ref().map(|c| c.text.as_str())
    }

    /// The owner answers the question on screen.
    pub fn answer(&mut self, yes: bool) {
        if let Some(confirm) = self.confirm.take()
            && yes
        {
            (confirm.action)(self);
        }
    }

    /// Reads the overview again.
    pub fn refresh(&mut self) {
        if let Some(overview) = self.attempt(self.app.overview())
            && let Ok(value) = serde_json::to_value(overview)
        {
            self.overview = value;
        }
        self.edit.restyle(&self.overview["actors"]);
    }

    pub(crate) fn actors(&self) -> &[Value] {
        util::items(&self.overview["actors"])
    }

    /// Looks for the machines, the lost results and the costs.
    pub fn look_at_machines(&mut self) {
        self.machines.at = Some(Instant::now());
        self.spawn(|app| {
            let instances = serde_json::to_value(app.instances()?)?;
            let lost = serde_json::to_value(app.lost_results()?)?;
            let costs = serde_json::to_value(app.costs()?)?;
            Ok(Box::new(move |s: &mut Studio| {
                s.machines.instances = instances;
                s.machines.lost = lost;
                s.machines.costs = costs;
            }))
        });
    }

    /// Applies what the workers have finished.
    pub fn pump(&mut self) {
        for done in self.tasks.drain() {
            match done {
                Done::Apply(apply) => apply(self),
                Done::Failed(text) => self.say(text),
            }
        }
        self.poll_jobs();
        self.follow_offers();
        self.edit.tick(&self.app);
        if let Some((_, at)) = &self.notice
            && at.elapsed().as_secs() >= NOTICE_SECONDS
        {
            self.notice = None;
        }
        if self
            .machines
            .at
            .is_none_or(|at| at.elapsed() >= MACHINES_EVERY)
        {
            self.look_at_machines();
        }
        if let Some(path) = self.dialog.take_picked() {
            self.picked(path);
        }
        if let Some(paths) = self.dialog.take_picked_multiple() {
            for path in paths {
                self.picked(path);
            }
        }
    }

    /// When the offer board changes (a search started or ended), the lists on the screen
    /// are read again from it: no network, and no repaint without a change (ADR-060).
    pub(crate) fn follow_offers(&mut self) {
        let version = self.app.offers.version();
        if version == self.offers_seen {
            return;
        }
        self.offers_seen = version;
        if self.voices.open && self.training.panel.offers.is_some() {
            self.reread_training_offers();
        }
        if self.encode.open && self.encode.panel.offers.is_some() {
            self.reread_render_offers();
        }
    }

    /// Reads the jobs every second; when the set of running ones changes, the lists
    /// that depend on them are read again.
    fn poll_jobs(&mut self) {
        if self
            .jobs_at
            .is_some_and(|at| at.elapsed() < Duration::from_secs(1))
        {
            return;
        }
        self.jobs_at = Some(Instant::now());
        let jobs: Vec<Value> = self
            .app
            .jobs
            .list()
            .into_iter()
            .filter_map(|j| serde_json::to_value(j).ok())
            .collect();
        let active: String = jobs
            .iter()
            .filter(|j| matches!(util::text(j, "state"), "running" | "queued"))
            .map(|j| util::text(j, "id"))
            .collect::<Vec<_>>()
            .join(",");
        self.jobs = jobs;
        self.play_ready_previews();
        if active != self.active_jobs {
            self.active_jobs = active;
            self.refresh();
            self.after_jobs_changed();
        }
    }

    fn after_jobs_changed(&mut self) {
        self.look_at_machines();
        self.show_lines();
        self.voices.reload = true;
    }

    /// The file dialog: asks for a file or a folder for `pick`.
    pub(crate) fn choose(&mut self, pick: Pick) {
        let name = match &pick {
            Pick::DownloadScript => "script.md",
            Pick::SaveText => "episode.txt",
            _ => "",
        };
        self.dialog = FileDialog::new()
            .default_file_name(name)
            .title(match &pick {
                Pick::ImportAudio => "Choose audio files (WAV or MP3)",
                Pick::ExportVoice(_) => "Choose the folder for the backup",
                Pick::ImportVoice => "Choose the backup file of a voice",
                Pick::SaveEpisode(_) => "Choose the folder for the file",
                Pick::DownloadScript => "Save the script",
                Pick::SaveText => "Save the episode text",
            });
        match &pick {
            Pick::ImportAudio => self.dialog.pick_multiple(),
            Pick::ExportVoice(_) | Pick::SaveEpisode(_) => self.dialog.pick_directory(),
            Pick::ImportVoice => self.dialog.pick_file(),
            Pick::DownloadScript | Pick::SaveText => self.dialog.save_file(),
        }
        self.pick = Some(pick);
    }

    /// The owner chose `path` in the file dialog.
    pub fn picked(&mut self, path: PathBuf) {
        match self.pick.clone() {
            Some(Pick::ImportAudio) => self.import_audio_file(path),
            Some(Pick::ExportVoice(id)) => self.export_voice_to(&id, path),
            Some(Pick::ImportVoice) => self.import_voice_file(path),
            Some(Pick::SaveEpisode(kind)) => self.save_episode_file(&kind, path),
            Some(Pick::DownloadScript) => self.download_script_to(path),
            Some(Pick::SaveText) => self.save_text_to(path),
            None => {}
        }
    }

    /// Everything that must happen before the window closes.
    pub fn finish(&mut self) {
        self.edit.save(&self.app);
    }

    /// One frame of the window.
    pub fn draw(&mut self, ui: &mut egui::Ui) {
        self.pump();
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            self.finish();
        }
        self.draw_banners(ui);
        self.draw_side(ui);
        let centre = egui::CentralPanel::default().show(ui, |ui| self.draw_editor_screen(ui));
        self.areas.centre = centre.response.rect;
        self.draw_windows(&ctx);
        self.draw_confirm(&ctx);
        self.dialog.update(&ctx);
        self.draw_notice(&ctx);
        // Nothing is repainted without input or a reason: running jobs once a second,
        // text waiting to be read or saved a little sooner, the meter while recording.
        if self.voices.recording {
            ctx.request_repaint_after(Duration::from_millis(50));
        } else if self.edit.pending() {
            ctx.request_repaint_after(Duration::from_millis(150));
        } else {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn draw_windows(&mut self, ctx: &egui::Context) {
        let mut open = self.settings.open;
        egui::Window::new("Settings")
            .open(&mut open)
            .default_width(560.0)
            .show(ctx, |ui| self.draw_settings(ui));
        self.settings.open = open;
        let mut open = self.voices.open;
        egui::Window::new("Train a voice model")
            .open(&mut open)
            .default_width(760.0)
            .default_height(560.0)
            .show(ctx, |ui| self.draw_voices(ui));
        self.voices.open = open;
        let mut open = self.encode.open;
        egui::Window::new("Encode episode")
            .open(&mut open)
            .default_width(760.0)
            .default_height(520.0)
            .show(ctx, |ui| self.draw_encode(ui));
        self.encode.open = open;
        if self.actor_form.is_some() {
            self.draw_actor_form(ctx);
        }
    }

    fn draw_confirm(&mut self, ctx: &egui::Context) {
        let Some(text) = self.confirming().map(str::to_string) else {
            return;
        };
        let mut answer = None;
        egui::Window::new("Please confirm")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.label(text);
                ui.horizontal(|ui| {
                    if ui.button("Yes").clicked() {
                        answer = Some(true);
                    }
                    if ui.button("No").clicked() {
                        answer = Some(false);
                    }
                });
            });
        if let Some(yes) = answer {
            self.answer(yes);
        }
    }

    fn draw_notice(&mut self, ctx: &egui::Context) {
        let Some((text, _)) = &self.notice else {
            return;
        };
        egui::Window::new("Message")
            .title_bar(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_BOTTOM, [0.0, -12.0])
            .show(ctx, |ui| {
                ui.set_max_width(520.0);
                ui.label(text);
            });
    }

    pub fn message(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }
}

impl eframe::App for Studio {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish();
    }
}

/// Opens the window and runs it until it is closed.
pub fn run(app: Arc<App>) -> Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Voice Podcast")
            .with_app_id("voice-podcast")
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Voice Podcast",
        options,
        Box::new(move |cc| Ok(Box::new(Studio::new(app, cc.egui_ctx.clone())))),
    )
    .map_err(|e| {
        crate::error::failed(format!(
            "the window could not be opened ({e}). It needs a graphics driver with OpenGL 3 \
             (or OpenGL ES 3): install or update the driver of your graphics card"
        ))
    })
}

#[cfg(test)]
mod tests;
