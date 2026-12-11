// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Small helpers for reading the views of the application and for writing amounts.

use egui::Color32;
use serde_json::Value;

static NONE: Vec<Value> = Vec::new();

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn num(v: &Value, key: &str) -> f64 {
    v[key].as_f64().unwrap_or_default()
}

pub fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or_default()
}

/// The items of a JSON array.
pub fn items(v: &Value) -> &[Value] {
    v.as_array().map_or(NONE.as_slice(), Vec::as_slice)
}

pub fn money(usd: f64) -> String {
    format!("{usd:.2} USD")
}

pub fn duration(seconds: f64) -> String {
    if seconds < 60.0 {
        format!("{} s", seconds.round())
    } else if seconds < 3600.0 {
        format!("{} min", (seconds / 60.0).round())
    } else {
        format!("{:.1} h", seconds / 3600.0)
    }
}

/// The colour of an actor, in the editor and on its button.
pub fn actor_colour(index: u64) -> Color32 {
    match index % 5 {
        0 => Color32::from_rgb(0x4e, 0x9a, 0xf1),
        1 => Color32::from_rgb(0xe0, 0x7a, 0x3a),
        2 => Color32::from_rgb(0x4c, 0xb0, 0x6b),
        3 => Color32::from_rgb(0xc2, 0x6b, 0xd6),
        _ => Color32::from_rgb(0xd9, 0xb3, 0x3a),
    }
}

/// A number typed by the owner; empty means "the default".
pub fn parse_number(label: &str, text: &str) -> crate::error::Result<Option<f64>> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(Some)
        .ok_or_else(|| crate::error::invalid(format!("{label} must be a number")))
}
