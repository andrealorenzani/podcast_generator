// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Text normalisation for speech: the owner's pronunciation list, then dates, times,
//! money, percentages, numbers and acronyms, in Italian or English.

mod numbers;

use serde::{Deserialize, Serialize};

use super::Language;
use numbers::{cardinal, decimal, digits, ordinal, year};

/// "Read `word` as `say`".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Pronunciation {
    pub word: String,
    pub say: String,
}

/// Acronyms that are read as words.
const READ_AS_WORDS: [&str; 12] = [
    "NASA", "NATO", "ONU", "UNESCO", "FIAT", "RAI", "UNICEF", "ENEA", "ISTAT", "COVID", "OPEC",
    "LASER",
];

pub fn normalise(text: &str, language: Language, pronunciations: &[Pronunciation]) -> String {
    let text = apply_pronunciations(text, pronunciations);
    let shouting = {
        let letters = text.chars().filter(|c| c.is_alphabetic()).count();
        let upper = text.chars().filter(|c| c.is_uppercase()).count();
        letters > 8 && upper * 10 > letters * 7
    };
    let words: Vec<String> = text
        .split_whitespace()
        .map(|word| normalise_word(word, language, shouting))
        .collect();
    words.join(" ")
}

/// Whole-word replacement ignoring case; longer entries first.
fn apply_pronunciations(text: &str, list: &[Pronunciation]) -> String {
    let mut entries: Vec<(Vec<char>, &str)> = list
        .iter()
        .map(|p| (p.word.trim().chars().collect(), p.say.trim()))
        .filter(|(w, _): &(Vec<char>, &str)| !w.is_empty())
        .collect();
    if entries.is_empty() {
        return text.to_string();
    }
    entries.sort_by_key(|(w, _)| std::cmp::Reverse(w.len()));
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let at_start = i == 0 || !chars[i - 1].is_alphanumeric();
        let found = at_start
            .then(|| {
                entries.iter().find(|(word, _)| {
                    chars.len() - i >= word.len()
                        && chars[i..i + word.len()]
                            .iter()
                            .zip(word)
                            .all(|(a, b)| a.to_lowercase().eq(b.to_lowercase()))
                        && chars
                            .get(i + word.len())
                            .is_none_or(|c| !c.is_alphanumeric())
                })
            })
            .flatten();
        match found {
            Some((word, say)) => {
                out.push_str(say);
                i += word.len();
            }
            None => {
                out.push(chars[i]);
                i += 1;
            }
        }
    }
    out
}

/// Splits a word into leading punctuation, core and trailing punctuation.
fn trim_punctuation(word: &str) -> (&str, &str, &str) {
    let keep = |c: char| c.is_alphanumeric() || "€$£%°ºª".contains(c);
    let start = word.find(keep).unwrap_or(word.len());
    let end = word
        .char_indices()
        .rev()
        .find(|(_, c)| keep(*c))
        .map_or(start, |(i, c)| i + c.len_utf8());
    (&word[..start], &word[start..end], &word[end..])
}

fn normalise_word(word: &str, language: Language, shouting: bool) -> String {
    let (before, core, after) = trim_punctuation(word);
    if core.is_empty() {
        return word.to_string();
    }
    let spoken = if core.chars().any(|c| c.is_ascii_digit()) {
        spoken_numeric(core, language)
    } else if !shouting && is_acronym(core) {
        spell(core, language)
    } else {
        core.to_string()
    };
    format!("{before}{spoken}{after}")
}

fn is_acronym(word: &str) -> bool {
    let letters: String = word.chars().filter(|c| *c != '.').collect();
    (2..=5).contains(&letters.chars().count())
        && letters.chars().all(|c| c.is_ascii_uppercase())
        && !READ_AS_WORDS.contains(&letters.as_str())
}

