// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

use super::*;

fn actors() -> Vec<String> {
    vec!["Andrea".into(), "Beatrice".into()]
}

fn spoken(parsed: &Parsed) -> Vec<(String, Vec<String>)> {
    parsed
        .turns
        .iter()
        .map(|t| (t.actor.clone(), t.paragraphs.clone()))
        .collect()
}

const PLAIN: &str = "Andrea: Good morning, Beatrice, how are you?\nBeatrice: All good, and you?\n";
const YAML: &str = "discussion:\n    - Andrea\n        Good morning, Beatrice, how are you?\n    - Beatrice\n        All good, and you?\n";
const XML: &str = "<discussion>\n    <Andrea>Good morning, Beatrice, how are you?</Andrea>\n    <Beatrice>All good, and you?</Beatrice>\n</discussion>\n";

// covers: REQ-042, REQ-046, REQ-048, REQ-049
#[test]
fn the_same_dialogue_gives_the_same_turns_in_each_format() {
    let standard = "discussion:\n  - andrea: \"Good morning, Beatrice, how are you?\"\n  - BEATRICE: All good, and you?\n";
    let mut results = Vec::new();
    for (text, format) in [
        (PLAIN, Format::Plain),
        (YAML, Format::Yaml),
        (standard, Format::Yaml),
        (XML, Format::Xml),
    ] {
        assert_eq!(detect(text), format);
        let parsed = parse(text, None, &actors());
        assert_eq!(parsed.format, format);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        results.push(spoken(&parsed));
    }
    assert_eq!(results[0].len(), 2);
    assert!(results.iter().all(|r| r == &results[0]));
    // The owner can override the detected format.
    let forced = parse(XML, Some(Format::Plain), &actors());
    assert_eq!(forced.format, Format::Plain);
    assert_eq!(forced.turns.len(), 1);
}

// covers: REQ-047
#[test]
fn plain_text_rules() {
    let text = "An introduction.\nandrea: Hello.\nstill me.\n\nSecond paragraph: yes.\nMarco: who am I?\nsee http://example.org\nBeatrice:\nHi.";
    let parsed = parse(text, None, &actors());
    assert_eq!(
        spoken(&parsed),
        vec![
            ("Andrea".into(), vec!["An introduction.".into()]),
            (
                "Andrea".into(),
                vec![
                    "Hello. still me.".into(),
                    "Second paragraph: yes. Marco: who am I? see http://example.org".into()
                ]
            ),
            ("Beatrice".into(), vec!["Hi.".into()]),
        ]
    );
    // Only the unknown name is underlined, and it does not block encoding.
    assert_eq!(parsed.diagnostics.len(), 1);
    assert_eq!(parsed.diagnostics[0].line, 6);
    assert!(parsed.diagnostics[0].message.contains("Marco"));
    assert!(!parsed.has_errors());
    assert!(parse("hello\nworld", None, &[]).has_errors());
}

// covers: REQ-043, REQ-050
#[test]
fn unknown_actors_block_yaml_and_xml() {
    for text in [
        "discussion:\n    - Marco\n        Hello\n",
        "<discussion>\n<Marco>Hello</Marco>\n</discussion>",
    ] {
        let parsed = parse(text, None, &actors());
        assert!(parsed.has_errors());
        assert_eq!(parsed.diagnostics.len(), 1, "{:?}", parsed.diagnostics);
        assert_eq!(parsed.diagnostics[0].line, 2);
        assert!(parsed.diagnostics[0].message.contains("Andrea, Beatrice"));
    }
}

