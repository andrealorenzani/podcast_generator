// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The episode text: three formats read into the same list of turns, plus the edits the
//! editor asks for (new turn, rename).

pub mod normalize;
mod plain;
mod render;
pub mod split;
mod xml;
mod yaml;

pub use render::{reformat, render};

use serde::{Deserialize, Serialize};

use crate::actors::same_name;

/// Largest episode text accepted.
pub const MAX_TEXT_BYTES: usize = 1_000_000;
/// Largest number of turns accepted.
pub const MAX_TURNS: usize = 5_000;
const WORDS_PER_SECOND: f64 = 2.5;
const SECONDS_BETWEEN_TURNS: f64 = 0.45;

/// The two supported languages.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    It,
    En,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Language::It => "it",
            Language::En => "en",
        }
    }
    /// The name the speech model expects.
    pub fn model_name(self) -> &'static str {
        match self {
            Language::It => "Italian",
            Language::En => "English",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Plain,
    Yaml,
    Xml,
}

/// How a turn begins with respect to the one before it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Link {
    /// After the previous turn has ended.
    #[default]
    Sequential,
    /// While the previous turn is still speaking.
    Overlap,
    /// Cutting the previous turn off.
    Interrupt,
}

/// The marks of plain text and YAML, at the start of what a turn says.
const MARKS: [(&str, Link); 2] = [
    ("[overlap]", Link::Overlap),
    ("[interrupt]", Link::Interrupt),
];

/// What stands in square brackets at the start of a turn.
#[derive(Default)]
struct Leading {
    links: Vec<Link>,
    emotions: Vec<String>,
    unknown: Vec<String>,
}

/// The emotion tags: the identifiers of the emotional styles (REQ-086).
pub fn emotion_tags() -> Vec<&'static str> {
    crate::recording::scripts::styles()
        .iter()
        .map(|s| s.id.as_str())
        .collect()
}

/// The canonical spelling of an emotion tag (ignoring case), if it is one.
pub fn emotion_tag(name: &str) -> Option<String> {
    crate::recording::scripts::styles()
        .iter()
        .find(|s| s.id.eq_ignore_ascii_case(name))
        .map(|s| s.id.clone())
}

/// `[word]` at the start of `text`: the word and what follows it.
fn bracket_word(text: &str) -> Option<(&str, &str)> {
    let inner = text.strip_prefix('[')?;
    let (word, rest) = inner.split_once(']')?;
    let valid = !word.is_empty()
        && word.len() <= 20
        && word.chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    valid.then(|| (word, rest.trim_start()))
}

/// Removes the marks and emotion tags at the start of `text` and returns them.
fn take_marks(text: &mut String) -> Leading {
    let mut found = Leading::default();
    let mut rest = text.as_str();
    while let Some((word, after)) = bracket_word(rest) {
        let lower = word.to_ascii_lowercase();
        match MARKS
            .iter()
            .find(|(mark, _)| mark[1..mark.len() - 1] == lower)
        {
            Some((_, link)) => {
                if !found.links.contains(link) {
                    found.links.push(*link);
                }
            }
            None => match emotion_tag(word) {
                Some(tag) => found.emotions.push(tag),
                None => found.unknown.push(word.to_string()),
            },
        }
        rest = after;
    }
    *text = rest.to_string();
    found
}

fn unknown_emotion_message(name: &str) -> String {
    format!(
        "unknown emotion tag '[{name}]': use one of {} (see docs/script-guide.md)",
        emotion_tags().join(", ")
    )
}

const BOTH_MARKS: &str = "a turn either overlaps or interrupts: keep only one of the two marks";

/// One actor speaking.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Turn {
    pub actor: String,
    pub paragraphs: Vec<String>,
    /// 1-based line where the turn starts.
    pub line: usize,
    pub link: Link,
    /// The emotional style of the turn (an emotion tag), if it has one.
    pub emotion: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// Encoding waits until it is fixed.
    Error,
    Warning,
}

/// A problem to underline in the editor.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Diagnostic {
    pub line: usize,
    pub severity: Severity,
    /// What is wrong and how to fix it.
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Parsed {
    pub format: Format,
    pub turns: Vec<Turn>,
    pub diagnostics: Vec<Diagnostic>,
}

impl Parsed {
    /// How many turns begin in this way.
    pub fn count(&self, link: Link) -> usize {
        self.turns.iter().filter(|t| t.link == link).count()
    }

    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Error)
    }

    /// Rough length of the audio.
    pub fn estimated_seconds(&self) -> f64 {
        let words: usize = self
            .turns
            .iter()
            .flat_map(|t| &t.paragraphs)
            .map(|p| p.split_whitespace().count())
            .sum();
        words as f64 / WORDS_PER_SECOND + self.turns.len() as f64 * SECONDS_BETWEEN_TURNS
    }
}

