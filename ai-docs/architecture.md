# Architecture notes (AI-only, owner: architect)

## Index of human docs
- docs/architecture.md § Architecture — L1-6 (6 lines)
- docs/architecture.md § Overview — L7-14 (8 lines)
- docs/architecture.md § Sub-documents — L15-23 (9 lines)
- docs/architecture.md § Main technical decisions — L24-43 (20 lines)
- docs/architecture.md § Open points — L44-48 (5 lines)
- docs/architecture-components.md § Components, data flow and interfaces — L1-4 (4 lines)
- docs/architecture-components.md § Components — L5-37 (33 lines)
- docs/architecture-components.md § Data flow — L38-61 (24 lines)
- docs/architecture-components.md § Interfaces — L62-69 (8 lines)
- docs/architecture-components.md § Storage layout — L70-86 (17 lines)
- docs/architecture-components.md § Job model — L87-93 (7 lines)
- docs/architecture-components.md § Start-up — L94-98 (5 lines)
- docs/architecture-security.md § Security model — L1-4 (4 lines)
- docs/architecture-security.md § Assets and trust — L5-15 (11 lines)
- docs/architecture-security.md § Threats and controls — L16-36 (21 lines)
- docs/architecture-security.md § Secrets — L37-42 (6 lines)
- docs/architecture-security.md § Cost safety (technical side of REQ-010..014) — L43-50 (8 lines)
- docs/architecture-security.md § Privacy — L51-56 (6 lines)
- docs/architecture-security.md § Supply chain and licences — L57-61 (5 lines)
- docs/architecture-quality.md § Non-functional requirements and test strategy — L1-4 (4 lines)
- docs/architecture-quality.md § Targets — L5-22 (18 lines)
- docs/architecture-quality.md § Portability — L23-29 (7 lines)
- docs/architecture-quality.md § Maintainability — L30-35 (6 lines)
- docs/architecture-quality.md § Test strategy — L36-50 (15 lines)
- docs/architecture-quality.md § Coverage — L51-56 (6 lines)
- docs/architecture-quality.md § MSRV — L57-59 (3 lines)
- docs/architecture-dependencies.md § Dependencies — L1-4 (4 lines)
- docs/architecture-dependencies.md § Rust crates — L5-46 (42 lines)
- docs/architecture-dependencies.md § Python packages (laptop environment, locked with hashes) — L47-55 (9 lines)
- docs/architecture-dependencies.md § Python packages (rented GPU, installed in the pinned image or by hash) — L56-64 (9 lines)
- docs/architecture-dependencies.md § Models and assets — L65-73 (9 lines)
- docs/architecture-dependencies.md § Build tools and external programs — L74-79 (6 lines)
- docs/architecture-dependencies.md § Rejected engines and models — L80-85 (6 lines)

## AI sub-documents (same owner)
- ai-docs/architecture-plan-0.1.0.md — technical plan 0.1.0: decisions T1-T19, risks R-S1..S7, ordered implementation steps 1-18 with tests; archived in the latest `releases/<version> - <name>/docs/ai-docs/` at release.
- ai-docs/architecture-vast-api.md — Vast.ai endpoints as documented (L1-18, 18 lines), client design, instance labels.

## Requirements mapped to components
- REQ-001 web, main; REQ-002 secrets; REQ-003 settings; REQ-004 python_env, system; REQ-005 python_env, engine; REQ-006 engine (model choice); REQ-007 generation (ratio threshold).
- REQ-010..016 cost, vast, ssh, training, secrets (see docs/architecture-security.md).
- REQ-020..039 recording, audio, training, voices.
- REQ-040..053 web, text, actors.
- REQ-060..065 actors, engine, text.
- REQ-070..079 generation, audio, web, jobs.
- REQ-080..084 cloud_render, cost, vast.
- Numbering gaps are unused (business rule).