// covers: REQ-043
#[test]
fn problems_are_reported_with_their_line() {
    let cases = [
        ("<discussion>\n<Andrea>Hello\n", "not closed"),
        (
            "<discussion>\n<Andrea>Hello</Beatrice>\n</discussion>",
            "broken",
        ),
        (
            "<discussion>\n<Andrea></Andrea>\n</discussion>",
            "says nothing",
        ),
        ("<discussion>\n<Andrea/>\n</discussion>", "says nothing"),
        (
            "<discussion>\nloose text\n</discussion>",
            "between an actor's tags",
        ),
        ("<talk>\n</talk>", "one <discussion>"),
        (
            "<!DOCTYPE x [<!ENTITY a \"b\">]>\n<discussion/>",
            "not allowed",
        ),
        (
            "<discussion><Andrea>&nope;x</Andrea></discussion>",
            "unknown entity",
        ),
        (
            "<discussion><Andrea><b>x</b></Andrea></discussion>",
            "inside a turn",
        ),
        ("<?xml version=\"1.0\"?>", "must start"),
        ("discussion:\nAndrea says hi\n", "start a turn"),
        ("discussion:\n    -\n        x\n", "after '-'"),
        (
            "discussion:\n    - Andrea\n    - Beatrice\n        x",
            "says nothing",
        ),
        ("Andrea:\n", "says nothing"),
    ];
    for (text, expected) in cases {
        let parsed = parse(text, None, &actors());
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.message.contains(expected)),
            "{text:?}: {:?}",
            parsed.diagnostics
        );
        assert!(parsed.diagnostics.iter().all(|d| d.line >= 1));
    }
    let parsed = parse("hello", Some(Format::Yaml), &actors());
    assert!(parsed.has_errors());
    assert!(parse("", Some(Format::Yaml), &actors()).has_errors());
}

// covers: REQ-049
#[test]
fn xml_entities_comments_and_paragraphs() {
    let text = "<?xml version=\"1.0\"?>\n<!-- note -->\n<discussion>\n  <Andrea>Tom &amp; Jerry &#233; <![CDATA[<ok>]]>\n\n  Again &lt;&gt;&quot;&apos;</Andrea>\n</discussion>";
    let parsed = parse(text, None, &actors());
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert_eq!(
        parsed.turns[0].paragraphs,
        vec!["Tom & Jerry é <ok>".to_string(), "Again <>\"'".to_string()]
    );
}

#[test]
fn yaml_blocks_quotes_and_comments() {
    let text = "# episode\ndiscussion:\n  # who\n  - Andrea: |\n      One.\n\n      Two - not an item.\n  - Beatrice: 'It''s me'\n";
    let parsed = parse(text, None, &actors());
    assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
    assert_eq!(
        parsed.turns[0].paragraphs,
        vec!["One.", "Two - not an item."]
    );
    assert_eq!(parsed.turns[1].paragraphs, vec!["It's me"]);
}

// covers: REQ-050
#[test]
fn broken_input_never_panics() {
    let pieces = [
        "<",
        ">",
        "</",
        "&",
        ";",
        "\"",
        "'",
        "-",
        ":",
        " ",
        "\n",
        "\t",
        "discussion",
        "Andrea",
        "é",
        "\u{0}",
        "<!",
        "[CDATA[",
        "?",
        "#",
        "|",
        "/",
    ];
    // A fixed pseudo-random walk: reproducible, no external crate.
    let mut state = 0x2545_f491_4f6c_dd1du64;
    for _ in 0..1500 {
        let mut text = String::new();
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let length = state % 40;
        for _ in 0..length {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            text.push_str(pieces[(state % pieces.len() as u64) as usize]);
        }
        for format in [Format::Plain, Format::Yaml, Format::Xml] {
            let parsed = parse(&text, Some(format), &actors());
            let _ = parsed.estimated_seconds();
            let _ = insert_turn(&text, format, "Andrea");
            let _ = rename_in_text(&text, format, "Andrea", "Zoe");
        }
    }
    let long = "a".repeat(200_000);
    assert_eq!(parse(&long, None, &actors()).turns.len(), 1);
}

