// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! `ssh` and `scp` to a rented machine, always with argument lists (no local shell),
//! a key made for one job and its own known-hosts file.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::error::{Error, Result, invalid};
use crate::store::{create_private_dir, set_mode};

/// Where and how to connect.
#[derive(Debug, Clone)]
pub struct Target {
    pub host: String,
    pub port: u16,
    pub key: PathBuf,
    pub known_hosts: PathBuf,
}

/// The host comes from the network: only names and addresses are accepted.
pub fn validate_host(host: &str) -> Result<()> {
    let ok = !host.is_empty()
        && host.len() <= 253
        && !host.starts_with('-')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-:".contains(c));
    if ok {
        Ok(())
    } else {
        Err(Error::Cloud(
            "the rented machine has an invalid address".into(),
        ))
    }
}

/// Remote paths are written by the app and stay simple.
pub fn validate_remote_path(path: &str) -> Result<()> {
    let ok = path.starts_with('/')
        && !path.contains("..")
        && path
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "/._-".contains(c));
    if ok {
        Ok(())
    } else {
        Err(invalid("invalid remote path"))
    }
}

impl Target {
    fn options(&self, port_flag: &str) -> Result<Vec<String>> {
        validate_host(&self.host)?;
        if self.port == 0 {
            return Err(Error::Cloud(
                "the rented machine has an invalid port".into(),
            ));
        }
        let mut args = vec![
            "-i".to_string(),
            self.key.to_string_lossy().into_owned(),
            port_flag.to_string(),
            self.port.to_string(),
        ];
        for option in [
            "IdentitiesOnly=yes".to_string(),
            "BatchMode=yes".to_string(),
            "StrictHostKeyChecking=accept-new".to_string(),
            format!("UserKnownHostsFile={}", self.known_hosts.display()),
            "ConnectTimeout=20".to_string(),
            "ServerAliveInterval=15".to_string(),
            "ServerAliveCountMax=4".to_string(),
        ] {
            args.push("-o".into());
            args.push(option);
        }
        Ok(args)
    }

    pub fn ssh_args(&self, command: &str) -> Result<Vec<String>> {
        let mut args = self.options("-p")?;
        args.push(format!("root@{}", self.host));
        args.push(command.to_string());
        Ok(args)
    }

    fn remote(&self, path: &str) -> Result<String> {
        validate_remote_path(path)?;
        // IPv6 addresses need brackets for scp.
        Ok(if self.host.contains(':') {
            format!("root@[{}]:{path}", self.host)
        } else {
            format!("root@{}:{path}", self.host)
        })
    }

    pub fn upload_args(&self, local: &Path, remote: &str) -> Result<Vec<String>> {
        let mut args = self.options("-P")?;
        args.extend(["-r".into(), "-q".into(), "--".into()]);
        args.push(local.to_string_lossy().into_owned());
        args.push(self.remote(remote)?);
        Ok(args)
    }

    /// Prints a remote file from byte `offset` to its end, to continue a download.
    pub fn fetch_args(&self, remote: &str, offset: u64) -> Result<Vec<String>> {
        validate_remote_path(remote)?;
        self.ssh_args(&format!(
            "tail -c +{} -- {remote}",
            offset.saturating_add(1)
        ))
    }
}

/// A connection to a rented machine.
pub trait RemoteShell {
    /// Runs a fixed command there and returns what it prints.
    fn run(&self, command: &str) -> Result<String>;
    fn upload(&self, local: &Path, remote: &str) -> Result<()>;
    /// Appends to `into` the bytes of the remote file from `offset` on. What arrived
    /// before an error stays in `into`.
    fn fetch(&self, remote: &str, offset: u64, into: &Path) -> Result<()>;
}

pub trait ShellProvider: Send + Sync {
    /// Makes a new key pair in `folder`; returns the private key file and the public key.
    fn create_key(&self, folder: &Path) -> Result<(PathBuf, String)>;
    fn connect(&self, target: Target) -> Box<dyn RemoteShell>;
}

/// The OpenSSH programs found on the `PATH`.
#[derive(Debug, Clone)]
pub struct OpenSsh {
    pub ssh: PathBuf,
    pub scp: PathBuf,
    pub keygen: PathBuf,
}

impl Default for OpenSsh {
    fn default() -> Self {
        OpenSsh {
            ssh: "ssh".into(),
            scp: "scp".into(),
            keygen: "ssh-keygen".into(),
        }
    }
}

/// Runs a program, sending what it prints to `output`.
fn run_program_to(program: &Path, args: &[String], output: Stdio) -> Result<Vec<u8>> {
    let name = program.file_name().unwrap_or_default().to_string_lossy();
    let output = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(Stdio::piped())
        .spawn()
        .and_then(std::process::Child::wait_with_output)
        .map_err(|e| Error::Cloud(format!("cannot run {name} (is OpenSSH installed?): {e}")))?;
    if !output.status.success() {
        let detail: String = String::from_utf8_lossy(&output.stderr)
            .trim()
            .chars()
            .take(300)
            .collect();
        return Err(Error::Cloud(format!("{name} failed: {detail}")));
    }
    Ok(output.stdout)
}

fn run_program(program: &Path, args: &[String]) -> Result<String> {
    let printed = run_program_to(program, args, Stdio::piped())?;
    Ok(String::from_utf8_lossy(&printed).into_owned())
}

