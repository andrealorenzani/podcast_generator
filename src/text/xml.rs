// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! XML: a `<discussion>` root and one element per turn, named after the actor.
//! No document types and no custom entities are accepted.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use super::{BOTH_MARKS, Builder, Link, known, unknown_actor_message};

fn line_at(text: &str, position: u64) -> usize {
    let end = (position as usize).min(text.len());
    text.as_bytes()[..end]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

/// Adds the text of one XML piece, keeping blank lines as paragraph breaks.
fn add_text(out: &mut Builder, content: &str) {
    let lines: Vec<&str> = content.split('\n').collect();
    let mut pending = String::new();
    for (i, line) in lines.iter().enumerate() {
        let inner = i > 0 && i + 1 < lines.len();
        if inner && line.trim().is_empty() {
            out.text(&pending);
            pending.clear();
            out.paragraph_break();
        } else {
            pending.push(' ');
            pending.push_str(line);
        }
    }
    out.text(&pending);
}

pub(super) fn parse(text: &str, actors: &[String], out: &mut Builder) {
    let mut reader = Reader::from_str(text);
    let mut depth = 0usize;
    let mut seen_root = false;
    // Text of the open turn; entity references split it into several events.
    let mut spoken = String::new();
    loop {
        let start = reader.buffer_position();
        let event = match reader.read_event() {
            Ok(event) => event,
            Err(error) => {
                let line = line_at(text, reader.error_position());
                out.error(
                    line,
                    format!("the XML is broken ({error}): check that every tag is closed"),
                );
                break;
            }
        };
        let line = line_at(text, start);
        match event {
            Event::Start(tag) => {
                let name = tag.name().as_ref().to_string();
                open_tag(&name, depth, line, actors, &mut seen_root, out);
                if depth == 1 {
                    mark(&tag, line, out);
                }
                depth += 1;
            }
            Event::Empty(tag) => {
                let name = tag.name().as_ref().to_string();
                open_tag(&name, depth, line, actors, &mut seen_root, out);
                if depth == 1 {
                    mark(&tag, line, out);
                    out.finish();
                }
            }
            Event::End(_) => {
                if depth == 2 {
                    add_text(out, &spoken);
                    spoken.clear();
                    out.finish();
                }
                depth = depth.saturating_sub(1);
            }
            Event::Text(content) => {
                let content = content.xml10_content();
                if depth >= 2 {
                    spoken.push_str(&content);
                } else if !content.trim().is_empty() {
                    let offset = content.len() - content.trim_start().len();
                    out.error(
                        line_at(text, start + offset as u64),
                        "put this text between an actor's tags, for example <Name>text</Name>",
                    );
                }
            }
            Event::CData(content) => {
                if depth >= 2 {
                    spoken.push_str(&content.xml10_content());
                }
            }
            Event::GeneralRef(reference) => {
                let name = reference.xml10_content();
                let resolved = match reference.resolve_char_ref() {
                    Ok(Some(c)) => Some(c),
                    _ => match name.as_ref() {
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "amp" => Some('&'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    },
                };
                match resolved {
                    Some(c) => spoken.push(c),
                    None => out.error(
                        line,
                        format!("unknown entity '&{name};': write '&amp;' for &"),
                    ),
                }
            }
            Event::DocType(_) => {
                out.error(
                    line,
                    "document type declarations are not allowed: delete it",
                );
            }
            Event::Eof => {
                if depth > 0 {
                    add_text(out, &spoken);
                    out.error(
                        line,
                        "a tag is not closed: add the closing tag, for example </discussion>",
                    );
                }
                break;
            }
            Event::Comment(_) | Event::Decl(_) | Event::PI(_) => {}
        }
    }
    if !seen_root && out.diagnostics.is_empty() {
        out.error(1, "the text must start with <discussion>");
    }
}

/// Reads `overlap="yes"` or `interrupt="yes"` on the tag of a turn.
fn mark(tag: &BytesStart, line: usize, out: &mut Builder) {
    let mut found = Vec::new();
    for attribute in tag.attributes() {
        let Ok(attribute) = attribute else {
            out.error(
                line,
                "an attribute is broken: write it like overlap=\"yes\"",
            );
            continue;
        };
        let name = attribute.key.as_ref();
        let link = match name {
            "overlap" => Link::Overlap,
            "interrupt" => Link::Interrupt,
            "emotion" => {
                out.emotion(&attribute.value);
                continue;
            }
            _ => continue,
        };
        match attribute.value.as_ref() {
            "yes" => found.push(link),
            "no" => {}
            _ => out.error(line, format!("write {name}=\"yes\", or delete it")),
        }
    }
    if found.len() > 1 {
        out.error(line, BOTH_MARKS);
    }
    if let Some(link) = found.first() {
        out.link(*link);
    }
}

fn open_tag(
    name: &str,
    depth: usize,
    line: usize,
    actors: &[String],
    seen_root: &mut bool,
    out: &mut Builder,
) {
    match depth {
        0 => {
            if name != "discussion" || *seen_root {
                out.error(line, "the text must be inside one <discussion> element");
            }
            *seen_root = true;
        }
        1 => match known(actors, name) {
            Some(actor) => out.start(actor, line),
            None => {
                out.error(line, unknown_actor_message(name, actors));
                out.start(name, line);
            }
        },
        _ => out.error(
            line,
            format!("<{name}> is inside a turn: close the previous tag first"),
        ),
    }
}
