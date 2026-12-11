# Code

One Rust program: a native desktop window (egui) with the editor, the recording and
training screens, plus Python scripts it installs and runs for speech. It opens no
browser page and no network port. The design is in [architecture.md](architecture.md).

- [code-modules.md](code-modules.md) — what each module does and the main patterns.

## Build and run

Needs Rust 1.100 or newer (the current stable) and, on Linux, the development files of
sound, D-Bus and the window (`sudo apt-get install libasound2-dev libdbus-1-dev
libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev
libgl1-mesa-dev libegl1-mesa-dev`). The window needs OpenGL 3 (or OpenGL ES 3). Using the
app also needs `ssh`, `scp` and `ssh-keygen` for rented machines, and about 35 GB of
free disk for the speech software.

```sh
cargo build --release
./target/release/podcast_generator            # opens the window
./target/release/podcast_generator --help     # --data-dir, --install-launcher, --version
```

The data (takes in `training-data/<voice name>/`, voices, episodes, settings) is in `voice-podcast/` inside the
user's data folder (`~/.local/share` on Linux). Installing the speech software from
Settings works on Linux x86_64 and macOS on Apple silicon; not yet on Windows.
The app refuses a data folder inside a project folder (one with `.git`), so recordings
and the provider keys cannot end up in a repository. On Linux the app writes its own
entry in the applications menu (`voice-podcast.desktop`) when it is missing or the
program moved; the macOS bundle and the Windows shortcut come from the CI build
(unsigned, not tried on a real machine).
From 0.5.0 the takes of 0.4.0 (`recordings/<id>/`) move once, at the first start, to
`training-data/<voice name>/` (a rename, never a copy or a delete); back up the data
folder before that first start.

## Test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo deny check      # licences and advisories of the dependencies (deny.toml)
```

No test rents a machine, spends money, downloads a model or needs a sound card: the
outside world is replaced by fakes (`src/testkit.rs`), including a fake server on the
loopback address for each of Vast.ai, GPU.ai, Packet.ai and RunPod
(`src/testkit/servers.rs`); the window is tested by drawing frames without a screen
(`src/ui/tests.rs`). A few tests need `python3` and `sh`. Each test names the
requirement it checks in a `// covers: REQ-NNN` comment. `tests/secret_scan.rs` fails
if anything in the project looks like a key. Tests are built with `opt-level = 2`
(they process half an hour of audio), so the first build takes longer.

Not covered by tests, and to be tried on real hardware: the speech models themselves,
the Python training and rendering scripts, the speech recogniser for imported
recordings, the live services of Vast.ai, GPU.ai, Packet.ai and RunPod (including the
timers that destroy a machine; the three newer adapters follow the public API pages
and are marked as unverified), a real sound card (the microphone rule on ALSA virtual entries) and window, the layout of the recording and training screens, and the sleep blocking on
macOS and Windows.

## Conventions

- Every source file starts with its SPDX line and copyright.
- `unsafe` is forbidden in the crate.
- Input from the user, the network or an archive never causes a panic: it becomes an
  `Error` with a message that says what to do.
- Files are written atomically and readable only by the owner.
- A provider key is held in a type that prints as redacted and is never logged. It is
  stored in the system keyring, or in a private file of the data folder. Only public
  keys are sent to a provider or a machine.
- `src/main.rs` only calls the library.

## Python files

| Folder | Content |
|--------|---------|
| `src/python/worker.py`, `speech.py` | speech engine, one JSON message per line |
| `src/python/pyproject.toml`, `uv.lock` | locked packages of the laptop (run `uv lock` after a change) |
| `src/python/remote/` | scripts of the rented machine; `requirements.txt` is locked with hashes |
| `src/python/finetuning/` | training scripts of Qwen3-TTS (Apache-2.0, see its `NOTICE`) |
| `src/python/models.json` | exact revision and checksums of every model |

All of them are embedded in the executable at build time.
