// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The app is a native window: no source of the program opens a listening socket or
//! depends on a web server. Only the fake servers of the tests (`src/testkit*`) do.

use std::path::Path;

fn sources(folder: &Path, found: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

// covers: REQ-001
#[test]
fn no_listener_is_opened() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("src"), &mut files);
    assert!(files.len() > 30);
    let forbidden = [
        concat!("Tcp", "Listener"),
        concat!("ax", "um"),
        concat!("hy", "per::"),
        concat!("tiny", "_http"),
        concat!("--", "port"),
    ];
    for file in files {
        let name = file.to_string_lossy().replace('\\', "/");
        if name.contains("/src/testkit") {
            continue;
        }
        let text = std::fs::read_to_string(&file).unwrap();
        for word in forbidden {
            assert!(!text.contains(word), "{name} mentions {word}");
        }
    }
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let before_dev = manifest.split("[dev-dependencies]").next().unwrap();
    assert!(!before_dev.contains(concat!("ax", "um")));
    assert!(!root.join("src/web").exists() && !root.join("src/web.rs").exists());
}
