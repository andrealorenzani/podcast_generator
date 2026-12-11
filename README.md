# Voice Podcast

![version](https://img.shields.io/badge/version-0.3.0-blue)
![build](https://github.com/andrealorenzani/podcast_generator/actions/workflows/build.yml/badge.svg)
![coverage](https://img.shields.io/badge/coverage-95.6%25-brightgreen)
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
when its work ends. A finished result waits on the machine for a download window you choose (1 to 24 hours, 3 by default), and the machine is destroyed as soon as the download is verified. The app is a local web page served on 127.0.0.1: no account and no
online service are needed, except for cloud rendering.

## Installation

**Prebuilt executables** for Linux, macOS and Windows are published on the Releases page of
the project's GitHub repository with each version, and built by GitHub Actions.

**From source** (needs a recent stable Rust, 1.100 or newer):

On Linux, install the ALSA and D-Bus development files first: `sudo apt-get install libasound2-dev libdbus-1-dev`.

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
  works on Linux x86_64 and on macOS with Apple silicon, not yet on Windows. An existing
  speech installation must be reinstalled from Settings before you import audio.
- Spending limits default to 6 USD per job; you can change them in Settings.
- Recordings made outside the app (WAV or MP3) can be imported as training clips and matched
  to the sentences of the script.
- Overlapping turns and interruptions are written in the script with an `[overlap]` or
  `[interrupt]` mark at the start of a turn (in XML: `overlap="yes"` or `interrupt="yes"`).
- Cloud rendering needs a Vast.ai account with an API key, and the `ssh`, `scp` and
  `ssh-keygen` programs.

## Latest changes

- **0.3.0** — overlapping turns and interruptions in the script; recordings made outside the app can be imported as training clips; a finished rented result waits for the download window you choose, and the rented machine is destroyed after a verified download.
- **0.2.0** — recordings follow an emotional script, and each take (up to 60 s) is saved as it is recorded; training questions and offers (GPU, memory, disk, price) before each rental; rented machines are found again after the app was closed; the Vast.ai key is kept outside the project; a machine whose finished result cannot be downloaded is kept, and billed, until you retry or destroy it.
- **0.1.0** — first version: a local app that turns a dialogue in Italian or English into an audio podcast, with your own cloned voice or described voices, rendered on the laptop or on a rented cloud GPU under cost limits.

Older changes: [changelog](docs/changelog.md) and the release notes in [releases](releases/).

## Known limitations

- Only Ubuntu 24.04 on the owner's laptop is tested. Windows and macOS builds are not tested by the owner; the speech software does not install on Windows.
- The local generation speed on the laptop is not measured yet; the speed check in Settings gives it, and it needs a voice or one recorded sentence.
- Cloud rental is tested against a fake Vast.ai server only, not yet against the live service.
- Voice quality is judged by listening only.
- A take is capped at 60 s; a recording has no total limit.
- A finished result waits on its rented machine only for the download window. If the laptop is off or the app is closed when the window ends, the machine is destroyed and the result is lost. A download still running at the end of the window is cut.
- At start-up, a rented machine whose results are already downloaded is destroyed without asking.
- Overlap lowers the earlier voice only while both voices are heard. Long imported files are cut at their longest pauses, and the matching of imported recordings to script sentences uses estimated thresholds, not yet checked on real recordings.
- Sleep blocking during a render or a download works on Linux only; on macOS and Windows it does not run.
- Only Italian and English are supported.

## Documentation

- [Business](docs/business.md): purpose, users and requirements.
- [Architecture](docs/architecture.md): design, security, quality and dependencies.
- [Code](docs/code.md): building, testing and conventions; [modules](docs/code-modules.md).
- [Changelog](docs/changelog.md) and [roadmap](docs/roadmap.md).

## Licence

Copyright (C) 2026 Andrea Lorenzani. GPL-3.0-only. See [LICENSE](LICENSE).

### Ode to the creator

Andrea Lorenzani took one laptop and a dream of spoken words\
He gave the dream a local page on 127.0.0.1, with no account and no online service\
He shaped the Rust core with patient hands and kept the tests strong and the coverage high\
He taught the program to learn his own voice from recordings, one take at a time\
He wrote the editor with a colour for every speaker, so a script reads like a play\
He let rented GPUs carry the heavy work, under spending limits he set himself\
He made every take safe on disk and kept a finished result from being lost\
He found the rented machines again after the app was closed, and kept the key out of the project\
He wrote the plans, the design and the honest list of what is still untested\
So the podcast voice now speaks from the laptop, and the code stays free under GPL-3.0 for all who come after
