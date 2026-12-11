// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Jobs, rented machines, lost results and costs: what is running, what is costing
//! money, and the buttons to stop it.

use std::time::Instant;

use egui::{Color32, RichText};
use serde_json::Value;
use uuid::Uuid;

use super::Studio;
use super::util::{flag, items, money, num, text};
use crate::providers::ProviderKind;

const WARNING: Color32 = Color32::from_rgb(0xe0, 0xa0, 0x20);

#[derive(Default)]
pub struct Machines {
    pub instances: Value,
    pub lost: Value,
    pub costs: Value,
    pub at: Option<Instant>,
}

/// The window a job belongs to.
fn shown_in(kind: &str) -> &'static str {
    match kind {
        "generation" | "cloud_render" => "encode",
        "training" => "training",
        "import" => "import",
        _ => "settings",
    }
}

impl Studio {
    pub fn cancel_job(&mut self, id: Uuid) {
        let done = self.app.cancel_job(id);
        self.attempt(done);
    }

    pub fn resume_job(&mut self, id: Uuid) {
        let done = self.app.resume_job(id);
        self.attempt(done);
    }

    /// Reconnects to the jobs that are still running on rented machines.
    pub fn reconnect(&mut self) {
        let done = self.app.catch_up();
        self.attempt(done);
        self.look_at_machines();
    }

    pub fn destroy_machine(&mut self, provider: ProviderKind, id: u64) {
        self.spawn(move |app| {
            app.destroy_instance(provider, id)?;
            Ok(Box::new(|s: &mut Studio| s.look_at_machines()))
        });
    }

    pub fn dismiss_lost(&mut self, job: Uuid) {
        let done = self.app.dismiss_lost(job);
        self.attempt(done);
        self.look_at_machines();
    }

    /// Rented machines and lost results, at the top of the window.
    pub(crate) fn draw_banners(&mut self, ui: &mut egui::Ui) {
        let instances = items(&self.machines.instances).to_vec();
        let lost = items(&self.machines.lost).to_vec();
        if instances.is_empty() && lost.is_empty() {
            return;
        }
        egui::Panel::top("machines").show(ui, |ui| {
            let mut destroy = None;
            let mut dismiss = None;
            let mut reconnect = false;
            if !instances.is_empty() {
                let idle = instances.iter().any(|i| text(i, "state") == "idle");
                ui.strong(if idle {
                    "Rented machines are costing money while doing nothing:"
                } else {
                    "Rented machines:"
                });
            }
            for i in &instances {
                let title = if text(i, "title").is_empty() {
                    String::new()
                } else {
                    format!(" ({})", text(i, "title"))
                };
                let billed = if i["billed"].is_null() {
                    " (estimate).".to_string()
                } else {
                    format!(", billed {}.", money(num(i, "billed")))
                };
                ui.horizontal_wrapped(|ui| {
                    ui.label(format!(
                        "Machine {}{title}: {}, {}. {:.2} USD per hour, about {} so far{billed}",
                        i["id"],
                        if text(i, "state") == "idle" { "IDLE" } else { "working" },
                        text(i, "reason"),
                        num(i, "price_per_hour"),
                        money(num(i, "cost_so_far")),
                    ));
                    let left = i["minutes_left"].as_u64();
                    if let Some(minutes) = left
                        && (flag(i, "can_reconnect") || minutes < 30)
                    {
                        let keep = if flag(i, "can_reconnect") {
                            "It keeps billing until the results are downloaded. "
                        } else {
                            ""
                        };
                        ui.colored_label(
                            WARNING,
                            format!(
                                "{keep}It destroys itself in {minutes} minutes at most: results not downloaded by then are lost."
                            ),
                        );
                    }
                    if flag(i, "can_reconnect") && ui.button("Reconnect").clicked() {
                        reconnect = true;
                    }
                    if text(i, "state") == "idle" && ui.button("Destroy").clicked() {
                        destroy = i["id"].as_u64().map(|id| {
                            (ProviderKind::from_code(text(i, "provider")).unwrap_or_default(), id)
                        });
                    }
                });
            }
            for r in &lost {
                ui.horizontal_wrapped(|ui| {
                    let title = if text(r, "title").is_empty() { "A rented job" } else { text(r, "title") };
                    let cost = if r["billed"].is_null() { num(r, "spent") } else { num(r, "billed") };
                    ui.colored_label(
                        WARNING,
                        format!(
                            "{title}: the machine ended before its results were downloaded, so they are lost. It cost about {}.",
                            money(cost)
                        ),
                    );
                    if ui.button("Dismiss").clicked() {
                        dismiss = text(r, "job").parse::<Uuid>().ok();
                    }
                });
            }
            if reconnect {
                self.reconnect();
            }
            if let Some((provider, id)) = destroy {
                self.ask(
                    format!("Destroy machine {id}? Anything on it that was not downloaded is lost."),
                    move |s| s.destroy_machine(provider, id),
                );
            }
            if let Some(job) = dismiss {
                self.dismiss_lost(job);
            }
        });
    }

