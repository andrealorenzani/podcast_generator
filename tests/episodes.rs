// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The episode generator is a development-environment tool (a command, an agent and the helper
//! `scripts/episode.sh`), not part of the app. The helper is tested by running it; the rules of
//! the command and of the actor are checked as text; the script it writes must pass the app's
//! own parser. Fixtures hold fake actors only: the real actor files are private.
#![cfg(unix)]

use podcast_generator::text::{self, Format};
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixtures() -> PathBuf {
    root().join("tests/fixtures/episodes")
}

fn actors_dir() -> PathBuf {
    fixtures().join("actors")
}

/// Runs the helper: exit code and standard output + error.
fn run(args: &[&str]) -> (i32, String) {
    let out = Command::new(root().join("scripts/episode.sh"))
        .args(args)
        .current_dir(root())
        .output()
        .expect("the helper runs");
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap_or(-1), text)
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

fn read(name: &str) -> String {
    std::fs::read_to_string(root().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

const TOPIC: &str = "The history of old stone bridges in Europe, how the builders chose the materials, why many of them still stand after eight hundred years, and what modern engineers learn from them today.";

// covers: REQ-149
#[test]
fn inputs_refuse_missing_or_invalid_input() {
    let dir = actors_dir();
    let d = s(&dir);
    let (code, out) = run(&["inputs", "20", d, TOPIC, "Alice", "Bob"]);
    assert_eq!((code, out.trim()), (0, "host=Alice"), "{out}");
    for (args, named) in [
        (vec!["inputs", "0", d, TOPIC, "Alice", "Bob"], "minutes"),
        (vec!["inputs", "abc", d, TOPIC, "Alice", "Bob"], "minutes"),
        (vec!["inputs", "999", d, TOPIC, "Alice", "Bob"], "minutes"),
        (
            vec!["inputs", "20", d, "too short", "Alice", "Bob"],
            "topic",
        ),
        (vec!["inputs", "20", d, TOPIC, "Alice"], "two actors"),
        (vec!["inputs", "20", d, TOPIC, "Alice", "alice"], "twice"),
        (vec!["inputs", "20", d, TOPIC, "Alice", "Carol"], "Carol"),
        (
            vec!["inputs", "20", "/nonexistent", TOPIC, "Alice", "Bob"],
            "folder",
        ),
        (vec!["inputs", "20"], "needs"),
    ] {
        let (code, out) = run(&args);
        assert_eq!(code, 1, "{args:?}: {out}");
        assert!(out.contains(named), "{args:?} must name '{named}': {out}");
    }
    assert_eq!(run(&[]).0, 2);
    assert_eq!(run(&["nothing"]).0, 2);
}

// covers: REQ-150
#[test]
fn actors_come_only_from_the_actor_folder_and_the_first_is_host() {
    let dir = actors_dir();
    let (code, out) = run(&["actors", s(&dir), "Bob", "Alice"]);
    assert_eq!((code, out.trim()), (0, "host=Bob"));
    let (code, out) = run(&["actors", s(&dir), "Bob", "../Alice"]);
    assert_eq!(code, 1, "{out}");
    // a file that is not an *.actor.md is not an actor
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("Dan.md"), "x").unwrap();
    std::fs::write(tmp.path().join("Eve.actor.md"), "x").unwrap();
    let (code, out) = run(&["actors", s(tmp.path()), "Eve", "Dan"]);
    assert_eq!(code, 1, "{out}");
    let command = read(".claude/commands/generate-episode.md");
    assert!(command.contains("the first is the host"));
    assert!(command.contains("podcast_secret_files/<Name>.actor.md"));
    assert!(read(".claude/agents/episode-actor.md").contains("you are the host"));
}

// covers: REQ-151
#[test]
fn actor_contexts_are_kept_by_resume_rules_in_command() {
    let command = read(".claude/commands/generate-episode.md");
    assert!(command.contains("Never spawn an actor twice"));
    assert!(command.contains("never stop one before `END`"));
    assert!(command.contains("separate context"));
    assert!(command.contains("SendMessage"));
    let agent = read(".claude/agents/episode-actor.md");
    assert!(agent.contains("model: haiku"));
    assert!(agent.contains("You keep your own context") || agent.contains("keep your own context"));
    assert!(agent.contains("`END`"));
}

// covers: REQ-152
#[test]
fn search_queries_are_topic_terms_only_in_the_rules() {
    let agent = read(".claude/agents/episode-actor.md");
    assert!(agent.contains("tools: WebSearch, WebFetch"));
    assert!(agent.contains("topic terms only"));
    assert!(agent.contains("never a personal detail"));
    assert!(agent.contains("authoritative sources"));
    assert!(agent.contains("RESEARCH"));
    // the actor cannot read or write files: only search tools
    let front = agent.split("---").nth(1).unwrap();
    for tool in ["Read", "Write", "Edit", "Bash"] {
        assert!(!front.contains(tool), "the actor must not have {tool}");
    }
    assert!(read(".claude/commands/generate-episode.md").contains("personal details"));
}

// covers: REQ-153
#[test]
fn append_takes_turns_of_any_length_and_places_cut_ins() {
    let tmp = tempfile::tempdir().unwrap();
    let rec = tmp.path().join("r.record.md");
    let r = s(&rec);
    let long = "word ".repeat(200);
    assert_eq!(
        run(&[
            "append",
            r,
            "Alice",
            "Bob",
            "speak",
            "cheerful",
            long.trim()
        ]),
        (0, "n=1\n".into())
    );
    let draft = "I think the old bridges stand because builders tested them.";
    assert_eq!(
        run(&["append", r, "Bob", "all", "speak", "-", draft]).1,
        "n=2\n"
    );
    // refusals name the input and add nothing
    for (args, named) in [
        (vec!["append", r, "Alice", "all", "speak", "-", ""], "empty"),
        (
            vec!["append", r, "Alice", "all", "speak", "-", "A [laughs] b"],
            "brackets",
        ),
        (
            vec!["append", r, "Alice", "all", "shout", "-", "Hi."],
            "kind",
        ),
        (
            vec!["append", r, "Alice", "all", "speak", "furious", "Hi."],
            "emotion",
        ),
        (
            vec!["append", r, "9bob", "all", "speak", "-", "Hi."],
            "speaker",
        ),
        (
            vec!["append", r, "Alice", "x y", "speak", "-", "Hi."],
            "addressee",
        ),
        (
            vec!["append", r, "Alice", "Bob", "interrupt", "-", "No."],
            "after",
        ),
        (
            vec![
                "append",
                r,
                "Alice",
                "Bob",
                "interrupt",
                "-",
                "No.",
                "never said",
            ],
            "after",
        ),
        (
            vec![
                "append",
                r,
                "Alice",
                "Bob",
                "overlap",
                "-",
                "No.",
                "tested them",
            ],
            "last word",
        ),
        (
            vec![
                "append",
                r,
                "Bob",
                "all",
                "interrupt",
                "-",
                "No.",
                "I think",
            ],
            "own turn",
        ),
        (
            vec!["append", r, "Alice", "Bob", "speak", "-", "No.", "I think"],
            "after",
        ),
    ] {
        let (code, out) = run(&args);
        assert_eq!(code, 1, "{args:?}: {out}");
        assert!(out.contains(named), "{args:?} must name '{named}': {out}");
    }
    assert_eq!(std::fs::read_to_string(&rec).unwrap().lines().count(), 2);
    // any number of interruptions, each recorded with the place where it comes
    let cut = [
        "append",
        r,
        "Alice",
        "Bob",
        "interrupt",
        "-",
        "No, wait.",
        "old BRIDGES, stand",
    ];
    assert_eq!(run(&cut).1, "n=3\n");
    assert_eq!(
        run(&[
            "append",
            r,
            "Bob",
            "Alice",
            "interrupt",
            "-",
            "Let me finish.",
            "no"
        ])
        .1,
        "n=4\n"
    );
    // words heard: 200 + the 6 before the cut + 1 before the second cut + 3
    assert_eq!(run(&["words", r]).1.trim(), "210");
    let tally = run(&["tally", r]).1;
    assert!(
        tally.contains("Alice turns=2 words=201 interrupted_others=1 was_interrupted=1"),
        "{tally}"
    );
    assert!(
        tally.contains("Bob turns=2 words=9 interrupted_others=1 was_interrupted=1"),
        "{tally}"
    );
    // the first turn cannot cut into anything
    let first = tmp.path().join("first.md");
    assert_eq!(
        run(&[
            "append",
            s(&first),
            "Bob",
            "all",
            "overlap",
            "-",
            "Hi.",
            "x"
        ])
        .0,
        1
    );
    // the actors never talk to each other: the command routes every word through the documenter
    let command = read(".claude/commands/generate-episode.md");
    assert!(command.contains("Actors never message each other"));
    assert!(command.contains("to **all the other actors**"));
    assert!(command.contains("any length"));
    let agent = read(".claude/agents/episode-actor.md");
    for reply in ["CUT after=", "ADD to=", "YIELD", "HOLD", "THEN:"] {
        assert!(command.contains(reply) && agent.contains(reply), "{reply}");
    }
}

// covers: REQ-153
#[test]
fn script_splits_a_turn_so_that_a_cut_in_starts_where_it_was_meant() {
    let tmp = tempfile::tempdir().unwrap();
    let script = |name: &str, kind: &str, after: &str| {
        let rec = tmp.path().join(format!("{name}.record.md"));
        let out = tmp.path().join(format!("{name}.txt"));
        let draft = "one two three four five six seven eight nine ten";
        assert_eq!(
            run(&["append", s(&rec), "Alice", "all", "speak", "serious", draft]).0,
            0
        );
        let (code, msg) = run(&["append", s(&rec), "Bob", "Alice", kind, "-", "Yes!", after]);
        assert_eq!(code, 0, "{msg}");
        assert_eq!(run(&["script", s(&rec), s(&out)]).0, 0);
        std::fs::read_to_string(out).unwrap()
    };
    // early overlap: the middle of the first piece is the cut, the rest follows
    assert_eq!(
        script("early", "overlap", "two three"),
        "Alice: [serious] one two three four five six\nBob: [overlap] Yes!\nAlice: [serious] seven eight nine ten\n"
    );
    // late overlap: the turn is split so that the second piece has its middle at the cut
    assert_eq!(
        script("late", "overlap", "eight"),
        "Alice: [serious] one two three four five six\nAlice: [serious] seven eight nine ten\nBob: [overlap] Yes!\n"
    );
    // an interrupted turn loses what would have been said after the cut piece
    assert_eq!(
        script("cut", "interrupt", "three"),
        "Alice: [serious] one two three four five six\nBob: [interrupt] Yes!\n"
    );
}

// covers: REQ-154
#[test]
fn status_wraps_at_90_and_forces_close_at_110_percent() {
    let tmp = tempfile::tempdir().unwrap();
    let rec = tmp.path().join("r.record.md");
    let r = s(&rec);
    // 1 minute = 130 words; 9 sentences of 13 words = 117 words (90%)
    let sentence = "one two three four five six seven eight nine ten eleven twelve thirteen";
    assert_eq!(run(&["words", r]).1.trim(), "0");
    assert!(run(&["status", r, "1"]).1.starts_with("continue"));
    for i in 0..8 {
        let who = if i % 2 == 0 { "Alice" } else { "Bob" };
        assert_eq!(run(&["append", r, who, "all", "speak", "-", sentence]).0, 0);
    }
    let (_, out) = run(&["status", r, "1"]);
    assert!(out.starts_with("continue words=104 target=130"), "{out}");
    run(&["append", r, "Alice", "all", "speak", "-", sentence]);
    assert!(run(&["status", r, "1"]).1.starts_with("wrap words=117"));
    for _ in 0..2 {
        run(&["append", r, "Bob", "all", "speak", "-", sentence]);
    }
    // 143 words = 110% of 130
    assert!(
        run(&["status", r, "1"])
            .1
            .starts_with("force-close words=143")
    );
    assert_eq!(run(&["status", r, "0"]).0, 1);
    // bracket tags are not counted: the script marks live in other fields
    let tags = tmp.path().join("t.md");
    run(&[
        "append",
        s(&tags),
        "Alice",
        "all",
        "speak",
        "excited",
        "Two words",
    ]);
    assert_eq!(run(&["words", s(&tags)]).1.trim(), "2");
}

// covers: REQ-155
#[test]
fn script_is_written_with_the_guide_rules_and_passes_the_app_parser() {
    let dir = actors_dir();
    let names: Vec<String> = vec!["Alice".into(), "Bob".into()];
    let ok = std::fs::read_to_string(fixtures().join("script-ok.txt")).unwrap();
    let parsed = text::parse(&ok, Some(Format::Plain), &names);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    assert_eq!(
        run(&[
            "check-script",
            s(&fixtures().join("script-ok.txt")),
            s(&dir)
        ])
        .1,
        "ok\n"
    );
    for bad in [
        "script-first-mark-bad.txt",
        "script-tag-bad.txt",
        "script-marks-bad.txt",
        "script-tags-bad.txt",
    ] {
        let path = fixtures().join(bad);
        let parsed = text::parse(
            &std::fs::read_to_string(&path).unwrap(),
            Some(Format::Plain),
            &names,
        );
        assert!(parsed.has_errors(), "{bad}: the app must report an error");
        assert_eq!(run(&["check-script", s(&path), s(&dir)]).0, 1, "{bad}");
    }
    // an unknown actor is a warning in the app, a refusal in the helper
    let path = fixtures().join("script-actor-bad.txt");
    assert_eq!(run(&["check-script", s(&path), s(&dir)]).0, 1);
    // the bracket in the middle of a sentence is a helper-only rule (the app reads it as text)
    let path = fixtures().join("script-bracket-bad.txt");
    assert_eq!(run(&["check-script", s(&path), s(&dir)]).0, 1);

    // a record becomes a script the app reads without errors
    let tmp = tempfile::tempdir().unwrap();
    let rec = tmp.path().join("r.record.md");
    let r = s(&rec);
    run(&[
        "append",
        r,
        "Alice",
        "Bob",
        "speak",
        "cheerful",
        "Welcome to the show.",
    ]);
    run(&[
        "append",
        r,
        "Bob",
        "all",
        "speak",
        "-",
        "Thanks for having me.",
    ]);
    run(&[
        "append",
        r,
        "Alice",
        "Bob",
        "interrupt",
        "-",
        "Let me stop you there.",
        "Thanks for",
    ]);
    run(&[
        "append",
        r,
        "Bob",
        "Alice",
        "overlap",
        "excited",
        "Yes, I agree!",
        "Let me stop",
    ]);
    let out = tmp.path().join("episodes/ep.txt");
    assert_eq!(run(&["script", r, s(&out)]).0, 0);
    let script = std::fs::read_to_string(&out).unwrap();
    assert_eq!(
        script,
        "Alice: [cheerful] Welcome to the show.\nBob: Thanks for having me.\nAlice: [interrupt] Let me stop you there.\nBob: [overlap] [excited] Yes, I agree!\n"
    );
    let parsed = text::parse(&script, Some(Format::Plain), &names);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    assert_eq!(run(&["check-script", s(&out), s(&dir)]).1, "ok\n");
    // never overwrites; refuses an empty record
    assert_eq!(run(&["script", r, s(&out)]).0, 1);
    assert_eq!(
        run(&[
            "script",
            s(&tmp.path().join("none.md")),
            s(&tmp.path().join("x.txt"))
        ])
        .0,
        1
    );
    // the first turn never carries a mark, even when recorded as an interruption
    let first = tmp.path().join("first.md");
    std::fs::write(&first, "1\tAlice\tall\tinterrupt\t-\tHi.\n").unwrap();
    let out2 = tmp.path().join("o2.txt");
    run(&["script", s(&first), s(&out2)]);
    assert_eq!(std::fs::read_to_string(&out2).unwrap(), "Alice: Hi.\n");
    // the command names the guide and the folder
    let command = read(".claude/commands/generate-episode.md");
    assert!(command.contains("script-guide.md"));
    assert!(command.contains("podcast_secret_files/episodes"));
}

// covers: REQ-155
#[test]
fn slug_summarises_topic_and_never_overwrites() {
    let tmp = tempfile::tempdir().unwrap();
    let d = s(tmp.path());
    let (code, slug) = run(&["slug", d, "Old stone bridges: Europe's best-kept secret!"]);
    assert_eq!(
        (code, slug.trim()),
        (0, "old-stone-bridges-europe-s-best-kept-secret")
    );
    std::fs::write(
        tmp.path()
            .join("old-stone-bridges-europe-s-best-kept-secret.txt"),
        "x",
    )
    .unwrap();
    assert_eq!(
        run(&["slug", d, "Old stone bridges: Europe's best-kept secret!"])
            .1
            .trim(),
        "old-stone-bridges-europe-s-best-kept-secret-2"
    );
    std::fs::write(
        tmp.path()
            .join("old-stone-bridges-europe-s-best-kept-secret-2.record.md"),
        "x",
    )
    .unwrap();
    assert!(
        run(&["slug", d, "Old stone bridges: Europe's best-kept secret!"])
            .1
            .trim()
            .ends_with("-3")
    );
    // accents, long topics and empty topics
    assert_eq!(run(&["slug", d, "Perché è così"]).1.trim(), "perche-e-cosi");
    let long = run(&["slug", d, &"abcdefghij-".repeat(20)]).1;
    assert!(long.trim().len() <= 60, "{long}");
    assert_eq!(run(&["slug", d, "!!!"]).1.trim(), "episode");
}

// covers: REQ-156
#[test]
fn private_folder_is_git_ignored_and_actor_files_are_not_in_repository() {
    let ignore = read(".gitignore");
    assert!(ignore.lines().any(|l| l.trim() == "podcast_secret_files/"));
    let (code, out) = run(&["check-privacy", s(&root())]);
    assert_eq!((code, out.trim()), (0, "ok"), "{out}");
    // a repository that tracks an actor file is refused
    let tmp = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        assert!(
            Command::new("git")
                .args(args)
                .current_dir(tmp.path())
                .output()
                .unwrap()
                .status
                .success()
        );
    };
    git(&["init", "-q"]);
    std::fs::write(tmp.path().join(".gitignore"), "podcast_secret_files/\n").unwrap();
    assert_eq!(run(&["check-privacy", s(tmp.path())]).0, 0);
    std::fs::write(tmp.path().join("Zed.actor.md"), "x").unwrap();
    git(&["add", "Zed.actor.md"]);
    assert_eq!(run(&["check-privacy", s(tmp.path())]).0, 1);
    // the folder not ignored is refused
    let other = tempfile::tempdir().unwrap();
    assert!(
        Command::new("git")
            .args(["init", "-q"])
            .current_dir(other.path())
            .output()
            .unwrap()
            .status
            .success()
    );
    assert_eq!(run(&["check-privacy", s(other.path())]).0, 1);
    assert!(read(".claude/commands/generate-episode.md").contains("git-ignored"));
}
