// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The API keys of the GPU providers: system keyring, or a file readable only by the
//! owner. A key is never written inside a project folder, so it cannot end up in a
//! repository.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;

use crate::error::{Result, invalid, refused};
use crate::store::write_atomic;

/// A value that never appears in logs: `Debug` is redacted and there is no `Display`.
#[derive(Clone)]
pub struct Secret(SecretString);

impl Secret {
    pub fn new(value: impl Into<String>) -> Self {
        Secret(SecretString::from(value.into()))
    }

    /// The only way to read the value; use it at the point where it is sent.
    pub fn expose(&self) -> &str {
        self.0.expose_secret()
    }

    /// Removes the value from a text that may echo it (for example a server error).
    pub fn redact(&self, text: &str) -> String {
        let value = self.expose();
        if value.is_empty() {
            text.to_string()
        } else {
            text.replace(value, "[redacted]")
        }
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret([redacted])")
    }
}

/// The project folder (one with a `.git` entry) that holds `path`, if any.
pub fn inside_project(path: &Path) -> Option<PathBuf> {
    // Links are followed as far as the path exists.
    let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
    let real = path
        .ancestors()
        .find_map(|a| {
            let found = a.canonicalize().ok()?;
            Some(found.join(path.strip_prefix(a).ok()?))
        })
        .unwrap_or(path);
    real.ancestors()
        .find(|a| a.join(".git").exists())
        .map(Path::to_path_buf)
}

/// A system keyring. Errors mean "not usable here" and lead to the file fallback.
pub trait Keyring: Send + Sync {
    fn get(&self) -> std::result::Result<Option<String>, String>;
    fn set(&self, value: &str) -> std::result::Result<(), String>;
    fn delete(&self) -> std::result::Result<(), String>;
}

/// The keyring of the operating system (Secret Service, Keychain, Credential Manager).
/// One entry per provider; Vast.ai keeps the entry name it has had since 0.1.0.
pub struct SystemKeyring {
    service: &'static str,
    user: &'static str,
}

impl SystemKeyring {
    pub fn vast() -> Self {
        SystemKeyring {
            service: "voice-podcast",
            user: "vast-api-key",
        }
    }

    /// The entry of GPU.ai, Packet.ai or RunPod: `voice-podcast/<code>`.
    pub fn of(kind: crate::providers::ProviderKind) -> Self {
        use crate::providers::ProviderKind::*;
        match kind {
            Vast => Self::vast(),
            GpuAi => SystemKeyring {
                service: "voice-podcast/gpuai",
                user: "api-key",
            },
            PacketAi => SystemKeyring {
                service: "voice-podcast/packetai",
                user: "api-key",
            },
            RunPod => SystemKeyring {
                service: "voice-podcast/runpod",
                user: "api-key",
            },
        }
    }
}

/// Connects the keyring library to the store of this system, once.
fn open_store() -> std::result::Result<(), String> {
    #[cfg(all(unix, not(target_os = "macos")))]
    let store = dbus_secret_service_keyring_store::Store::new();
    #[cfg(target_os = "macos")]
    let store = apple_native_keyring_store::keychain::Store::new();
    #[cfg(windows)]
    let store = windows_native_keyring_store::Store::new();
    keyring_core::set_default_store(store.map_err(|e| e.to_string())?);
    Ok(())
}

impl SystemKeyring {
    fn entry(&self) -> std::result::Result<keyring_core::Entry, String> {
        static STORE: LazyLock<std::result::Result<(), String>> = LazyLock::new(open_store);
        STORE.clone()?;
        keyring_core::Entry::new(self.service, self.user).map_err(|e| e.to_string())
    }
}

impl Keyring for SystemKeyring {
    fn get(&self) -> std::result::Result<Option<String>, String> {
        match self.entry()?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring_core::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, value: &str) -> std::result::Result<(), String> {
        self.entry()?.set_password(value).map_err(|e| e.to_string())
    }
    fn delete(&self) -> std::result::Result<(), String> {
        match self.entry()?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// Where the key is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyLocation {
    NotSet,
    Keyring,
    File,
}

/// Stores the key in the keyring when possible, otherwise in a 0600 file.
pub struct KeyStore {
    keyring: Box<dyn Keyring>,
    file: PathBuf,
}

impl KeyStore {
    pub fn new(keyring: Box<dyn Keyring>, file: PathBuf) -> Self {
        KeyStore { keyring, file }
    }