#[test]
fn size_limits() {
    let huge = "a".repeat(MAX_TEXT_BYTES + 1);
    assert!(parse(&huge, None, &actors()).has_errors());
    let many = "Andrea: x\n".repeat(MAX_TURNS + 1);
    let parsed = parse(&many, None, &actors());
    assert!(parsed.has_errors());
    assert_eq!(parsed.turns.len(), MAX_TURNS);
}

// covers: REQ-041
#[test]
fn a_thousand_turns_parse_quickly() {
    let text = "Andrea: Good morning, how are you today, my friend?\n".repeat(1_000);
    let started = std::time::Instant::now();
    let parsed = parse(&text, None, &actors());
    // The target is 50 ms in a release build; this is a generous bound for a test build.
    assert!(started.elapsed().as_millis() < 1_000);
    assert_eq!(parsed.turns.len(), 1_000);
}

// covers: REQ-045
#[test]
fn estimated_length_grows_with_the_text() {
    let parsed = parse(PLAIN, None, &actors());
    assert!((parsed.estimated_seconds() - (9.0 / 2.5 + 0.9)).abs() < 1.0);
}

// covers: REQ-044
#[test]
fn a_new_turn_is_written_in_the_current_format() {
    for format in [Format::Plain, Format::Yaml, Format::Xml] {
        for start in [
            "",
            match format {
                Format::Plain => PLAIN,
                Format::Yaml => YAML,
                Format::Xml => XML,
            },
        ] {
            let (text, cursor) = insert_turn(start, format, "Andrea");
            // Typing at the cursor adds a turn for that actor.
            let units: Vec<u16> = text.encode_utf16().collect();
            let typed = format!(
                "{}New words{}",
                String::from_utf16(&units[..cursor]).unwrap(),
                String::from_utf16(&units[cursor..]).unwrap()
            );
            let parsed = parse(&typed, Some(format), &actors());
            assert!(!parsed.has_errors(), "{typed:?} {:?}", parsed.diagnostics);
            let last = parsed.turns.last().unwrap();
            assert_eq!(last.actor, "Andrea");
            assert_eq!(last.paragraphs.last().unwrap(), "New words");
        }
    }
    let (text, _) = insert_turn("<broken", Format::Xml, "Andrea");
    assert!(text.contains("<Andrea></Andrea>"));
}

// covers: REQ-063
#[test]
fn renaming_changes_only_the_speaker_marks() {
    for (text, format) in [
        (PLAIN, Format::Plain),
        (YAML, Format::Yaml),
        (XML, Format::Xml),
    ] {
        let (renamed, count) = rename_in_text(text, format, "beatrice", "Bea");
        assert!(count >= 1);
        let parsed = parse(&renamed, Some(format), &["Andrea".into(), "Bea".into()]);
        assert!(!parsed.has_errors());
        assert_eq!(parsed.turns[1].actor, "Bea");
        // "Beatrice" spoken by Andrea stays.
        assert!(parsed.turns[0].paragraphs[0].contains("Beatrice"));
    }
    assert_eq!(
        rename_in_text("Andreas: x", Format::Plain, "Andrea", "Bo").1,
        0
    );
}

