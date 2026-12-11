// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Starting the program: options, single instance, wiring of the real parts.

use std::fs::{File, OpenOptions};
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crate::app::{App, Parts, RealProviders};
use crate::engine::ProcessFactory;
use crate::error::{Result, failed, invalid};
use crate::providers::ProviderKind;
use crate::python_env::{HttpDownloader, uv_release, worker_command};
use crate::recording::device::SoundCard;
use crate::rental::Timing;
use crate::secrets::{Keyring, SystemKeyring, inside_project};
use crate::ssh::OpenSsh;
use crate::store::DataDir;
use crate::system::RealSystem;

pub const HELP: &str = "Voice Podcast: write a dialogue, get a podcast.

Usage: podcast_generator [options]
  --data-dir <folder>   where recordings, voices and episodes are kept
  --install-launcher    add the app to the applications menu, then exit
  --version             print the version
  --help                print this help
";

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub data_dir: Option<PathBuf>,
    pub install_launcher: bool,
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Run(Options),
    Help,
    Version,
}

pub fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Command> {
    let mut options = Options::default();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| invalid(format!("{arg} needs a value")))
        };
        match arg.as_str() {
            "--help" | "-h" => return Ok(Command::Help),
            "--version" | "-V" => return Ok(Command::Version),
            "--install-launcher" => options.install_launcher = true,
            "--data-dir" => options.data_dir = Some(value()?.into()),
            other => return Err(invalid(format!("unknown option {other} (see --help)"))),
        }
    }
    Ok(Command::Run(options))
}

/// The real connections to this computer and to the network.
pub fn real_parts(data: &DataDir) -> Parts {
    let launcher_dir = if cfg!(target_os = "linux") {
        dirs::data_dir().map(|d| d.join("applications"))
    } else {
        None
    };
    Parts {
        system: Arc::new(RealSystem),
        keyring: Box::new(SystemKeyring::vast()),
        provider_keyrings: ProviderKind::ALL
            .into_iter()
            .filter(|k| *k != ProviderKind::Vast)
            .map(|k| (k, Box::new(SystemKeyring::of(k)) as Box<dyn Keyring>))
            .collect(),
        capture: Arc::new(SoundCard),
        engines: Arc::new(ProcessFactory::new(
            worker_command(data),
            data.python().join("scratch"),
        )),
        shells: Arc::new(OpenSsh::default()),
        cloud: Arc::new(RealProviders),
        downloader: Arc::new(HttpDownloader),
        uv: uv_release(),
        timing: Timing::default(),
        launcher_dir,
    }
}

/// Holds the lock that allows one running app per data folder.
pub struct InstanceLock {
    _file: File,
}

pub enum Instance {
    First(InstanceLock),
    /// Another copy is running on this data folder.
    AlreadyRunning,
}

