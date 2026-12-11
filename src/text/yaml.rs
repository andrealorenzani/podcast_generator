// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The YAML layout of the app:
//!
//! ```yaml
//! discussion:
//!     - Andrea
//!         Good morning.
//!     - Beatrice: All good.
//! ```
//!
//! Standard YAML would read the first form as one string, so the app reads it itself.

use super::{Builder, known, unknown_actor_message};

fn unquote(text: &str) -> String {
    let text = text.trim();
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        text[1..text.len() - 1]
            .replace("\\\"", "\"")
            .replace("\\\\", "\\")
    } else if text.len() >= 2 && text.starts_with('\'') && text.ends_with('\'') {
        text[1..text.len() - 1].replace("''", "'")
    } else {
        text.to_string()
    }
}

pub(super) fn parse(text: &str, actors: &[String], out: &mut Builder) {
    let mut seen_root = false;
    // Indentation of the list dashes, set by the first item.
    let mut dash_indent: Option<usize> = None;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let content = line.trim();
        let indent = line.len() - line.trim_start().len();
        if content.is_empty() {
            out.paragraph_break();
            continue;
        }
        let is_comment = content.starts_with('#') && dash_indent.is_none_or(|d| indent <= d);
        if is_comment {
            continue;
        }
        if !seen_root {
            seen_root = true;
            if !content.eq_ignore_ascii_case("discussion:") {
                out.error(number, "the first line must be 'discussion:'");
            } else {
                continue;
            }
        }
        let item = if content == "-" {
            Some("")
        } else {
            content.strip_prefix("- ")
        };
        match item {
            Some(item) if dash_indent.is_none_or(|d| indent <= d) => {
                dash_indent = Some(indent);
                let (name, inline) = match item.split_once(':') {
                    Some((name, inline)) => (name.trim(), inline.trim()),
                    None => (item.trim(), ""),
                };
                match known(actors, name) {
                    Some(actor) => out.start(actor, number),
                    None => {
                        let message = if name.is_empty() {
                            "write the actor's name after '-'".to_string()
                        } else {
                            unknown_actor_message(name, actors)
                        };
                        out.error(number, message);
                        // The turn is still read, so that its text raises no further errors.
                        out.start(name, number);
                    }
                }
                // "|" and ">" announce a block of text on the following lines.
                if !matches!(inline, "|" | ">" | "|-" | ">-") {
                    out.text(&unquote(inline));
                }
            }
            _ if out.is_open() && dash_indent.is_some_and(|d| indent > d) => out.text(content),
            _ => out.error(
                number,
                "start a turn with '- Name', then indent its text below the name",
            ),
        }
    }
    if !seen_root {
        out.error(1, "the first line must be 'discussion:'");
    }
}
