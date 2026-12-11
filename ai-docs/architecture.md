# Architecture notes (AI-only, owner: architect)

## Index of human docs
- docs/architecture.md § Architecture — L1-6 (6 lines)
- docs/architecture.md § Overview — L7-16 (10 lines)
- docs/architecture.md § Sub-documents — L17-26 (10 lines)
- docs/architecture.md § Main technical decisions — L27-59 (33 lines)
- docs/architecture.md § Open points — L60-69 (10 lines)
- docs/architecture-components.md § Components, data flow and interfaces — L1-4 (4 lines)
- docs/architecture-components.md § Components — L5-39 (35 lines)
- docs/architecture-components.md § Data flow — L40-71 (32 lines)
- docs/architecture-components.md § Interfaces — L72-81 (10 lines)
- docs/architecture-components.md § Storage layout — L82-99 (18 lines)
- docs/architecture-components.md § Job model — L100-107 (8 lines)
- docs/architecture-components.md § Start-up — L108-112 (5 lines)
- docs/architecture-security.md § Security model — L1-4 (4 lines)
- docs/architecture-security.md § Assets and trust — L5-17 (13 lines)
- docs/architecture-security.md § Threats and controls — L18-49 (32 lines)
- docs/architecture-security.md § Secrets — L50-58 (9 lines)
- docs/architecture-security.md § Cost safety (technical side of REQ-010..014) — L59-67 (9 lines)
- docs/architecture-security.md § Privacy — L68-74 (7 lines)
- docs/architecture-security.md § Supply chain and licences — L75-82 (8 lines)
- docs/architecture-quality.md § Non-functional requirements and test strategy — L1-4 (4 lines)
- docs/architecture-quality.md § Targets — L5-26 (22 lines)
- docs/architecture-quality.md § Portability — L27-33 (7 lines)
- docs/architecture-quality.md § Maintainability — L34-39 (6 lines)
- docs/architecture-quality.md § Test strategy — L40-56 (17 lines)
- docs/architecture-quality.md § Coverage — L57-62 (6 lines)
- docs/architecture-quality.md § MSRV — L63-66 (4 lines)
- docs/architecture-dependencies.md § Dependencies — L1-4 (4 lines)
- docs/architecture-dependencies.md § Rust crates — L5-55 (51 lines)
- docs/architecture-dependencies.md § Python packages (laptop environment, locked with hashes) — L56-64 (9 lines)
- docs/architecture-dependencies.md § Python packages (rented GPU, installed in the pinned image or by hash) — L65-74 (10 lines)
- docs/architecture-dependencies.md § Models and assets — L75-83 (9 lines)
- docs/architecture-dependencies.md § Build tools and external programs — L84-90 (7 lines)
- docs/architecture-dependencies.md § Rejected engines and models — L91-96 (6 lines)
- docs/architecture-cloud-storage.md § Results on the rented machine: download window (0.3.0) — L1-4 (4 lines)
- docs/architecture-cloud-storage.md § Decision — L5-10 (6 lines)
- docs/architecture-cloud-storage.md § Download window — L11-19 (9 lines)
- docs/architecture-cloud-storage.md § Why this shape — L20-25 (6 lines)
- docs/architecture-cloud-storage.md § Consequences for the rest of the design — L26-31 (6 lines)

Refresh with `scripts/doc-index.sh <file>` after any change of a managed file (line counts move).

## AI sub-documents (same owner)
- ai-docs/architecture-plan-0.3.0.md — technical plan 0.3.0 (REFINE 2026-12-11): decisions T38-T51 (T50-T51 = download window), ordered steps 1-11 with test names (L24-36), NFR, risks R-S13..S19, future work.
- ai-docs/architecture-vast-storage.md — Vast.ai storage facts 2026-12-11 and the closed decision Q-S (no storage).
- ai-docs/architecture-plan-0.2.0.md — technical plan 0.2.0 (L1-53): decisions T20-T37, ordered steps 1-14, risks R-S8..S12. Archived at release.
- ai-docs/architecture-plan-0.1.0.md — technical plan 0.1.0: decisions T1-T19, risks R-S1..S7, steps 1-18. Archived at release.
- ai-docs/architecture-vast-api.md — Vast.ai endpoints, offer fields, estimate formulas, client design, labels and catch-up (L1-end).

