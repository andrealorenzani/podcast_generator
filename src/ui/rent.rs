// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! What is shared by every rental: the form of choices, the list of offers of all the
//! providers with a key, the price of the offer chosen and the confirmation. Nothing is
//! rented before the owner presses the confirm button under the price.

use egui::{Color32, RichText};
use serde_json::{Map, Value, json};

use super::util::{flag, items, money, num, parse_number, text};

/// The fields of the form, as `(name, label, hint)`.
pub const FIELDS: [(&str, &str, &str); 6] = [
    (
        "gpu_name",
        "GPU model",
        "For example RTX 3090. Empty means any model with enough memory.",
    ),
    (
        "min_gpu_ram_gb",
        "GPU memory, at least (GB)",
        "More memory means dearer machines. Too little and the job cannot run.",
    ),
    (
        "disk_gb",
        "Disk (GB)",
        "Room for the software, the models and the results. A larger disk adds a little to the price.",
    ),
    (
        "max_price_per_hour",
        "Maximum price per hour (USD)",
        "Dearer offers are not shown. A higher limit finds more and faster machines.",
    ),
    (
        "max_hours",
        "Maximum run time (hours)",
        "A job not finished by then is stopped and its machine destroyed. A finished one still waits for the download.",
    ),
    (
        "wait_hours",
        "Wait for the download (hours)",
        "If this computer is off or the app closed when the job ends, the machine waits this long, billed, then destroys \
         itself and the results are lost. A longer wait costs more only if it is used.",
    ),
];

#[derive(Default)]
pub struct Panel {
    /// What the owner typed; empty means the default.
    pub values: [String; 6],
    /// The defaults in use, shown in the empty fields.
    pub defaults: [String; 6],
    pub offers: Option<Value>,
    /// The offer picked: provider code and its id.
    pub selected: Option<(String, u64)>,
    pub quote: Option<Value>,
    pub accept_upload: bool,
    pub accept_risk: bool,
}

/// What the owner asked in the panel.
#[derive(Debug, PartialEq)]
pub enum Action {
    None,
    /// The price of the offer picked.
    Price,
    Confirm,
}

impl Panel {
    pub fn clear(&mut self) {
        self.offers = None;
        self.selected = None;
        self.quote = None;
        self.accept_upload = false;
        self.accept_risk = false;
    }

    /// The choices as the application reads them; the offer picked is added.
    pub fn input(&self, with_offer: bool) -> crate::error::Result<Value> {
        let mut input = Map::new();
        for (i, (name, label, _)) in FIELDS.iter().enumerate() {
            let value = self.values[i].trim();
            if value.is_empty() {
                continue;
            }
            if *name == "gpu_name" {
                input.insert((*name).into(), json!(value));
            } else if let Some(n) = parse_number(label, value)? {
                input.insert((*name).into(), json!(n));
            }
        }
        if with_offer && let Some((provider, id)) = &self.selected {
            input.insert("offer_id".into(), json!(id));
            input.insert("provider".into(), json!(provider));
        }
        Ok(Value::Object(input))
    }

    /// Remembers the defaults used, to show them in the empty fields.
    pub fn show_defaults(&mut self, rental: &Value) {
        for (i, (name, _, _)) in FIELDS.iter().enumerate() {
            self.defaults[i] = match &rental[*name] {
                Value::Null => "any".to_string(),
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
        }
    }

    pub fn set_offers(&mut self, offers: Value) {
        self.show_defaults(&offers["rental"]);
        self.selected = offers["selected"]["id"]
            .as_u64()
            .map(|id| (text(&offers["selected"], "provider").to_string(), id));
        self.offers = Some(offers);
        self.quote = None;
    }
}

pub fn draw_form(ui: &mut egui::Ui, panel: &mut Panel) -> bool {
    let mut changed = false;
    for (i, (_, label, hint)) in FIELDS.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(*label);
            let edit = egui::TextEdit::singleline(&mut panel.values[i])
                .hint_text(if panel.defaults[i].is_empty() {
                    "default"
                } else {
                    panel.defaults[i].as_str()
                })
                .desired_width(120.0);
            changed |= ui.add(edit).changed();
        });
        ui.weak(*hint);
    }
    if changed {
        panel.offers = None;
        panel.quote = None;
    }
    changed
}