    pub fn set(&self, value: &str) -> Result<KeyLocation> {
        let value = value.trim();
        if value.is_empty() || value.len() > 512 || !value.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(invalid(
                "the API key must be one word of at most 512 characters",
            ));
        }
        if self.keyring.set(value).is_ok() {
            if self.file.exists() {
                fs::remove_file(&self.file)?;
            }
            Ok(KeyLocation::Keyring)
        } else {
            if let Some(project) = inside_project(&self.file) {
                return Err(refused(format!(
                    "the key is not saved: the data folder is inside the project {}. Start the \
                     app with --data-dir and a folder outside it.",
                    project.display()
                )));
            }
            write_atomic(&self.file, value.as_bytes())?;
            Ok(KeyLocation::File)
        }
    }

    fn lookup(&self) -> Option<(Secret, KeyLocation)> {
        // The file wins: it exists only when the keyring refused the newest key.
        if let Ok(value) = fs::read_to_string(&self.file) {
            return Some((Secret::new(value.trim()), KeyLocation::File));
        }
        match self.keyring.get() {
            Ok(Some(value)) => Some((Secret::new(value), KeyLocation::Keyring)),
            _ => None,
        }
    }

    pub fn get(&self) -> Option<Secret> {
        self.lookup().map(|(key, _)| key)
    }

    pub fn location(&self) -> KeyLocation {
        self.lookup()
            .map_or(KeyLocation::NotSet, |(_, place)| place)
    }

    pub fn delete(&self) -> Result<()> {
        let _ = self.keyring.delete();
        if self.file.exists() {
            fs::remove_file(&self.file)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::FakeKeyring;

    // covers: REQ-002
    #[test]
    fn key_never_appears_in_debug_or_error_text() {
        let key = Secret::new("vast-secret-123");
        assert!(!format!("{key:?}").contains("123"));
        assert_eq!(
            key.redact("401: bad key vast-secret-123"),
            "401: bad key [redacted]"
        );
        assert_eq!(Secret::new("").redact("text"), "text");
    }

    // covers: REQ-002
    #[test]
    fn key_goes_to_the_keyring_when_it_works() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("vast.key");
        let store = KeyStore::new(Box::new(FakeKeyring::working()), file.clone());
        assert_eq!(store.location(), KeyLocation::NotSet);
        assert_eq!(store.set(" abc123 ").unwrap(), KeyLocation::Keyring);
        assert!(!file.exists());
        assert_eq!(store.get().unwrap().expose(), "abc123");
        store.delete().unwrap();
        assert!(store.get().is_none());
    }

    // covers: REQ-002
    #[test]
    fn without_a_keyring_the_key_is_in_a_private_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("vast.key");
        let store = KeyStore::new(Box::new(FakeKeyring::broken()), file.clone());
        assert_eq!(store.set("abc123").unwrap(), KeyLocation::File);
        assert_eq!(store.location(), KeyLocation::File);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&file).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        assert!(store.set("two words").is_err());
        assert!(store.set("").is_err());
        store.delete().unwrap();
        assert!(!file.exists());
    }

    // covers: REQ-093
    #[test]
    fn the_key_is_never_written_inside_a_project_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let project = tmp.path().join("project");
        fs::create_dir_all(project.join(".git")).unwrap();
        let file = project.join("some/data/vast.key");
        assert_eq!(
            inside_project(&file).unwrap(),
            project.canonicalize().unwrap()
        );
        assert!(inside_project(&tmp.path().join("data/vast.key")).is_none());
        let store = KeyStore::new(Box::new(FakeKeyring::broken()), file.clone());
        let error = store.set("abc123").unwrap_err().to_string();
        assert!(
            error.contains("--data-dir") && !error.contains("abc123"),
            "{error}"
        );
        assert!(!file.exists());
        // The system keyring is not a file of the project.
        let keyring = KeyStore::new(Box::new(FakeKeyring::working()), file.clone());
        assert_eq!(keyring.set("abc123").unwrap(), KeyLocation::Keyring);
        assert!(!file.exists());
    }
}