struct Connection {
    programs: OpenSsh,
    target: Target,
}

impl RemoteShell for Connection {
    fn run(&self, command: &str) -> Result<String> {
        run_program(&self.programs.ssh, &self.target.ssh_args(command)?)
    }
    fn upload(&self, local: &Path, remote: &str) -> Result<()> {
        run_program(&self.programs.scp, &self.target.upload_args(local, remote)?).map(drop)
    }
    fn fetch(&self, remote: &str, offset: u64, into: &Path) -> Result<()> {
        let args = self.target.fetch_args(remote, offset)?;
        let mut options = std::fs::OpenOptions::new();
        options.append(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        run_program_to(&self.programs.ssh, &args, options.open(into)?.into()).map(drop)
    }
}

impl ShellProvider for OpenSsh {
    fn create_key(&self, folder: &Path) -> Result<(PathBuf, String)> {
        create_private_dir(folder)?;
        let key = folder.join("id_ed25519");
        let args = ["-q", "-t", "ed25519", "-N", "", "-C", "voice-podcast", "-f"]
            .iter()
            .map(|s| s.to_string())
            .chain([key.to_string_lossy().into_owned()])
            .collect::<Vec<_>>();
        run_program(&self.keygen, &args)?;
        set_mode(&key, 0o600)?;
        let public = std::fs::read_to_string(folder.join("id_ed25519.pub"))?;
        Ok((key, public.trim().to_string()))
    }

    fn connect(&self, target: Target) -> Box<dyn RemoteShell> {
        Box::new(Connection {
            programs: self.clone(),
            target,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(host: &str) -> Target {
        Target {
            host: host.into(),
            port: 2222,
            key: "/data/key".into(),
            known_hosts: "/data/known_hosts".into(),
        }
    }

    // covers: REQ-027
    #[test]
    fn arguments_are_a_list_and_hostile_values_are_refused() {
        let args = target("ssh4.vast.ai").ssh_args("true").unwrap();
        assert_eq!(&args[..4], ["-i", "/data/key", "-p", "2222"]);
        assert!(args.contains(&"UserKnownHostsFile=/data/known_hosts".to_string()));
        assert_eq!(&args[args.len() - 2..], ["root@ssh4.vast.ai", "true"]);
        for bad in [
            "",
            "-oProxyCommand=x",
            "a;rm -rf /",
            "a b",
            "$(x)",
            "a@b",
            "a`b`",
        ] {
            assert!(target(bad).ssh_args("true").is_err(), "{bad}");
        }
        let mut zero = target("host");
        zero.port = 0;
        assert!(zero.ssh_args("true").is_err());
        let up = target("::1")
            .upload_args(Path::new("/tmp/x"), "/workspace/job")
            .unwrap();
        assert_eq!(up.last().unwrap(), "root@[::1]:/workspace/job");
        // A download continues from the bytes already received.
        let fetch = target("h").fetch_args("/workspace/job/out/x", 10).unwrap();
        assert_eq!(fetch.last().unwrap(), "tail -c +11 -- /workspace/job/out/x");
        assert!(target("h").fetch_args("/a;b", 0).is_err());
        for bad in ["relative", "/a/../b", "/a;b", "/a b", "/$(x)"] {
            assert!(
                target("h").upload_args(Path::new("x"), bad).is_err(),
                "{bad}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn runs_the_programs_and_reports_their_errors() {
        // `echo` stands for ssh and scp: it prints the arguments it received.
        let echo = OpenSsh {
            ssh: "/bin/echo".into(),
            scp: "/bin/echo".into(),
            ..OpenSsh::default()
        };
        let shell = echo.connect(target("host"));
        assert!(
            shell
                .run("nvidia-smi")
                .unwrap()
                .contains("root@host nvidia-smi")
        );
        shell.upload(Path::new("/tmp/a"), "/workspace/a").unwrap();
        // What the program prints is added to the file.
        let tmp = tempfile::tempdir().unwrap();
        let part = tmp.path().join("part");
        std::fs::write(&part, "had ").unwrap();
        shell.fetch("/workspace/a", 4, &part).unwrap();
        let text = std::fs::read_to_string(&part).unwrap();
        assert!(
            text.starts_with("had ") && text.contains("tail -c +5 -- /workspace/a"),
            "{text}"
        );
        let failing = OpenSsh {
            ssh: "/bin/false".into(),
            scp: "/no/such/scp".into(),
            ..OpenSsh::default()
        };
        let shell = failing.connect(target("host"));
        assert!(
            shell
                .run("true")
                .unwrap_err()
                .to_string()
                .contains("failed")
        );
        assert!(
            shell
                .upload(Path::new("a"), "/a")
                .unwrap_err()
                .to_string()
                .contains("OpenSSH")
        );
    }

    // covers: REQ-027
    #[cfg(unix)]
    #[test]
    fn a_one_off_key_is_created() {
        let tmp = tempfile::tempdir().unwrap();
        let (key, public) = OpenSsh::default()
            .create_key(&tmp.path().join("job"))
            .unwrap();
        assert!(key.is_file());
        assert!(public.starts_with("ssh-ed25519 "));
        let (_, other) = OpenSsh::default()
            .create_key(&tmp.path().join("job2"))
            .unwrap();
        assert_ne!(public, other);
    }
}
