// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The README and the guides are part of the product: the table of contents must reach
//! every chapter, the Usage chapter must link the script guide, and the training guide
//! must cover the eight steps of the training.

use std::path::Path;

fn read(name: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(name))
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// The `## ` headings of a Markdown file, outside code blocks.
fn chapters(text: &str) -> Vec<String> {
    let mut fenced = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        } else if !fenced && let Some(title) = line.strip_prefix("## ") {
            out.push(title.trim().to_string());
        }
    }
    out
}

/// The anchor GitHub gives to a heading.
fn anchor(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

// covers: REQ-141
#[test]
fn the_readme_table_of_contents_follows_the_badges_and_links_every_chapter() {
    let readme = read("README.md");
    let chapters = chapters(&readme);
    let toc = chapters
        .iter()
        .position(|c| c.eq_ignore_ascii_case("table of contents"))
        .expect("the README needs a 'Table of contents' chapter");
    // It comes first: after the badges and before every other chapter.
    assert_eq!(toc, 0, "the table of contents must be the first chapter");
    let start = readme.find("## Table of contents").unwrap();
    let last_badge = readme.rfind("![").unwrap();
    assert!(
        last_badge < start,
        "the badges come before the table of contents"
    );
    let between = &readme[last_badge..start];
    assert!(
        between
            .lines()
            .skip(1)
            .all(|l| l.trim().is_empty() || l.starts_with('#')),
        "nothing but the table of contents follows the badges: {between}"
    );
    let end = readme[start + 3..]
        .find("\n## ")
        .map_or(readme.len(), |at| start + 3 + at);
    let table = &readme[start..end];
    for chapter in &chapters[1..] {
        assert!(
            table.contains(&format!("(#{})", anchor(chapter))),
            "no link to the chapter '{chapter}'"
        );
    }
}

// covers: REQ-142
#[test]
fn usage_links_the_script_guide_which_lists_the_marks_formats_and_errors() {
    let readme = read("README.md");
    let start = readme.find("\n## Usage").expect("a Usage chapter");
    let end = readme[start + 3..]
        .find("\n## ")
        .map_or(readme.len(), |at| start + 3 + at);
    assert!(
        readme[start..end].contains("(docs/script-guide.md"),
        "Usage must link docs/script-guide.md"
    );
    let guide = read("docs/script-guide.md");
    for needle in [
        "[overlap]",
        "[interrupt]",
        "discussion:",
        "<discussion>",
        "emotion=",
    ] {
        assert!(
            guide.contains(needle),
            "the script guide does not explain {needle}"
        );
    }
}

// covers: REQ-148
#[test]
fn the_training_guide_covers_the_material_and_the_eight_steps() {
    let guide = read("docs/training-guide.md");
    let titles = chapters(&guide);
    for n in 1..=8 {
        assert!(
            titles.iter().any(|t| t.starts_with(&format!("Step {n}"))),
            "the training guide has no chapter 'Step {n}'"
        );
    }
    assert!(
        guide.to_lowercase().contains("estimate"),
        "figures in the guide must be marked as estimates"
    );
}