/// The offers, with one chosen. Returns [`Action::Price`] when the owner asks the price.
pub fn draw_offers(ui: &mut egui::Ui, panel: &mut Panel) -> Action {
    let Some(found) = panel.offers.clone() else {
        return Action::None;
    };
    let offers = items(&found["offers"]);
    if offers.is_empty() {
        ui.label(
            "No machine fits these choices right now. Raise the price limit, change the choices or try later.",
        );
        for note in items(&found["notes"]) {
            ui.weak(note.as_str().unwrap_or_default());
        }
        return Action::None;
    }
    ui.label(format!(
        "Estimated time: {:.1} h{}",
        num(&found, "estimated_hours"),
        if flag(&found, "speed_measured") {
            " (from the speed of your last training)."
        } else {
            "."
        }
    ));
    let presets = items(&found["presets"]);
    if !presets.is_empty() {
        egui::Grid::new("presets").striped(true).show(ui, |ui| {
            for h in ["Detail", "Time", "About", "What it means"] {
                ui.strong(h);
            }
            ui.end_row();
            for p in presets {
                ui.label(text(p, "detail"));
                ui.label(format!("{:.1} h", num(p, "hours")));
                ui.label(p["cost"].as_f64().map_or("-".into(), money));
                ui.label(text(p, "effect"));
                ui.end_row();
            }
        });
    }
    for note in items(&found["notes"]) {
        ui.weak(note.as_str().unwrap_or_default());
    }
    egui::Grid::new("offers").striped(true).show(ui, |ui| {
        for h in [
            "",
            "Provider",
            "GPU",
            "GPU memory",
            "System memory",
            "Disk",
            "Reliability",
            "Where",
            "Per hour",
            "Estimated total",
        ] {
            ui.strong(h);
        }
        ui.end_row();
        for o in offers {
            let key = (
                text(o, "provider").to_string(),
                o["id"].as_u64().unwrap_or_default(),
            );
            let on = panel.selected.as_ref() == Some(&key);
            if ui.radio(on, "").clicked() {
                panel.selected = Some(key);
            }
            ui.label(provider_name(text(o, "provider")));
            ui.label(text(o, "gpu_name"));
            ui.label(format!("{:.0} GB", num(o, "gpu_ram_gb")));
            ui.label(format!("{:.0} GB", num(o, "cpu_ram_gb")));
            ui.label(format!("{:.0} GB", num(o, "disk_gb")));
            ui.label(format!("{:.1}%", num(o, "reliability") * 100.0));
            ui.label(text(o, "location"));
            ui.label(format!("{:.3} USD", num(o, "price_per_hour")));
            ui.label(money(num(o, "estimated_total")));
            ui.end_row();
        }
    });
    if ui.button("Price of the chosen offer").clicked() {
        return Action::Price;
    }
    Action::None
}

fn provider_name(code: &str) -> &'static str {
    crate::providers::ProviderKind::from_code(code).map_or("Vast.ai", |k| k.name())
}

/// The price. Returns [`Action::Confirm`] when the owner confirms; the button is
/// disabled until what must be read has been accepted.
pub fn draw_quote(ui: &mut egui::Ui, panel: &mut Panel, upload_accepted: bool) -> Action {
    let Some(quote) = panel.quote.clone() else {
        return Action::None;
    };
    let offer = &quote["offer"];
    ui.group(|ui| {
        ui.strong(format!(
            "{}, {} {}: {:.3} USD per hour, {} GB of disk",
            provider_name(text(offer, "provider")),
            text(offer, "gpu_name"),
            text(offer, "location"),
            num(offer, "price_per_hour"),
            quote["disk_gb"]
        ));
        ui.label(format!(
            "Estimated: {:.1} h, about {}. At most {} h of running.",
            num(&quote, "estimated_hours"),
            money(num(&quote, "estimated_cost")),
            quote["max_hours"]
        ));
        ui.label(format!(
            "If the download has to wait, up to {} h more of billing, {}. Held against your spending limit: {}.",
            quote["waiting_hours"],
            money(num(&quote, "waiting_cost")),
            money(num(&quote, "worst_case_cost"))
        ));
        for n in items(&quote["notices"]) {
            ui.weak(n.as_str().unwrap_or_default());
        }
        for risk in items(&quote["risks"]) {
            ui.label(RichText::new(risk.as_str().unwrap_or_default()).color(Color32::from_rgb(0xe0, 0xa0, 0x20)));
        }
        let needs_notice = !upload_accepted;
        if needs_notice {
            ui.checkbox(&mut panel.accept_upload, "I have read this");
        }
        let needs_risk = flag(&quote, "needs_risk_confirmation");
        if needs_risk {
            ui.checkbox(&mut panel.accept_risk, "I accept this risk for this rental");
        }
        let ready = (!needs_notice || panel.accept_upload) && (!needs_risk || panel.accept_risk);
        if ui.add_enabled(ready, egui::Button::new("Confirm and rent")).clicked() {
            return Action::Confirm;
        }
        Action::None
    })
    .inner
}
