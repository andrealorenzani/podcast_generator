# Technical plan 0.1.0 (AI-only, owner: architect; archived at release)

Source plan: `voice_cloned_podcast_plan.md` (deleted after implementation; its content is in `ai-docs/business-spec.md` and here). Human design: `docs/architecture*.md`. Decisions: `ai-docs/architecture.md`.

## Decisions taken in PLAN (all [TECHNICAL] unless marked)

- T1 Binary `podcast_generator`; data folder `~/.local/share/voice-podcast/` (plan's path kept, via `dirs`).
- T2 Recording in Rust via `cpal` (not browser). Masters 48 kHz mono 24-bit WAV.
- T3 Local engine: official Python on CPU (torch). C runtime not used: README loads LoRA packs only (checked). Speed risk stated in docs.
- T4 Training scripts vendored from upstream `finetuning/` at a pinned commit, Apache-2.0 notice kept. Upstream commit and sample rate [verify while coding].
- T5 Clip rate: 24 kHz constant `MODEL_SAMPLE_RATE` [verify Qwen rate]; changed only in one place.
- T6 Vast: `POST bundles`, `PUT asks`, `GET v1 instances`, `DELETE instances`; base `console.vast.ai`; one-off pubkey through `onstart`; system `ssh`/`scp`.
- T7 Quote then confirm (quote_id, TTL 10 min). Spending ledger reserves price x max hours.
- T8 Own parsers for plain and YAML layout; `quick-xml` for XML; `serde_yaml` not used.
- T9 Normalisation and sentence splitting in Rust for IT and EN; pronunciation lists are JSON per language in config.
- T10 Jobs: in-process runner, one per kind; JSON state; manifests per sentence.
- T11 Description actors: VoiceDesign renders one reference once (REQ-065); afterwards the Base model clones that reference. [verify VoiceDesign checkpoint and whether it is a separate download]
- T12 MP3 via `mp3lame-encoder` 0.3.0 (LGPL-3.0). WAV always.
- T13 Sleep inhibit `keepawake`; notify `notify-rust`; open `open`.
- T14 uv pinned binary with SHA-256 downloaded at install; `uv.lock` with hashes; Python 3.12; two sets: laptop (CPU torch), GPU (image digest pinned).
- T15 Security: loopback, Host and Origin checks, session token, body limits, redacting `Secret`.
- T16 Voice export as uncompressed tar; import validated.
- T17 `Cargo.toml` `rust-version` = 1.89 (highest MSRV of chosen crates); edition 2024.
- T18 Consent record for non-owner voices stored in `voice.json`.
- T19 Trial run (REQ-037) is a training stage that trains on 1 epoch and a few clips; the full run button stays disabled until it passes.

## Open questions

- None [SEVERE]. Technical risks below.

## Risks for the PE and the owner

- R-S1 Speed: PyTorch CPU may be far above 5x for 1.7B; if so, 0.6B or cloud rendering (existing fallbacks). Measured by REQ-005 only on the owner's laptop.
- R-S2 Memory: fp32 1.7B model on CPU ≈ 7 GB; keep one model at a time; measure peak.
- R-S3 Vast: live SSH port fields, on-instance timer, scoped keys, prepaid rules unconfirmed. Tests use fakes; owner confirms with one approved rental later (not in 0.1.0 tests).
- R-S4 Qwen fine-tuning details (JSONL keys, sample rate, 0.6B commands, language per clip) unverified until the upstream code is read.
- R-S5 `cpal` on Linux needs ALSA headers; CI runners must install `libasound2-dev`. That is a workflow change (via `/change-workflow`), flag to the documenter/command.
- R-S6 Keyring on headless Linux may have no secret service: `0600` fallback.
- R-S7 Build time: `mp3lame-encoder` compiles LAME with `cc`; CI needs a C compiler (present on GitHub runners).

## Implementation steps for the Principal Engineer (ordered; each step lists tests)

Version: set with `scripts/version.sh set 0.1.0` by the command (not by hand). Create `Cargo.toml` (edition 2024, `rust-version = "1.89"`, licence GPL-3.0-only, dependencies from `docs/architecture-dependencies.md`), `src/lib.rs`, `src/main.rs`, SPDX + copyright header in every Rust file (rule 10).

1. **Foundations** (`store`, `secrets`, `settings`): data folder creation with `0700`; atomic JSON writes; UUID IDs; config and ledger types; `Secret` with redacted `Debug`; keyring with `0600` fallback behind a trait. Tests: REQ-002 (key never in Debug/logs, file mode 0600), atomic write survives a simulated crash, path builder rejects non-UUID.
2. **Text** (`text`): format detection; plain parser; YAML-layout parser (incl. `- Name: text`); XML parser (quick-xml, no DTD/entities); diagnostics with line numbers; turns model. Tests: REQ-042, REQ-046 (same dialogue, same turns), REQ-047, REQ-048, REQ-049, REQ-050 (unknown actor error in YAML/XML; no panic on broken input), REQ-051 (name rules, reserved names, case-insensitive uniqueness), 1,000-turn parse time.
3. **Actors** (`actors`): max 5 (sixth refused), voice model XOR description, rename plan producing text edits. Tests: REQ-060, REQ-061, REQ-063, REQ-051.
4. **Text processing** (`text`): normalisation IT/EN (numbers, dates, acronyms, pronunciation list); sentence split with abbreviations; paragraph breaks. Tests: REQ-071, REQ-072, REQ-053 (language selects rules).
5. **Audio core** (`audio`): WAV I/O (hound); resampling (rubato); clip checks (length 3-15 s, clipping, silence, noise floor, peak guidance); loudness (ebur128) and gain to -16 LUFS; join with sentence and paragraph pauses in script order; MP3 export; disclosure note (ID3 comment and `notes.txt`). Tests: REQ-022, REQ-024, REQ-026, REQ-075 (order), REQ-076 (loudness within 0.5 LU of target on a generated signal), REQ-079.
6. **Engine** (`engine`): trait `TtsEngine`; `FakeEngine` (tones of known length); `ProcessEngine` using the JSON-line protocol with the embedded worker; `uv` install with pinned SHA-256 (download behind a trait, tests use a local file). Tests: REQ-004 (disk check refuses below 35 GB via a fake `sysinfo` source), REQ-005 (ratio and threshold logic; peak memory read), stub worker answers JSON lines (protocol test without a model).
7. **Generation job** (`generation`, `jobs`): manifest per sentence; per-actor loop with one engine at a time; flag and retry with another seed; resume after crash at every clip; job state transitions; cancel; progress; redo one line; sleep inhibit and notification behind traits. Tests: REQ-072..078 (resume test kills the job after N clips and restarts), REQ-073, REQ-074, REQ-077, REQ-078, REQ-075, REQ-007 (threshold triggers the message, no switch to cloud).
8. **Web** (`web`): loopback bind, Host/Origin/token checks, body limits, JSON API for steps 1-7, embedded page with vendored CodeMirror 6 bundle (licence file, SHA-256 recorded), editor features (line numbers, colours per actor, undo, find, replace, autosave, diagnostics underlines), format override, status line, actor bar, sidebar, popups. Tests: REQ-001 (bind address is 127.0.0.1; a request with foreign Host gets refused), REQ-040..045, REQ-052 (popup state independent of job), REQ-053.
9. **Recording** (`recording`): `Capture` trait; `cpal` implementation (device and channel choice, 48 kHz mono, rtrb ring buffer, writer thread); level meter; takes; script packs per language (original or public domain; a provenance header per pack); progress per language. Tests with a fake capture: REQ-020, REQ-021 (settings applied, mono 48 kHz), REQ-022, REQ-023, REQ-025 (each pack has a provenance line; test fails if missing), REQ-036 (takes kept). Real device is not tested.
10. **Cost and Vast client** (`cost`, `vast`): quotes with TTL, limits, ledger and reservations, fake axum Vast server. Tests: REQ-010, REQ-011, REQ-012 (destroy retry; confirmation list), REQ-014 (leftover listing and destroy offer), REQ-016 (credit shown, reminder), REQ-084 (cheapest fitting offer), refusal to create without quote, no create on 401.
11. **SSH wrapper** (`ssh`): argument builders for ssh and scp, known-hosts per job, one-off key generation via `ssh-keygen` argument list or key generation in Rust (decide in code; no shell). Tests: argument lists contain no shell metacharacters; host and port validation.
12. **Voices** (`voices`): voice folder, pinned versions, SHA-256 checks, export and import (tar, validated), consent record for non-owner voices, recordings kept. Tests: REQ-034, REQ-035 (import refuses `..`, absolute paths, links), REQ-038, REQ-036, REQ-039 (no path leaves the data folder except export).
13. **Training job** (`training`): checks → quote → start (confirmed quote only) → instance with onstart (one-off pubkey, timer loop with instance key) → upload → remote Whisper check → prepare → trial run (REQ-037 gate) → full train → render test sentences → download chosen checkpoints → checksum → destroy → confirm gone. Tests with fake Vast and fake remote shell: REQ-026..033, REQ-030 (5% held out), REQ-033 (generation never starts training: no call to the training module from generation, asserted by a test on the job kinds), REQ-037, destroy on failure at each step.
14. **VoiceDesign and description actors** (`engine`, `actors`): design one reference clip per actor once; store it with the actor; render through the Base model clone. Tests: REQ-061, REQ-064, REQ-065 (no voice model file for description actors; reference fixed across episodes; checked by hash).
15. **Cloud render** (`cloud_render`): quote with cheapest fitting offer, warning on mixed local and cloud clips, upload of voices and pending lines only, download, destroy. Tests: REQ-080..083, REQ-084, REQ-082 (only missing lines uploaded).
16. **Start-up and launcher**: leftover list (REQ-014); desktop entry written by the Settings install action (XDG `.desktop`, Linux only; other OS skipped); README-facing install notes are the documenter's job. Tests: REQ-001 (launcher file content), REQ-014.
17. **Settings**: API key entry (never echoed), limits, dependency install, disk check, speed check, model size choice (REQ-006: 1.7B default, 0.6B option), pronunciation list editor (REQ-071). Tests: REQ-003, REQ-006 (only the two Apache-2.0 models are selectable).
18. **Gate**: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `scripts/coverage.sh --fail-under 85`, `scripts/feature-coverage.sh`. Only the PE runs them (rule 7), through `scripts/limited.sh`.

Test rules for every step: no test rents, downloads weights, starts Python ML code or calls the real Vast.ai. The `vast` base URL is always the fake server in tests.

## Not built in 0.1.0 (for the future-work list)

- Chatterbox fallback; C runtime for local rendering; other languages; overlapping speech; other OS testing; a live rental test (owner-approved manual step).
