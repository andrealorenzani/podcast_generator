// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The data folder: layout, atomic writes, permissions and checksums.
//!
//! Paths are built only from [`Uuid`] values and fixed names, never from user text.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::error::{Result, invalid};

/// Root of everything the app stores.
#[derive(Debug, Clone)]
pub struct DataDir {
    root: PathBuf,
    /// Where the takes folder of each voice was last found (see `recording::folder`).
    folders: Arc<Mutex<HashMap<Uuid, PathBuf>>>,
}

impl DataDir {
    /// Opens (and creates with mode 0700) the data folder.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self> {
        let data = DataDir {
            root: root.into(),
            folders: Arc::default(),
        };
        create_private_dir(&data.root)?;
        for sub in [
            "training-data",
            "voices",
            "episodes",
            "jobs",
            "actors",
            "candidates",
        ] {
            create_private_dir(&data.root.join(sub))?;
        }
        Ok(data)
    }

    /// The default location (`~/.local/share/voice-podcast/` on Linux).
    pub fn default_root() -> Option<PathBuf> {
        dirs::data_dir().map(|d| d.join("voice-podcast"))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn config_file(&self) -> PathBuf {
        self.root.join("config.json")
    }
    pub fn ledger_file(&self) -> PathBuf {
        self.root.join("ledger.json")
    }
    pub fn key_file(&self) -> PathBuf {
        self.root.join("vast.key")
    }
    /// Where the key of a provider other than Vast.ai goes when there is no keyring.
    pub fn provider_key_file(&self, code: &str) -> PathBuf {
        self.root.join(format!("{code}.key"))
    }

    pub fn lock_file(&self) -> PathBuf {
        self.root.join("app.lock")
    }
    pub fn python(&self) -> PathBuf {
        self.root.join("python")
    }
    /// The folder of 0.4.0 takes (`recordings/<id>`); only the migration reads it.
    pub fn legacy_recordings(&self) -> PathBuf {
        self.root.join("recordings")
    }
    /// One folder per voice, named with the voice name (`training-data/<name>`).
    pub fn training_data(&self) -> PathBuf {
        self.root.join("training-data")
    }
    /// The takes folder of a voice, found by the voice identifier inside it. A voice
    /// without a folder gets a path that does not exist.
    pub fn recording(&self, id: Uuid) -> PathBuf {
        crate::recording::folder::locate(self, id)
    }
    pub(crate) fn remember_folder(&self, id: Uuid, path: Option<PathBuf>) {
        let mut known = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        match path {
            Some(path) => known.insert(id, path),
            None => known.remove(&id),
        };
    }
    pub(crate) fn known_folder(&self, id: Uuid) -> Option<PathBuf> {
        let known = self.folders.lock().unwrap_or_else(|e| e.into_inner());
        known.get(&id).cloned()
    }
    pub fn voices(&self) -> PathBuf {
        self.root.join("voices")
    }
    pub fn voice(&self, id: Uuid) -> PathBuf {
        self.voices().join(id.to_string())
    }
    /// Checkpoints downloaded after a training, waiting for the owner's choice.
    pub fn candidates(&self, voice: Uuid) -> PathBuf {
        self.root.join("candidates").join(voice.to_string())
    }
    pub fn episodes(&self) -> PathBuf {
        self.root.join("episodes")
    }
    pub fn episode(&self, id: Uuid) -> PathBuf {
        self.episodes().join(id.to_string())
    }
    /// Files of a described actor (its fixed reference sample, previews).
    pub fn actor(&self, id: Uuid) -> PathBuf {
        self.root.join("actors").join(id.to_string())
    }
    pub fn jobs(&self) -> PathBuf {
        self.root.join("jobs")
    }
    pub fn job_file(&self, id: Uuid) -> PathBuf {
        self.jobs().join(format!("{id}.json"))
    }
    /// Scratch folder of one job (keys, bundles).
    pub fn job_work(&self, id: Uuid) -> PathBuf {
        self.jobs().join(id.to_string())
    }
}

/// Parses an identifier received from outside.
pub fn parse_id(text: &str) -> Result<Uuid> {
    Uuid::parse_str(text).map_err(|_| invalid("not a valid identifier"))
}

/// Creates a folder (and parents) readable only by the owner.
pub fn create_private_dir(path: &Path) -> Result<()> {
    fs::create_dir_all(path)?;
    set_mode(path, 0o700)?;
    Ok(())
}

/// Sets Unix permissions; does nothing on other systems.
pub fn set_mode(path: &Path, mode: u32) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
    Ok(())
}

/// Writes a file so that a crash leaves either the old or the new content:
/// temporary file in the same folder, `fsync`, rename. The file gets mode 0600.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path.parent().ok_or_else(|| invalid("path has no folder"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(format!(".tmp-{}", Uuid::new_v4()));
    let written = (|| -> std::io::Result<()> {
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    Ok(written?)
}

pub fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(value)?)
}

pub fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

/// Like [`read_json`], but a missing file gives the default value.
pub fn read_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> Result<T> {
    if path.exists() {
        read_json(path)
    } else {
        Ok(T::default())
    }
}

/// Hexadecimal SHA-256 of a byte string.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// Hexadecimal SHA-256 of a file, read in blocks.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex(hasher.finalize().as_slice()))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Copies a folder tree of regular files.
pub fn copy_tree(from: &Path, to: &Path) -> Result<()> {
    create_private_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if entry.file_type()?.is_file() {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// All regular files under `root`, as sorted `/`-separated relative paths.
pub fn list_files(root: &Path) -> Result<Vec<String>> {
    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) -> Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &format!("{name}/"), out)?;
            } else if entry.file_type()?.is_file() {
                out.push(name);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(root, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// Whether a relative path stays inside its base folder.
pub fn is_safe_relative(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_folder_is_private() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        assert!(data.voices().is_dir());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(data.root()).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700);
        }
        assert!(DataDir::default_root().is_none_or(|p| p.ends_with("voice-podcast")));
    }

    #[test]
    fn identifiers_must_be_uuids() {
        assert!(parse_id("../../etc/passwd").is_err());
        let id = Uuid::new_v4();
        assert_eq!(parse_id(&id.to_string()).unwrap(), id);
    }

    #[test]
    fn atomic_write_keeps_old_content_when_interrupted() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("job.json");
        write_json(&path, &vec![1, 2]).unwrap();
        // A crash before the rename leaves only a temporary file next to the old one.
        fs::write(tmp.path().join(".tmp-crashed"), b"[1,").unwrap();
        assert_eq!(read_json::<Vec<u32>>(&path).unwrap(), vec![1, 2]);
        // A failed write (the target is a folder) leaves no temporary file behind.
        let folder = tmp.path().join("folder");
        fs::create_dir(&folder).unwrap();
        assert!(write_atomic(&folder, b"x").is_err());
        assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 3);
    }

    #[test]
    fn checksums_and_trees() {
        let tmp = tempfile::tempdir().unwrap();
        let a = tmp.path().join("a");
        write_atomic(&a.join("sub/file"), b"abc").unwrap();
        assert_eq!(
            sha256_file(&a.join("sub/file")).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            sha256_file(&a.join("sub/file")).unwrap()
        );
        copy_tree(&a, &tmp.path().join("b")).unwrap();
        assert_eq!(list_files(&tmp.path().join("b")).unwrap(), vec!["sub/file"]);
        assert!(is_safe_relative("checkpoint/model.safetensors"));
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a\\..\\x"] {
            assert!(!is_safe_relative(bad), "{bad}");
        }
    }
}
