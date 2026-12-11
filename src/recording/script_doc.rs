// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The script of a voice as one markdown document, `script.md` in the recording folder.
//!
//! It is written when the voice is created and lists every sentence of both languages:
//! a `## Italiano` or `## English` heading, then one `# <style name>: <how to read it>`
//! heading per emotional style, and the sentences of the style as list items. It can be
//! opened in any markdown application, read aloud or recorded from outside the program,
//! and edited; [`parse`] reads it back. The text before the colon of a `#` heading must
//! be the name of a known style: it is the training label of the clips. Anything that
//! cannot be read is listed in [`ScriptDoc::errors`] and left out, never guessed.
//! The text is plain text: it is never rendered as HTML.

use std::path::PathBuf;

use uuid::Uuid;

use super::scripts::{self, Sentence};
use crate::error::{Result, refused};
use crate::store::{DataDir, sha256_hex, write_atomic};
use crate::text::Language;

/// A longer file is not read.
const MAX_BYTES: u64 = 4 * 1024 * 1024;
/// A sentence this long cannot be read in one breath.
const MAX_SENTENCE_CHARS: usize = 400;
const LANGUAGES: [Language; 2] = [Language::It, Language::En];

/// What was read from the document.
#[derive(Debug, Default)]
pub struct ScriptDoc {
    pub it: Vec<Sentence>,
    pub en: Vec<Sentence>,
    /// What could not be used, each with its line, for the owner to fix.
    pub errors: Vec<String>,
}

impl ScriptDoc {
    pub fn sentences(&self, language: Language) -> &[Sentence] {
        match language {
            Language::It => &self.it,
            Language::En => &self.en,
        }
    }

    fn list(&mut self, language: Language) -> &mut Vec<Sentence> {
        match language {
            Language::It => &mut self.it,
            Language::En => &mut self.en,
        }
    }
}

pub fn path(data: &DataDir, set: Uuid) -> PathBuf {
    data.recording(set).join("script.md")
}

fn language_heading(language: Language) -> &'static str {
    match language {
        Language::It => "Italiano",
        Language::En => "English",
    }
}

/// The document with every sentence of the built-in script.
pub fn render(voice_name: &str) -> String {
    let mut out = format!(
        "Script of the voice \"{}\". Read each sentence aloud, in the tone given in the heading \
         above it, with the same microphone and distance every time, then import the files in \
         the app.\n\n\
         You may change the sentences. Keep the headings: `## Italiano` and `## English` give the \
         language; a `# Style: how to read it` heading must start with the name of one of the \
         styles below, and its sentences are the list items under it.\n",
        voice_name.replace(['"', '\n', '\r'], " ")
    );
    for language in LANGUAGES {
        out.push_str(&format!("\n## {}\n", language_heading(language)));
        let all = scripts::sentences(language);
        for style in scripts::styles() {
            out.push_str(&format!("\n# {}: {}\n\n", style.name, style.direction));
            for sentence in all.iter().filter(|s| s.style == style.id) {
                out.push_str(&format!("- {}\n", sentence.text));
            }
        }
    }
    out
}

/// Writes the document of a new voice. An existing one is replaced only when
/// `overwrite` says the owner agreed, because it may hold his edits.
pub fn write(data: &DataDir, set: Uuid, voice_name: &str, overwrite: bool) -> Result<PathBuf> {
    let file = path(data, set);
    if file.exists() && !overwrite {
        return Err(refused(
            "the script of this voice already exists and may hold your changes: confirm to replace it",
        ));
    }
    write_atomic(&file, render(voice_name).as_bytes())?;
    Ok(file)
}

fn style_named(name: &str) -> Option<&'static scripts::Style> {
    let name = name.trim();
    scripts::styles()
        .iter()
        .find(|s| s.name.eq_ignore_ascii_case(name) || s.id.eq_ignore_ascii_case(name))
}

fn language_named(name: &str) -> Option<Language> {
    match name.trim().to_lowercase().as_str() {
        "italiano" | "italian" | "it" => Some(Language::It),
        "english" | "inglese" | "en" => Some(Language::En),
        _ => None,
    }
}

/// The identifier of a sentence: the built-in one when the text is unchanged, else one
/// made from the text, so that takes stay with their sentence when the list is reordered.
fn identify(language: Language, style: &str, text: &str, builtin: &[Sentence]) -> String {
    builtin
        .iter()
        .find(|s| s.style == style && s.text == text)
        .map(|s| s.id.clone())
        .unwrap_or_else(|| {
            let hash = sha256_hex(text.as_bytes());
            format!("{}-{style}-e{}", language.code(), &hash[..8])
        })
}

