// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! Copying files to and from a rented machine, with a checksum for every file.

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::error::{Error, Result, failed};
use crate::jobs::Monitor;
use crate::ssh::{RemoteShell, validate_remote_path};
use crate::store::{create_private_dir, is_safe_relative, list_files, sha256_file, write_atomic};

/// The list of checksums sent along with an upload.
pub const SUMS_FILE: &str = "SHA256SUMS";
const ATTEMPTS: u32 = 3;
/// A job has far fewer files than this.
const MAX_FILES: usize = 20_000;

/// Writes the checksum of every file of `folder` into it. Returns the file names.
fn write_sums(folder: &Path) -> Result<Vec<String>> {
    let mut sums = String::new();
    let mut files = Vec::new();
    for file in list_files(folder)? {
        if file == SUMS_FILE {
            continue;
        }
        sums.push_str(&format!("{}  {file}\n", sha256_file(&folder.join(&file))?));
        files.push(file);
    }
    write_atomic(&folder.join(SUMS_FILE), sums.as_bytes())?;
    Ok(files)
}

/// Copies the folder `bundle` to `remote` and has the machine check every file. A file
/// that did not arrive intact is sent again; after three attempts it is reported.
pub fn upload_checked(
    shell: &dyn RemoteShell,
    bundle: &Path,
    remote: &str,
    pause: Duration,
    monitor: &dyn Monitor,
) -> Result<()> {
    validate_remote_path(remote)?;
    let files = write_sums(bundle)?;
    let mut copied = Err(failed("nothing was copied"));
    for attempt in 0..ATTEMPTS {
        monitor.check_cancelled()?;
        if attempt > 0 {
            monitor.log("the upload was interrupted: sending again");
            std::thread::sleep(pause);
        }
        // Copying onto an existing folder would put the files one level too deep.
        copied = shell
            .run(&format!("mkdir -p /workspace && rm -rf {remote}"))
            .and_then(|_| shell.upload(bundle, remote));
        if copied.is_ok() {
            break;
        }
    }
    copied?;
    for attempt in 0.. {
        monitor.check_cancelled()?;
        let answer = shell.run(&format!(
            "cd {remote} && sha256sum -c {SUMS_FILE} 2>/dev/null; true"
        ))?;
        let intact: std::collections::HashSet<&str> = answer
            .lines()
            .filter_map(|l| l.strip_suffix(": OK"))
            .collect();
        let damaged: Vec<&String> = files
            .iter()
            .filter(|f| !intact.contains(f.as_str()))
            .collect();
        if damaged.is_empty() {
            monitor.log(&format!(
                "{} files copied and their checksums verified on the rented machine",
                files.len()
            ));
            break;
        }
        if attempt + 1 >= ATTEMPTS {
            let names: Vec<&str> = damaged.iter().take(5).map(|f| f.as_str()).collect();
            return Err(failed(format!(
                "{} files could not be copied intact to the rented machine: {}",
                damaged.len(),
                names.join(", ")
            )));
        }
        monitor.log(&format!(
            "{} files arrived damaged: sending them again",
            damaged.len()
        ));
        std::thread::sleep(pause);
        // The list itself may be the damaged file.
        for file in damaged
            .iter()
            .map(|f| f.as_str())
            .chain(std::iter::once(SUMS_FILE))
        {
            // A failure here shows up at the next check.
            if let Err(error) = shell.upload(&bundle.join(file), &format!("{remote}/{file}")) {
                monitor.log(&error.to_string());
            }
        }
    }
    Ok(())
}

/// Reads the output of `sha256sum` and refuses names that leave the folder.
fn parse_listing(text: &str) -> Result<Vec<(String, String)>> {
    let mut files = Vec::new();
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let bad = || failed("the rented machine sent an invalid file list");
        let (sum, name) = line.split_once("  ").ok_or_else(bad)?;
        let name = name.strip_prefix("./").unwrap_or(name);
        if sum.len() != 64 || !sum.bytes().all(|b| b.is_ascii_hexdigit()) || !is_safe_relative(name)
        {
            return Err(bad());
        }
        files.push((sum.to_ascii_lowercase(), name.to_string()));
        if files.len() > MAX_FILES {
            return Err(bad());
        }
    }
    files.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(files)
}

fn fetch_file(
    shell: &dyn RemoteShell,
    remote: &str,
    sum: &str,
    target: &Path,
    pause: Duration,
    monitor: &dyn Monitor,
) -> Result<()> {
    if target.is_file() && sha256_file(target)? == sum {
        return Ok(());
    }
    if let Some(parent) = target.parent() {
        create_private_dir(parent)?;
    }
    let mut part = target.as_os_str().to_owned();
    part.push(".part");
    let part = std::path::PathBuf::from(part);
    let mut last: Option<Error> = None;
    for attempt in 0..ATTEMPTS {
        monitor.check_cancelled()?;
        if attempt > 0 {
            std::thread::sleep(pause);
        }
        // What already arrived is not downloaded again.
        let offset = fs::metadata(&part).map_or(0, |m| m.len());
        match shell.fetch(remote, offset, &part) {
            Ok(()) if sha256_file(&part)? == sum => {
                fs::rename(&part, target)?;
                return Ok(());
            }
            Ok(()) => {
                // Complete but wrong: nothing of it can be trusted.
                let _ = fs::remove_file(&part);
                monitor.log("a downloaded file has the wrong checksum: downloading it again");
                last = Some(failed("checksum mismatch: the download is damaged"));
            }
            Err(error) => {
                monitor.log("the download was interrupted: continuing where it stopped");
                last = Some(error);
            }
        }
    }
    Err(last.unwrap_or_else(|| failed("the download failed")))
}