## ADRs (id, choice, alternatives, reason)
- ADR-001 Rust host: axum + tokio single binary. Alt: Tauri/Electron, Python web server. Reason: plan; one program.
- ADR-002 UI: web page on 127.0.0.1, no toolkit. Alt: egui, Tauri. Reason: rich editor needed; plan.
- ADR-003 Editor: CodeMirror 6 (MIT), vendored prebuilt bundle, no Node at build. Alt: Monaco (large), textarea (fails REQ-041/043). Reason: features and offline.
- ADR-004 TTS: Qwen3-TTS 1.7B Base default, 0.6B option (Apache-2.0). Alt: XTTS-v2 (non-commercial), Piper (quality), Chatterbox (fallback, not built). Reason: plan; licence.
- ADR-005 Local engine: official Python on CPU; C runtime not used. Reason: C runtime (MIT) loads LoRA expression packs only, not fine-tuned checkpoints (README checked 2026-12-11). Consequence: speed risk R-S1.
- ADR-006 Python env: `uv` pinned version + SHA-256, `uv.lock` hashes, Python 3.12, laptop set (CPU torch) and GPU set (image digest). Alt: system pip/venv, conda. Reason: reproducible, no system Python.
- ADR-007 Python boundary: JSON lines over stdio, one worker per actor; trait `TtsEngine`, fake for tests. Reason: one model in RAM; testable.
- ADR-008 Recording in Rust with cpal. Alt: browser getUserMedia. Reason: AGC/NS/echo off guaranteed and channel choice. Consequence: ALSA headers on Linux CI (R-S5).
- ADR-009 Audio crates: hound, rubato, ebur128, mp3lame-encoder 0.3.0 (LGPL-3.0). Alt: ffmpeg subprocess, symphonia. Reason: no external program; GPL-compatible.
- ADR-010 Vast client: reqwest(rustls) REST, base console.vast.ai, fake server in tests. Alt: stop instead of destroy (rejected by plan: bills disk). Reason: plan; documented endpoints (ai-docs/architecture-vast-api.md).
- ADR-011 Rented access: one-off pubkey in onstart; system ssh/scp via argument lists, per-job known_hosts TOFU. Alt: russh; SSH-key attach API (undocumented). Reason: no undocumented endpoint; fewer lines of crypto code.
- ADR-012 Timer on instance uses the instance key to destroy itself. Reason: documented key scope; covers laptop sleep (REQ-013). Consequence: [verify live] owner-approved test later.
- ADR-013 Storage: JSON files + WAV, atomic writes, manifests, data folder 0700. Alt: SQLite (rusqlite). Reason: no query needs; simple resume.
- ADR-014 Secrets: keyring 4.2 else 0600 file; `secrecy`. Reason: REQ-002.
- ADR-015 Parsers: own plain and YAML-layout parser; quick-xml for XML. Alt: serde_yaml (deprecated). Reason: plan's layout is not standard YAML.
- ADR-016 Text: normalisation and splitting in Rust for IT/EN, JSON pronunciation lists. Alt: Python text frontends, num2words. Reason: testable, licence simple.
- ADR-017 Jobs: in-process runner, one per kind, persisted state. Alt: external queue. Reason: single user.
- ADR-018 Quote-then-confirm with quote_id TTL 10 min bound to price and limits. Reason: REQ-010 and no price change after click.
- ADR-019 Loopback security: Host and Origin checks, session token, body limits. Reason: CSRF and DNS rebinding on a local server.
- ADR-020 Training code: vendored upstream finetuning scripts (Apache-2.0, notice kept), pinned upstream commit [verify]. Alt: clone on instance (unpinned). Reason: reproducible remote code.
- ADR-021 Description actors: VoiceDesign renders one reference once; Base model clones it afterwards. Alt: VoiceDesign per line (inconsistent). Reason: REQ-065 fixed reference [verify availability].
- ADR-022 Licence policy: MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL-3.0 allowed; non-commercial rejected. Reason: GPL-3.0 and earn-money goal.
- ADR-023 Sleep and notifications: keepawake 0.6.1, notify-rust 4.19.0. Reason: cross-platform, MIT or Apache.
- ADR-024 Packaging: one binary per OS, Python files embedded (rust-embed); Linux tested, others built by CI untested. Reason: plan platform; CI rule 11.
- ADR-025 Audio rates: 48 kHz 24-bit masters; training clips and generation at model rate constant (24 kHz assumed [verify]). Reason: lossless masters; one constant.
- ADR-026 Rust version: edition 2024, rust-version 1.89 (from notify-rust). Reason: highest MSRV of the crates; project follows latest stable.
- ADR-027 Export: uncompressed tar for voices; WAV always; MP3 optional via LAME. Reason: checkpoints are large; REQ-076 allows WAV or MP3.