/// Collects the output of the three parsers.
#[derive(Default)]
struct Builder {
    turns: Vec<Turn>,
    diagnostics: Vec<Diagnostic>,
    open: Option<Open>,
    /// The format writes overlaps and interruptions inside the text.
    text_marks: bool,
}

/// The turn being read.
struct Open {
    actor: String,
    line: usize,
    link: Link,
    emotion: Option<String>,
    paragraphs: Vec<Vec<String>>,
}

impl Builder {
    fn error(&mut self, line: usize, message: impl Into<String>) {
        self.push(line, Severity::Error, message.into());
    }
    fn warning(&mut self, line: usize, message: impl Into<String>) {
        self.push(line, Severity::Warning, message.into());
    }
    fn push(&mut self, line: usize, severity: Severity, message: String) {
        // A hostile text must not produce an unbounded list.
        if self.diagnostics.len() < 200 {
            self.diagnostics.push(Diagnostic {
                line,
                severity,
                message,
            });
        }
    }

    fn start(&mut self, actor: &str, line: usize) {
        self.finish();
        self.open = Some(Open {
            actor: actor.to_string(),
            line,
            link: Link::default(),
            emotion: None,
            paragraphs: vec![Vec::new()],
        });
    }

    /// Marks the open turn, for the formats that do it outside the text.
    fn link(&mut self, link: Link) {
        if let Some(open) = &mut self.open {
            open.link = link;
        }
    }

    /// Sets the emotion of the open turn, for the formats that do it outside the text.
    fn emotion(&mut self, name: &str) {
        let line = self.open.as_ref().map_or(1, |o| o.line);
        match emotion_tag(name) {
            Some(tag) => {
                if let Some(open) = &mut self.open {
                    open.emotion = Some(tag);
                }
            }
            None => self.error(line, unknown_emotion_message(name)),
        }
    }

    fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Adds a line of text to the open turn.
    fn text(&mut self, text: &str) {
        if let Some(open) = &mut self.open
            && let Some(last) = open.paragraphs.last_mut()
        {
            last.extend(text.split_whitespace().map(str::to_string));
        }
    }

    fn paragraph_break(&mut self) {
        if let Some(open) = &mut self.open
            && open.paragraphs.last().is_some_and(|p| !p.is_empty())
        {
            open.paragraphs.push(Vec::new());
        }
    }

    fn finish(&mut self) {
        let Some(Open {
            actor,
            line,
            mut link,
            mut emotion,
            paragraphs,
        }) = self.open.take()
        else {
            return;
        };
        let mut paragraphs: Vec<String> = paragraphs
            .into_iter()
            .filter(|p| !p.is_empty())
            .map(|p| p.join(" "))
            .collect();
        if self.text_marks
            && let Some(first) = paragraphs.first_mut()
        {
            let marks = take_marks(first);
            if marks.links.len() > 1 {
                self.error(line, BOTH_MARKS);
            }
            if let Some(mark) = marks.links.first() {
                link = *mark;
            }
            for name in &marks.unknown {
                self.error(line, unknown_emotion_message(name));
            }
            if marks.emotions.len() > 1 {
                self.error(line, "a turn has one emotion: keep only one emotion tag");
            }
            if let Some(tag) = marks.emotions.into_iter().next() {
                emotion = Some(tag);
            }
            paragraphs.retain(|p| !p.is_empty());
        }
        if paragraphs.is_empty() {
            self.warning(
                line,
                format!("{actor} says nothing here: write the text or delete the turn"),
            );
        } else {
            self.turns.push(Turn {
                actor,
                paragraphs,
                line,
                link,
                emotion,
            });
        }
    }
}

/// The configured spelling of a name, if it is a known actor.
fn known<'a>(actors: &'a [String], name: &str) -> Option<&'a str> {
    actors
        .iter()
        .find(|a| same_name(a, name))
        .map(String::as_str)
}

fn unknown_actor_message(name: &str, actors: &[String]) -> String {
    if actors.is_empty() {
        format!("unknown actor '{name}': add actors in the sidebar first")
    } else {
        format!(
            "unknown actor '{name}': use one of {} or add it in the sidebar",
            actors.join(", ")
        )
    }
}

/// Guesses the format from the first meaningful line.
pub fn detect(text: &str) -> Format {
    let first = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#'))
        .unwrap_or("");
    if first.starts_with('<') {
        Format::Xml
    } else if first.eq_ignore_ascii_case("discussion:") {
        Format::Yaml
    } else {
        Format::Plain
    }
}

