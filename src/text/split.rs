// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Turns become sentences, each with the pause that follows it.

use super::normalize::{Pronunciation, normalise};
use super::{Language, Link, Turn};

pub const SENTENCE_PAUSE_MS: u32 = 200;
pub const TURN_PAUSE_MS: u32 = 450;
pub const PARAGRAPH_PAUSE_MS: u32 = 900;
/// Longer sentences are cut at a comma or similar, to keep clips short.
const MAX_SENTENCE_CHARS: usize = 300;

const ABBREVIATIONS_IT: [&str; 12] = [
    "sig", "sig.ra", "dott", "prof", "ing", "avv", "ecc", "es", "pag", "art", "n", "dr",
];
const ABBREVIATIONS_EN: [&str; 10] = [
    "mr", "mrs", "ms", "dr", "prof", "st", "e.g", "i.e", "vs", "no",
];

/// One sentence to be generated.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub actor: String,
    pub text: String,
    pub pause_ms: u32,
    /// Set on the first sentence of a turn: how the turn begins.
    pub turn_start: Option<Link>,
    /// The emotion tag of the turn, on every sentence of it.
    pub emotion: Option<String>,
}

fn ends_with_abbreviation(sentence: &str, language: Language) -> bool {
    let Some(word) = sentence
        .split_whitespace()
        .last()
        .and_then(|w| w.strip_suffix('.'))
    else {
        return false;
    };
    let word = word.trim_start_matches(['(', '"', '\'']).to_lowercase();
    let list: &[&str] = match language {
        Language::It => &ABBREVIATIONS_IT,
        Language::En => &ABBREVIATIONS_EN,
    };
    // A single letter is an initial, as in "J. Smith".
    list.contains(&word.as_str())
        || (word.chars().count() == 1 && word.chars().all(char::is_alphabetic))
}

/// Splits a paragraph at sentence ends, keeping abbreviations together.
pub fn sentences(paragraph: &str, language: Language) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let words: Vec<&str> = paragraph.split_whitespace().collect();
    for (i, word) in words.iter().enumerate() {
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
        let bare = word.trim_end_matches(['"', '\'', ')', '»', '”']);
        let ends = bare.ends_with(['.', '!', '?', '…']);
        let next_starts_new = words
            .get(i + 1)
            .is_none_or(|next| next.chars().next().is_some_and(|c| !c.is_lowercase()));
        let sentence_end = ends && next_starts_new && !ends_with_abbreviation(&current, language);
        // A very long sentence is cut at a comma, or anywhere when it has none.
        let length = current.chars().count();
        let too_long = (length > MAX_SENTENCE_CHARS && word.ends_with([',', ';', ':']))
            || length > MAX_SENTENCE_CHARS * 2;
        if sentence_end || too_long {
            out.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

/// Splits into sentences and normalises each one. Paragraph breaks get longer pauses.
pub fn segments(turns: &[Turn], language: Language, list: &[Pronunciation]) -> Vec<Segment> {
    let mut out: Vec<Segment> = Vec::new();
    for turn in turns {
        let mut start = Some(turn.link);
        for (p, paragraph) in turn.paragraphs.iter().enumerate() {
            let parts = sentences(paragraph, language);
            let count = parts.len();
            for (s, sentence) in parts.into_iter().enumerate() {
                let text = normalise(&sentence, language, list);
                // A sentence of punctuation only has nothing to say.
                if !text.chars().any(char::is_alphanumeric) {
                    continue;
                }
                let pause_ms = if s + 1 < count {
                    SENTENCE_PAUSE_MS
                } else if p + 1 < turn.paragraphs.len() {
                    PARAGRAPH_PAUSE_MS
                } else {
                    TURN_PAUSE_MS
                };
                out.push(Segment {
                    actor: turn.actor.clone(),
                    text,
                    pause_ms,
                    turn_start: start.take(),
                    emotion: turn.emotion.clone(),
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-072
    #[test]
    fn sentences_respect_abbreviations() {
        assert_eq!(
            sentences(
                "Il dott. Rossi è qui. Davvero?! Sì… ecco. J. Bach",
                Language::It
            ),
            vec!["Il dott. Rossi è qui.", "Davvero?!", "Sì… ecco.", "J. Bach"]
        );
        assert_eq!(
            sentences("Mr. Smith paid 3.5 dollars. \"Fine.\" Bye", Language::En),
            vec!["Mr. Smith paid 3.5 dollars.", "\"Fine.\"", "Bye"]
        );
    }

    #[test]
    fn very_long_sentences_are_cut() {
        let commas = "word, ".repeat(200);
        assert!(
            sentences(&commas, Language::En)
                .iter()
                .all(|s| s.len() <= 320)
        );
        let none = "word ".repeat(300);
        assert!(sentences(&none, Language::En).len() >= 2);
    }

    // covers: REQ-072, REQ-053
    #[test]
    fn paragraph_breaks_become_longer_pauses() {
        let turn = Turn {
            actor: "Andrea".into(),
            paragraphs: vec!["Uno. Due.".into(), "Sono 3. ...".into()],
            line: 1,
            link: Link::Overlap,
            emotion: None,
        };
        let out = segments(&[turn], Language::It, &[]);
        let pauses: Vec<u32> = out.iter().map(|s| s.pause_ms).collect();
        assert_eq!(
            pauses,
            vec![SENTENCE_PAUSE_MS, PARAGRAPH_PAUSE_MS, SENTENCE_PAUSE_MS]
        );
        const { assert!(PARAGRAPH_PAUSE_MS > TURN_PAUSE_MS) };
        assert_eq!(out[2].text, "Sono tre.");
        // Only the first sentence says how the turn begins.
        let starts: Vec<Option<Link>> = out.iter().map(|s| s.turn_start).collect();
        assert_eq!(starts, vec![Some(Link::Overlap), None, None]);
    }
}
