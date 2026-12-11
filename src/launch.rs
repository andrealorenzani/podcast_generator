// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Starting the program: options, single instance, wiring of the real parts.

use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, Write};
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;

use crate::app::{App, Parts, VastProvider};
use crate::engine::ProcessFactory;
use crate::error::{Result, failed, invalid};
use crate::python_env::{HttpDownloader, uv_release, worker_command};
use crate::recording::device::SoundCard;
use crate::rental::Timing;
use crate::secrets::{SystemKeyring, inside_project};
use crate::ssh::OpenSsh;
use crate::store::DataDir;
use crate::system::RealSystem;
use crate::web;

pub const HELP: &str = "Voice Podcast: write a dialogue, get a podcast.

Usage: podcast_generator [options]
  --data-dir <folder>   where recordings, voices and episodes are kept
  --port <number>       port on 127.0.0.1 (default: any free port)
  --no-browser          do not open the page in the browser
  --install-launcher    add the app to the applications menu, then exit
  --version             print the version
  --help                print this help
";

#[derive(Debug, Default, PartialEq)]
pub struct Options {
    pub data_dir: Option<PathBuf>,
    pub port: u16,
    pub no_browser: bool,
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
            "--no-browser" => options.no_browser = true,
            "--install-launcher" => options.install_launcher = true,
            "--data-dir" => options.data_dir = Some(value()?.into()),
            "--port" => {
                options.port = value()?
                    .parse()
                    .map_err(|_| invalid("--port needs a number from 0 to 65535"))?;
            }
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
        keyring: Box::new(SystemKeyring),
        capture: Arc::new(SoundCard),
        engines: Arc::new(ProcessFactory::new(
            worker_command(data),
            data.python().join("scratch"),
        )),
        shells: Arc::new(OpenSsh::default()),
        cloud: Arc::new(VastProvider),
        downloader: Arc::new(HttpDownloader),
        uv: uv_release(),
        timing: Timing::default(),
        launcher_dir,
    }
}

/// Holds the lock that allows one running app per data folder. The file also keeps the
/// address of the running app, so a second start just opens its page.
pub struct InstanceLock {
    file: File,
}

pub enum Instance {
    First(InstanceLock),
    /// Another copy is running at this address.
    AlreadyRunning(String),
}

pub fn single_instance(data: &DataDir) -> Result<Instance> {
    let mut file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.lock_file())?;
    match file.try_lock() {
        Ok(()) => Ok(Instance::First(InstanceLock { file })),
        Err(std::fs::TryLockError::WouldBlock) => {
            let mut url = String::new();
            file.read_to_string(&mut url)?;
            Ok(Instance::AlreadyRunning(url.trim().to_string()))
        }
        Err(std::fs::TryLockError::Error(e)) => Err(e.into()),
    }
}

impl InstanceLock {
    pub fn publish(&mut self, url: &str) -> Result<()> {
        self.file.set_len(0)?;
        self.file.rewind()?;
        self.file.write_all(url.as_bytes())?;
        self.file.flush()?;
        Ok(())
    }
}

fn open_page(url: &str) {
    if let Err(error) = open::that_detached(url) {
        eprintln!("Open {url} in your browser ({error}).");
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

/// Runs the app until Quit or Ctrl-C.
pub fn run(
    options: &Options,
    parts: impl FnOnce(&DataDir) -> Parts,
    open: impl Fn(&str),
    stop: impl Future<Output = ()> + Send + 'static,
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
    let mut lock = match single_instance(&data)? {
        Instance::First(lock) => lock,
        Instance::AlreadyRunning(url) => {
            println!("Voice Podcast is already running at {url}");
            if !options.no_browser && url.starts_with("http://127.0.0.1:") {
                open(&url);
            }
            return Ok(());
        }
    };
    let app = App::new(data, parts)?;
    let runtime = tokio::runtime::Runtime::new()?;
    runtime.block_on(async {
        let bound = web::bind(app, options.port).await?;
        let url = bound.url();
        lock.publish(&url)?;
        println!("Voice Podcast is running at {url}");
        if !options.no_browser {
            open(&url);
        }
        warn_before_expiry(Arc::downgrade(&bound.server.app));
        // Jobs left on rented machines are taken up again, without delaying the page.
        let app = bound.server.app.clone();
        std::thread::spawn(move || {
            if let Err(error) = app.catch_up() {
                tracing::warn!("cannot look for rented machines: {error}");
            }
        });
        bound.serve(stop).await
    })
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
        Command::Run(options) => run(&options, real_parts, open_page, async {
            let _ = tokio::signal::ctrl_c().await;
        }),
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
    use std::sync::Mutex;

    fn args(list: &[&str]) -> Result<Command> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options_are_read() {
        assert_eq!(args(&[]).unwrap(), Command::Run(Options::default()));
        let full = args(&[
            "--data-dir",
            "/x",
            "--port",
            "8080",
            "--no-browser",
            "--install-launcher",
        ])
        .unwrap();
        assert_eq!(
            full,
            Command::Run(Options {
                data_dir: Some("/x".into()),
                port: 8080,
                no_browser: true,
                install_launcher: true,
            })
        );
        assert_eq!(args(&["-h"]).unwrap(), Command::Help);
        assert_eq!(args(&["--version"]).unwrap(), Command::Version);
        for bad in [&["--port", "x"][..], &["--port"], &["--nope"]] {
            assert!(args(bad).is_err());
        }
        assert_eq!(main(["--help".to_string()]), 0);
        assert_eq!(main(["--version".to_string()]), 0);
        assert_eq!(main(["--bad".to_string()]), 1);
    }

    // covers: REQ-001
    #[test]
    fn it_serves_on_loopback_opens_the_page_and_runs_only_once() {
        let tmp = tempfile::tempdir().unwrap();
        let options = Options {
            data_dir: Some(tmp.path().join("data")),
            ..Default::default()
        };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let (opened, url) = std::sync::mpsc::channel::<String>();
        let first = std::thread::spawn({
            let options = Options {
                data_dir: options.data_dir.clone(),
                ..Default::default()
            };
            let launcher = tmp.path().join("apps");
            move || {
                let opened = Mutex::new(opened);
                run(
                    &options,
                    |data| fake_parts(data, &launcher).0,
                    |url| opened.lock().unwrap().send(url.to_string()).unwrap(),
                    async {
                        let _ = stopped.await;
                    },
                )
            }
        });
        let url = url.recv().unwrap();
        assert!(url.starts_with("http://127.0.0.1:"), "{url}");
        // A second start opens the same page and exits.
        let second = Mutex::new(Vec::new());
        run(
            &options,
            |data| fake_parts(data, tmp.path()).0,
            |u| second.lock().unwrap().push(u.to_string()),
            async {},
        )
        .unwrap();
        assert_eq!(*second.lock().unwrap(), vec![url]);
        stop.send(()).unwrap();
        first.join().unwrap().unwrap();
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
        let error = run(
            &options,
            |data| fake_parts(data, tmp.path()).0,
            |_| {},
            async {},
        )
        .unwrap_err();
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
            ..Default::default()
        };
        run(
            &options,
            |data| fake_parts(data, &launcher).0,
            |_| {},
            async {},
        )
        .unwrap();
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
