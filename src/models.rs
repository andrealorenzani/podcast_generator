// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The pinned model weights: exact revision and checksums of every download.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The same file is given to the Python scripts, which verify the checksums.
pub const MANIFEST: &str = include_str!("python/models.json");
/// Version of the speech package; the same in the lock file and on rented machines.
pub const QWEN_TTS_VERSION: &str = "0.1.1";

#[derive(Debug, Clone, Deserialize)]
pub struct Pinned {
    pub revision: String,
    pub license: String,
    pub sha256: BTreeMap<String, String>,
}

pub fn all() -> BTreeMap<String, Pinned> {
    // The manifest is part of the program; a test checks that it parses.
    serde_json::from_str(MANIFEST).unwrap_or_default()
}

pub fn revision(model: &str) -> String {
    all()
        .get(model)
        .map(|p| p.revision.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::DESIGN_MODEL;
    use crate::settings::ModelSize;

    // covers: REQ-006, REQ-034
    #[test]
    fn every_model_is_pinned_and_allows_commercial_use() {
        let models = all();
        for name in [
            ModelSize::Large.base_model(),
            ModelSize::Small.base_model(),
            DESIGN_MODEL,
        ] {
            assert_eq!(models[name].license, "Apache-2.0", "{name}");
        }
        for (name, pinned) in &models {
            assert!(
                matches!(pinned.license.as_str(), "Apache-2.0" | "MIT"),
                "{name}"
            );
            assert_eq!(pinned.revision.len(), 40);
            assert!(pinned.sha256.values().all(|h| h.len() == 64));
        }
        assert_eq!(revision("unknown"), "");
    }
}