// covers: REQ-096, REQ-046
#[test]
fn overlap_mark_same_turns_in_all_formats() {
    let plain = "Andrea: So I was saying\nBeatrice: [overlap] Yes, yes.\nAndrea: [INTERRUPT]Wait, listen.\n";
    let yaml = "discussion:\n    - Andrea\n        So I was saying\n    - Beatrice\n        [overlap]\n        Yes, yes.\n    - Andrea: \"[interrupt] Wait, listen.\"\n";
    let xml = "<discussion>\n<Andrea>So I was saying</Andrea>\n<Beatrice overlap=\"yes\">Yes, yes.</Beatrice>\n<Andrea interrupt=\"yes\" overlap=\"no\" mood=\"x\">Wait, listen.</Andrea>\n</discussion>";
    let read = |text: &str| {
        let parsed = parse(text, None, &actors());
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let links: Vec<Link> = parsed.turns.iter().map(|t| t.link).collect();
        (spoken(&parsed), links)
    };
    let expected = read(plain);
    assert_eq!(
        expected.1,
        vec![Link::Sequential, Link::Overlap, Link::Interrupt]
    );
    assert_eq!(expected.0[1].1, vec!["Yes, yes.".to_string()]);
    assert_eq!(expected.0[2].1, vec!["Wait, listen.".to_string()]);
    assert_eq!(read(yaml), expected);
    assert_eq!(read(xml), expected);
    // Brackets elsewhere, and in XML text, are just text.
    let parsed = parse("Andrea: Say [overlap] aloud.", None, &actors());
    assert_eq!(parsed.turns[0].paragraphs[0], "Say [overlap] aloud.");
    let parsed = parse(
        "<discussion><Andrea>[interrupt] no</Andrea></discussion>",
        None,
        &actors(),
    );
    assert_eq!(parsed.turns[0].link, Link::Sequential);
    // A mark with nothing to say is an empty turn.
    let parsed = parse("Andrea: Hi.\nBeatrice: [interrupt]\n", None, &actors());
    assert_eq!(parsed.turns.len(), 1);
    assert!(parsed.diagnostics[0].message.contains("says nothing"));
}

// covers: REQ-098, REQ-043
#[test]
fn mark_on_first_turn_is_error() {
    for text in [
        "Andrea: [overlap] Hello.\nBeatrice: Hi.",
        "discussion:\n    - Andrea: \"[interrupt] Hello.\"\n",
        "<discussion>\n<Andrea interrupt=\"yes\">Hello.</Andrea>\n</discussion>",
        "<discussion>\n<Andrea overlap=\"yes\"/>\n<Andrea overlap=\"yes\">Hello.</Andrea></discussion>",
    ] {
        let parsed = parse(text, None, &actors());
        assert!(parsed.has_errors(), "{text}");
        assert!(
            parsed
                .diagnostics
                .iter()
                .any(|d| d.message.contains("first turn")),
            "{:?}",
            parsed.diagnostics
        );
    }
    // Both marks, or a value that is not yes, are errors on their line.
    for (text, word) in [
        (
            "Andrea: Hi.\nBeatrice: [overlap] [interrupt] No.",
            "only one",
        ),
        (
            "<discussion><Andrea>Hi.</Andrea>\n<Beatrice overlap=\"yes\" interrupt=\"yes\">No.</Beatrice></discussion>",
            "only one",
        ),
        (
            "<discussion><Andrea>Hi.</Andrea>\n<Beatrice overlap=\"true\">No.</Beatrice></discussion>",
            "overlap=\"yes\"",
        ),
        (
            "<discussion><Andrea>Hi.</Andrea>\n<Beatrice overlap>No.</Beatrice></discussion>",
            "broken",
        ),
    ] {
        let parsed = parse(text, None, &actors());
        let found = parsed.diagnostics.iter().find(|d| d.message.contains(word));
        assert_eq!(
            found.map(|d| d.line),
            Some(2),
            "{text} {:?}",
            parsed.diagnostics
        );
        assert!(parsed.has_errors());
    }
}

// covers: REQ-098
#[test]
fn status_counts_overlaps() {
    let text = "Andrea: One.\nBeatrice: [overlap] Two.\nAndrea: [interrupt] Three.\nBeatrice: [overlap] Four.";
    let parsed = parse(text, None, &actors());
    assert_eq!(parsed.count(Link::Overlap), 2);
    assert_eq!(parsed.count(Link::Interrupt), 1);
}

const MARKED: &str = "Andrea: First line, with a & b < c.\nBeatrice: [overlap] I agree.\n\nAnd a second paragraph.\nAndrea: [interrupt] Stop!\n";

fn shape(parsed: &Parsed) -> Vec<(String, Vec<String>, Link)> {
    parsed
        .turns
        .iter()
        .map(|t| (t.actor.clone(), t.paragraphs.clone(), t.link))
        .collect()
}