/// Reads the document. Never fails: problems are listed in the result.
pub fn parse(text: &str) -> ScriptDoc {
    let builtin: [Vec<Sentence>; 2] = [
        scripts::sentences(Language::It),
        scripts::sentences(Language::En),
    ];
    let mut doc = ScriptDoc::default();
    let mut language: Option<Language> = None;
    // `None` after a heading that names no known style: its items are skipped.
    let mut style: Option<Option<&'static scripts::Style>> = None;
    let mut fence = false;
    for (index, line) in text.lines().enumerate() {
        let n = index + 1;
        if line.trim_start().starts_with("```") {
            fence = !fence;
            continue;
        }
        if fence {
            continue;
        }
        if let Some(rest) = line.strip_prefix("## ") {
            match language_named(rest) {
                Some(found) => language = Some(found),
                None => {
                    language = None;
                    doc.errors.push(format!(
                        "line {n}: the language \"{}\" is unknown: use Italiano or English",
                        rest.trim()
                    ));
                }
            }
            style = None;
        } else if let Some(rest) = line.strip_prefix("# ") {
            let name = rest.split(':').next().unwrap_or_default();
            match style_named(name) {
                Some(found) => style = Some(Some(found)),
                None => {
                    style = Some(None);
                    doc.errors.push(format!(
                        "line {n}: the heading \"{}\" does not start with a known style name; its sentences are not used",
                        name.trim()
                    ));
                }
            }
        } else if line.starts_with('#') {
            doc.errors.push(format!(
                "line {n}: only `#` (style) and `##` (language) headings are used"
            ));
        } else if let Some(item) = line
            .strip_prefix("- ")
            .or_else(|| line.strip_prefix("* "))
            .or_else(|| line.strip_prefix("+ "))
        {
            let item = item.trim();
            match (language, style) {
                (Some(language), Some(Some(style))) => {
                    add(&mut doc, &builtin, language, style, item, n);
                }
                (_, Some(None)) => {}
                _ => doc.errors.push(format!(
                    "line {n}: this sentence is under no known language and style"
                )),
            }
        } else {
            let trimmed = line.trim_start();
            let numbered = trimmed
                .split_once(". ")
                .is_some_and(|(a, _)| !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()));
            let nested =
                trimmed != line && ["- ", "* ", "+ "].iter().any(|m| trimmed.starts_with(m));
            if numbered || nested {
                doc.errors.push(format!(
                    "line {n}: only plain `- sentence` list items are read (no numbers, no nesting)"
                ));
            }
        }
    }
    for language in LANGUAGES {
        if doc.sentences(language).is_empty() {
            doc.errors
                .push(format!("there is no sentence in {}", language.model_name()));
        }
    }
    doc
}

fn add(
    doc: &mut ScriptDoc,
    builtin: &[Vec<Sentence>; 2],
    language: Language,
    style: &'static scripts::Style,
    item: &str,
    line: usize,
) {
    if item.is_empty() || item.chars().any(char::is_control) {
        doc.errors.push(format!(
            "line {line}: the sentence is empty or has control characters"
        ));
        return;
    }
    if item.chars().count() > MAX_SENTENCE_CHARS {
        doc.errors.push(format!(
            "line {line}: the sentence is longer than {MAX_SENTENCE_CHARS} characters"
        ));
        return;
    }
    let id = identify(language, &style.id, item, &builtin[language as usize]);
    if doc.sentences(language).iter().any(|s| s.id == id) {
        doc.errors
            .push(format!("line {line}: this sentence is already in the list"));
        return;
    }
    doc.list(language).push(Sentence {
        id,
        text: item.to_string(),
        style: style.id.as_str(),
    });
}

/// The document of a voice, read from the folder. Without a file (a voice made before
/// the document existed) the result is the built-in script.
pub fn load(data: &DataDir, set: Uuid) -> ScriptDoc {
    let file = path(data, set);
    let too_big = std::fs::metadata(&file).is_ok_and(|m| m.len() > MAX_BYTES);
    let text = if too_big {
        None
    } else {
        std::fs::read_to_string(&file).ok()
    };
    match text {
        Some(text) => parse(&text),
        None if too_big => ScriptDoc {
            errors: vec!["the script file is larger than 4 MB and is not read".into()],
            ..builtin()
        },
        None => builtin(),
    }
}

fn builtin() -> ScriptDoc {
    ScriptDoc {
        it: scripts::sentences(Language::It),
        en: scripts::sentences(Language::En),
        errors: Vec::new(),
    }
}

