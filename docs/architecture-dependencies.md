# Dependencies

Back to the [architecture overview](architecture.md). Versions are the latest published when the plan was written (2026-12-11, checked on crates.io and PyPI); the exact versions are fixed by `Cargo.lock` and `uv.lock` when the code is written.

## Rust crates

- 0.2.0 adds no crate: takes use `hound`, checksums use `sha2`, the Vast.ai calls use `reqwest`, timestamps use `std`. Rejected for 0.2.0: `jiff` 1.1.1 and `time` 0.3.55 (not needed), `ssh-key` 0.7.0 (keys stay with `ssh-keygen`). Dev tool at release: `cargo-deny` (MIT or Apache-2.0) in the gate.
- 0.3.0 adds `symphonia` (MP3 decoding of imports) and `dbus` (Linux only). It changes `keyring` and `keepawake` features to remove the zbus 5 stack flagged by the audit (RUSTSEC-2026-0370, 0371, 0372; ADR-046). Exact versions are read from `Cargo.lock` at build time.
- 0.4.0 adds the window toolkit `eframe` 0.38.0 (features `glow`, `x11`, `wayland`, `clipboard`, `links`; no `accesskit`, no `wgpu`), `egui-file-dialog` 0.17.0 and `pulldown-cmark` 0.13.6 (both MIT, egui 0.38 compatible), and `egui_kittest` 0.38.0 as a dev crate (window tests). It removes `axum` (no HTTP server) and the direct `tokio` dependency (still in the tree through `reqwest`). `open` and `notify-rust` stay.
- 0.7.1 turns on the `clipboard` feature of `eframe` (it was listed since 0.4.0 but missing from `Cargo.toml`). It adds `smithay-clipboard` 0.7.3 (MIT, MSRV 1.85, Linux only) and uses `arboard` 3.7.0 (MIT / Apache-2.0, MSRV 1.71) already in `Cargo.lock`. No other crate. Reason: copy, paste and cut of the episode editor (ADR-091). Its two Windows-only clipboard libraries use BSL-1.0 (permissive); `deny.toml` allows that licence, approved by the owner.