/// Copies every file of the remote folder into `local`, resuming after an interruption
/// and checking each checksum. Files that did arrive are kept even if another fails.
pub fn download_checked(
    shell: &dyn RemoteShell,
    remote: &str,
    local: &Path,
    pause: Duration,
    monitor: &dyn Monitor,
) -> Result<()> {
    validate_remote_path(remote)?;
    let listing = shell.run(&format!(
        "cd {remote} && find . -type f -exec sha256sum {{}} +"
    ))?;
    let files = parse_listing(&listing)?;
    create_private_dir(local)?;
    let mut failure = None;
    for (sum, name) in &files {
        let source = format!("{remote}/{name}");
        match fetch_file(shell, &source, sum, &local.join(name), pause, monitor) {
            Ok(()) => {}
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => failure = Some(error),
        }
    }
    match failure {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::{FakeShells, RemoteBehaviour, TestMonitor};

    const REMOTE: &str = "/workspace/job";

    fn setup(behaviour: RemoteBehaviour) -> (tempfile::TempDir, FakeShells) {
        let tmp = tempfile::tempdir().unwrap();
        let shells = FakeShells::new(&tmp.path().join("remote"));
        shells.set(behaviour);
        write_atomic(&tmp.path().join("bundle/job.json"), b"{}").unwrap();
        write_atomic(&tmp.path().join("bundle/clips/0001.wav"), &[7; 1000]).unwrap();
        (tmp, shells)
    }

    fn upload(tmp: &Path, shells: &FakeShells, monitor: &TestMonitor) -> Result<()> {
        upload_checked(shells, &tmp.join("bundle"), REMOTE, Duration::ZERO, monitor)
    }

    // covers: REQ-089
    #[test]
    fn every_uploaded_file_is_checked_there_and_a_damaged_one_is_sent_again() {
        let (tmp, shells) = setup(RemoteBehaviour {
            damaged_uploads: 1,
            ..Default::default()
        });
        let monitor = TestMonitor::default();
        upload(tmp.path(), &shells, &monitor).unwrap();
        assert!(
            monitor
                .logs()
                .iter()
                .any(|l| l.contains("1 files arrived damaged"))
        );
        assert!(
            monitor
                .logs()
                .iter()
                .any(|l| l.contains("2 files copied and their checksums verified"))
        );
        assert_eq!(
            fs::read(shells.local("/workspace/job/clips/0001.wav")).unwrap(),
            vec![7; 1000]
        );
    }

    // covers: REQ-089
    #[test]
    fn a_file_that_never_arrives_intact_is_reported() {
        let (tmp, shells) = setup(RemoteBehaviour {
            damaged_uploads: usize::MAX,
            ..Default::default()
        });
        let error = upload(tmp.path(), &shells, &TestMonitor::default()).unwrap_err();
        assert!(error.to_string().contains("clips/0001.wav"), "{error}");
        let (tmp, shells) = setup(RemoteBehaviour {
            fail_upload: true,
            ..Default::default()
        });
        assert!(upload(tmp.path(), &shells, &TestMonitor::default()).is_err());
        let cancelled = upload(tmp.path(), &shells, &TestMonitor::cancelled());
        assert!(matches!(cancelled, Err(Error::Cancelled)));
    }

    fn download(behaviour: RemoteBehaviour) -> (tempfile::TempDir, FakeShells, Result<()>) {
        let (tmp, shells) = setup(RemoteBehaviour::default());
        upload(tmp.path(), &shells, &TestMonitor::default()).unwrap();
        shells.set(behaviour);
        let result = download_checked(
            &shells,
            REMOTE,
            &tmp.path().join("down"),
            Duration::ZERO,
            &TestMonitor::default(),
        );
        (tmp, shells, result)
    }

    // covers: REQ-029, REQ-092
    #[test]
    fn a_cut_download_continues_at_the_byte_where_it_stopped() {
        let (tmp, shells, result) = download(RemoteBehaviour {
            cut_downloads: 2,
            ..Default::default()
        });
        result.unwrap();
        assert_eq!(
            fs::read(tmp.path().join("down/clips/0001.wav")).unwrap(),
            vec![7; 1000]
        );
        // The second request starts after the half that had arrived.
        let offsets = shells.fetched_offsets();
        assert_eq!(offsets[0], 0);
        assert!(offsets[1] > 0 && offsets[2] > offsets[1], "{offsets:?}");
    }

    // covers: REQ-029
    #[test]
    fn a_wrong_checksum_is_downloaded_again_and_then_reported() {
        let (tmp, _shells, result) = download(RemoteBehaviour {
            damaged_downloads: 1,
            ..Default::default()
        });
        result.unwrap();
        assert!(tmp.path().join("down/job.json").is_file());
        let (tmp, _shells, result) = download(RemoteBehaviour {
            damaged_downloads: usize::MAX,
            ..Default::default()
        });
        assert!(result.unwrap_err().to_string().contains("checksum"));
        assert!(!tmp.path().join("down/clips/0001.wav").exists());
    }

    #[test]
    fn a_hostile_file_list_is_refused() {
        let sum = "a".repeat(64);
        assert_eq!(
            parse_listing(&format!("{sum}  ./a/b.wav\n")).unwrap()[0].1,
            "a/b.wav"
        );
        for bad in [
            format!("{sum}  ../x"),
            format!("{sum}  /etc/passwd"),
            "short  x".to_string(),
            "nonsense".to_string(),
        ] {
            assert!(parse_listing(&bad).is_err(), "{bad}");
        }
    }
}
