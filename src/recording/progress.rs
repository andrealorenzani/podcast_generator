// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! How far the recording of one language is: the completion bar and the style row.
//! Pure functions of the script and the takes, so they are cheap to test; the app keeps
//! the result until a take is added, redone or deleted.

use std::collections::HashSet;

use serde::Serialize;

use super::Take;
use super::scripts::{self, Sentence};

/// The fewest sentences of a style that make it usable for the training (REQ-023, D30).
pub const MIN_PER_STYLE: usize = 30;

/// The colour of a style or of a section of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Fewer than the minimum recorded.
    Red,
    /// The minimum is there, but not every sentence.
    Yellow,
    /// Every sentence of the style is recorded.
    Green,
}

pub fn state(recorded: usize, total: usize) -> State {
    if total > 0 && recorded >= total {
        State::Green
    } else if recorded >= MIN_PER_STYLE {
        State::Yellow
    } else {
        State::Red
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct StyleBar {
    pub style: String,
    pub name: String,
    pub recorded: usize,
    pub total: usize,
    pub state: State,
}

/// The bar of a language: sentences by colour, and the hover numbers.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Bar {
    pub red: usize,
    pub yellow: usize,
    pub green: usize,
    pub recorded: usize,
    pub total: usize,
}

impl Bar {
    /// The share (0 to 1) of each section: red, yellow, green.
    pub fn shares(&self) -> [f32; 3] {
        let total = self.total.max(1) as f32;
        [
            self.red as f32 / total,
            self.yellow as f32 / total,
            self.green as f32 / total,
        ]
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Completion {
    pub bar: Bar,
    pub styles: Vec<StyleBar>,
}

/// `latest` holds the newest take of each sentence; only the usable ones count.
pub fn completion(sentences: &[Sentence], latest: &[Take]) -> Completion {
    let usable: HashSet<&str> = latest
        .iter()
        .filter(|t| t.usable())
        .map(|t| t.sentence.as_str())
        .collect();
    let mut bar = Bar {
        red: 0,
        yellow: 0,
        green: 0,
        recorded: 0,
        total: sentences.len(),
    };
    let mut styles = Vec::new();
    for style in scripts::styles() {
        let of_style = sentences.iter().filter(|s| s.style == style.id.as_str());
        let total = of_style.clone().count();
        let recorded = of_style.filter(|s| usable.contains(s.id.as_str())).count();
        let state = state(recorded, total);
        bar.recorded += recorded;
        match state {
            State::Red => bar.red += total,
            State::Yellow => bar.yellow += total,
            State::Green => bar.green += total,
        }
        styles.push(StyleBar {
            style: style.id.clone(),
            name: style.name.clone(),
            recorded,
            total,
            state,
        });
    }
    Completion { bar, styles }
}

/// The first sentence, in script order, without a usable take; of one style when given.
/// `None` when everything (of the style) is recorded.
pub fn next_missing(sentences: &[Sentence], latest: &[Take], style: Option<&str>) -> Option<usize> {
    let usable: HashSet<&str> = latest
        .iter()
        .filter(|t| t.usable())
        .map(|t| t.sentence.as_str())
        .collect();
    sentences
        .iter()
        .position(|s| style.is_none_or(|st| s.style == st) && !usable.contains(s.id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::check::Warning;
    use crate::text::Language;

    fn take(sentence: &Sentence, usable: bool) -> Take {
        Take {
            sentence: sentence.id.clone(),
            file: format!("{}.wav", sentence.id),
            text: sentence.text.clone(),
            seconds: 5.0,
            warnings: if usable {
                Vec::new()
            } else {
                vec![Warning {
                    message: "silent".into(),
                    blocking: true,
                }]
            },
            style: sentence.style.to_string(),
            clean: None,
        }
    }

    fn takes_of(sentences: &[Sentence], style: &str, count: usize) -> Vec<Take> {
        sentences
            .iter()
            .filter(|s| s.style == style)
            .take(count)
            .map(|s| take(s, true))
            .collect()
    }

    // covers: REQ-124
    #[test]
    fn bar_sections_follow_minimum_and_completion() {
        let all = scripts::sentences(Language::It);
        let styles = scripts::styles();
        let mut latest = takes_of(&all, &styles[0].id, usize::MAX);
        latest.extend(takes_of(&all, &styles[1].id, MIN_PER_STYLE - 1));
        let done = completion(&all, &latest);
        let first = all.iter().filter(|s| s.style == styles[0].id).count();
        assert_eq!(done.bar.green, first);
        assert_eq!(done.bar.yellow, 0);
        assert_eq!(done.bar.red, all.len() - first);
        assert_eq!(done.bar.recorded, first + MIN_PER_STYLE - 1);
        assert_eq!(done.bar.total, all.len());
        let [r, y, g] = done.bar.shares();
        assert!((r + y + g - 1.0).abs() < 0.001);
        // An empty script has an empty bar, not a division by zero.
        assert_eq!(completion(&[], &[]).bar.shares(), [0.0; 3]);
    }

    // covers: REQ-125
    #[test]
    fn style_colours_red_yellow_green() {
        assert_eq!(state(0, 40), State::Red);
        assert_eq!(state(MIN_PER_STYLE - 1, 40), State::Red);
        assert_eq!(state(MIN_PER_STYLE, 40), State::Yellow);
        assert_eq!(state(39, 40), State::Yellow);
        assert_eq!(state(40, 40), State::Green);
        // A style with no sentence is never green.
        assert_eq!(state(0, 0), State::Red);
        // An unusable take does not count.
        let all = scripts::sentences(Language::It);
        let one = all
            .iter()
            .find(|s| s.style == scripts::styles()[0].id)
            .unwrap();
        let done = completion(&all, &[take(one, false)]);
        assert_eq!(done.styles[0].recorded, 0);
    }

    // covers: REQ-121
    #[test]
    fn resume_starts_at_first_sentence_without_take() {
        let all = scripts::sentences(Language::It);
        let latest: Vec<Take> = all[..3].iter().map(|s| take(s, true)).collect();
        assert_eq!(next_missing(&all, &latest, None), Some(3));
        // An unusable take is still to do.
        let mut latest = latest;
        latest[1] = take(&all[1], false);
        assert_eq!(next_missing(&all, &latest, None), Some(1));
        // In a style: the first sentence of that style.
        let style = &scripts::styles()[1].id;
        let first = all.iter().position(|s| s.style == style.as_str()).unwrap();
        assert_eq!(next_missing(&all, &latest, Some(style)), Some(first));
        let every: Vec<Take> = all.iter().map(|s| take(s, true)).collect();
        assert_eq!(next_missing(&all, &every, None), None);
    }
}
