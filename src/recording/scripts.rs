// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The sentences the owner reads while recording, built from the original texts in
//! `script-it.txt` and `script-en.txt`: each clip is one statement with an opening or a
//! closing line, which gives questions, exclamations, numbers and names.

use serde::Serialize;

use crate::text::Language;

const ITALIAN: &str = include_str!("script-it.txt");
const ENGLISH: &str = include_str!("script-en.txt");
/// Reading speed used to estimate durations.
const WORDS_PER_SECOND: f64 = 2.5;

/// Minutes of usable recording to aim for.
pub fn target_minutes(language: Language) -> f64 {
    match language {
        Language::It => 30.0,
        Language::En => 25.0,
    }
}

/// How many sentences the script has: about a third more than the target needs.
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

pub fn sentences(language: Language) -> Vec<Sentence> {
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
            }
        })
        .collect()
}

/// Estimated time to read a sentence.
pub fn seconds(text: &str) -> f64 {
    text.split_whitespace().count() as f64 / WORDS_PER_SECOND
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // covers: REQ-025
    #[test]
    fn every_script_pack_states_its_provenance() {
        for language in [Language::It, Language::En] {
            let line = provenance(language).expect("a script pack without provenance");
            assert!(line.contains("original text"));
        }
    }

    // covers: REQ-023, REQ-024, REQ-008
    #[test]
    fn a_third_more_than_the_target_in_clips_of_a_few_seconds() {
        for language in [Language::It, Language::En] {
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
            let unique: HashSet<&str> = all.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(unique.len(), all.len());
            assert!(all.iter().any(|s| s.text.contains('?')));
            assert!(all.iter().any(|s| s.text.contains('!')));
        }
        assert_eq!(target_minutes(Language::It), 30.0);
        assert!((20.0..=30.0).contains(&target_minutes(Language::En)));
    }
}
