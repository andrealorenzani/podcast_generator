// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Installs the Python environment of the speech engine: a pinned `uv`, checked by
//! SHA-256, then the locked packages.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use rust_embed::Embed;
use serde::Serialize;

use crate::engine::WorkerCommand;
use crate::error::{Result, failed, refused};
use crate::jobs::Monitor;
use crate::store::{DataDir, create_private_dir, set_mode, sha256_file, write_atomic};
use crate::system::System;

pub const UV_VERSION: &str = "0.13.14";
/// Free space needed before installing.
pub const REQUIRED_FREE_BYTES: u64 = 35_000_000_000;

/// The Python files shipped inside the program.
#[derive(Embed)]
#[folder = "src/python/"]
struct Scripts;

/// Writes the shipped Python files whose name passes `wanted` into `folder`.
pub fn write_scripts(folder: &Path, wanted: impl Fn(&str) -> bool) -> Result<()> {
    for name in Scripts::iter() {
        if wanted(&name)
            && let Some(file) = Scripts::get(&name)
        {
            write_atomic(&folder.join(name.as_ref()), &file.data)?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct UvRelease {
    pub url: String,
    pub sha256: String,
}

/// The pinned download for this computer, if installation is supported on it.
pub fn uv_release() -> Option<UvRelease> {
    let (target, sha256) = if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        (
            "x86_64-unknown-linux-gnu",
            "7102a7a85acbd33cd847451ead0b1e955ce28029e17ddb6bcc2bbc35f8fa2595",
        )
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        (
            "aarch64-apple-darwin",
            "698daab0890891db80485b6f400c1952b322c651f0a2a0213ce933da91e6a368",
        )
    } else {
        return None;
    };
    Some(UvRelease {
        url: format!(
            "https://github.com/astral-sh/uv/releases/download/{UV_VERSION}/uv-{target}.tar.gz"
        ),
        sha256: sha256.to_string(),
    })
}

#[derive(Debug, Clone, Serialize)]
pub struct DiskStatus {
    pub free_gb: Option<f64>,
    pub required_gb: f64,
    pub enough: bool,
}

pub fn disk_status(system: &dyn System, path: &Path) -> DiskStatus {
    let free = system.free_disk_bytes(path);
    DiskStatus {
        free_gb: free.map(|b| b as f64 / 1e9),
        required_gb: REQUIRED_FREE_BYTES as f64 / 1e9,
        enough: free.is_some_and(|b| b >= REQUIRED_FREE_BYTES),
    }
}

pub trait Downloader: Send + Sync {
    fn fetch(&self, url: &str, target: &Path) -> Result<()>;
}

/// Downloads over HTTPS.
pub struct HttpDownloader;

impl Downloader for HttpDownloader {
    fn fetch(&self, url: &str, target: &Path) -> Result<()> {
        let fail = |e: String| failed(format!("download failed: {e}"));
        if !url.starts_with("https://") {
            return Err(fail("only HTTPS addresses are used".into()));
        }
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(600))
            .https_only(true)
            .build()
            .map_err(|e| fail(e.to_string()))?;
        let mut response = client
            .get(url)
            .send()
            .and_then(reqwest::blocking::Response::error_for_status)
            .map_err(|e| fail(e.to_string()))?;
        let mut file = std::fs::File::create(target)?;
        std::io::copy(&mut response, &mut file)?;
        Ok(())
    }
}

/// The Python interpreter of the installed environment.
fn interpreter(data: &DataDir) -> PathBuf {
    let venv = data.python().join(".venv");
    if cfg!(windows) {
        venv.join("Scripts/python.exe")
    } else {
        venv.join("bin/python")
    }
}

/// The marker written after a complete installation.
fn marker(data: &DataDir) -> PathBuf {
    data.python().join("installed")
}

pub fn is_installed(data: &DataDir) -> bool {
    marker(data).is_file() && interpreter(data).exists()
}

/// How to start the worker of the speech engine.
pub fn worker_command(data: &DataDir) -> WorkerCommand {
    let python = data.python();
    WorkerCommand {
        program: interpreter(data),
        args: vec![python.join("worker.py").to_string_lossy().into_owned()],
        env: vec![(
            "HF_HOME".into(),
            python.join("models").to_string_lossy().into_owned(),
        )],
    }
}

/// Takes the `uv` program out of the downloaded archive.
fn extract_uv(archive: &Path, target: &Path) -> Result<()> {
    let file = std::fs::File::open(archive)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in tar.entries()? {
        let mut entry = entry?;
        let is_uv = entry.header().entry_type().is_file()
            && entry.path()?.file_name().is_some_and(|n| n == "uv");
        if is_uv {
            let mut bytes = Vec::new();
            entry.read_to_end(&mut bytes)?;
            write_atomic(target, &bytes)?;
            set_mode(target, 0o700)?;
            return Ok(());
        }
    }
    Err(failed("the downloaded archive does not contain uv"))
}

/// Runs a program to its end, stopping it if the job is cancelled.
fn run_cancellable(mut command: Command, log: &Path, monitor: &dyn Monitor) -> Result<()> {
    let output = std::fs::File::create(log)?;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(output.try_clone()?)
        .stderr(output)
        .spawn()
        .map_err(|e| failed(format!("cannot start the installer: {e}")))?;
    loop {
        if let Some(status) = child.try_wait()? {
            if status.success() {
                return Ok(());
            }
            let text = std::fs::read_to_string(log).unwrap_or_default();
            let lines: Vec<&str> = text.lines().collect();
            for line in &lines[lines.len().saturating_sub(10)..] {
                monitor.log(line);
            }
            return Err(failed(
                "the installation of the Python packages failed (see the log)",
            ));
        }
        if monitor.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(crate::error::Error::Cancelled);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The one-click installation.
pub fn install(
    data: &DataDir,
    system: &dyn System,
    downloader: &dyn Downloader,
    release: Option<UvRelease>,
    monitor: &dyn Monitor,
) -> Result<String> {
    let disk = disk_status(system, data.root());
    if !disk.enough {
        return Err(refused(format!(
            "at least {:.0} GB of free disk space are needed, {} are free",
            disk.required_gb,
            disk.free_gb
                .map_or("an unknown amount".to_string(), |g| format!("{g:.0} GB")),
        )));
    }
    let release = release.ok_or_else(|| {
        refused("automatic installation is only available on Linux (x86-64) and macOS (Apple chip)")
    })?;
    let python = data.python();
    create_private_dir(&python)?;
    let _ = std::fs::remove_file(marker(data));

    monitor.progress(0.05, "downloading the installer");
    let archive = python.join("uv.tar.gz");
    downloader.fetch(&release.url, &archive)?;
    if sha256_file(&archive)? != release.sha256 {
        let _ = std::fs::remove_file(&archive);
        return Err(failed(
            "the downloaded installer does not match its checksum: nothing was run",
        ));
    }
    let uv = python.join("bin").join("uv");
    extract_uv(&archive, &uv)?;
    std::fs::remove_file(&archive)?;
    write_scripts(&python, |_| true)?;
    monitor.check_cancelled()?;

    monitor.progress(
        0.15,
        "installing Python and the speech packages (several GB)",
    );
    let mut command = Command::new(&uv);
    command
        .args(["sync", "--frozen", "--no-dev", "--project"])
        .arg(&python)
        .env("UV_PYTHON_INSTALL_DIR", python.join("interpreters"))
        .env("UV_CACHE_DIR", python.join("cache"))
        .env("UV_PYTHON_PREFERENCE", "only-managed");
    run_cancellable(command, &python.join("install.log"), monitor)?;
    write_atomic(&marker(data), UV_VERSION.as_bytes())?;
    Ok("The speech software is installed. The models are downloaded at first use.".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{FakeSystem, FileDownloader, TestMonitor};

    // covers: REQ-004
    #[test]
    fn installation_is_refused_below_35_gb() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path()).unwrap();
        let system = FakeSystem::with_free_disk(34_000_000_000);
        assert!(!disk_status(&system, data.root()).enough);
        let downloader = FileDownloader::new(tmp.path().join("none"));
        let error = install(
            &data,
            &system,
            &downloader,
            uv_release(),
            &TestMonitor::default(),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("35 GB") && error.contains("34 GB"),
            "{error}"
        );
        assert_eq!(downloader.calls(), 0);
        assert!(disk_status(&FakeSystem::with_free_disk(35_000_000_000), data.root()).enough);
    }

    /// An archive like the real one, holding a shell script named `uv`.
    fn fake_archive(path: &Path, script: &str) -> String {
        let gz = flate2::write::GzEncoder::new(
            std::fs::File::create(path).unwrap(),
            flate2::Compression::fast(),
        );
        let mut tar = tar::Builder::new(gz);
        let mut header = tar::Header::new_gnu();
        header.set_size(script.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        tar.append_data(&mut header, "uv-x86_64/uv", script.as_bytes())
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        sha256_file(path).unwrap()
    }

    // covers: REQ-004
    #[cfg(unix)]
    #[test]
    fn one_action_installs_the_pinned_environment() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        let archive = tmp.path().join("uv.tar.gz");
        // The fake uv creates the interpreter, as `uv sync` would.
        let sha256 = fake_archive(
            &archive,
            "#!/bin/sh\nfor last; do :; done\necho \"$@\" > \"$last/args\"\nmkdir -p \"$last/.venv/bin\"\ntouch \"$last/.venv/bin/python\"\n",
        );
        let release = UvRelease {
            url: "https://example.invalid/uv.tar.gz".into(),
            sha256,
        };
        let system = FakeSystem::default();
        let downloader = FileDownloader::new(archive.clone());
        assert!(!is_installed(&data));
        install(
            &data,
            &system,
            &downloader,
            Some(release.clone()),
            &TestMonitor::default(),
        )
        .unwrap();
        assert!(is_installed(&data));
        let args = std::fs::read_to_string(data.python().join("args")).unwrap();
        assert!(args.starts_with("sync --frozen"), "{args}");
        for file in ["worker.py", "pyproject.toml", "uv.lock", "models.json"] {
            assert!(data.python().join(file).is_file(), "{file}");
        }
        let command = worker_command(&data);
        assert!(command.program.ends_with("python"));

        // A download that does not match the checksum is never run.
        let wrong = UvRelease {
            sha256: "0".repeat(64),
            ..release.clone()
        };
        let error = install(
            &data,
            &system,
            &downloader,
            Some(wrong),
            &TestMonitor::default(),
        );
        assert!(error.unwrap_err().to_string().contains("checksum"));
        assert!(!is_installed(&data));
        assert!(install(&data, &system, &downloader, None, &TestMonitor::default()).is_err());
    }

    // covers: REQ-004
    #[cfg(unix)]
    #[test]
    fn failures_and_cancel_are_reported() {
        let tmp = tempfile::tempdir().unwrap();
        let data = DataDir::open(tmp.path().join("data")).unwrap();
        let archive = tmp.path().join("uv.tar.gz");
        let run = |script: &str, monitor: &TestMonitor| {
            let release = UvRelease {
                url: "https://example.invalid/".into(),
                sha256: fake_archive(&archive, script),
            };
            let downloader = FileDownloader::new(archive.clone());
            install(
                &data,
                &FakeSystem::default(),
                &downloader,
                Some(release),
                monitor,
            )
        };
        let monitor = TestMonitor::default();
        assert!(run("#!/bin/sh\necho resolver exploded\nexit 1\n", &monitor).is_err());
        assert!(
            monitor
                .logs()
                .iter()
                .any(|l| l.contains("resolver exploded"))
        );
        let log = tmp.path().join("log");
        let mut sleeper = Command::new("/bin/sleep");
        sleeper.arg("30");
        let result = run_cancellable(sleeper, &log, &TestMonitor::cancelled());
        assert!(matches!(result, Err(crate::error::Error::Cancelled)));
        std::fs::write(&archive, b"not an archive").unwrap();
        assert!(extract_uv(&archive, &tmp.path().join("uv")).is_err());
    }

    #[test]
    fn the_real_download_is_pinned() {
        if let Some(release) = uv_release() {
            assert!(release.url.contains(UV_VERSION));
            assert_eq!(release.sha256.len(), 64);
        }
        let tmp = tempfile::tempdir().unwrap();
        assert!(
            HttpDownloader
                .fetch("http://example.org", &tmp.path().join("x"))
                .is_err()
        );
    }

    /// The real worker script answers the protocol before any speech library is needed.
    #[cfg(unix)]
    #[test]
    fn the_worker_script_speaks_the_protocol() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        write_scripts(tmp.path(), |name| name == "worker.py").unwrap();
        let mut child = Command::new("python3")
            .arg("-B")
            .arg(tmp.path().join("worker.py"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(b"{\"cmd\":\"ping\"}\n{\"cmd\":\"render\"}\n{\"cmd\":\"fly\"}\nnot json\n")
            .unwrap();
        let output = child.wait_with_output().unwrap();
        let answers: Vec<serde_json::Value> = String::from_utf8(output.stdout)
            .unwrap()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(answers.len(), 4);
        assert_eq!(answers[0]["ok"], true);
        assert!(answers[1]["error"].as_str().unwrap().contains("no voice"));
        assert!(
            answers[2]["error"]
                .as_str()
                .unwrap()
                .contains("unknown command")
        );
        assert_eq!(answers[3]["ok"], false);
    }
}
