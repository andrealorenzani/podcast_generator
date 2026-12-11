// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Episodes: a title, a language and the text, saved as the owner types.

use std::fs;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Error, Result, invalid};
use crate::store::{DataDir, create_private_dir, read_json, write_atomic, write_json};
use crate::text::{Format, Language, MAX_TEXT_BYTES};

const MAX_TITLE_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Episode {
    pub id: Uuid,
    pub title: String,
    pub language: Language,
    /// The format chosen by the owner; `None` means detected.
    pub format: Option<Format>,
    pub updated: u64,
}

/// The format menu of the page.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatChoice {
    Auto,
    Plain,
    Yaml,
    Xml,
}

impl FormatChoice {
    pub fn format(self) -> Option<Format> {
        match self {
            FormatChoice::Auto => None,
            FormatChoice::Plain => Some(Format::Plain),
            FormatChoice::Yaml => Some(Format::Yaml),
            FormatChoice::Xml => Some(Format::Xml),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct EpisodeChange {
    pub title: Option<String>,
    pub language: Option<Language>,
    pub format: Option<FormatChoice>,
    pub text: Option<String>,
}

fn clean_title(title: &str) -> Result<String> {
    let title: String = title.chars().filter(|c| !c.is_control()).collect();
    if title.chars().count() > MAX_TITLE_CHARS {
        return Err(invalid("the title is too long"));
    }
    Ok(title.trim().to_string())
}

fn meta_file(data: &DataDir, id: Uuid) -> std::path::PathBuf {
    data.episode(id).join("episode.json")
}

pub fn load(data: &DataDir, id: Uuid) -> Result<Episode> {
    let path = meta_file(data, id);
    if !path.exists() {
        return Err(Error::NotFound("no such episode".into()));
    }
    read_json(&path)
}

pub fn text(data: &DataDir, id: Uuid) -> Result<String> {
    load(data, id)?;
    Ok(fs::read_to_string(data.episode(id).join("text.txt")).unwrap_or_default())
}

pub fn create(data: &DataDir, title: &str, language: Language, now: u64) -> Result<Episode> {
    let episode = Episode {
        id: Uuid::new_v4(),
        title: clean_title(title)?,
        language,
        format: None,
        updated: now,
    };
    create_private_dir(&data.episode(episode.id))?;
    write_json(&meta_file(data, episode.id), &episode)?;
    Ok(episode)
}

pub fn save(data: &DataDir, id: Uuid, change: &EpisodeChange, now: u64) -> Result<Episode> {
    let mut episode = load(data, id)?;
    if let Some(title) = &change.title {
        episode.title = clean_title(title)?;
    }
    if let Some(language) = change.language {
        episode.language = language;
    }
    if let Some(choice) = change.format {
        episode.format = choice.format();
    }
    if let Some(text) = &change.text {
        if text.len() > MAX_TEXT_BYTES {
            return Err(invalid("the text is larger than 1 MB: split the episode"));
        }
        write_atomic(&data.episode(id).join("text.txt"), text.as_bytes())?;
    }
    episode.updated = now;
    write_json(&meta_file(data, id), &episode)?;
    Ok(episode)
}

/// All episodes, the most recently changed first.
pub fn list(data: &DataDir) -> Result<Vec<Episode>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(data.episodes())? {
        if let Ok(episode) = read_json::<Episode>(&entry?.path().join("episode.json")) {
            out.push(episode);
        }
    }
    out.sort_by_key(|e| (std::cmp::Reverse(e.updated), e.id));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // covers: REQ-041, REQ-053
    #[test]
    fn text_title_and_language_are_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let first = create(&data, "Pilot", Language::It, 1).unwrap();
        let second = create(&data, "Two", Language::En, 2).unwrap();
        assert_eq!(text(&data, first.id).unwrap(), "");
        let change = EpisodeChange {
            title: Some(" New title\n".into()),
            language: Some(Language::En),
            format: Some(FormatChoice::Yaml),
            text: Some("discussion:\n".into()),
        };
        let saved = save(&data, first.id, &change, 3).unwrap();
        assert_eq!(saved.title, "New title");
        assert_eq!(saved.format, Some(Format::Yaml));
        assert_eq!(load(&data, first.id).unwrap().language, Language::En);
        assert_eq!(text(&data, first.id).unwrap(), "discussion:\n");
        let auto = EpisodeChange {
            format: Some(FormatChoice::Auto),
            ..Default::default()
        };
        assert_eq!(save(&data, first.id, &auto, 3).unwrap().format, None);
        let ids: Vec<Uuid> = list(&data).unwrap().iter().map(|e| e.id).collect();
        assert_eq!(ids, vec![first.id, second.id]);
        let huge = EpisodeChange {
            text: Some("x".repeat(MAX_TEXT_BYTES + 1)),
            ..Default::default()
        };
        assert!(save(&data, first.id, &huge, 4).is_err());
        assert!(create(&data, &"t".repeat(201), Language::It, 1).is_err());
        assert!(load(&data, Uuid::new_v4()).is_err());
        for choice in [FormatChoice::Plain, FormatChoice::Xml] {
            assert!(choice.format().is_some());
        }
    }
}