pub fn single_instance(data: &DataDir) -> Result<Instance> {
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.lock_file())?;
    match file.try_lock() {
        Ok(()) => Ok(Instance::First(InstanceLock { _file: file })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(Instance::AlreadyRunning),
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

/// Looks every minute for a rented machine that is about to destroy itself, for as
/// long as the app exists.
fn warn_before_expiry(app: Weak<App>) {
    std::thread::spawn(move || {
        while let Some(running) = app.upgrade() {
            if let Err(error) = running.warn_expiring() {
                tracing::warn!("cannot look at the rented machines: {error}");
            }
            drop(running);
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

/// Starts the app and runs `window` (the native window) until it is closed.
pub fn run(
    options: &Options,
    parts: impl FnOnce(&DataDir) -> Parts,
    window: impl FnOnce(Arc<App>) -> Result<()>,
) -> Result<()> {
    let root = options
        .data_dir
        .clone()
        .or_else(DataDir::default_root)
        .ok_or_else(|| failed("cannot find your data folder: use --data-dir"))?;
    // Recordings, voices and the API key must never end up in a repository.
    if let Some(project) = inside_project(&root) {
        return Err(invalid(format!(
            "the data folder is inside the project {}: use --data-dir with a folder outside it",
            project.display()
        )));
    }
    let data = DataDir::open(root)?;
    let parts = parts(&data);
    if options.install_launcher {
        let app = App::new(data, parts)?;
        let path = app.create_launcher(&std::env::current_exe()?)?;
        println!("Added to the applications menu: {}", path.display());
        return Ok(());
    }
    let _lock = match single_instance(&data)? {
        Instance::First(lock) => lock,
        Instance::AlreadyRunning => {
            println!("Voice Podcast is already running: look for its window.");
            return Ok(());
        }
    };
    let app = App::new(data, parts)?;
    // The entry in the applications menu is kept up to date by the program itself.
    if let Err(error) = std::env::current_exe()
        .map_err(Into::into)
        .and_then(|program| app.ensure_launcher(&program))
    {
        tracing::warn!("cannot write the applications menu entry: {error}");
    }
    warn_before_expiry(Arc::downgrade(&app));
    // Jobs left on rented machines are taken up again, without delaying the window.
    let background = app.clone();
    std::thread::spawn(move || {
        if let Err(error) = background.catch_up() {
            tracing::warn!("cannot look for rented machines: {error}");
        }
    });
    window(app)
}

/// The whole program; returns the exit code.
pub fn main(args: impl IntoIterator<Item = String>) -> i32 {
    let _ = tracing_subscriber::fmt().with_target(false).try_init();
    let result = parse_args(args).and_then(|command| match command {
        Command::Help => {
            print!("{HELP}");
            Ok(())
        }
        Command::Version => {
            println!("podcast_generator {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Command::Run(options) => run(&options, real_parts, crate::ui::run),
    });
    match result {
        Ok(()) => 0,
        Err(error) => {
            eprintln!("Error: {error}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::fake_parts;

    fn args(list: &[&str]) -> Result<Command> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options_are_read() {
        assert_eq!(args(&[]).unwrap(), Command::Run(Options::default()));
        let full = args(&["--data-dir", "/x", "--install-launcher"]).unwrap();
        assert_eq!(
            full,
            Command::Run(Options {
                data_dir: Some("/x".into()),
                install_launcher: true,
            })
        );
        assert_eq!(args(&["-h"]).unwrap(), Command::Help);
        assert_eq!(args(&["--version"]).unwrap(), Command::Version);
        for bad in [&["--data-dir"][..], &["--nope"]] {
            assert!(args(bad).is_err());
        }
        assert_eq!(main(["--help".to_string()]), 0);
        assert_eq!(main(["--version".to_string()]), 0);
        assert_eq!(main(["--bad".to_string()]), 1);
    }

    // covers: REQ-001
    #[test]
    fn no_listener_is_opened_and_the_app_runs_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let options = Options {
            data_dir: Some(tmp.path().join("data")),
            ..Default::default()
        };
        let launcher = tmp.path().join("apps");
        let mut seen = None;
        run(
            &options,
            |data| fake_parts(data, &launcher).0,
            |app| {
                // While the window is open a second start finds the lock.
                let second = single_instance(&app.data).unwrap();
                seen = Some(matches!(second, Instance::AlreadyRunning));
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(seen, Some(true));
        // After the window is closed the lock is free again.
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        assert!(matches!(
            single_instance(&data).unwrap(),
            Instance::First(_)
        ));
        // A second start while the first runs exits quietly.
        let _first = single_instance(&data).unwrap();
        let mut ran = false;
        run(
            &options,
            |d| fake_parts(d, &launcher).0,
            |_| {
                ran = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(!ran);
    }

    // covers: REQ-093
    #[test]
    fn a_data_folder_inside_a_project_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(".git")).unwrap();
        let options = Options {
            data_dir: Some(tmp.path().join("data")),
            ..Default::default()
        };
        let error = run(&options, |data| fake_parts(data, tmp.path()).0, |_| Ok(())).unwrap_err();
        assert!(error.to_string().contains("--data-dir"), "{error}");
        assert!(!tmp.path().join("data").exists());
    }

    // covers: REQ-001
    #[test]
    fn the_launcher_can_be_installed_from_the_command_line() {
        let tmp = tempfile::tempdir().unwrap();
        let launcher = tmp.path().join("apps");
        let options = Options {
            data_dir: Some(tmp.path().join("data")),
            install_launcher: true,
        };
        run(&options, |data| fake_parts(data, &launcher).0, |_| Ok(())).unwrap();
        let entry = std::fs::read_to_string(launcher.join("voice-podcast.desktop")).unwrap();
        assert!(entry.contains("Terminal=false") && entry.contains("Exec=\""));
    }

    #[test]
    fn the_real_parts_can_be_assembled() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let parts = real_parts(&data);
        assert_eq!(parts.launcher_dir.is_some(), cfg!(target_os = "linux"));
    }
}