/// Reads the text. `format` overrides detection. Never fails: problems become diagnostics.
pub fn parse(text: &str, format: Option<Format>, actors: &[String]) -> Parsed {
    let format = format.unwrap_or_else(|| detect(text));
    let mut builder = Builder {
        text_marks: format != Format::Xml,
        ..Default::default()
    };
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    if text.len() > MAX_TEXT_BYTES {
        builder.error(1, "the text is larger than 1 MB: split the episode");
    } else {
        match format {
            Format::Plain => plain::parse(text, actors, &mut builder),
            Format::Yaml => yaml::parse(text, actors, &mut builder),
            Format::Xml => xml::parse(text, actors, &mut builder),
        }
    }
    builder.finish();
    if let Some(first) = builder.turns.first()
        && first.link != Link::Sequential
    {
        builder.error(
            first.line,
            "the first turn has nobody to overlap or interrupt: delete the mark",
        );
    }
    if builder.turns.len() > MAX_TURNS {
        builder.turns.truncate(MAX_TURNS);
        builder.error(1, "more than 5000 turns: split the episode");
    }
    Parsed {
        format,
        turns: builder.turns,
        diagnostics: builder.diagnostics,
    }
}

fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// Appends an empty turn for `name`; returns the new text and the cursor position
/// (in UTF-16 units, as the browser counts).
pub fn insert_turn(text: &str, format: Format, name: &str) -> (String, usize) {
    let body = text.trim_end_matches(['\n', '\r', ' ', '\t']);
    let newline = if body.is_empty() { "" } else { "\n" };
    match format {
        Format::Plain => {
            let out = format!("{body}{newline}{name}: ");
            let cursor = utf16_len(&out);
            (out, cursor)
        }
        Format::Yaml => {
            let head = if body.is_empty() {
                "discussion:\n".to_string()
            } else {
                format!("{body}\n")
            };
            let out = format!("{head}    - {name}\n        ");
            let cursor = utf16_len(&out);
            (out, cursor)
        }
        Format::Xml => {
            let (before, after) = match body.rfind("</discussion>") {
                Some(at) => (body[..at].trim_end().to_string(), body[at..].to_string()),
                None if body.is_empty() => ("<discussion>".into(), "</discussion>".into()),
                None => (body.to_string(), String::new()),
            };
            let head = format!("{before}\n    <{name}>");
            let cursor = utf16_len(&head);
            (format!("{head}</{name}>\n{after}\n"), cursor)
        }
    }
}

/// If `text` starts with `name` (ignoring case), returns what follows it.
fn strip_name<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = text.chars();
    for expected in name.chars() {
        let found = rest.next()?;
        if !found.to_lowercase().eq(expected.to_lowercase()) {
            return None;
        }
    }
    Some(rest.as_str())
}

/// Replaces an actor's name where it marks a turn; the spoken text is not touched.
/// Returns the new text and how many places changed.
pub fn rename_in_text(text: &str, format: Format, old: &str, new: &str) -> (String, usize) {
    let mut count = 0;
    let out = match format {
        Format::Plain | Format::Yaml => text
            .split_inclusive('\n')
            .map(|line| {
                let mut start = line.len() - line.trim_start().len();
                if format == Format::Yaml {
                    match line[start..].strip_prefix("- ") {
                        Some(item) => start = line.len() - item.trim_start().len(),
                        None => return line.to_string(),
                    }
                }
                match strip_name(&line[start..], old) {
                    Some(rest)
                        if rest.trim_start().starts_with(':')
                            || (format == Format::Yaml && rest.trim().is_empty()) =>
                    {
                        count += 1;
                        format!("{}{new}{rest}", &line[..start])
                    }
                    _ => line.to_string(),
                }
            })
            .collect(),
        Format::Xml => {
            let mut out = String::with_capacity(text.len());
            for (i, piece) in text.split('<').enumerate() {
                if i == 0 {
                    out.push_str(piece);
                    continue;
                }
                out.push('<');
                let (slash, tag) = match piece.strip_prefix('/') {
                    Some(tag) => ("/", tag),
                    None => ("", piece),
                };
                match strip_name(tag, old) {
                    Some(rest)
                        if rest.starts_with(['>', '/'])
                            || rest.starts_with(char::is_whitespace) =>
                    {
                        count += 1;
                        out.push_str(&format!("{slash}{new}{rest}"));
                    }
                    _ => out.push_str(piece),
                }
            }
            out
        }
    };
    (out, count)
}

#[cfg(test)]
mod tests;