## Requirements mapped to components
- REQ-001 web, main; REQ-002 secrets; REQ-003 settings; REQ-004 python_env, system; REQ-005 python_env, engine; REQ-006 engine; REQ-007 generation.
- REQ-010..016 cost, vast, ssh, training, secrets, rental (see docs/architecture-security.md).
- REQ-014 rental, jobs (catch-up, idle) [0.2.0]; REQ-020..022, 024..026 recording, audio; REQ-023 training readiness; REQ-027..039 training, voices, ssh.
- REQ-040..053 web, text, actors; REQ-060..065 actors, engine, text; REQ-070..079 generation, audio, web, jobs.
- REQ-080..084 cloud_render, cost, vast; REQ-095 cloud_render (render options), training (questions) [0.2.0].
- REQ-085 recording (takes streamed); REQ-086..087 recording (emotion packs, no limit); REQ-088 training (readiness); REQ-089 ssh, training (upload checksums); REQ-090 training, cost (questions, quote); REQ-091 vast (offers); REQ-092 rental, jobs, training (catch-up); REQ-093 secrets, launch; REQ-094 cost, vast (billed).
- 0.3.0 (planned): REQ-096 text, audio (overlap marks, timeline); REQ-097 audio (timeline); REQ-098 text, web (diagnostic, status count); REQ-099 imports, audio (upload, decode); REQ-100 imports, audio, engine (cut, transcribe); REQ-101 imports (missing list); REQ-102..106 rental (download window, expired list), training, cloud_render, cost (window in reservation), system (30-min warning) — no storage (ADR-047); REQ-077 system (Linux sleep inhibit, D-Bus).
- Numbering gaps are unused (business rule). Next free ID: REQ-107 [check after the product manager's rewrite].

## Component map
web → jobs, text, actors, recording, voices, settings, cost, rental (offers, quotes), imports (0.3.0); generation → engine (python_env), audio (timeline 0.3.0), text, jobs; imports → audio, engine (transcribe), voices, jobs [0.3.0]; training → rental, vast, ssh, cost, voices, audio, jobs, recording (readiness); rental → vast, ssh, cost, jobs (shared by training and cloud_render; download window 0.3.0); cloud_render → rental, ssh, cost, generation pieces; secrets → launch (placement guard); system → Linux: dbus sleep inhibit (0.3.0), macOS/Windows: keepawake; notify-rust, sysinfo, open. Full table: docs/architecture-components.md. No storage component (ADR-047).

## NFR targets (full list: docs/architecture-quality.md)
- Speed: ≤5 h processing per audio hour (REQ-007), measured on laptop; planning risk 3-10x [estimate].
- Memory: one model at a time; planning budget ≤10 GB peak [estimate]. Takes are streamed (no memory limit on recording length).
- Recording: no dropped sample in a 2 h session; disk about 144 kB/s per take at 48 kHz 24-bit mono (computed); stop below 5 GB free.
- Disk: ≥35 GB free before install (REQ-004).
- Editor parse of 1,000 turns <50 ms; save within 1 s of pause; API <200 ms.
- Loudness -16 LUFS; clip 3-15 s; peaks -12..-6 dBFS guidance.
- 0.3.0 [estimate]: overlap assembly 1 h of episode <30 s; MP3 decode 1 h <60 s; upload cap 512 MiB per file; transcript match <1 min CPU per 10 min; 100% downloaded results SHA-256 checked before destroy; worst-case job cost = price x (run-time limit + download window), window 1-24 h, preset 3 h.
- Coverage ≥85% line, 100% feature (rule 7b).

## Crate shortlist (latest at 2026-12-11; exact in Cargo.lock)
axum 0.8.9 (MIT); tokio 1.54.1 (MIT); serde 1.0.230 / serde_json 1.0.157 (MIT/Apache); quick-xml 0.42.0 (MIT); reqwest 0.13.5 rustls (MIT/Apache); keyring-core 1.1.0 and store crates (MIT/Apache, ADR-048; MSRV 1.88; 0.3.0: default features off, per-OS store, Linux `dbus-secret-service-keyring-store`); secrecy 0.10.3 (MIT/Apache); cpal 0.18.2 (Apache-2.0, MSRV 1.85); rtrb 0.4.1 (MIT/Apache); hound 3.5.1 (Apache-2.0); rubato 5.1.1 (MIT); ebur128 0.1.11 (MIT); mp3lame-encoder 0.3.0 (LGPL-3.0, MSRV 1.85); symphonia 0.6.1 (MPL-2.0, MSRV 1.85, feature `mp3` only, 0.3.0); dbus 0.9.12 (Apache-2.0/MIT, Linux only, 0.3.0; needs libdbus-1-dev); rust-embed 8.14.0 (MIT); sysinfo 0.40.5 (MIT); keepawake 0.6.1 (MIT; macOS and Windows only from 0.3.0); notify-rust 4.19.0 (MIT/Apache, MSRV 1.89); open 5.4.5 (MIT); dirs 7.0.0 (MIT/Apache); uuid 1.29.3 (MIT/Apache); sha2 0.11.3 (MIT/Apache, MSRV 1.88); tar 0.4.46 (MIT/Apache); flate2 1 (MIT/Apache); tracing 0.1.44 / tracing-subscriber 0.3.23 (MIT); thiserror 2.0.21 (MIT/Apache); tempfile 3.27.0 dev (MIT/Apache).
Dev tools (not in Cargo.toml): cargo-deny (MIT/Apache, gate, ADR-040, installed locally; 0.3.0 config `deny.toml` with the three release targets); cargo-llvm-cov (coverage script).
Python laptop: qwen-tts 0.1.1 (Apache-2.0), torch CPU (BSD-3), faster-whisper + CTranslate2 (MIT, 0.3.0, `base` model). Python GPU: + faster-whisper (MIT), vendored upstream finetuning (Apache-2.0).
Not used: serde_yaml (deprecated), rusqlite, russh, tower-http, ssh-key, jiff, time, vastai CLI, zbus 6 (no upstream dependent release yet), rfd (GTK/portal stack), minimp3 (C code), secret-service 6 direct (custom store), cloud storage SDKs (no storage, ADR-047).

## ADRs (id, choice, alternatives, reason)
- ADR-001 Rust host: axum + tokio single binary. Alt: Tauri/Electron, Python web server. Reason: plan; one program.
- ADR-002 UI: web page on 127.0.0.1, no toolkit. Alt: egui, Tauri. Reason: rich editor needed; plan.
- ADR-003 Editor: CodeMirror 6 (MIT), vendored prebuilt bundle, no Node at build. Alt: Monaco (large), textarea (fails REQ-041/043). Reason: features and offline.
- ADR-004 TTS: Qwen3-TTS 1.7B Base default, 0.6B option (Apache-2.0). Alt: XTTS-v2 (non-commercial), Piper (quality), Chatterbox (fallback, not built). Reason: plan; licence.
- ADR-005 Local engine: official Python on CPU; C runtime not used. Reason: C runtime (MIT) loads LoRA expression packs only (checked 2026-12-11). Consequence: speed risk R-S1.
- ADR-006 Python env: `uv` pinned version + SHA-256, `uv.lock` hashes, Python 3.12, laptop set (CPU torch) and GPU set (image digest). Alt: system pip/venv, conda. Reason: reproducible, no system Python.
- ADR-007 Python boundary: JSON lines over stdio, one worker per actor; trait `TtsEngine`, fake for tests. Reason: one model in RAM; testable.
- ADR-008 Recording in Rust with cpal. Alt: browser getUserMedia. Reason: AGC/NS/echo off guaranteed and channel choice. Consequence: ALSA headers on Linux CI (R-S5).
- ADR-009 Audio crates: hound, rubato, ebur128, mp3lame-encoder 0.3.0 (LGPL-3.0). Alt: ffmpeg subprocess; symphonia (not needed in 0.1.0, decoding added by ADR-043). Reason: no external program; GPL-compatible.
- ADR-010 Vast client: reqwest(rustls) REST, base console.vast.ai, fake server in tests. Alt: stop instead of destroy (rejected: bills disk). Reason: plan; documented endpoints (ai-docs/architecture-vast-api.md). Extended in 0.2.0 by ADR-028.
- ADR-011 Rented access: one-off pubkey in onstart; system ssh/scp via argument lists, per-job known_hosts TOFU. Alt: russh; SSH-key attach API (undocumented). Reason: no undocumented endpoint; fewer lines of crypto code.
- ADR-012 Timer on instance uses the instance key to destroy itself. Reason: documented key scope; covers laptop sleep (REQ-013). Extended in 0.3.0 by ADR-047 (download window). Consequence: [verify live] owner-approved test later.
- ADR-013 Storage: JSON files + WAV, atomic writes, manifests, data folder 0700. Alt: SQLite (rusqlite). Reason: no query needs; simple resume.
- ADR-014 Secrets: keyring 4.2 else 0600 file; `secrecy`. Reason: REQ-002. Placement guard: ADR-035. 0.3.0: store per OS (ADR-046).
- ADR-015 Parsers: own plain and YAML-layout parser; quick-xml for XML. Alt: serde_yaml (deprecated). Reason: plan's layout is not standard YAML.
- ADR-016 Text: normalisation and splitting in Rust for IT/EN, JSON pronunciation lists. Alt: Python text frontends, num2words. Reason: testable, licence simple.
- ADR-017 Jobs: in-process runner, one per kind, persisted state. Alt: external queue. Reason: single user.
- ADR-018 Quote-then-confirm with quote_id TTL 10 min bound to price and limits. Reason: REQ-010; no price change after click.
- ADR-019 Loopback security: Host and Origin checks, session token, body limits. Reason: CSRF and DNS rebinding on a local server. 0.3.0: 512 MiB upload route exception (ADR-042).
- ADR-020 Training code: vendored upstream finetuning scripts (Apache-2.0, notice kept), pinned upstream commit [verify]. Alt: clone on instance (unpinned). Reason: reproducible remote code.
- ADR-021 Description actors: VoiceDesign renders one reference once; Base model clones it afterwards. Alt: VoiceDesign per line. Reason: REQ-065 fixed reference [verify availability].
- ADR-022 Licence policy: MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL-3.0 allowed; non-commercial rejected. Reason: GPL-3.0 and earn-money goal.
- ADR-023 Sleep and notifications: keepawake 0.6.1, notify-rust 4.19.0. Reason: cross-platform, MIT or Apache. Superseded for Linux sleep inhibit by ADR-046; keepawake removed by ADR-048.
- ADR-024 Packaging: one binary per OS, Python files embedded (rust-embed); Linux tested, others built by CI untested. Reason: plan platform; CI rule 11.
- ADR-025 Audio rates: 48 kHz 24-bit masters; training clips and generation at model rate constant (24 kHz assumed [verify]). Reason: lossless masters; one constant.
- ADR-026 SUPERSEDED by ADR-034 (rust-version 1.89 then 1.95).
- ADR-027 Export: uncompressed tar for voices; WAV always; MP3 optional via LAME. Reason: checkpoints are large; REQ-076 allows WAV or MP3.
- ADR-028 Vast access by REST only; no `vastai` CLI. Alt: vastai Python CLI with `--raw`. Reason: the CLI needs Python on the laptop and the key on a command line (visible in process lists); REST already in ADR-010. Consequence: billing endpoint path to confirm live (T28).
- ADR-029 Takes streamed to WAV (hound) while recorded; 1 s flush; header repaired at start-up from the file length; a take under 0.5 s is dropped. Alt: raw `.part` file then finalise; SQLite. Reason: REQ-085 with WAV kept; no new format.
- ADR-030 Training presets: quick 3, standard 6, detailed 10, maximum 15 epochs; default standard; trial 1 epoch; checkpoints to compare default 2; batch 2, lr 2e-6 as 0.1.0. Alt: free epoch number. Reason: D24 presets with effect shown. [estimate of effect]
- ADR-031 Catch-up by label: instances matched to `jobs/<id>.json`; outcomes reconnect, download, flag idle; idle = job not running or status unchanged for 15 min [estimate]; only the instance timer destroys by itself. Alt: timer only. Reason: REQ-014, REQ-092, D26.
- ADR-032 Resumable download: `ssh` runs `tail -c +<offset+1>` on a fixed file name and appends to `.part`; SHA-256 per file against remote `sha256sum`; 3 attempts. Alt: scp from zero; rsync. Reason: multi-GB checkpoints; no new dependency.
- ADR-033 Cost: estimate from the offer (formulas in ai-docs/architecture-vast-api.md), billed from Vast.ai charges when the endpoint is confirmed; labels "estimate" or "billed" always. Alt: estimate only; manual invoice import. Reason: REQ-094.
- ADR-034 Rust toolchain: edition 2024; `rust-version` = the stable toolchain that runs the release gate, set at release (1.100 expected for 0.2.0, local rustc 1.100.0 on 2026-12-11); `rustup update` and `cargo update` before release. Alt: keep 1.95. Reason: owner's request "highest possible version". Replaces ADR-026.
- ADR-035 Key placement: data folder refused inside any folder with a `.git` entry; `vast.key` and `*.key` in `.gitignore`; secret scan in the release gate (64-hex strings, `vast.key` file names, in sources, docs, snapshots, archives). Alt: warn only; keyring only. Reason: REQ-093.
- ADR-036 Model size fixed per voice (pinned versions), chosen at training only; cloud render chooses the offer only. Alt: render any size. Reason: REQ-034 and owner's answer Q1 (2026-12-11).
- ADR-037 Emotion packs: `src/recording/styles.json`, 11 styles x {it, en}, original sentences, at least 30 per style and language; used as training material and as labels in the manifest. Alt: one txt per style; style tags as upstream instructions (not verified). Reason: REQ-086, REQ-088. Owner answer Q2 (2026-12-11): emotion tags later.
- ADR-038 Time: Unix milliseconds from `std`; the page formats; no date crate. Alt: `jiff` 1.1.1, `time` 0.3.55. Reason: needs only "now", deadlines and API date filters.
- ADR-039 Readiness is a pure function over the clip index and the packs, run before any upload and before any quote. Alt: check during upload. Reason: REQ-088; nothing rented or sent when it fails. 0.3.0: imports counted in the same index (T45).
- ADR-040 Supply chain gate: `cargo deny check` (licences, advisories) in the release gate; cargo-deny is MIT or Apache-2.0. Alt: none; CI-only. Reason: supply-chain section of the security doc.
- ADR-041 (0.3.0) Overlaps: turn link in `text` (Sequential, Overlap, Interrupt); timeline in `audio` (pure, at assembly): overlap start = previous start + previous length / 2; previous voice -6 dB over the overlap with 10 ms ramps; interrupt cuts the previous voice with a 20 ms linear fade; sum never clipped (episode scaled down if its peak exceeds 0.98). Alt: explicit cut-point marks (future); re-render clips with silence (rejected: clips are cached, REQ-072). Reason: business D42, REQ-096..097.
- ADR-042 (0.3.0) Recording import: browser file input, multipart upload streamed to disk, 512 MiB per file on that route only, magic-byte type check, UUID name. Alt: native file dialog `rfd` 0.18.0 (GTK or portal and zbus on Linux: rejected); typing the path (poor). Reason: same on all systems; no GUI stack; the owner's "selecting it from the filesystem" is met by the browser picker.
- ADR-043 (0.3.0) Decoding: `symphonia` 0.6.1 with `default-features = false` and feature `mp3` for MP3 imports (MPL-2.0, pure Rust, MSRV 1.85); `hound` for WAV; decode limit 2 h and 512 MiB input. Alt: `minimp3` 0.6.1 (MIT, bundles C); ffmpeg (rejected by ADR-009). Reason: pure Rust, licence allowed (ADR-022), no external program. Supersedes the "not needed" note of ADR-009.
- ADR-044 (0.3.0) Transcript match on the laptop: `faster-whisper` `base` (multilingual, CPU, int8) through a `transcribe` message of the laptop worker; normalised text, sentence of the same language with normalised Levenshtein ratio >= 0.80 [estimate]; tie or no match lists the clip. Alt: match on the rented GPU (uploads the owner's recordings, costs a rental: rejected); match against the script only (cannot identify unknown files). Reason: REQ-100, privacy; [verify model size and speed].
- ADR-045 (0.3.0) SUPERSEDED by ADR-047 (no long-living storage; owner answer Q-S, 2026-12-11).
- ADR-046 (0.3.0) Advisory fix (zbus 5 flagged as unmaintained, RUSTSEC-2026-0370, 0371, 0372; no vulnerability): keyring-core with one store crate per OS (ADR-048 deviation) (Linux `dbus-secret-service-keyring-store`, macOS `apple-native-keyring-store`, Windows `windows-native-keyring-store`); keepawake removed (ADR-048); Linux sleep inhibit through `org.freedesktop.login1` via the `dbus` crate 0.9.12 behind trait `SleepInhibitor`; `deny.toml` with the three release targets, no ignore entries. Alt: upgrade to zbus 6 (no upstream release of keepawake or keyring uses it, 2026-12-11); ignore the advisories (hides future issues); drop Linux sleep inhibit (regression). Consequence: libdbus-1-dev needed to build on Linux (R-S17). Reason: the audit's "no fix available" holds only for the upstream releases; the change removes the stack without waiting.
- ADR-047 (0.3.0) Results wait on the rented machine; no long-living storage. Context: owner answers Q-S (2026-12-11): (1) keep the machine alive until the result is downloaded, money risk accepted; (2) if the laptop is off, a download window asked per job, preset 3 h, then the machine destroys itself. Choice: no storage component, credential or account. Download by the resumable `ssh` path (ADR-032), SHA-256 per file, then `vast` destroy and confirm gone (REQ-103 as worded by the product manager). Window 1-24 h [TECHNICAL]; the start script's timer (ADR-012) destroys a finished machine at ready + window, even past the run-time limit; an unfinished job is destroyed at the run-time limit; a download running at the window end stops (no heartbeat, [TECHNICAL]); quote and ledger reserve price x (run-time limit + window); desktop warning 30 min before the end while the app runs; expired results listed as lost at start-up with cost. Alt: Vast volume (rejected: tied to the physical host, no direct download, billed after destroy, retrieval needs a rental on that host); owner's bucket (rejected: second account and key, credential on the rented machine); Vast Cloud Sync (rejected: owner credentials copied to the host, behaviour after destroy undocumented); keep until download with no window (rejected: unbounded cost). Reason: owner's answers; no new provider, no new credential; cost bounded and shown. Consequence: result lost if the laptop is off past the window (R-S16).
- ADR-048 (0.3.0, accepted deviations, owner, 2026-12-11) Built differently from ADR-046 and T38-T51 in five points: (1) keyring: `keyring-core` 1.1.0 plus one store crate per system (Linux `dbus-secret-service-keyring-store` 1.1.0, macOS `apple-native-keyring-store` 1.0.3, Windows `windows-native-keyring-store` 1.1.0), not `keyring` 4.2.0; (2) sleep: `keepawake` removed, macOS runs `caffeinate` and Windows a PowerShell helper for the life of a job; neither has been run on those systems; (3) overlap: the earlier voice is lowered by 6 dB only while both voices are heard; (4) imports: a file over 15 s is cut at its longest pauses; (5) start-up: a machine whose results are already downloaded and checked is destroyed without asking. Reason: owner acceptance. Consequence: [verify live] sleep inhibition on macOS and Windows.

## Open items
- [verify live, owner-approved, not in tests] Vast billing endpoint and units (offer memory, disk); SSH port fields; on-instance timer and the download-window destroy (ADR-012, ADR-047); scoped keys; prepaid rules; image digest.
- [verify] Qwen fine-tune JSONL, sample rate, 0.6B fine-tune commands, per-clip language, upstream commit to vendor.
- [verify] VoiceDesign checkpoint separate download; weights licences on model pages before first download.
- [verify 0.3.0] faster-whisper `base` size and CPU speed on the laptop; `dbus` 0.9.12 and `symphonia` 0.6.1 maintenance at each release.
- Speed fallback: C runtime cannot load fine-tuned voices yet (ADR-005).
- Closed: Q-S (owner, 0.3.0) answered 2026-12-11 → ADR-047.

## Status
- 0.1.0 built and committed (plan: ai-docs/architecture-plan-0.1.0.md).
- 0.2.0 built and committed (plan: ai-docs/architecture-plan-0.2.0.md); ADR-028..040.
- 0.3.0 PLAN (2026-12-11) and REFINE (2026-12-11, owner answers Q-S): plan ai-docs/architecture-plan-0.3.0.md; ADR-041..048 (ADR-045 superseded by ADR-047; ADR-048 accepted deviations; REFINE 2 same day: a finished machine waits the full window even past the run-time limit; default spending limit 6 USD per job); T38-T51; human docs updated (architecture, components, security, quality, dependencies, cloud-storage now "download window"). No storage component. Dependency audit: the three advisories come from zbus 5 via keepawake 0.6.1 and keyring 4.2.0 (checked with cargo-deny advisories and cargo info 2026-12-11); fix by feature and target changes (ADR-046), no ignore entry. Not built.
- Vast storage facts (2026-12-11, official docs): volumes survive destruction but are tied to the host; no direct download; see ai-docs/architecture-vast-storage.md.
- Drift found in 0.1.0 notes: ADR-026 said 1.89 while Cargo.toml and docs say 1.95 (fixed by ADR-034 at release).