/// The sentences to record in a language, as the voice's document gives them. A
/// language the document leaves empty falls back to the built-in sentences.
pub fn sentences(data: &DataDir, set: Uuid, language: Language) -> Vec<Sentence> {
    let doc = load(data, set);
    let found = match language {
        Language::It => doc.it,
        Language::En => doc.en,
    };
    if found.is_empty() {
        scripts::sentences(language)
    } else {
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> (tempfile::TempDir, DataDir) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("d")).unwrap();
        (tmp, data)
    }

    // covers: REQ-117
    #[test]
    fn the_document_has_a_heading_per_style_and_a_list_of_sentences() {
        let text = render("Andrea");
        for style in scripts::styles() {
            assert!(
                text.contains(&format!("# {}: {}\n", style.name, style.direction)),
                "{}",
                style.id
            );
            assert!(!style.name.contains(':'));
        }
        assert!(text.contains("\n## Italiano\n") && text.contains("\n## English\n"));
        for language in LANGUAGES {
            for sentence in scripts::sentences(language) {
                assert!(text.contains(&format!("- {}\n", sentence.text)));
            }
        }
    }

    // covers: REQ-117
    #[test]
    fn the_document_is_written_once_and_replaced_only_on_request() {
        let (_tmp, data) = data();
        let set = Uuid::new_v4();
        std::fs::create_dir_all(data.recording(set)).unwrap();
        let file = write(&data, set, "Andrea", false).unwrap();
        assert!(file.ends_with("script.md"));
        std::fs::write(&file, "my edits").unwrap();
        let error = write(&data, set, "Andrea", false).unwrap_err();
        assert!(error.to_string().contains("confirm"), "{error}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "my edits");
        write(&data, set, "Andrea", true).unwrap();
        assert!(
            std::fs::read_to_string(&file)
                .unwrap()
                .contains("## English")
        );
    }

    // covers: REQ-119
    #[test]
    fn the_document_reads_back_into_the_built_in_script() {
        let doc = parse(&render("Andrea"));
        assert!(doc.errors.is_empty(), "{:?}", doc.errors);
        for language in LANGUAGES {
            let expected = scripts::sentences(language);
            let read = doc.sentences(language);
            assert_eq!(read.len(), expected.len());
            for (a, b) in read.iter().zip(&expected) {
                assert_eq!((&a.id, &a.text, a.style), (&b.id, &b.text, b.style));
            }
        }
    }

    // covers: REQ-119
    #[test]
    fn edits_made_elsewhere_are_used_by_the_recording_step() {
        let (_tmp, data) = data();
        let set = Uuid::new_v4();
        std::fs::create_dir_all(data.recording(set)).unwrap();
        std::fs::write(
            path(&data, set),
            "notes are ignored\n\n## Italiano\n\n# cheerful: read happily\n\n- Una frase nuova e allegra.\n\n## English\n\n# Sad: slowly\n- A new sad sentence.\n",
        )
        .unwrap();
        let italian = sentences(&data, set, Language::It);
        assert_eq!(italian.len(), 1);
        assert_eq!(
            (italian[0].style, italian[0].text.as_str()),
            ("cheerful", "Una frase nuova e allegra.")
        );
        assert!(italian[0].id.starts_with("it-cheerful-e"));
        assert_eq!(sentences(&data, set, Language::En)[0].style, "sad");
        // The same text keeps the same identifier wherever it is listed.
        let again = parse("## Italiano\n# Cheerful: x\n- Una frase nuova e allegra.\n");
        assert_eq!(again.it[0].id, italian[0].id);
    }

    // covers: REQ-119
    #[test]
    fn a_sentence_under_no_known_style_is_listed_as_an_error() {
        let doc = parse(
            "- orphan\n## Italiano\n# Whistling: loud\n- under an unknown style\n# Serious: calm\n- ok\n  - nested\n1. numbered\n### deep\n## Klingon\n- x\n## English\n# Sad: low\n- fine\n- fine\n-\t\n",
        );
        let text = doc.errors.join("\n");
        for needle in [
            "line 1:",
            "\"Whistling\" does not start with a known style name",
            "no known language and style",
            "only plain",
            "only `#`",
            "\"Klingon\" is unknown",
            "already in the list",
        ] {
            assert!(text.contains(needle), "{needle} in {text}");
        }
        assert_eq!(doc.it.len(), 1);
        assert_eq!(doc.en.len(), 1);
        assert!(doc.it.iter().all(|s| s.text != "under an unknown style"));
    }

    // covers: REQ-119
    #[test]
    fn unusable_sentences_and_files_are_refused_not_guessed() {
        let long = "x".repeat(MAX_SENTENCE_CHARS + 1);
        let doc = parse(&format!(
            "## Italiano\n# Sad: x\n- \u{7}bell\n- {long}\n```\n- in a fence\n```\n"
        ));
        assert!(doc.it.is_empty());
        assert_eq!(doc.errors.iter().filter(|e| e.contains("line")).count(), 2);
        assert!(
            doc.errors
                .iter()
                .any(|e| e.contains("no sentence in Italian"))
        );
        // Without a file, or with a language left empty, the built-in script is used.
        let (_tmp, data) = data();
        let set = Uuid::new_v4();
        assert_eq!(
            sentences(&data, set, Language::En).len(),
            scripts::sentences(Language::En).len()
        );
        std::fs::create_dir_all(data.recording(set)).unwrap();
        std::fs::write(path(&data, set), "## English\n# Sad: x\n- One.\n").unwrap();
        assert_eq!(sentences(&data, set, Language::En).len(), 1);
        assert_eq!(
            sentences(&data, set, Language::It).len(),
            scripts::sentences(Language::It).len()
        );
        let big = std::fs::File::create(path(&data, set)).unwrap();
        big.set_len(MAX_BYTES + 1).unwrap();
        assert!(load(&data, set).errors[0].contains("larger than 4 MB"));
    }
}