// covers: REQ-046, REQ-134
#[test]
fn render_round_trips_each_format() {
    let original = parse(MARKED, Some(Format::Plain), &actors());
    assert!(
        original.diagnostics.is_empty(),
        "{:?}",
        original.diagnostics
    );
    assert_eq!(original.count(Link::Overlap), 1);
    assert_eq!(original.count(Link::Interrupt), 1);
    for format in [Format::Plain, Format::Yaml, Format::Xml] {
        let text = render(&original.turns, format);
        let again = parse(&text, Some(format), &actors());
        assert!(
            again.diagnostics.is_empty(),
            "{format:?}: {:?}",
            again.diagnostics
        );
        assert_eq!(shape(&again), shape(&original), "{format:?}");
        assert_eq!(detect(&text), format);
    }
}

// covers: REQ-134, REQ-046
#[test]
fn reformat_keeps_turns_and_marks_only() {
    let with_comments = "# a comment\ndiscussion:\n    # another\n    - Andrea\n        Hello.\n    - Beatrice\n        [overlap] Hi.\n";
    let xml = reformat(with_comments, Format::Yaml, Format::Xml, &actors()).unwrap();
    assert!(!xml.contains("comment"));
    assert!(xml.contains("<Beatrice overlap=\"yes\">"));
    let back = reformat(&xml, Format::Xml, Format::Plain, &actors()).unwrap();
    assert_eq!(back, "Andrea: Hello.\n\nBeatrice: [overlap] Hi.\n");
    let original = parse(with_comments, Some(Format::Yaml), &actors());
    assert_eq!(
        shape(&parse(&back, Some(Format::Plain), &actors())),
        shape(&original)
    );
}

// covers: REQ-134, REQ-043
#[test]
fn unreadable_text_is_not_changed() {
    let broken = "<discussion>\n    <Andrea>Hello\n";
    let errors = reformat(broken, Format::Xml, Format::Plain, &actors()).unwrap_err();
    assert!(!errors.is_empty());
    assert!(errors.iter().all(|d| d.severity == Severity::Error));
    // A warning alone (a turn that says nothing) does not stop the change.
    let empty_turn = "Andrea: Hello.\nBeatrice:\n";
    assert_eq!(
        reformat(empty_turn, Format::Plain, Format::Yaml, &actors()).unwrap(),
        "discussion:\n    - Andrea\n        Hello.\n"
    );
}

fn emotions(parsed: &Parsed) -> Vec<(Option<String>, Link, String)> {
    parsed
        .turns
        .iter()
        .map(|t| (t.emotion.clone(), t.link, t.paragraphs[0].clone()))
        .collect()
}

// covers: REQ-143
#[test]
fn an_emotion_tag_is_read_in_the_three_formats() {
    let plain = "Andrea: [Cheerful] Good morning.\nBeatrice: [interrupt] [serious] No.\nAndrea: [whispered][overlap] Shh.\nBeatrice: Plain.\n";
    let yaml = "discussion:\n    - Andrea\n        [cheerful] Good morning.\n    - Beatrice\n        [interrupt] [SERIOUS] No.\n    - Andrea\n        [overlap] [whispered] Shh.\n    - Beatrice\n        Plain.\n";
    let xml = "<discussion>\n<Andrea emotion=\"cheerful\">Good morning.</Andrea>\n<Beatrice interrupt=\"yes\" emotion=\"Serious\">No.</Beatrice>\n<Andrea overlap=\"yes\" emotion=\"whispered\">Shh.</Andrea>\n<Beatrice>Plain.</Beatrice>\n</discussion>\n";
    let expected = vec![
        (
            Some("cheerful".to_string()),
            Link::Sequential,
            "Good morning.".to_string(),
        ),
        (
            Some("serious".to_string()),
            Link::Interrupt,
            "No.".to_string(),
        ),
        (
            Some("whispered".to_string()),
            Link::Overlap,
            "Shh.".to_string(),
        ),
        (None, Link::Sequential, "Plain.".to_string()),
    ];
    for (text, format) in [
        (plain, Format::Plain),
        (yaml, Format::Yaml),
        (xml, Format::Xml),
    ] {
        let parsed = parse(text, Some(format), &actors());
        assert!(
            parsed.diagnostics.is_empty(),
            "{format:?}: {:?}",
            parsed.diagnostics
        );
        assert_eq!(emotions(&parsed), expected, "{format:?}");
    }
}

