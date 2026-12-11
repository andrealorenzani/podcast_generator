// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Whether the recordings are enough for a training: every chosen language has its
//! minutes, every style in it too, and every clip has its transcript. Nothing is
//! uploaded or rented before this passes.

use serde::Serialize;

use super::Clip;
use crate::recording::scripts;
use crate::text::Language;

/// Rounding of clip lengths must not leave the owner 0.0 minutes short.
const TOLERANCE_MINUTES: f64 = 0.001;

#[derive(Debug, Clone, Serialize)]
pub struct Need {
    pub language: Language,
    /// `None` for the total of the language.
    pub style: Option<String>,
    pub name: String,
    pub minutes: f64,
    pub required_minutes: f64,
}

impl Need {
    pub fn met(&self) -> bool {
        self.minutes + TOLERANCE_MINUTES >= self.required_minutes
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Readiness {
    pub passed: bool,
    /// Every minimum, met or not.
    pub needs: Vec<Need>,
    /// What is still missing, in words.
    pub missing: Vec<String>,
}

fn language_name(language: Language) -> &'static str {
    language.model_name()
}

/// `untranscribed` names the recordings that have no transcript.
pub fn readiness(
    clips: &[Clip],
    untranscribed: &[(Language, String)],
    languages: &[Language],
) -> Readiness {
    let mut needs = Vec::new();
    for &language in languages {
        let minutes = |style: Option<&str>| {
            clips
                .iter()
                .filter(|c| c.language == language && style.is_none_or(|s| c.style == s))
                .filter(|c| !c.text.trim().is_empty())
                // `sum` of nothing is -0.0, which would be shown with its sign.
                .fold(0.0, |total, c| total + c.seconds)
                / 60.0
        };
        needs.push(Need {
            language,
            style: None,
            name: "all styles together".into(),
            minutes: minutes(None),
            required_minutes: scripts::target_minutes(language),
        });
        needs.extend(scripts::styles().iter().map(|style| Need {
            language,
            style: Some(style.id.clone()),
            name: style.name.clone(),
            minutes: minutes(Some(&style.id)),
            required_minutes: scripts::STYLE_MINUTES,
        }));
    }
    let mut missing: Vec<String> = needs
        .iter()
        .filter(|n| !n.met())
        .map(|n| {
            format!(
                "{}, {}: {:.1} of {:.0} minutes, {:.1} missing",
                language_name(n.language),
                n.name,
                n.minutes,
                n.required_minutes,
                n.required_minutes - n.minutes
            )
        })
        .collect();
    let silent = untranscribed
        .iter()
        .filter(|(l, _)| languages.contains(l))
        .map(|(l, s)| (*l, s.clone()))
        .chain(
            clips
                .iter()
                .filter(|c| languages.contains(&c.language) && c.text.trim().is_empty())
                .map(|c| (c.language, c.path.display().to_string())),
        );
    missing.extend(silent.map(|(language, sentence)| {
        format!(
            "{}, sentence {sentence}: it has no transcript, record it again",
            language_name(language)
        )
    }));
    Readiness {
        passed: !languages.is_empty() && missing.is_empty(),
        needs,
        missing,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(language: Language, style: &str, seconds: f64) -> Clip {
        Clip {
            path: "x.wav".into(),
            text: "t".into(),
            language,
            style: style.into(),
            seconds,
        }
    }

    /// Exactly the minimum: two minutes of every style and the rest neutral.
    fn minimum(language: Language) -> Vec<Clip> {
        let mut clips: Vec<Clip> = scripts::styles()
            .iter()
            .map(|s| clip(language, &s.id, 120.0))
            .collect();
        let rest = scripts::target_minutes(language) * 60.0 - 120.0 * clips.len() as f64;
        clips.push(clip(language, "neutral", rest.max(0.0)));
        clips
    }

    // covers: REQ-088, REQ-023, REQ-087
    #[test]
    fn readiness_passes_at_the_minimum_and_has_no_maximum() {
        let mut clips = minimum(Language::It);
        clips.extend(minimum(Language::En));
        let both = [Language::It, Language::En];
        let ready = readiness(&clips, &[], &both);
        assert!(ready.passed, "{:?}", ready.missing);
        assert_eq!(ready.needs.len(), 2 * 12);
        // Hours more are welcome.
        clips.extend(std::iter::repeat_n(clip(Language::It, "sad", 15.0), 2000));
        assert!(readiness(&clips, &[], &both).passed);
    }

    // covers: REQ-088, REQ-087
    #[test]
    fn readiness_lists_the_missing_style_and_language() {
        let mut clips = minimum(Language::It);
        clips.retain(|c| c.style != "angry");
        let ready = readiness(&clips, &[], &[Language::It]);
        assert!(!ready.passed);
        assert!(
            ready
                .missing
                .iter()
                .any(|m| m.starts_with("Italian, Angry: 0.0 of 2 minutes")),
            "{:?}",
            ready.missing
        );
        // A language that was not recorded at all.
        let both = readiness(&minimum(Language::It), &[], &[Language::It, Language::En]);
        assert!(!both.passed);
        assert!(both.missing.iter().any(|m| m.starts_with("English, all")));
        assert!(!readiness(&clips, &[], &[]).passed);
    }

    // covers: REQ-088
    #[test]
    fn a_clip_without_a_transcript_blocks_the_training() {
        let mut clips = minimum(Language::It);
        let untranscribed = [(Language::It, "it-0007".to_string())];
        let ready = readiness(&clips, &untranscribed, &[Language::It]);
        assert!(!ready.passed);
        assert!(ready.missing[0].contains("it-0007"));
        let mut empty = clip(Language::It, "sad", 5.0);
        empty.text = " ".into();
        clips.push(empty);
        assert!(!readiness(&clips, &[], &[Language::It]).passed);
        // Another language does not matter if it is not trained.
        let other = [(Language::En, "en-0001".to_string())];
        assert!(readiness(&minimum(Language::It), &other, &[Language::It]).passed);
    }
}
