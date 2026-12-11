# Architecture

This is the technical overview of the voice-cloned podcast app (target 0.1.0). The business side is in [business.md](business.md).

Status: 0.1.0 is built. 0.2.0 is planned: takes written to disk, an emotion script, an upload check, training questions with offers and estimates, catch-up after the app is closed, cost read from Vast.ai, selectable rental options, and the key kept off the project. The module architecture of the built code is in `docs/code-architecture.md` (written by the principal engineer).

## Overview

- One local Rust program (`podcast_generator`, edition 2024). It serves the web page on `127.0.0.1` only, keeps all data on the laptop, runs jobs, talks to Vast.ai over HTTPS and runs `ssh`/`scp` for rented machines.
- The page is plain HTML and JavaScript embedded in the binary. The text editor is CodeMirror 6 (MIT), bundled so that the app works offline.
- Machine learning runs in Python, in an environment the app installs with a pinned `uv` and a locked dependency set. Rust does not replace this part: it starts Python workers and reads their results.
- Two Python sides: the **laptop worker** (voice cloning and reference-voice design, CPU) and the **rented GPU scripts** (fine-tuning, transcript check, cloud rendering).
- Local rendering is the default. A rented GPU is used only after the owner's click, for one episode or one training run.
- 0.2.0: every rental (training or cloud render) is preceded by a quote with its options and estimate; a rented machine left running is found at the next start (catch-up); the billed cost is read from Vast.ai when its billing endpoint is confirmed live.

## Sub-documents

- [architecture-components.md](architecture-components.md): components, data flow, interfaces, storage layout, job model.
- [architecture-security.md](architecture-security.md): threat model, controls, secrets, cost safety, privacy, supply chain.
- [architecture-quality.md](architecture-quality.md): non-functional targets (speed, memory, reliability, portability), test strategy, MSRV.
- [architecture-dependencies.md](architecture-dependencies.md): Rust crates and Python packages with licence, version and reason; rejected options.

The module architecture of the code (after it is built): `docs/code-architecture.md` (written by the principal engineer).

## Main technical decisions

| Area | Decision | Reason |
|---|---|---|
| Host | Rust, axum on tokio, one binary | The plan; single program for the owner |
| UI | Web page on loopback, no desktop toolkit | Rich text editor needed (CodeMirror) |
| TTS model | Qwen3-TTS 1.7B Base (default), 0.6B Base (option), Apache-2.0 | Plan's first choice; Italian and English supported |
| Local engine | Official Python code on CPU | The C runtime (MIT) loads only LoRA expression packs, not fine-tuned voices (checked 2026-12-11) |
| Python | `uv` pinned by version and SHA-256, locked dependencies with hashes | Reproducible installs, no system Python needed |
| Recording | Rust capture (`cpal`), not the browser | Browser cannot guarantee echo cancellation, noise suppression and gain all off, nor pick the channel |
| Rented GPU | Vast.ai REST API; instance destroyed when its work ends; a finished result that cannot be downloaded keeps the machine until the owner retries or destroys it (at most to the run-time limit) | Plan; destroy, not stop (stopped instances still bill disk) |
| Rented access | One-off SSH public key in the start script; system `ssh`/`scp` | No SSH-key endpoint is documented on the API page |
| Storage | JSON files and WAV files in `~/.local/share/voice-podcast/`, atomic writes | No database needed; resume from per-sentence manifests |
| Secrets | System keyring, else a `0600` file in the data folder; the data folder is refused inside a git project; a redacting type | REQ-002, REQ-093 |
| Recording to disk (0.2.0) | Each take is a WAV file written while recorded; a crash repairs its header at the next start | A crash loses at most the take in progress (REQ-085) |
| Rented-GPU access (0.2.0) | Vast.ai REST only; no `vastai` CLI | The key must not appear on a command line; the CLI needs Python on the laptop |
| Downloads (0.2.0) | `ssh` with a byte offset (`tail -c`), resumed after a cut; SHA-256 per file | Checkpoints are gigabytes; no new dependency |
| Training estimate (0.2.0) | Presets quick, standard, detailed, maximum set the epochs; the estimate is replaced by the measured trial | The owner sees time and cost before any click |
| Cost figures (0.2.0) | Estimate from the offer, labelled "estimate"; "billed" only from Vast.ai charges | REQ-094: no invented figure |
| Rust (0.2.0) | Latest stable toolchain at release; `rust-version` set to it; `cargo update` before release | Owner's request; ADR-034 |
| Time (0.2.0) | Unix milliseconds from `std`; no date crate | One crate fewer |
| Parsers | Own parser for plain text and the YAML layout, `quick-xml` for XML; no `serde_yaml` | `serde_yaml` is marked deprecated on crates.io |
| Audio | `hound` (WAV), `rubato` (resampling), `ebur128` (loudness), `mp3lame-encoder` (MP3, LGPL-3.0) | Pure Rust where possible; no ffmpeg dependency |
| Models licence | Only commercial-use licences shipped | Owner wants to earn money (REQ rules in business docs) |

Full decision records (context, alternatives, reasons) are in the architect's private notes; the table above is the public summary.

## Open points

- The Vast.ai API page does not document SSH-key attachment, scoped keys or an instance timer endpoint. The design avoids the first; the timer uses the per-instance key documented on that page. All are to be confirmed against the live service by the owner, not by tests (no live rental in development).
- Qwen3-TTS output and training sample rates are not stated in the official README: the code keeps the rate as one constant, to be confirmed in the upstream code.
- The rented-GPU image must be pinned by digest; the digest is chosen during implementation.
- 0.2.0 [verify live, owner-approved]: the units of offer memory and disk fields, the billing endpoint, and the storage price unit. Until confirmed, the app labels costs as estimates.
- 0.2.0 owner answers (2026-12-11): (1) model size is chosen at training only; a voice keeps the model size it was trained with, so cloud render cannot switch size; (2) emotion tags later: 0.2.0 records the emotion styles as training material and manifest labels; a per-line emotion tag in the editor is checked and possibly added in a later version.
