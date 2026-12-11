// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The sentences the owner reads while recording.
//!
//! Two sources, both original text: the general script built from `script-it.txt` and
//! `script-en.txt` (each clip is one statement with an opening or a closing line, which
//! gives questions, exclamations, numbers and names), and the emotion packs of
//! `styles.json`, one list per style and language. The general script is read in the
//! neutral style.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};

use crate::text::Language;

const ITALIAN: &str = include_str!("script-it.txt");
const ENGLISH: &str = include_str!("script-en.txt");
const PACKS: &str = include_str!("styles.json");
/// Reading speed used to estimate durations.
const WORDS_PER_SECOND: f64 = 2.5;
/// Usable minutes needed for every style in every language that is trained.
pub const STYLE_MINUTES: f64 = 2.0;
/// The style of the general script.
pub const NEUTRAL: &str = "neutral";

/// Minutes of usable recording to aim for.
pub fn target_minutes(language: Language) -> f64 {
    match language {
        Language::It => 30.0,
        Language::En => 20.0,
    }
}

/// How many sentences the general script has: about a third more than the target needs.
fn count(language: Language) -> usize {
    match language {
        Language::It => 320,
        Language::En => 270,
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Sentence {
    pub id: String,
    pub text: String,
    /// Identifier of the emotional style it is read in.
    pub style: &'static str,
}

/// One emotional style and its sentences.
#[derive(Debug, Deserialize)]
pub struct Style {
    pub id: String,
    pub name: String,
    /// How to read it, shown to the owner.
    pub direction: String,
    it: Vec<String>,
    en: Vec<String>,
}

impl Style {
    pub fn sentences(&self, language: Language) -> &[String] {
        match language {
            Language::It => &self.it,
            Language::En => &self.en,
        }
    }
}

#[derive(Debug, Deserialize)]
struct Packs {
    provenance: String,
    styles: Vec<Style>,
}

// The file is part of the program and a test reads it, so a damaged one cannot ship;
// if it were, the app would show only the general script.
static PARSED: LazyLock<Packs> = LazyLock::new(|| {
    serde_json::from_str(PACKS).unwrap_or(Packs {
        provenance: String::new(),
        styles: Vec::new(),
    })
});

pub fn styles() -> &'static [Style] {
    &PARSED.styles
}

/// Where the text of the emotion packs comes from.
pub fn packs_provenance() -> &'static str {
    &PARSED.provenance
}

fn source(language: Language) -> &'static str {
    match language {
        Language::It => ITALIAN,
        Language::En => ENGLISH,
    }
}

/// Where the text of a script pack comes from.
pub fn provenance(language: Language) -> Option<&'static str> {
    source(language)
        .lines()
        .find_map(|l| l.strip_prefix("# Provenance: "))
}

fn section(language: Language, name: &str) -> Vec<&'static str> {
    let header = format!("[{name}]");
    source(language)
        .lines()
        .skip_while(|l| *l != header)
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.trim().is_empty())
        .collect()
}

fn general(language: Language) -> Vec<Sentence> {
    let openers = section(language, "openers");
    let statements = section(language, "statements");
    let closers = section(language, "closers");
    if openers.is_empty() || statements.is_empty() || closers.is_empty() {
        return Vec::new();
    }
    (0..count(language))
        .map(|i| {
            let statement = statements[i % statements.len()];
            let round = i / statements.len();
            let pick = i % statements.len() + (round / 2) * 7;
            let text = if round.is_multiple_of(2) {
                format!("{} {statement}", openers[pick % openers.len()])
            } else {
                format!("{statement} {}", closers[pick % closers.len()])
            };
            Sentence {
                id: format!("{}-{:04}", language.code(), i + 1),
                text,
                style: NEUTRAL,
            }
        })
        .collect()
}

/// Every sentence of a language: the general script, then the packs style by style.
pub fn sentences(language: Language) -> Vec<Sentence> {
    let mut all = general(language);
    for style in styles() {
        all.extend(
            style
                .sentences(language)
                .iter()
                .enumerate()
                .map(|(i, text)| Sentence {
                    id: format!("{}-{}-{:03}", language.code(), style.id, i + 1),
                    text: text.clone(),
                    style: &style.id,
                }),
        );
    }
    all
}

/// Estimated time to read a sentence.
pub fn seconds(text: &str) -> f64 {
    text.split_whitespace().count() as f64 / WORDS_PER_SECOND
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const LANGUAGES: [Language; 2] = [Language::It, Language::En];
    const STYLES: [&str; 11] = [
        "neutral",
        "cheerful",
        "serious",
        "sad",
        "angry",
        "surprised",
        "tender",
        "questioning",
        "excited",
        "whispered",
        "laughing",
    ];

    // covers: REQ-025
    #[test]
    fn every_script_pack_states_its_provenance() {
        for language in LANGUAGES {
            let line = provenance(language).expect("a script pack without provenance");
            assert!(line.contains("original text"));
        }
        assert!(packs_provenance().contains("original text"));
    }

    // covers: REQ-086
    #[test]
    fn every_style_has_sentences_in_both_languages() {
        let ids: Vec<&str> = styles().iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, STYLES);
        for style in styles() {
            assert!(!style.name.is_empty() && !style.direction.is_empty());
            for language in LANGUAGES {
                let list = style.sentences(language);
                assert!(list.len() >= 30, "{} {language:?}", style.id);
                for text in list {
                    let s = seconds(text);
                    assert!((3.0..=15.0).contains(&s), "{s}: {text}");
                }
            }
        }
    }

    // covers: REQ-086
    #[test]
    fn packs_have_no_duplicate_sentences_and_safe_identifiers() {
        for language in LANGUAGES {
            let all = sentences(language);
            let texts: HashSet<&str> = all.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(texts.len(), all.len());
            let ids: HashSet<&str> = all.iter().map(|s| s.id.as_str()).collect();
            assert_eq!(ids.len(), all.len());
            // Identifiers become file names.
            assert!(
                ids.iter()
                    .all(|i| i.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            );
        }
    }

    // covers: REQ-086, REQ-087
    #[test]
    fn minutes_per_style_are_enough_with_a_third_to_spare() {
        for language in LANGUAGES {
            for style in styles() {
                let minutes: f64 = style
                    .sentences(language)
                    .iter()
                    .map(|t| seconds(t))
                    .sum::<f64>()
                    / 60.0;
                assert!(
                    minutes >= STYLE_MINUTES * 4.0 / 3.0,
                    "{} {language:?}: {minutes}",
                    style.id
                );
            }
        }
    }

    // covers: REQ-023, REQ-024, REQ-008
    #[test]
    fn a_third_more_than_the_target_in_clips_of_a_few_seconds() {
        for language in LANGUAGES {
            let all = sentences(language);
            let minutes: f64 = all.iter().map(|s| seconds(&s.text)).sum::<f64>() / 60.0;
            assert!(
                minutes >= target_minutes(language) * 4.0 / 3.0,
                "{language:?}: {minutes}"
            );
            for sentence in &all {
                let s = seconds(&sentence.text);
                assert!((3.0..=15.0).contains(&s), "{s}: {}", sentence.text);
            }
            assert!(all.iter().any(|s| s.text.contains('?')));
            assert!(all.iter().any(|s| s.text.contains('!')));
        }
        assert_eq!(target_minutes(Language::It), 30.0);
        assert_eq!(target_minutes(Language::En), 20.0);
    }
}