// covers: REQ-143, REQ-043
#[test]
fn an_unknown_or_doubled_emotion_tag_is_an_error() {
    for (text, format) in [
        ("Andrea: [furious] Hello.", Format::Plain),
        (
            "discussion:\n    - Andrea\n        [furious] Hello.\n",
            Format::Yaml,
        ),
        (
            "<discussion><Andrea emotion=\"furious\">Hello.</Andrea></discussion>",
            Format::Xml,
        ),
    ] {
        let parsed = parse(text, Some(format), &actors());
        assert!(parsed.has_errors(), "{format:?}");
        let message = &parsed.diagnostics[0].message;
        assert!(
            message.contains("furious") && message.contains("cheerful"),
            "{message}"
        );
    }
    let two = parse(
        "Andrea: [sad] [tender] Hello.",
        Some(Format::Plain),
        &actors(),
    );
    assert!(two.has_errors());
    // Text that only looks like a tag is spoken as before.
    let spoken = parse("Andrea: [1] See you.", Some(Format::Plain), &actors());
    assert!(!spoken.has_errors());
    assert_eq!(spoken.turns[0].paragraphs[0], "[1] See you.");
}

// covers: REQ-134, REQ-143
#[test]
fn rewriting_the_format_keeps_the_emotion_tags() {
    let text = "Andrea: [cheerful] Good morning.\nBeatrice: [overlap] [sad] Oh.\n";
    let original = parse(text, Some(Format::Plain), &actors());
    let mut current = text.to_string();
    let mut from = Format::Plain;
    for to in [Format::Xml, Format::Yaml, Format::Plain] {
        current = reformat(&current, from, to, &actors()).unwrap();
        from = to;
        let again = parse(&current, Some(to), &actors());
        assert_eq!(emotions(&again), emotions(&original), "{to:?}");
    }
}

/// The blocks opened by "```example" in a guide: complete scripts, with actors Andrea and
/// Beatrice, that the app must read without errors.
fn example_blocks(guide: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut open: Option<String> = None;
    for line in guide.lines() {
        match (&mut open, line.trim_end()) {
            (None, "```example") => open = Some(String::new()),
            (Some(_), "```") => blocks.extend(open.take()),
            (Some(block), text) => {
                block.push_str(text);
                block.push('\n');
            }
            (None, _) => {}
        }
    }
    blocks
}

// covers: REQ-145, REQ-142
#[test]
fn the_script_guide_examples_are_read_without_errors_and_every_tag_is_listed() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/script-guide.md");
    let guide = std::fs::read_to_string(path).expect("docs/script-guide.md must exist");
    let blocks = example_blocks(&guide);
    assert!(
        !blocks.is_empty(),
        "the guide needs an example script in a block opened by ```example"
    );
    for block in &blocks {
        let parsed = parse(block, None, &actors());
        assert!(
            parsed.diagnostics.is_empty(),
            "example of the guide: {:?}\n{block}",
            parsed.diagnostics
        );
        assert!(!parsed.turns.is_empty());
    }
    // The generated example must show an emotion tag, so the reader sees how it is used.
    assert!(blocks.iter().any(|b| {
        parse(b, None, &actors())
            .turns
            .iter()
            .any(|t| t.emotion.is_some())
    }));
    for tag in emotion_tags() {
        assert!(
            guide.contains(&format!("[{tag}]")),
            "tag [{tag}] is not in the guide"
        );
    }
}