    /// The last jobs of the kinds shown in one window, as cards.
    pub(crate) fn draw_jobs(&mut self, ui: &mut egui::Ui, place: &str) {
        let jobs: Vec<Value> = self
            .jobs
            .iter()
            .filter(|j| shown_in(text(j, "kind")) == place)
            .take(3)
            .cloned()
            .collect();
        let mut cancel = None;
        let mut resume = None;
        for job in &jobs {
            let active = matches!(text(job, "state"), "queued" | "running");
            let rented = matches!(text(job, "kind"), "training" | "cloud_render");
            ui.group(|ui| {
                ui.strong(format!("{}: {}", text(job, "title"), text(job, "state")));
                if active {
                    ui.add(egui::ProgressBar::new(num(job, "progress") as f32).show_percentage());
                    ui.label(text(job, "stage"));
                } else {
                    ui.label(text(job, "message"));
                }
                if !job["cost_usd"].is_null() {
                    ui.label(format!(
                        "Cost so far: about {} (estimate)",
                        money(num(job, "cost_usd"))
                    ));
                }
                if !job["estimate_usd"].is_null() {
                    let billed = if job["billed_usd"].is_null() {
                        if active {
                            String::new()
                        } else {
                            "The provider has not given the bill yet.".to_string()
                        }
                    } else {
                        format!("Billed by the provider: {}.", money(num(job, "billed_usd")))
                    };
                    ui.label(format!(
                        "Estimated before renting: {}. {billed}",
                        money(num(job, "estimate_usd"))
                    ));
                }
                let log = items(&job["log"]);
                if !log.is_empty() {
                    ui.collapsing("Log", |ui| {
                        let lines: Vec<&str> = log.iter().filter_map(Value::as_str).collect();
                        ui.add(
                            egui::Label::new(RichText::new(lines.join("\n")).monospace()).wrap(),
                        );
                    });
                }
                let id: Option<Uuid> = text(job, "id").parse().ok();
                if active
                    && ui
                        .button(if rented { "Stop and destroy" } else { "Stop" })
                        .clicked()
                {
                    cancel = id;
                }
                if !active
                    && !rented
                    && text(job, "state") != "done"
                    && ui.button("Resume").clicked()
                {
                    resume = id;
                }
            });
        }
        if let Some(id) = cancel {
            self.cancel_job(id);
        }
        if let Some(id) = resume {
            self.resume_job(id);
        }
    }

    /// What the rented machines have cost so far.
    pub(crate) fn draw_costs(&mut self, ui: &mut egui::Ui) {
        let costs = self.machines.costs.clone();
        if costs.is_null() {
            return;
        }
        let total = if costs["total_billed"].is_null() {
            format!(
                "Spent so far: about {} (estimate).",
                money(num(&costs, "total"))
            )
        } else {
            format!(
                "Spent so far: {}. Billed by the providers: {}.",
                money(num(&costs, "total")),
                money(num(&costs, "total_billed"))
            )
        };
        ui.label(total);
        if let Some(note) = costs["note"].as_str() {
            ui.weak(note);
        }
        let rentals = items(&costs["rentals"]);
        if !rentals.is_empty() {
            ui.collapsing("Each rental", |ui| {
                egui::Grid::new("rentals").striped(true).show(ui, |ui| {
                    for h in [
                        "Job",
                        "Provider",
                        "Estimated before",
                        "Computed here",
                        "Billed",
                    ] {
                        ui.strong(h);
                    }
                    ui.end_row();
                    for r in rentals {
                        ui.label(if text(r, "title").is_empty() {
                            "-"
                        } else {
                            text(r, "title")
                        });
                        ui.label(if text(r, "provider").is_empty() {
                            "Vast.ai"
                        } else {
                            text(r, "provider")
                        });
                        ui.label(money(num(r, "estimate")));
                        ui.label(if r["spent"].is_null() {
                            "running".to_string()
                        } else {
                            money(num(r, "spent"))
                        });
                        ui.label(if r["billed"].is_null() {
                            "not yet".to_string()
                        } else {
                            money(num(r, "billed"))
                        });
                        ui.end_row();
                    }
                });
            });
        }
    }
}
