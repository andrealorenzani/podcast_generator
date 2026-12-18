# Voice Podcast

![version](https://img.shields.io/badge/version-0.6.1-blue)
![build](https://github.com/andrealorenzani/podcast_generator/actions/workflows/build.yml/badge.svg)
![coverage](https://img.shields.io/badge/coverage-92.1%25-green)
![rust](https://img.shields.io/badge/rust-1.100%2B-orange)
![licence](https://img.shields.io/badge/licence-GPL--3.0-blue)
![eframe](https://img.shields.io/badge/eframe-0.38.0-blue)
![cpal](https://img.shields.io/badge/cpal-0.18.2-blue)
![rubato](https://img.shields.io/badge/rubato-5.1.1-blue)
![reqwest](https://img.shields.io/badge/reqwest-0.13.5-blue)
![keyring-core](https://img.shields.io/badge/keyring--core-1.0.0-blue)

## Table of contents

- [What it is](#what-it-is)
- [Installation](#installation)
- [Usage](#usage)
- [Latest changes](#latest-changes)
- [Known limitations](#known-limitations)
- [Documentation](#documentation)
- [Licence](#licence)

## What it is

Voice Podcast is a desktop program for one laptop that turns a written dialogue into a podcast
audio file, in Italian or English. You write the episode in a large text editor, with one
colour per speaker, and press **Encode**. The voices can be your own voice, trained once
from your recordings, other voices trained the same way, or voices described in words.
Episodes are rendered on the laptop or, when the laptop is too slow, on a rented cloud GPU
from Vast.ai, GPU.ai, Packet.ai or RunPod. Spending is kept under limits you set, and every
rented machine is destroyed when its work ends. A finished result waits on the machine for a
download window you choose (1 to 24 hours, 3 by default), and the machine is destroyed as soon
as the download is verified. The program runs in its own window: no account and no online
service are needed, except for cloud rendering.

## Installation

**Prebuilt executables** are published on the Releases page of the project's GitHub
repository with each version, and built by GitHub Actions:

- Linux: the executable and a desktop entry (`voice-podcast.desktop`).
- macOS: an application bundle (`Voice Podcast.app`), zipped.
- Windows: an archive with the executable and a shortcut (`Voice Podcast.lnk`).

The macOS and Windows builds are made by CI, are unsigned and are not tested by the owner.

**From source** (needs a recent stable Rust, 1.100 or newer). On Linux, install the libraries
of the window and of the audio and keyring code first:

```sh
sudo apt-get install libasound2-dev libdbus-1-dev libxkbcommon-dev libwayland-dev \
  libx11-dev libxcursor-dev libxi-dev libxrandr-dev libgl1-mesa-dev libegl1-mesa-dev
```

```sh
cargo build --release
./target/release/podcast_generator
```

## Usage

The program opens its window at once. Options: `--data-dir <folder>` (where recordings, voices
and episodes are kept), `--install-launcher` (adds the Linux desktop entry to the applications
menu) and `--help` for all of them.

- Your recordings, voices, episodes and settings are kept in the `voice-podcast/` folder of
  your user data folder (`~/.local/share` on Linux). Training data is kept per voice in the
  `training-data/<voice name>/` folder, written as each take is recorded.
- Before the first start of 0.5.0, back up the `voice-podcast/` folder: the takes move once
  from `recordings/<id>/` to `training-data/<voice name>/`.
- Recording goes one sentence at a time, with a completion bar per language. The microphone
  list shows input devices only. A voice can be renamed or deleted; a deleted voice's takes stay
  under "takes without a voice" until you delete them.
- Each take is cleaned before training: rumble and steady hiss or hum are reduced, silence is
  trimmed at both ends, and the level is set so that the peak falls between -3 and -1 dBFS. Training
  uses the cleaned copy; the take as recorded is kept beside it. A switch in Settings turns the
  cleaning off (on by default). A silent take is rejected and must be recorded again; a clipped or
  too-quiet take is marked in the recording step and still used.
- Installing the speech software from Settings needs about 35 GB of free disk space. It
  works on Linux x86_64 and on macOS with Apple silicon, not yet on Windows. An existing
  speech installation must be reinstalled from Settings before you import audio.
- Spending limits default to 6 USD per job; you can change them in Settings.
- Recordings made outside the app (WAV or MP3) can be imported as training clips and matched
  to the sentences of the script.
- Overlapping turns and interruptions are written in the script with an `[overlap]` or
  `[interrupt]` mark at the start of a turn (in XML: `overlap="yes"` or `interrupt="yes"`).
- An emotion tag in square brackets sets the emotional style of a turn, for example
  `Beatrice: [cheerful] Good morning.`; there are eleven tags (`[neutral]`, `[cheerful]`,
  `[serious]`, `[sad]`, `[angry]`, `[surprised]`, `[tender]`, `[questioning]`, `[excited]`,
  `[whispered]`, `[laughing]`). For a voice described in words, without a trained model, a tag
  does not yet change the audio.
- The script formats (plain text, YAML and XML), the marks, the emotion tags and the errors the
  editor reports are explained in the [script guide](docs/script-guide.md), which also has a prompt
  for writing a script with a text-generation tool. The steps of a voice training and the material
  to record are explained in the [training guide](docs/training-guide.md).
- A trained voice is kept in its own folder, `voice-podcast/voices/<voice id>/`, which is readable
  only by you on Linux and can be used outside the app. The folder is not encrypted.
- The recording script is shown as one markdown document, with a `#` heading per emotional
  style; a button opens it in a markdown application.
- Cloud rendering and training need an account and an API key with one of the providers:
  - **Vast.ai**: an API key, and the `ssh`, `scp` and `ssh-keygen` programs.
  - **GPU.ai**: an API key; its server deadline ends the machine at the end of the run and waiting time.
  - **Packet.ai**: an API key, and your SSH key registered once in its console. Packet.ai has no
    timer and no cost reading, so each rental asks for your risk confirmation: if the laptop is
    off, the machine keeps running and billing until you destroy it.
  - **RunPod**: an API key. Each rental uses a one-off public key.
  - GPU.ai and RunPod are not yet verified on the live services; the owner checks each one
    with one rental before relying on it. Vast.ai is also tested against a fake server only.

## Latest changes

- **0.6.1** — the script takes emotion tags (`[cheerful]`, `[sad]` and nine more) on each turn; a table of contents, a script guide and a training guide are added to the documentation; a trained voice is kept in a folder that can be used outside the app and is readable only by its owner.
- **0.6.0** — every take is cleaned before training with filters only (no machine-learning model), and the take as recorded is kept beside the cleaned copy; a Settings switch turns the cleaning off; silent takes are rejected, and clipped or too-quiet takes are reported; the provider lists load in the background when Train a voice model is clicked, refresh on every Send to a provider, and each provider shows its own error.
- **0.5.0** — training data is kept per voice in a training-data folder and training can be resumed after the app was closed; the recording step is redesigned (one sentence at a time, progress bars, a level meter, a histogram, and a collapsed "Record externally" section); the microphone list shows input devices only; voices can be renamed and deleted; the provider form has dropdowns with defaults; Check costs shows the cost and the forecast time; Save text, with the text rewritten when the format changes. Back up the `voice-podcast/` folder before the first start of 0.5.0, because takes move once to the new folder.

Older changes: [changelog](docs/changelog.md) and the release notes in [releases](releases/).

## Known limitations

- Only Ubuntu 24.04 on the owner's laptop is tested. Windows and macOS builds are not tested by the owner and are unsigned; the speech software does not install on Windows.
- The Windows shortcut points to the executable file name only, so it may not resolve after the archive is unzipped.
- The local generation speed on the laptop is not measured yet; the speed check in Settings gives it, and it needs a voice or one recorded sentence.
- Cloud rental is tested against fake servers only, not yet against the live services of Vast.ai, GPU.ai, Packet.ai and RunPod.
- Packet.ai has no machine timer and no cost reading; if the laptop is off when a result is waiting, the machine runs until you destroy it.
- Voice quality is judged by listening only.
- Take cleaning uses filters only. A take with no quiet pause to measure the background noise is not noise-reduced. Takes recorded before 0.6.0 are not cleaned unless a cleaning control is added, and cleaning not finished when the app closes is not resumed.
- A take is capped at 60 s; a recording has no total limit.
- A finished result waits on its rented machine only for the download window. If the laptop is off or the app is closed when the window ends, the machine is destroyed and the result is lost. A download still running at the end of the window is cut.
- At start-up, a rented machine whose results are already downloaded is destroyed without asking.
- Overlap lowers the earlier voice only while both voices are heard. Long imported files are cut at their longest pauses, and the matching of imported recordings to script sentences uses estimated thresholds, not yet checked on real recordings.
- The markdown reader of the recording script handles only `- ` list items.
- Audio previews open in the system player.
- Sleep blocking during a render or a download works on Linux only; on macOS and Windows it does not run.
- Only Italian and English are supported.
- An emotion tag does not yet change the audio of a voice described in words (no trained model), because that voice is rendered as a copy of its preview clip. Trained voices use the tags; how clearly they show the emotion is judged by listening.
- Voices trained before 0.6.1 have no per-style reference clips, so their emotion tags use the default voice.
- The memory use of a trained voice next to its checkpoint, and the cloning from clips of 3 to 10 seconds, are not yet verified on the live system.
- The remote render path has not been run on a real machine.
- The trained voice folder is not encrypted; it is readable only by its owner on Linux.

## Documentation

- [Business](docs/business.md): purpose, users and requirements.
- [Architecture](docs/architecture.md): design, security, quality and dependencies.
- [Code](docs/code.md): building, testing and conventions; [modules](docs/code-modules.md).
- [Script guide](docs/script-guide.md): writing a script, emotion tags and errors.
- [Training guide](docs/training-guide.md): training material and the eight training steps.
- [Changelog](docs/changelog.md) and [roadmap](docs/roadmap.md).

## Licence

Copyright (C) 2026 Andrea Lorenzani. GPL-3.0-only. See [LICENSE](LICENSE).

The window uses fonts built into its library (egui default fonts), under the SIL Open Font
License 1.1 (OFL-1.1) and the Ubuntu Font Licence 1.0.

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
