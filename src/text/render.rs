// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Writing turns back as text in one of the three formats, and changing the format of a
//! text. Comments and layout of the original are not kept (D70).

use super::{Diagnostic, Format, Link, Parsed, Severity, Turn, parse};

fn mark(link: Link) -> &'static str {
    match link {
        Link::Sequential => "",
        Link::Overlap => "[overlap] ",
        Link::Interrupt => "[interrupt] ",
    }
}

/// The emotion tag as it starts a turn in plain text and YAML.
fn tag(turn: &Turn) -> String {
    turn.emotion
        .as_ref()
        .map_or(String::new(), |e| format!("[{e}] "))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The turns as text in `format`: the same actors, paragraphs and overlap or
/// interruption marks, one blank line between paragraphs.
pub fn render(turns: &[Turn], format: Format) -> String {
    let mut out = String::new();
    match format {
        Format::Plain => {
            for (i, turn) in turns.iter().enumerate() {
                if i > 0 {
                    out.push('\n');
                }
                out.push_str(&format!("{}: {}{}", turn.actor, mark(turn.link), tag(turn)));
                out.push_str(&turn.paragraphs.join("\n\n"));
                out.push('\n');
            }
        }
        Format::Yaml => {
            out.push_str("discussion:\n");
            for turn in turns {
                out.push_str(&format!("    - {}\n", turn.actor));
                let body = turn.paragraphs.join("\n\n");
                for (i, line) in body.split('\n').enumerate() {
                    if line.is_empty() {
                        out.push('\n');
                    } else if i == 0 {
                        out.push_str(&format!("        {}{}{line}\n", mark(turn.link), tag(turn)));
                    } else {
                        out.push_str(&format!("        {line}\n"));
                    }
                }
            }
        }
        Format::Xml => {
            out.push_str("<discussion>\n");
            for turn in turns {
                let attribute = match turn.link {
                    Link::Sequential => "",
                    Link::Overlap => " overlap=\"yes\"",
                    Link::Interrupt => " interrupt=\"yes\"",
                };
                let emotion = turn
                    .emotion
                    .as_ref()
                    .map_or(String::new(), |e| format!(" emotion=\"{e}\""));
                out.push_str(&format!("    <{}{attribute}{emotion}>\n", turn.actor));
                for (i, paragraph) in turn.paragraphs.iter().enumerate() {
                    if i > 0 {
                        out.push('\n');
                    }
                    out.push_str(&format!("        {}\n", escape(paragraph)));
                }
                out.push_str(&format!("    </{}>\n", turn.actor));
            }
            out.push_str("</discussion>\n");
        }
    }
    out
}

/// The text rewritten from the format it is in to another. If it cannot be read in
/// `from`, nothing is written and the problems are returned.
pub fn reformat(
    text: &str,
    from: Format,
    to: Format,
    actors: &[String],
) -> Result<String, Vec<Diagnostic>> {
    let Parsed {
        turns, diagnostics, ..
    } = parse(text, Some(from), actors);
    let errors: Vec<Diagnostic> = diagnostics
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    if errors.is_empty() {
        Ok(render(&turns, to))
    } else {
        Err(errors)
    }
}
