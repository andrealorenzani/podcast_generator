// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Numbers written out in words.

use crate::text::Language;

const IT_UNITS: [&str; 20] = [
    "zero",
    "uno",
    "due",
    "tre",
    "quattro",
    "cinque",
    "sei",
    "sette",
    "otto",
    "nove",
    "dieci",
    "undici",
    "dodici",
    "tredici",
    "quattordici",
    "quindici",
    "sedici",
    "diciassette",
    "diciotto",
    "diciannove",
];
const IT_TENS: [&str; 8] = [
    "venti",
    "trenta",
    "quaranta",
    "cinquanta",
    "sessanta",
    "settanta",
    "ottanta",
    "novanta",
];
const EN_UNITS: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const EN_TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];

fn italian_below_1000(n: u64) -> String {
    let (hundreds, rest) = (n / 100, n % 100);
    let mut out = String::new();
    if hundreds > 0 {
        if hundreds > 1 {
            out.push_str(IT_UNITS[hundreds as usize]);
        }
        // "cento" loses its vowel before "otto" and "ottanta".
        out.push_str(if rest == 8 || (80..90).contains(&rest) {
            "cent"
        } else {
            "cento"
        });
    }
    if rest >= 20 {
        let tens = IT_TENS[(rest / 10 - 2) as usize];
        let unit = rest % 10;
        // "venti" + "uno" = "ventuno".
        if unit == 1 || unit == 8 {
            out.push_str(&tens[..tens.len() - 1]);
        } else {
            out.push_str(tens);
        }
        match unit {
            0 => {}
            3 => out.push_str("tré"),
            _ => out.push_str(IT_UNITS[unit as usize]),
        }
    } else if rest == 3 && hundreds > 0 {
        out.push_str("tré");
    } else if rest > 0 || hundreds == 0 {
        out.push_str(IT_UNITS[rest as usize]);
    }
    out
}

fn italian(n: u64) -> String {
    if n < 1_000 {
        return italian_below_1000(n);
    }
    if n < 1_000_000 {
        let thousands = n / 1_000;
        let mut out = if thousands == 1 {
            "mille".to_string()
        } else {
            format!("{}mila", italian_below_1000(thousands).replace('é', "e"))
        };
        if !n.is_multiple_of(1_000) {
            out.push_str(&italian_below_1000(n % 1_000));
        }
        return out;
    }
    let (unit, one, many) = if n < 1_000_000_000 {
        (1_000_000, "un milione", "milioni")
    } else {
        (1_000_000_000, "un miliardo", "miliardi")
    };
    let head = match n / unit {
        1 => one.to_string(),
        k => format!("{} {many}", italian(k)),
    };
    match n % unit {
        0 => head,
        rest => format!("{head} {}", italian(rest)),
    }
}

fn english(n: u64) -> String {
    match n {
        0..=19 => EN_UNITS[n as usize].to_string(),
        20..=99 => {
            let tens = EN_TENS[(n / 10 - 2) as usize];
            match n % 10 {
                0 => tens.to_string(),
                unit => format!("{tens}-{}", EN_UNITS[unit as usize]),
            }
        }
        _ => {
            let (unit, name) = match n {
                100..=999 => (100, "hundred"),
                1_000..=999_999 => (1_000, "thousand"),
                1_000_000..=999_999_999 => (1_000_000, "million"),
                _ => (1_000_000_000, "billion"),
            };
            let head = format!("{} {name}", english(n / unit));
            match n % unit {
                0 => head,
                rest => format!("{head} {}", english(rest)),
            }
        }
    }
}

/// A whole number below one thousand billion.
pub(super) fn cardinal(n: u64, language: Language) -> String {
    let n = n.min(999_999_999_999);
    match language {
        Language::It => italian(n),
        Language::En => english(n),
    }
}

