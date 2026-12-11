# Code

One Rust program: a local web server with its page built in, plus Python scripts it
installs and runs for speech. The design is in [architecture.md](architecture.md).

- [code-modules.md](code-modules.md) — what each module does and the main patterns.

## Build and run

Needs Rust 1.100 or newer (the current stable) and, on Linux, the ALSA and D-Bus
development files (`sudo apt-get install libasound2-dev libdbus-1-dev`). Using the app also needs `ssh`, `scp` and
`ssh-keygen` for rented machines, and about 35 GB of free disk for the speech software.

```sh
cargo build --release
./target/release/podcast_generator            # opens the page in the browser
./target/release/podcast_generator --help     # --data-dir, --port, --no-browser, --install-launcher
```

The data (recordings, voices, episodes, settings) is in `voice-podcast/` inside the
user's data folder (`~/.local/share` on Linux). Installing the speech software from
Settings works on Linux x86_64 and macOS on Apple silicon; not yet on Windows.
The app refuses a data folder inside a project folder (one with `.git`), so recordings
and the Vast.ai key cannot end up in a repository.

## Test

```sh
cargo test
cargo clippy --all-targets -- -D warnings
cargo deny check      # licences and advisories of the dependencies (deny.toml)
```

No test rents a machine, spends money, downloads a model or needs a sound card: the
outside world is replaced by fakes (`src/testkit.rs`), including a fake Vast.ai server
on the loopback address. A few tests need `python3` and `sh`. Each test names the
requirement it checks in a `// covers: REQ-NNN` comment. `tests/secret_scan.rs` fails
if anything in the project looks like a key. Tests are built with `opt-level = 2`
(they process half an hour of audio), so the first build takes longer.

Not covered by tests, and to be tried on real hardware: the speech models themselves,
the Python training and rendering scripts, the speech recogniser for imported
recordings, the live Vast.ai service (including the timer that destroys a machine), a
real sound card, and the sleep blocking on macOS and Windows.

## Conventions

- Every source file starts with its SPDX line and copyright.
- `unsafe` is forbidden in the crate.
- Input from the user, the network or an archive never causes a panic: it becomes an
  `Error` with a message that says what to do.
- Files are written atomically and readable only by the owner.
- The API key is held in a type that prints as redacted and is never logged. It is
  stored in the system keyring, or in a private file of the data folder.
- `src/main.rs` only calls the library.

## Python and web files

| Folder | Content |
|--------|---------|
| `src/python/worker.py`, `speech.py` | speech engine, one JSON message per line |
| `src/python/pyproject.toml`, `uv.lock` | locked packages of the laptop (run `uv lock` after a change) |
| `src/python/remote/` | scripts of the rented machine; `requirements.txt` is locked with hashes |
| `src/python/finetuning/` | training scripts of Qwen3-TTS (Apache-2.0, see its `NOTICE`) |
| `src/python/models.json` | exact revision and checksums of every model |
| `src/web/assets/` | the page; `codemirror.js` is a vendored bundle (see its licence file) |

All of them are embedded in the executable at build time.
