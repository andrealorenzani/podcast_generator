// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Access to the machine: free disk space, sleep inhibition, notifications, the clock.

use std::any::Any;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// What the app needs from the operating system.
pub trait System: Send + Sync {
    /// Free bytes on the disk holding `path`, if it can be read.
    fn free_disk_bytes(&self, path: &Path) -> Option<u64>;
    /// Blocks automatic sleep until the returned guard is dropped.
    fn keep_awake(&self, reason: &str) -> Box<dyn Any>;
    /// Shows a desktop notification; failures are ignored.
    fn notify(&self, title: &str, body: &str);
    /// Seconds since the Unix epoch.
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
}

/// The real operating system.
pub struct RealSystem;

impl System for RealSystem {
    fn free_disk_bytes(&self, path: &Path) -> Option<u64> {
        let path = path.canonicalize().ok()?;
        let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
        disks
            .iter()
            .filter(|d| path.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
            .map(|d| d.available_space())
    }

    fn keep_awake(&self, reason: &str) -> Box<dyn Any> {
        let guard = keepawake::Builder::default()
            .idle(true)
            .sleep(true)
            .reason(reason)
            .app_name("voice-podcast")
            .create();
        match guard {
            Ok(guard) => Box::new(guard),
            Err(error) => {
                tracing::warn!("cannot block automatic sleep: {error}");
                Box::new(())
            }
        }
    }

    fn notify(&self, title: &str, body: &str) {
        if let Err(error) = notify_rust::Notification::new()
            .appname("Voice Podcast")
            .summary(title)
            .body(body)
            .show()
        {
            tracing::warn!("cannot show a notification: {error}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_system_reads_disk_space_and_time() {
        let tmp = tempfile::tempdir().unwrap();
        // The value depends on the machine; it only has to be readable without a panic.
        let _ = RealSystem.free_disk_bytes(tmp.path());
        assert!(
            RealSystem
                .free_disk_bytes(Path::new("/no/such/folder"))
                .is_none()
        );
        assert!(RealSystem.now() > 1_700_000_000);
    }
}
