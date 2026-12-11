# Dependencies

Back to the [architecture overview](architecture.md). Versions are the latest published when the plan was written (2026-12-11, checked on crates.io and PyPI); the exact versions are fixed by `Cargo.lock` and `uv.lock` when the code is written.

## Rust crates

- 0.2.0 adds no crate: takes use `hound`, checksums use `sha2`, the Vast.ai calls use `reqwest`, timestamps use `std`. Rejected for 0.2.0: `jiff` 1.1.1 and `time` 0.3.55 (not needed), `ssh-key` 0.7.0 (keys stay with `ssh-keygen`). Dev tool at release: `cargo-deny` (MIT or Apache-2.0) in the gate.

| Crate | Version | Licence | Used for | Reason |
|---|---|---|---|---|
| `axum` | 0.8.9 | MIT | HTTP server and routes | Plan; tokio ecosystem |
| `tokio` | 1.54.1 | MIT | Async runtime, processes, timers | Standard |
| `serde`, `serde_json` | 1.0.230, 1.0.157 | MIT / Apache-2.0 | Config, jobs, API bodies | Standard |
| `quick-xml` | 0.42.0 | MIT | XML episode format | Plan's XML format; no external entities |
| `reqwest` (rustls, json, no default features) | 0.13.5 | MIT / Apache-2.0 | Vast.ai HTTPS client | Pure-Rust TLS, no system OpenSSL |
| `keyring` | 4.2.0 | MIT / Apache-2.0 | Vast.ai key in the system keyring | REQ-002 |
| `secrecy` | 0.10.3 | MIT / Apache-2.0 | Secret wrapper with redacted `Debug` | REQ-002 |
| `cpal` | 0.18.2 | Apache-2.0 | Audio input from the chosen card and channel | ADR; needs ALSA headers on Linux |
| `rtrb` | 0.4.1 | MIT / Apache-2.0 | Lock-free ring buffer between capture and writer | No allocation in the audio callback |
| `hound` | 3.5.1 | Apache-2.0 | WAV read and write | Simple, lossless 24-bit PCM |
| `rubato` | 5.1.1 | MIT | Resampling to the model rate | Pure Rust |
| `ebur128` | 0.1.11 | MIT | LUFS measurement and loudness gain | EBU R128 |
| `mp3lame-encoder` | 0.3.0 | LGPL-3.0 | MP3 export (LAME) | Compatible with GPL-3.0; builds LAME from source with a C compiler |
| `rust-embed` | 8.14.0 | MIT | Embeds the page, assets and Python scripts | One binary |
| `sysinfo` | 0.40.5 | MIT | Free disk space, process memory | Cross-platform |
| `keepawake` | 0.6.1 | MIT | Blocks automatic sleep during jobs | REQ-077 |
| `notify-rust` | 4.19.0 | MIT / Apache-2.0 | Desktop notification when done | REQ-077 |
| `open` | 5.4.5 | MIT | Opens the page in the browser | REQ-001 |
| `dirs` | 7.0.0 | MIT / Apache-2.0 | Data folder location | Plan's `~/.local/share` path on Linux |
| `uuid` | 1.29.3 | MIT / Apache-2.0 | Job, episode, voice and actor IDs | No path from user text |
| `sha2` | 0.11.3 | MIT / Apache-2.0 | Checksums of downloads and checkpoints | REQ-029 |
| `tar` | 0.4.46 | MIT / Apache-2.0 | Voice export and import; `flate2` 1 (MIT / Apache-2.0) gzips them, added in 0.1.0 | REQ-035 |
| `tracing`, `tracing-subscriber` | 0.1.44, 0.3.23 | MIT | Logs without secrets or text | Standard |
| `thiserror` | 2.0.21 | MIT / Apache-2.0 | Error types | Standard |
| `tempfile` (dev) | 3.27.0 | MIT / Apache-2.0 | Temporary folders in tests | Standard |

Minimum Rust versions of the chosen crates: `notify-rust` 1.89, `keyring` 1.88, `sha2` 1.88, `mp3lame-encoder` 1.85, `cpal` 1.85.

Rejected or not used:

- `serde_yaml`: marked deprecated on crates.io. The app uses its own parser for the plain YAML layout of the plan.
- `symphonia`: decoding is not needed, the app reads its own WAV files with `hound`.
- `rusqlite`: a database is not needed; JSON files with atomic writes and manifests are enough.
- `russh`: system `ssh` and `scp` are used instead (fewer lines of security-sensitive code, the owner's OpenSSH configuration applies).
- `tower-http`, Node.js tooling: not needed; the page is vendored.
- `ffmpeg` as an external program: not needed for WAV, LAME covers MP3.
- `num2words`-style crates: text normalisation is written in Rust for the two languages, with tests.

## Python packages (laptop environment, locked with hashes)

| Package | Licence | Used for |
|---|---|---|
| Python 3.12 (managed by `uv`) | PSF | Runtime; `qwen-tts` supports 3.9 and newer, 3.12 chosen as the pin |
| `qwen-tts` 0.1.1 | Apache-2.0 | Qwen3-TTS loading, voice cloning and voice design [verify the exact dependency list in the wheel] |
| `torch` (CPU build from the PyTorch index) | BSD-3-Clause | Inference on the laptop |
| `transformers`, `numpy`, `soundfile` | Apache-2.0, BSD | Pulled by `qwen-tts` or used by the worker [verify] |

## Python packages (rented GPU, installed in the pinned image or by hash)

| Package | Licence | Used for |
|---|---|---|
| `torch` (CUDA build, from the pinned image) | BSD-3-Clause | Fine-tuning and rendering |
| `qwen-tts` (same pin as laptop) | Apache-2.0 | Same model code on the GPU |
| `faster-whisper` (CTranslate2 underneath) | MIT | Transcript check (REQ-028) |
| Vendored upstream `finetuning/` scripts from Qwen3-TTS | Apache-2.0 | Fine-tuning; notice kept in the vendored folder; one script modified (attention option added, TensorBoard removed, accepted in 0.1.0) |

## Models and assets

| Asset | Licence | Use |
|---|---|---|
| Qwen3-TTS 1.7B Base, 0.6B Base (Hugging Face) | Apache-2.0 [checked on the repository; weights page to re-check before download] | Voice cloning |
| Qwen3-TTS 1.7B VoiceDesign | Apache-2.0 per the upstream release [verify on the model page] | Reference voice of a described actor |
| Whisper model used by `faster-whisper` | MIT (model weights per the upstream release) [verify] | Transcript check |
| CodeMirror 6 (prebuilt bundle, vendored with its licence file) | MIT | Text editor |

## Build tools and external programs

- `uv` (Astral), Apache-2.0 or MIT: downloaded at a pinned version, checked by SHA-256.
- System `ssh` and `scp` (OpenSSH): used from `PATH`; they must exist, the app says so if not.
- A C compiler for `mp3lame-encoder` and the ALSA headers for `cpal` on Linux.

## Rejected engines and models

- XTTS-v2 (Coqui Public Model License, non-commercial): rejected, the podcast is meant to earn money.
- Piper: rejected, not natural enough (owner's judgement in the plan).
- Chatterbox Multilingual (MIT): fallback, not built in 0.1.0.
- The C runtime `gabriele-mastrapasqua/qwen3-tts` (MIT, C, Italian and 0.6B/1.7B supported, 24 kHz output): not used in 0.1.0, because its README only describes loading LoRA expression packs, not fine-tuned voice checkpoints. It would be a faster local path if that changes.
