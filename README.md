# Voice Podcast

![version](https://img.shields.io/badge/version-0.2.0-blue)
![coverage](https://img.shields.io/badge/coverage-95.5%25-brightgreen)
![rust](https://img.shields.io/badge/rust-1.100%2B-orange)
![licence](https://img.shields.io/badge/licence-GPL--3.0-blue)
![axum](https://img.shields.io/badge/axum-0.8.9-blue)
![tokio](https://img.shields.io/badge/tokio-1.54.1-blue)
![cpal](https://img.shields.io/badge/cpal-0.18.2-blue)
![rubato](https://img.shields.io/badge/rubato-5.1.1-blue)
![reqwest](https://img.shields.io/badge/reqwest-0.13.5-blue)
![keyring](https://img.shields.io/badge/keyring-4.2.0-blue)

## What it is

Voice Podcast is a program for one laptop that turns a written dialogue into a podcast
audio file, in Italian or English. You write the episode in a large text editor, with one
colour per speaker, and press **Encode**. The voices can be your own voice, trained once
from your recordings, other voices trained the same way, or voices described in words.
Episodes are rendered on the laptop or, when the laptop is too slow, on a rented cloud GPU
(Vast.ai). Spending is kept under limits you set, and every rented machine is destroyed
when its work ends, except a finished result that cannot be downloaded: that machine is kept, and billed, until you retry or destroy it. The app is a local web page served on 127.0.0.1: no account and no
online service are needed, except for cloud rendering.

## Installation

**Prebuilt executables** for Linux, macOS and Windows are published on the Releases page of
the project's GitHub repository with each version, and built by GitHub Actions.

**From source** (needs a recent stable Rust, 1.100 or newer):

On Linux, install the ALSA development files first: `sudo apt-get install libasound2-dev`.

```sh
cargo build --release
./target/release/podcast_generator
```

## Usage

The page opens in your browser. Options: `--data-dir`, `--port`, `--no-browser` and
`--install-launcher` (run `--help` for all of them).

- Your recordings, voices, episodes and settings are kept in the `voice-podcast/` folder of
  your user data folder (`~/.local/share` on Linux).
- Installing the speech software from Settings needs about 35 GB of free disk space. It
  works on Linux x86_64 and on macOS with Apple silicon, not yet on Windows.
- Cloud rendering needs a Vast.ai account with an API key, and the `ssh`, `scp` and
  `ssh-keygen` programs.

## Latest changes

- **0.2.0** — recordings follow an emotional script, and each take (up to 60 s) is saved as it is recorded; training questions and offers (GPU, memory, disk, price) before each rental; rented machines are found again after the app was closed; the Vast.ai key is kept outside the project; a machine whose finished result cannot be downloaded is kept, and billed, until you retry or destroy it.
- **0.1.0** — first version: a local app that turns a dialogue in Italian or English into an audio podcast, with your own cloned voice or described voices, rendered on the laptop or on a rented cloud GPU under cost limits.

Older changes: [changelog](docs/changelog.md) and the release notes in [releases](releases/).

## Known limitations

- Only Ubuntu 24.04 on the owner's laptop is tested. Windows and macOS builds are not tested by the owner; the speech software does not install on Windows.
- The local generation speed on the laptop is not measured yet; the speed check in Settings gives it, and it needs a voice or one recorded sentence.
- Cloud rental is tested against a fake Vast.ai server only, not yet against the live service.
- Voice quality is judged by listening only.
- A take is capped at 60 s; a recording has no total limit.
- If a finished training result cannot be downloaded, its rented machine is kept and keeps billing until you retry or destroy it, at most until its run-time limit.
- Only Italian and English are supported; overlapping speech is not supported.

## Documentation

- [Business](docs/business.md): purpose, users and requirements.
- [Architecture](docs/architecture.md): design, security, quality and dependencies.
- [Code](docs/code.md): building, testing and conventions; [modules](docs/code-modules.md).
- [Changelog](docs/changelog.md) and [roadmap](docs/roadmap.md).

## Licence

Copyright (C) 2026 Andrea Lorenzani. GPL-3.0-only. See [LICENSE](LICENSE).
