// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Saved voices: one folder each, with the checkpoint, a reference clip, the pinned
//! versions and a checksum of every file. Export and import as one tar file.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{Error, Result, invalid, refused};
use crate::store::{
    DataDir, copy_tree, create_private_dir, is_safe_relative, list_files, read_json, sha256_file,
    write_json,
};
use crate::text::Language;

pub(crate) const META: &str = "voice.json";
const REFERENCE: &str = "reference.wav";
const CHECKPOINT: &str = "checkpoint";
/// Limits of an imported file.
const MAX_IMPORT_BYTES: u64 = 20 * 1024 * 1024 * 1024;
const MAX_IMPORT_FILES: usize = 500;

/// Written consent of a person other than the owner, as confirmed by the owner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Consent {
    pub person: String,
    /// Date of the consent, `YYYY-MM-DD`.
    pub date: String,
}

/// A voice is either the owner's or needs a recorded consent.
pub fn check_consent(owner: bool, consent: Option<&Consent>) -> Result<()> {
    if owner {
        return Ok(());
    }
    let valid_date = |d: &str| {
        let b = d.as_bytes();
        b.len() == 10
            && b.iter().enumerate().all(|(i, c)| match i {
                4 | 7 => *c == b'-',
                _ => c.is_ascii_digit(),
            })
    };
    match consent {
        Some(c) if !c.person.trim().is_empty() && c.person.len() <= 200 && valid_date(&c.date) => {
            Ok(())
        }
        _ => Err(refused(
            "a voice of another person needs their written consent: enter their name and the date",
        )),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileSum {
    pub path: String,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceMeta {
    pub id: Uuid,
    pub name: String,
    /// Speaker name inside the checkpoint.
    pub speaker: String,
    pub languages: Vec<Language>,
    pub base_model: String,
    pub base_revision: String,
    /// Versions of the software that made the voice.
    pub runtime: BTreeMap<String, String>,
    /// Which checkpoint of the training was chosen.
    pub checkpoint: String,
    pub reference_text: String,
    pub owner: bool,
    pub consent: Option<Consent>,
    pub created: u64,
    #[serde(default)]
    pub files: Vec<FileSum>,
}

impl VoiceMeta {
    /// Changes whenever the weights change, so that old clips are not reused.
    pub fn fingerprint(&self) -> String {
        let weights: Vec<&str> = self.files.iter().map(|f| f.sha256.as_str()).collect();
        crate::store::sha256_hex(weights.join(",").as_bytes())
    }
}

pub fn model_dir(data: &DataDir, id: Uuid) -> PathBuf {
    data.voice(id).join(CHECKPOINT)
}

pub fn reference_file(data: &DataDir, id: Uuid) -> PathBuf {
    data.voice(id).join(REFERENCE)
}

pub fn load(data: &DataDir, id: Uuid) -> Result<VoiceMeta> {
    let path = data.voice(id).join(META);
    if !path.exists() {
        return Err(Error::NotFound("no such voice model".into()));
    }
    read_json(&path)
}

pub fn list(data: &DataDir) -> Result<Vec<VoiceMeta>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(data.voices())? {
        let entry = entry?;
        if entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        if let Ok(meta) = read_json::<VoiceMeta>(&entry.path().join(META)) {
            out.push(meta);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(out)
}

/// Checks every file of a voice folder against its recorded checksum.
fn verify_folder(folder: &Path, meta: &VoiceMeta) -> Result<()> {
    if meta.files.is_empty() {
        return Err(invalid("the voice has no files"));
    }
    for file in &meta.files {
        if !is_safe_relative(&file.path) {
            return Err(invalid("the voice lists a file outside its folder"));
        }
        let path = folder.join(&file.path);
        if !path.is_file() || sha256_file(&path)? != file.sha256 {
            return Err(invalid(format!(
                "the voice '{}' is damaged: {} does not match its checksum; import a backup",
                meta.name, file.path
            )));
        }
    }
    Ok(())
}

/// Loads a voice and verifies its files before use.
pub fn verify(data: &DataDir, id: Uuid) -> Result<VoiceMeta> {
    let meta = load(data, id)?;
    verify_folder(&data.voice(id), &meta)?;
    Ok(meta)
}

/// Moves a complete staging folder into place, replacing an older version of the voice.
fn put_in_place(data: &DataDir, staging: &Path, id: Uuid) -> Result<()> {
    let target = data.voice(id);
    let old = data.voices().join(format!(".old-{id}"));
    if target.exists() {
        let _ = fs::remove_dir_all(&old);
        fs::rename(&target, &old)?;
    }
    fs::rename(staging, &target)?;
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Creates the folder of a new voice from a downloaded checkpoint.
pub fn install(
    data: &DataDir,
    mut meta: VoiceMeta,
    checkpoint: &Path,
    reference: &Path,
) -> Result<VoiceMeta> {
    check_consent(meta.owner, meta.consent.as_ref())?;
    let staging = data.voices().join(format!(".new-{}", Uuid::new_v4()));
    let result = (|| -> Result<VoiceMeta> {
        copy_tree(checkpoint, &staging.join(CHECKPOINT))?;
        fs::copy(reference, staging.join(REFERENCE))?;
        meta.files = list_files(&staging)?
            .into_iter()
            .map(|path| {
                Ok(FileSum {
                    sha256: sha256_file(&staging.join(&path))?,
                    path,
                })
            })
            .collect::<Result<_>>()?;
        write_json(&staging.join(META), &meta)?;
        put_in_place(data, &staging, meta.id)?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

/// Writes the voice as one tar file into `folder`; returns the file.
pub fn export(data: &DataDir, id: Uuid, folder: &Path) -> Result<PathBuf> {
    let meta = verify(data, id)?;
    if !folder.is_absolute() || !folder.is_dir() {
        return Err(invalid(
            "choose an existing folder (full path) for the backup",
        ));
    }
    let safe_name: String = meta
        .name
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let target = folder.join(format!("voice-{safe_name}-{}.tar", &id.to_string()[..8]));
    let file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&target)
        .map_err(|e| invalid(format!("cannot create {}: {e}", target.display())))?;
    let written = (|| -> Result<()> {
        crate::store::set_mode(&target, 0o600)?;
        let mut tar = tar::Builder::new(file);
        let source = data.voice(id);
        tar.append_path_with_name(source.join(META), META)?;
        for entry in &meta.files {
            tar.append_path_with_name(source.join(&entry.path), &entry.path)?;
        }
        tar.into_inner()?.sync_all()?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&target);
    }
    written.map(|()| target)
}

/// Extracts only regular files with expected relative names.
fn unpack(archive: &Path, staging: &Path) -> Result<()> {
    let bad = |why: &str| invalid(format!("this is not a valid voice backup: {why}"));
    let mut tar = tar::Archive::new(fs::File::open(archive)?);
    let (mut files, mut bytes) = (0usize, 0u64);
    for entry in tar.entries()? {
        let mut entry = entry.map_err(|e| bad(&e.to_string()))?;
        let kind = entry.header().entry_type();
        let name = entry
            .path()
            .map_err(|_| bad("unreadable file name"))?
            .to_str()
            .ok_or_else(|| bad("unreadable file name"))?
            .to_string();
        let name = name.trim_end_matches('/');
        let expected = name == META
            || name == REFERENCE
            || name == CHECKPOINT
            || name.starts_with("checkpoint/");
        if !is_safe_relative(name) || !expected {
            return Err(bad("unexpected file path"));
        }
        if kind.is_dir() {
            continue;
        }
        if !kind.is_file() {
            return Err(bad("links and special files are not allowed"));
        }
        files += 1;
        bytes = bytes.saturating_add(entry.size());
        if files > MAX_IMPORT_FILES || bytes > MAX_IMPORT_BYTES {
            return Err(bad("it is too large"));
        }
        let target = staging.join(name);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    Ok(())
}

/// Reads a backup made by [`export`]. `consent` is required when the voice is not the
/// owner's and the backup has no record of it.
pub fn import(data: &DataDir, archive: &Path, consent: Option<Consent>) -> Result<VoiceMeta> {
    if !archive.is_absolute() || !archive.is_file() {
        return Err(invalid("choose the backup file (full path)"));
    }
    let staging = data.voices().join(format!(".new-{}", Uuid::new_v4()));
    create_private_dir(&staging)?;
    let result = (|| -> Result<VoiceMeta> {
        unpack(archive, &staging)?;
        let mut meta: VoiceMeta = read_json(&staging.join(META))
            .map_err(|_| invalid("this is not a voice backup: voice.json is missing or broken"))?;
        meta.consent = meta.consent.or(consent);
        check_consent(meta.owner, meta.consent.as_ref())?;
        verify_folder(&staging, &meta)?;
        // Files that the voice does not list must not slip in.
        if list_files(&staging)?.len() != meta.files.len() + 1 {
            return Err(invalid("this voice backup contains unexpected files"));
        }
        if data.voice(meta.id).exists() {
            return Err(refused(format!(
                "the voice '{}' is already here",
                meta.name
            )));
        }
        write_json(&staging.join(META), &meta)?;
        put_in_place(data, &staging, meta.id)?;
        Ok(meta)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&staging);
    }
    result
}

pub fn remove(data: &DataDir, id: Uuid) -> Result<()> {
    load(data, id)?;
    fs::remove_dir_all(data.voice(id))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::sample_voice;

    fn setup() -> (tempfile::TempDir, DataDir, VoiceMeta) {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        let meta = sample_voice(&data, "Andrea");
        (tmp, data, meta)
    }

    // covers: REQ-034
    #[test]
    fn a_saved_voice_is_a_folder_with_pinned_versions_and_checksums() {
        let (_tmp, data, meta) = setup();
        let folder = data.voice(meta.id);
        for file in [
            "voice.json",
            "reference.wav",
            "checkpoint/model.safetensors",
        ] {
            assert!(folder.join(file).is_file(), "{file}");
        }
        let loaded = verify(&data, meta.id).unwrap();
        assert_eq!(loaded.base_revision.len(), 40);
        assert!(loaded.runtime.contains_key("qwen-tts"));
        assert_eq!(list(&data).unwrap().len(), 1);
        fs::write(folder.join("checkpoint/model.safetensors"), b"tampered").unwrap();
        assert!(
            verify(&data, meta.id)
                .unwrap_err()
                .to_string()
                .contains("damaged")
        );
    }

    // covers: REQ-035, REQ-039
    #[test]
    fn export_then_import_gives_the_same_voice() {
        let (tmp, data, meta) = setup();
        let disk = tmp.path().join("disk");
        fs::create_dir(&disk).unwrap();
        assert!(export(&data, meta.id, Path::new("relative")).is_err());
        let file = export(&data, meta.id, &disk).unwrap();
        // An existing backup is never overwritten.
        assert!(export(&data, meta.id, &disk).is_err());
        assert!(
            import(&data, &file, None)
                .unwrap_err()
                .to_string()
                .contains("already")
        );
        remove(&data, meta.id).unwrap();
        assert!(load(&data, meta.id).is_err());
        let back = import(&data, &file, None).unwrap();
        assert_eq!(back.fingerprint(), meta.fingerprint());
        verify(&data, back.id).unwrap();
    }

    /// A tar entry written by hand, so that hostile names can be expressed.
    fn raw_tar(path: &Path, name: &str, kind: tar::EntryType) {
        let mut header = tar::Header::new_gnu();
        header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
        header.set_entry_type(kind);
        header.set_size(0);
        header.set_mode(0o600);
        header.set_cksum();
        let mut tar = tar::Builder::new(fs::File::create(path).unwrap());
        tar.append(&header, std::io::empty()).unwrap();
        tar.finish().unwrap();
    }

    // covers: REQ-035, REQ-039
    #[test]
    fn hostile_backups_are_refused() {
        let (tmp, data, _meta) = setup();
        let archive = tmp.path().join("bad.tar");
        for (name, kind) in [
            ("../escape", tar::EntryType::Regular),
            ("/etc/passwd", tar::EntryType::Regular),
            ("checkpoint/../../escape", tar::EntryType::Regular),
            ("checkpoint/link", tar::EntryType::Symlink),
            ("checkpoint/hard", tar::EntryType::Link),
            ("other.sh", tar::EntryType::Regular),
        ] {
            raw_tar(&archive, name, kind);
            let error = import(&data, &archive, None).unwrap_err().to_string();
            assert!(
                error.contains("not a valid voice backup"),
                "{name}: {error}"
            );
        }
        raw_tar(&archive, "reference.wav", tar::EntryType::Regular);
        assert!(import(&data, &archive, None).is_err());
        fs::write(&archive, b"not a tar file at all").unwrap();
        assert!(import(&data, &archive, None).is_err());
        assert!(import(&data, Path::new("nope.tar"), None).is_err());
        assert!(!tmp.path().join("escape").exists());
        // No staging folder is left behind.
        assert_eq!(fs::read_dir(data.voices()).unwrap().count(), 1);
    }

    // covers: REQ-038
    #[test]
    fn another_persons_voice_needs_consent() {
        let (_tmp, data, mut meta) = setup();
        meta.id = Uuid::new_v4();
        meta.owner = false;
        let checkpoint = model_dir(&data, list(&data).unwrap()[0].id);
        let reference = checkpoint.parent().unwrap().join(REFERENCE);
        assert!(install(&data, meta.clone(), &checkpoint, &reference).is_err());
        for (person, date) in [
            ("", "2026-01-01"),
            ("Bea", "yesterday"),
            ("Bea", "2026/01/01"),
        ] {
            let consent = Consent {
                person: person.into(),
                date: date.into(),
            };
            assert!(check_consent(false, Some(&consent)).is_err());
        }
        meta.consent = Some(Consent {
            person: "Beatrice Rossi".into(),
            date: "2026-12-01".into(),
        });
        let saved = install(&data, meta.clone(), &checkpoint, &reference).unwrap();
        assert_eq!(load(&data, saved.id).unwrap().consent, meta.consent);
        // Installing again replaces the voice.
        install(&data, meta, &checkpoint, &reference).unwrap();
        assert_eq!(list(&data).unwrap().len(), 2);
    }
}
