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
    /// Blocks automatic sleep until the returned guard is dropped. The error says why
    /// it could not be done; the work goes on anyway.
    fn keep_awake(&self, reason: &str) -> std::result::Result<Box<dyn Any>, String>;
    /// Shows a desktop notification; failures are ignored.
    fn notify(&self, title: &str, body: &str);
    /// Opens a file in the application the owner chose for its type.
    fn open_path(&self, path: &Path) -> std::result::Result<(), String>;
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

    fn keep_awake(&self, reason: &str) -> std::result::Result<Box<dyn Any>, String> {
        sleep::block(reason)
    }

    fn open_path(&self, path: &Path) -> std::result::Result<(), String> {
        open::that_detached(path).map_err(|e| e.to_string())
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

/// Linux: a lock asked to the login manager over D-Bus, held as long as the file it
/// gives back stays open.
#[cfg(all(unix, not(target_os = "macos")))]
mod sleep {
    use std::any::Any;
    use std::time::Duration;

    use dbus::blocking::Connection;

    const TIMEOUT: Duration = Duration::from_secs(5);

    pub fn block(reason: &str) -> Result<Box<dyn Any>, String> {
        inhibit(Connection::new_system(), reason)
    }

    pub fn inhibit(
        bus: Result<Connection, dbus::Error>,
        reason: &str,
    ) -> Result<Box<dyn Any>, String> {
        let bus = bus.map_err(|e| e.to_string())?;
        let login = bus.with_proxy("org.freedesktop.login1", "/org/freedesktop/login1", TIMEOUT);
        let (lock,): (dbus::arg::OwnedFd,) = login
            .method_call(
                "org.freedesktop.login1.Manager",
                "Inhibit",
                ("sleep:idle", "voice-podcast", reason, "block"),
            )
            .map_err(|e| e.to_string())?;
        Ok(Box::new(lock))
    }
}

/// macOS and Windows: a program of the system holds the lock while it runs. It also
/// ends by itself if this app dies.
#[cfg(any(target_os = "macos", windows, test))]
mod helper {
    use std::any::Any;
    use std::process::{Child, Command, Stdio};

    struct Running(Child);

    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    pub fn hold(program: &str, args: &[String]) -> Result<Box<dyn Any>, String> {
        let child = Command::new(program)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("cannot run {program}: {e}"))?;
        Ok(Box::new(Running(child)))
    }

    /// No idle sleep and no system sleep, until the process `pid` ends.
    pub fn caffeinate(pid: u32) -> (&'static str, Vec<String>) {
        let args = ["-i", "-s", "-w"].map(String::from);
        ("caffeinate", [&args[..], &[pid.to_string()]].concat())
    }

    /// `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)`, held by a
    /// PowerShell that waits for the process `pid` to end.
    pub fn powershell(pid: u32) -> (&'static str, Vec<String>) {
        let script = format!(
            "$k = Add-Type -Name Power -Namespace VoicePodcast -PassThru -MemberDefinition \
             '[DllImport(\"kernel32.dll\")] public static extern uint SetThreadExecutionState(uint f);'; \
             [void]$k::SetThreadExecutionState([uint32]2147483649); Wait-Process -Id {pid}"
        );
        let args = ["-NoProfile", "-NonInteractive", "-Command"].map(String::from);
        ("powershell", [&args[..], &[script]].concat())
    }
}

#[cfg(any(target_os = "macos", windows))]
mod sleep {
    use std::any::Any;

    use super::helper;

    pub fn block(_reason: &str) -> Result<Box<dyn Any>, String> {
        #[cfg(target_os = "macos")]
        let (program, args) = helper::caffeinate(std::process::id());
        #[cfg(windows)]
        let (program, args) = helper::powershell(std::process::id());
        helper::hold(program, &args)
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

    // covers: REQ-077
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn sleep_inhibit_falls_back_when_bus_missing() {
        let nowhere = dbus::channel::Channel::open_private("unix:path=/no/such/bus")
            .map(dbus::blocking::Connection::from);
        let error = sleep::inhibit(nowhere, "test").err().unwrap();
        assert!(!error.is_empty());
    }

    // covers: REQ-077
    #[test]
    fn the_helper_programs_wait_for_this_app_and_are_stopped_with_the_job() {
        let (program, args) = helper::caffeinate(42);
        assert_eq!(
            (program, args.join(" ")),
            ("caffeinate", "-i -s -w 42".into())
        );
        let (program, args) = helper::powershell(42);
        assert_eq!(program, "powershell");
        let script = args.last().unwrap();
        assert!(script.contains("SetThreadExecutionState") && script.ends_with("-Id 42"));
        assert!(helper::hold("/no/such/program", &[]).is_err());
        // Dropping the guard ends the program: this returns at once, not in a minute.
        #[cfg(unix)]
        drop(helper::hold("sleep", &["60".into()]).unwrap());
    }
}