## Component map
web → jobs, text, actors, recording, voices, settings, cost; generation → engine (python_env), audio, text, jobs; training → vast, ssh, cost, voices, audio, jobs; cloud_render → vast, ssh, cost, generation pieces; system → keepawake, notify-rust, sysinfo, open. Full table: docs/architecture-components.md.

## NFR targets (full list: docs/architecture-quality.md)
- Speed: ≤5 h processing per audio hour (REQ-007), measured on laptop; planning risk 3-10x [estimate].
- Memory: one model at a time; planning budget ≤10 GB peak [estimate].
- Disk: ≥35 GB free before install (REQ-004).
- Editor parse of 1,000 turns <50 ms; save within 1 s of pause; API <200 ms.
- Loudness -16 LUFS; clip 3-15 s; peaks -12..-6 dBFS guidance.
- Coverage ≥85% line, 100% feature (rule 7b).

## Crate shortlist (latest at 2026-12-11; exact in Cargo.lock)
axum 0.8.9 (MIT); tokio 1.54.1 (MIT); serde 1.0.230 / serde_json 1.0.157 (MIT/Apache); quick-xml 0.42.0 (MIT); reqwest 0.13.5 rustls (MIT/Apache); keyring 4.2.0 (MIT/Apache, MSRV 1.88); secrecy 0.10.3 (MIT/Apache); cpal 0.18.2 (Apache-2.0, MSRV 1.85); rtrb 0.4.1 (MIT/Apache); hound 3.5.1 (Apache-2.0); rubato 5.1.1 (MIT); ebur128 0.1.11 (MIT); mp3lame-encoder 0.3.0 (LGPL-3.0, MSRV 1.85); rust-embed 8.14.0 (MIT); sysinfo 0.40.5 (MIT); keepawake 0.6.1 (MIT); notify-rust 4.19.0 (MIT/Apache, MSRV 1.89); open 5.4.5 (MIT); dirs 7.0.0 (MIT/Apache); uuid 1.29.3 (MIT/Apache); sha2 0.11.3 (MIT/Apache, MSRV 1.88); tar 0.4.46 (MIT/Apache); tracing 0.1.44 / tracing-subscriber 0.3.23 (MIT); thiserror 2.0.21 (MIT/Apache); tempfile 3.27.0 dev (MIT/Apache).
Python laptop: qwen-tts 0.1.1 (Apache-2.0), torch CPU (BSD-3). Python GPU: + faster-whisper (MIT), vendored upstream finetuning (Apache-2.0).
Not used: serde_yaml (deprecated), symphonia, rusqlite, russh, tower-http.

## Open items (none SEVERE)
- [verify] Qwen fine-tune JSONL, sample rate, 0.6B fine-tune commands, per-clip language, upstream commit to vendor.
- [verify] VoiceDesign checkpoint separate download and reference use; weights licences on model pages before first download.
- [verify live, owner-approved, not in tests] Vast SSH port fields, on-instance timer, scoped keys, prepaid rules, image digest.
- Speed fallback: C runtime cannot load fine-tuned voices yet (ADR-005); if laptop speed fails REQ-007, options are 0.6B or cloud (existing rules).

## Status
- 0.1.0 plan written (PLAN mode). Human docs: docs/architecture*.md. No code yet.