| Crate | Version | Licence | Used for | Reason |
|---|---|---|---|---|
| `eframe` (default features off; `glow`, `x11`, `wayland`, `clipboard`, `links`) | 0.38.0 | MIT / Apache-2.0 | Native window, event loop, OpenGL drawing (ADR-049) | Pure Rust toolkit; no webview; no `accesskit` (its Linux part brings `zbus` 5) |
| `egui-file-dialog` | 0.17.0 | MIT | Choosing the recordings to import and the export folder (ADR-051) | egui 0.38; no GTK or portal stack, unlike `rfd` |
| `pulldown-cmark` (default features off) | 0.13.6 | MIT | Reading `script.md` back (ADR-053) | CommonMark parser; no HTML output used |
| `egui_kittest` (dev) | 0.38.0 | MIT / Apache-2.0 | Headless tests of the screens | Same egui version; no display needed |
| `tokio` (no longer a direct dependency) | 1.54.1 | MIT | Async runtime of `reqwest` and `hyper` | Removed with `axum` |
| `serde`, `serde_json` | 1.0.230, 1.0.157 | MIT / Apache-2.0 | Config, jobs, API bodies | Standard |
| `quick-xml` | 0.42.0 | MIT | XML episode format | Plan's XML format; no external entities |
| `reqwest` (rustls, json, no default features) | 0.13.5 | MIT / Apache-2.0 | HTTPS clients of the four providers | Pure-Rust TLS, no system OpenSSL |
| `keyring-core` 1.1.0 plus one store crate per OS (accepted deviation, ADR-048): Linux `dbus-secret-service-keyring-store` 1.1.0 (feature `crypto-rust`), macOS `apple-native-keyring-store` 1.0.3 (feature `keychain`), Windows `windows-native-keyring-store` 1.1.0 | 1.1.0 / 1.0.3 / 1.1.0 | MIT / Apache-2.0 | Vast.ai key in the system keyring | REQ-002; 0.3.0: the default store used zbus 5 (flagged), removed; `keyring` 4.2.0 not used |
| `secrecy` | 0.10.3 | MIT / Apache-2.0 | Secret wrapper with redacted `Debug` | REQ-002 |
| `cpal` | 0.18.2 | Apache-2.0 | Audio input from the chosen card and channel | ADR; needs ALSA headers on Linux |
| `rtrb` | 0.4.1 | MIT / Apache-2.0 | Lock-free ring buffer between capture and writer | No allocation in the audio callback |
| `hound` | 3.5.1 | Apache-2.0 | WAV read and write | Simple, lossless 24-bit PCM |
| `rubato` | 5.1.1 | MIT | Resampling to the model rate | Pure Rust |
| `realfft` (0.6.0, direct) | 3.5.1 | MIT | FFT for the spectral gate of take cleaning (REQ-135) | Already in the tree through `rubato`; no new crate, MSRV 1.61 (ADR-075) |
| `ebur128` | 0.1.11 | MIT | LUFS measurement and loudness gain | EBU R128 |
| `mp3lame-encoder` | 0.3.0 | LGPL-3.0 | MP3 export (LAME) | Compatible with GPL-3.0; builds LAME from source with a C compiler |
| `symphonia` 0.6.1 (default features off, feature `mp3` only) | 0.6.1 | MPL-2.0 | MP3 decoding of imported recordings (0.3.0, ADR-043) | Pure Rust; MPL-2.0 allowed and compatible with GPL-3.0; WAV imports use `hound` |
| `dbus` (Linux only) | 0.9.12 | Apache-2.0 / MIT | Sleep inhibit through `org.freedesktop.login1` (0.3.0); the keyring store uses it too | Maintained D-Bus binding; no zbus; needs libdbus at build time (ADR-046) |
| `rust-embed` | 8.14.0 | MIT | Embeds the Python scripts (the web page was removed in 0.4.0) | One binary |
| `sysinfo` | 0.40.5 | MIT | Free disk space, process memory | Cross-platform |
| `keepawake` | Not used (0.3.0, accepted deviation from ADR-046) | MIT | Was: blocks automatic sleep during jobs | REQ-077; macOS runs `caffeinate` and Windows a PowerShell helper instead; neither has been run on those systems yet |
| `notify-rust` | 4.19.0 | MIT / Apache-2.0 | Desktop notification when done | REQ-077 |
| `open` | 5.4.5 | MIT | Opens the markdown script and the export folder in the owner's applications | REQ-118 |
| `dirs` | 7.0.0 | MIT / Apache-2.0 | Data folder location | Plan's `~/.local/share` path on Linux |
| `uuid` | 1.29.3 | MIT / Apache-2.0 | Job, episode, voice and actor IDs | No path from user text |
| `sha2` | 0.11.3 | MIT / Apache-2.0 | Checksums of downloads and checkpoints | REQ-029 |
| `tar` | 0.4.46 | MIT / Apache-2.0 | Voice export and import; `flate2` 1 (MIT / Apache-2.0) gzips them, added in 0.1.0 | REQ-035 |
| `tracing`, `tracing-subscriber` | 0.1.44, 0.3.23 | MIT | Logs without secrets or text | Standard |
| `thiserror` | 2.0.21 | MIT / Apache-2.0 | Error types | Standard |
| `tempfile` (dev) | 3.27.0 | MIT / Apache-2.0 | Temporary folders in tests | Standard |

Minimum Rust versions of the chosen crates: `notify-rust` 1.89, `keyring-core` 1.85, `dbus-secret-service-keyring-store` and `windows-native-keyring-store` 1.88, `sha2` 1.88, `mp3lame-encoder` 1.85, `cpal` 1.85, `symphonia` 1.85 (0.3.0).

Rejected or not used:

