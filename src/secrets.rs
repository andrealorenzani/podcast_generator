// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The Vast.ai API key: system keyring, or a file readable only by the owner.

use std::fmt;
use std::fs;
use std::path::PathBuf;

use secrecy::{ExposeSecret, SecretString};
use serde::Serialize;

use crate::error::{Result, invalid};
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

/// A system keyring. Errors mean "not usable here" and lead to the file fallback.
pub trait Keyring: Send + Sync {
    fn get(&self) -> std::result::Result<Option<String>, String>;
    fn set(&self, value: &str) -> std::result::Result<(), String>;
    fn delete(&self) -> std::result::Result<(), String>;
}

/// The keyring of the operating system (Secret Service, Keychain, Credential Manager).
pub struct SystemKeyring;

impl SystemKeyring {
    fn entry() -> std::result::Result<keyring::Entry, String> {
        keyring::Entry::new("voice-podcast", "vast-api-key").map_err(|e| e.to_string())
    }
}

impl Keyring for SystemKeyring {
    fn get(&self) -> std::result::Result<Option<String>, String> {
        match Self::entry()?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }
    fn set(&self, value: &str) -> std::result::Result<(), String> {
        Self::entry()?
            .set_password(value)
            .map_err(|e| e.to_string())
    }
    fn delete(&self) -> std::result::Result<(), String> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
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
}