/// A run of digits read one by one.
pub(super) fn digits(text: &str, language: Language) -> String {
    text.chars()
        .filter_map(|c| c.to_digit(10))
        .map(|d| cardinal(u64::from(d), language))
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn decimal(whole: &str, fraction: &str, language: Language) -> String {
    match language {
        Language::It => {
            // "3,14" is "tre virgola quattordici"; "3,05" is "tre virgola zero cinque".
            let part = match fraction.parse::<u64>() {
                Ok(n) if fraction.len() <= 2 && !fraction.starts_with('0') => cardinal(n, language),
                _ => digits(fraction, language),
            };
            format!("{whole} virgola {part}")
        }
        Language::En => format!("{whole} point {}", digits(fraction, language)),
    }
}

/// An English year, for example "nineteen eighty-four".
pub(super) fn year(n: u64) -> String {
    let (century, rest) = (n / 100, n % 100);
    if (2000..2010).contains(&n) || !(1100..2100).contains(&n) {
        english(n)
    } else if rest == 0 {
        format!("{} hundred", english(century))
    } else if rest < 10 {
        format!("{} oh {}", english(century), english(rest))
    } else {
        format!("{} {}", english(century), english(rest))
    }
}

pub(super) fn ordinal(n: u64, language: Language) -> String {
    match language {
        Language::It => {
            const FIRST: [&str; 10] = [
                "primo", "secondo", "terzo", "quarto", "quinto", "sesto", "settimo", "ottavo",
                "nono", "decimo",
            ];
            match n {
                1..=10 => FIRST[(n - 1) as usize].to_string(),
                _ => {
                    let word = cardinal(n, language);
                    let stem = match n % 10 {
                        3 => word.replace('é', "e"),
                        6 => word,
                        _ => {
                            let mut w = word;
                            w.pop();
                            w
                        }
                    };
                    format!("{stem}esimo")
                }
            }
        }
        Language::En => {
            let word = cardinal(n, language);
            let split = word.rfind([' ', '-']).map_or(0, |i| i + 1);
            let (head, last) = word.split_at(split);
            let last = match last {
                "one" => "first".to_string(),
                "two" => "second".to_string(),
                "three" => "third".to_string(),
                "five" => "fifth".to_string(),
                "eight" => "eighth".to_string(),
                "nine" => "ninth".to_string(),
                "twelve" => "twelfth".to_string(),
                other => match other.strip_suffix('y') {
                    Some(stem) => format!("{stem}ieth"),
                    None => format!("{other}th"),
                },
            };
            format!("{head}{last}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn italian_words() {
        for (n, word) in [
            (0, "zero"),
            (21, "ventuno"),
            (38, "trentotto"),
            (100, "cento"),
            (103, "centotré"),
            (108, "centotto"),
            (180, "centottanta"),
            (201, "duecentouno"),
            (1000, "mille"),
            (23_000, "ventitremila"),
            (1_000_000, "un milione"),
            (2_000_005, "due milioni cinque"),
            (3_000_000_000, "tre miliardi"),
        ] {
            assert_eq!(cardinal(n, Language::It), word);
        }
        assert_eq!(ordinal(23, Language::It), "ventitreesimo");
        assert_eq!(ordinal(11, Language::It), "undicesimo");
        assert_eq!(
            decimal("tre", "05", Language::It),
            "tre virgola zero cinque"
        );
    }

    #[test]
    fn english_words() {
        for (n, word) in [
            (0, "zero"),
            (40, "forty"),
            (115, "one hundred fifteen"),
            (2_000_001, "two million one"),
            (1_000_000_000, "one billion"),
        ] {
            assert_eq!(cardinal(n, Language::En), word);
        }
        assert_eq!(ordinal(20, Language::En), "twentieth");
        assert_eq!(ordinal(12, Language::En), "twelfth");
        assert_eq!(ordinal(104, Language::En), "one hundred fourth");
        assert_eq!(year(1900), "nineteen hundred");
        assert_eq!(year(1905), "nineteen oh five");
        assert_eq!(year(2005), "two thousand five");
    }
}