fn spell(word: &str, language: Language) -> String {
    const ITALIAN: [&str; 26] = [
        "a",
        "bi",
        "ci",
        "di",
        "e",
        "effe",
        "gi",
        "acca",
        "i",
        "i lunga",
        "cappa",
        "elle",
        "emme",
        "enne",
        "o",
        "pi",
        "cu",
        "erre",
        "esse",
        "ti",
        "u",
        "vu",
        "doppia vu",
        "ics",
        "ipsilon",
        "zeta",
    ];
    word.chars()
        .filter(char::is_ascii_uppercase)
        .map(|c| match language {
            Language::It => ITALIAN[(c as u8 - b'A') as usize].to_string(),
            Language::En => c.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn month_name(month: u64, language: Language) -> &'static str {
    const IT: [&str; 12] = [
        "gennaio",
        "febbraio",
        "marzo",
        "aprile",
        "maggio",
        "giugno",
        "luglio",
        "agosto",
        "settembre",
        "ottobre",
        "novembre",
        "dicembre",
    ];
    const EN: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let index = (month.clamp(1, 12) - 1) as usize;
    match language {
        Language::It => IT[index],
        Language::En => EN[index],
    }
}

fn number(text: &str) -> Option<u64> {
    (!text.is_empty() && text.len() <= 15 && text.bytes().all(|b| b.is_ascii_digit()))
        .then(|| text.parse().ok())
        .flatten()
}

fn date(core: &str, language: Language) -> Option<String> {
    let separator = if core.contains('/') { '/' } else { '-' };
    let parts: Vec<&str> = core.split(separator).collect();
    let [a, b, c] = parts[..] else { return None };
    let (day, month, full_year) = if a.len() == 4 {
        (number(c)?, number(b)?, number(a)?)
    } else if c.len() == 4 {
        let (first, second) = (number(a)?, number(b)?);
        // English reads month first unless that is impossible.
        if language == Language::En && first <= 12 {
            (second, first, number(c)?)
        } else {
            (first, second, number(c)?)
        }
    } else {
        return None;
    };
    if !(1..=31).contains(&day) || !(1..=12).contains(&month) {
        return None;
    }
    let month = month_name(month, language);
    Some(match language {
        Language::It => {
            let day = if day == 1 {
                "primo".to_string()
            } else {
                cardinal(day, language)
            };
            format!("{day} {month} {}", cardinal(full_year, language))
        }
        Language::En => format!("{month} {}, {}", ordinal(day, language), year(full_year)),
    })
}

fn time(core: &str, language: Language) -> Option<String> {
    let (h, m) = core.split_once(':')?;
    if m.len() != 2 || h.len() > 2 {
        return None;
    }
    let (h, m) = (number(h)?, number(m)?);
    if h > 23 || m > 59 {
        return None;
    }
    let hour = cardinal(h, language);
    Some(match (language, m) {
        (_, 0) => hour,
        (Language::It, _) => format!("{hour} e {}", cardinal(m, language)),
        (Language::En, 1..=9) => format!("{hour} oh {}", cardinal(m, language)),
        (Language::En, _) => format!("{hour} {}", cardinal(m, language)),
    })
}

/// A number with the separators of the language, for example `1.234,5` in Italian.
fn quantity(core: &str, language: Language) -> Option<String> {
    let (thousands, point) = match language {
        Language::It => ('.', ','),
        Language::En => (',', '.'),
    };
    let (whole, fraction) = match core.split_once(point) {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (core, None),
    };
    let groups: Vec<&str> = whole.split(thousands).collect();
    let grouped = groups.len() > 1;
    if grouped && (groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3)) {
        return None;
    }
    let plain: String = groups.concat();
    if plain.is_empty() || !plain.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Leading zeros and very long runs (codes, phone numbers) are read digit by digit.
    let whole = match number(&plain) {
        Some(n) if (plain.len() == 1 || !plain.starts_with('0')) && plain.len() <= 12 => {
            let is_year = !grouped && fraction.is_none() && plain.len() == 4;
            if is_year && language == Language::En && (1100..=2099).contains(&n) {
                year(n)
            } else {
                cardinal(n, language)
            }
        }
        _ => digits(&plain, language),
    };
    match fraction {
        None => Some(whole),
        Some(f) if !f.is_empty() && f.bytes().all(|b| b.is_ascii_digit()) => {
            Some(decimal(&whole, f, language))
        }
        Some(_) => None,
    }
}

fn spoken_numeric(core: &str, language: Language) -> String {
    let it = language == Language::It;
    if let Some(spoken) = date(core, language).or_else(|| time(core, language)) {
        return spoken;
    }
    if let Some(value) = core.strip_suffix('%')
        && let Some(n) = quantity(value, language)
    {
        return format!("{n} {}", if it { "per cento" } else { "percent" });
    }
    for (symbol, italian, english) in [
        ('€', "euro", "euros"),
        ('$', "dollari", "dollars"),
        ('£', "sterline", "pounds"),
    ] {
        let value = core
            .strip_prefix(symbol)
            .or_else(|| core.strip_suffix(symbol));
        if let Some(n) = value.and_then(|v| quantity(v, language)) {
            return format!("{n} {}", if it { italian } else { english });
        }
    }
    if it {
        let feminine = core.strip_suffix('ª');
        let masculine = core.strip_suffix('º').or_else(|| core.strip_suffix('°'));
        if let Some(n) = feminine.or(masculine).and_then(number) {
            let word = ordinal(n, language);
            return match (feminine, word.strip_suffix('o')) {
                (Some(_), Some(stem)) => format!("{stem}a"),
                _ => word,
            };
        }
    } else {
        for suffix in ["st", "nd", "rd", "th"] {
            if let Some(n) = core.strip_suffix(suffix).and_then(number) {
                return ordinal(n, language);
            }
        }
    }
    if let Some(spoken) = quantity(core, language) {
        return spoken;
    }
    // Mixed words such as "MP3" or "3-4": handle each run of digits on its own.
    let mut parts: Vec<String> = Vec::new();
    let mut run = String::new();
    let mut digit_run = false;
    let flush = |run: &mut String, digit_run: bool, parts: &mut Vec<String>| {
        if run.is_empty() {
            return;
        }
        let piece = std::mem::take(run);
        if digit_run {
            parts.push(quantity(&piece, language).unwrap_or_else(|| digits(&piece, language)));
        } else if is_acronym(&piece) {
            parts.push(spell(&piece, language));
        } else if piece != "-" {
            parts.push(piece);
        }
    };
    for c in core.chars() {
        if c.is_ascii_digit() != digit_run {
            flush(&mut run, digit_run, &mut parts);
            digit_run = c.is_ascii_digit();
        }
        run.push(c);
    }
    flush(&mut run, digit_run, &mut parts);
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn it(text: &str) -> String {
        normalise(text, Language::It, &[])
    }
    fn en(text: &str) -> String {
        normalise(text, Language::En, &[])
    }

    // covers: REQ-071, REQ-008, REQ-053
    #[test]
    fn numbers_dates_and_acronyms_in_italian() {
        assert_eq!(it("Sono 23."), "Sono ventitré.");
        assert_eq!(it("Il 1/3/2026,"), "Il primo marzo duemilaventisei,");
        assert_eq!(it("il 2026-12-11"), "il undici dicembre duemilaventisei");
        assert_eq!(
            it("1.234,5 metri"),
            "milleduecentotrentaquattro virgola cinque metri"
        );
        assert_eq!(it("il 50% di 20€"), "il cinquanta per cento di venti euro");
        assert_eq!(
            it("alle 10:30 o alle 9:00"),
            "alle dieci e trenta o alle nove"
        );
        assert_eq!(
            it("la 1ª volta, il 3º posto"),
            "la prima volta, il terzo posto"
        );
        assert_eq!(it("la RAI e la TV"), "la RAI e la ti vu");
        assert_eq!(it("MP3 007"), "emme pi tre zero zero sette");
    }

    // covers: REQ-071, REQ-008, REQ-053
    #[test]
    fn numbers_dates_and_acronyms_in_english() {
        assert_eq!(en("I have 23."), "I have twenty-three.");
        assert_eq!(
            en("on 12/11/2026"),
            "on December eleventh, twenty twenty-six"
        );
        assert_eq!(
            en("on 25/12/1999"),
            "on December twenty-fifth, nineteen ninety-nine"
        );
        assert_eq!(
            en("1,234.5 km"),
            "one thousand two hundred thirty-four point five km"
        );
        assert_eq!(
            en("$5 and 3.5%"),
            "five dollars and three point five percent"
        );
        assert_eq!(en("at 10:05 on the 2nd"), "at ten oh five on the second");
        assert_eq!(en("in 1984"), "in nineteen eighty-four");
        assert_eq!(en("the USA and NASA"), "the U S A and NASA");
        assert_eq!(en("STOP DOING THAT NOW"), "STOP DOING THAT NOW");
        assert_eq!(en("pages 3-4"), "pages three four");
    }

    // covers: REQ-071
    #[test]
    fn pronunciation_list_replaces_whole_words() {
        let list = vec![
            Pronunciation {
                word: "Qwen".into(),
                say: "kwen".into(),
            },
            Pronunciation {
                word: "Qwen three".into(),
                say: "kwen tree".into(),
            },
            Pronunciation {
                word: " ".into(),
                say: "x".into(),
            },
        ];
        assert_eq!(
            normalise("qwen, Qwen three, Qwenny", Language::En, &list),
            "kwen, kwen tree, Qwenny"
        );
    }

    #[test]
    fn odd_input_is_left_readable() {
        for text in [
            "",
            "...",
            "1.2.3.4",
            "99/99/9999",
            "25:99",
            "€",
            "%",
            "12345678901234567890",
        ] {
            let _ = it(text);
            let _ = en(text);
        }
    }
}
