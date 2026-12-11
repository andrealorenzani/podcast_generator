// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Plain text: `Name: text`; other lines continue the previous turn.

use super::{Builder, known, unknown_actor_message};
use crate::actors::validate_name;

/// `Name: rest` when the line starts with something shaped like a name and a colon.
fn speaker(line: &str) -> Option<(&str, &str)> {
    let (head, rest) = line.split_once(':')?;
    let head = head.trim_end();
    validate_name(head).is_ok().then_some((head, rest))
}

pub(super) fn parse(text: &str, actors: &[String], out: &mut Builder) {
    let mut no_actor_reported = false;
    for (index, line) in text.lines().enumerate() {
        let number = index + 1;
        let line = line.trim();
        if line.is_empty() {
            out.paragraph_break();
            continue;
        }
        if let Some((name, rest)) = speaker(line) {
            if let Some(actor) = known(actors, name) {
                out.start(actor, number);
                out.text(rest);
                continue;
            }
            // "Marco: hello" looks like a turn; "http://..." does not.
            let looks_like_turn = name.starts_with(char::is_uppercase)
                && (rest.is_empty() || rest.starts_with(char::is_whitespace));
            if looks_like_turn {
                out.warning(number, unknown_actor_message(name, actors));
            }
        }
        if !out.is_open() {
            match actors.first() {
                Some(default) => out.start(default, number),
                None => {
                    if !no_actor_reported {
                        out.error(
                            number,
                            "there is no actor to read this: add one in the sidebar",
                        );
                        no_actor_reported = true;
                    }
                    continue;
                }
            }
        }
        out.text(line);
    }
}
