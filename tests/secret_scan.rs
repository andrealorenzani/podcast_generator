// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! No key may be in the project: not in the sources, the documents, the release
//! snapshots or anything else that could be pushed or published.

use std::fs;
use std::path::Path;

/// Not part of the repository.
const SKIPPED: [&str; 2] = [".git", "target"];
const MAX_BYTES: u64 = 4_000_000;
/// A Vast.ai key is this many hexadecimal digits.
const KEY_DIGITS: usize = 64;

/// A line that gives a name to a long hexadecimal value which looks like a key.
/// Checksums are as long, so the line must also talk about a key.
fn leaks(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    let names = [
        "api_key",
        "apikey",
        "api key",
        "vast_key",
        "vast.key",
        "bearer ",
        "authorization",
    ];
    names.iter().any(|n| lower.contains(n))
        && line
            .split(|c: char| !c.is_ascii_hexdigit())
            .any(|run| run.len() == KEY_DIGITS && run.bytes().any(|b| b != run.as_bytes()[0]))
}

fn secret_file(name: &str) -> bool {
    name.ends_with(".key") || name.starts_with("id_ed25519") || name == ".env"
}

fn scan(folder: &Path, found: &mut Vec<String>) {
    for entry in fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            if !SKIPPED.contains(&name.as_str()) {
                scan(&path, found);
            }
        } else if kind.is_file() {
            if secret_file(&name) {
                found.push(format!("{}: a key file", path.display()));
            }
            if entry.metadata().unwrap().len() > MAX_BYTES {
                continue;
            }
            // Binary files do not read as text.
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            for (number, line) in text.lines().enumerate() {
                if leaks(line) {
                    // The line itself is not printed: it would put the key in a log.
                    found.push(format!(
                        "{}:{}: looks like a key",
                        path.display(),
                        number + 1
                    ));
                }
            }
        }
    }
}

// covers: REQ-093
#[test]
fn the_project_holds_no_key() {
    let mut found = Vec::new();
    scan(Path::new(env!("CARGO_MANIFEST_DIR")), &mut found);
    assert!(found.is_empty(), "{found:#?}");
}

// covers: REQ-093
#[test]
fn key_files_are_ignored_by_git() {
    let ignore = Path::new(env!("CARGO_MANIFEST_DIR")).join(".gitignore");
    let ignored = fs::read_to_string(ignore).unwrap();
    for pattern in ["vast.key", "*.key"] {
        assert!(ignored.lines().any(|l| l.trim() == pattern), "{pattern}");
    }
}

// covers: REQ-093
#[test]
fn the_scan_notices_a_key() {
    let key = "0123456789abcdef".repeat(4);
    assert!(leaks(&format!("VAST_API_KEY={key}")));
    assert!(leaks(&format!("curl -H 'Authorization: Bearer {key}'")));
    assert!(!leaks(&format!("sha256 = \"{key}\"")));
    assert!(!leaks(&format!("api_key = \"{}\"", "0".repeat(64))));
    assert!(secret_file("vast.key") && secret_file(".env") && !secret_file("keys.rs"));
}