- `serde_yaml`: marked deprecated on crates.io. The app uses its own parser for the plain YAML layout of the plan.
- `symphonia` with all codecs or the default features: not used; only the `mp3` feature is enabled, for the 0.3.0 imports.
- `zbus` 6.6.0 (MIT): the fix for the three advisories is in zbus 6, but keepawake 0.6.1 and keyring 4.2.0 still use zbus 5 and no newer release exists (checked 2026-12-11). Not used directly.
- `rfd` 0.18.0 (native file dialog): rejected for 0.3.0; on Linux it brings a GTK or portal stack. Imports used the browser file picker in 0.3.0 (ADR-042); since 0.4.0 they use the native file dialog (`egui-file-dialog`).
- `minimp3` 0.6.1 (MIT, bundles a C library): rejected for 0.3.0 in favour of the pure-Rust `symphonia`.
- `secret-service` 6.0.0 used directly: rejected; it would need our own Linux credential store, while `dbus-secret-service-keyring-store` keeps the `keyring` interface.
- `rusqlite`: a database is not needed; JSON files with atomic writes and manifests are enough.
- `russh`: system `ssh` and `scp` are used instead (fewer lines of security-sensitive code, the owner's OpenSSH configuration applies).
- `iced` 0.14.0 (MIT): not chosen for the window; its text editor colours lines through a highlighter and it brings `wgpu` by default (ADR-049).
- `slint` 1.19.1 (GPL-3.0 or royalty-free or commercial licence): not chosen; its text input has no per-span colours for the dialogue editor (ADR-049).
- `gpui` 0.3.0 (Apache-2.0): not chosen; young crate with sparse documentation for this use.
- Webview toolkits (`tauri`, `dioxus` desktop, `wry`): rejected by the owner; the window is not a web page.
- `egui` `accesskit` feature (eframe default): not used; `accesskit_unix` 0.24.2 depends on `zbus` 5.19, the advisory stack removed in 0.3.0.
- `axum`, `tower-http`, Node.js tooling: not needed since 0.4.0 (no server); the web page was removed.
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
| 0.3.0: `faster-whisper` on the laptop (CPU, same pin), `base` multilingual model | MIT | Transcript match of imported recordings (REQ-100); the laptop set grows [verify size and speed] |
| Vendored upstream `finetuning/` scripts from Qwen3-TTS | Apache-2.0 | Fine-tuning; notice kept in the vendored folder; one script modified (attention option added, TensorBoard removed, accepted in 0.1.0) |

## Models and assets

| Asset | Licence | Use |
|---|---|---|
| Qwen3-TTS 1.7B Base, 0.6B Base (Hugging Face) | Apache-2.0 [checked on the repository; weights page to re-check before download] | Voice cloning |
| Qwen3-TTS 1.7B VoiceDesign | Apache-2.0 per the upstream release [verify on the model page] | Reference voice of a described actor |
| Whisper model used by `faster-whisper` (rented GPU; `base` on the laptop from 0.3.0) | MIT (model weights per the upstream release) [verify] | Transcript check |
| Fonts of `egui` (default fonts, if kept) | Ubuntu Font Licence 1.0 and others, to check [verify before release, R-S25] | Window text |

## Build tools and external programs

- `uv` (Astral), Apache-2.0 or MIT: downloaded at a pinned version, checked by SHA-256.
- System `ssh` and `scp` (OpenSSH): used from `PATH`; they must exist, the app says so if not.
- A C compiler for `mp3lame-encoder` and the ALSA headers for `cpal` on Linux.
- 0.3.0: the libdbus development files (`libdbus-1-dev`) for `dbus` on Linux, in CI and for source builds; desktop Linux systems already have the runtime library.
- 0.4.0: the window needs the X11, Wayland, xkbcommon and OpenGL development packages on Linux at build time (the list is in the CI workflow, to be confirmed by the first CI run; R-S28). At run time an OpenGL 3 or GLES 3 driver is needed.

## Rejected engines and models

- XTTS-v2 (Coqui Public Model License, non-commercial): rejected, the podcast is meant to earn money.
- Piper: rejected, not natural enough (owner's judgement in the plan).
- Chatterbox Multilingual (MIT): fallback, not built in 0.1.0.
- The C runtime `gabriele-mastrapasqua/qwen3-tts` (MIT, C, Italian and 0.6B/1.7B supported, 24 kHz output): not used in 0.1.0, because its README only describes loading LoRA expression packs, not fine-tuned voice checkpoints. It would be a faster local path if that changes.
