# Architecture notes (AI-only, owner: architect)

## Index of human docs
- docs/architecture.md § Architecture — L1-6 (6 lines)
- docs/architecture.md § Overview — L7-15 (9 lines)
- docs/architecture.md § Sub-documents — L16-24 (9 lines)
- docs/architecture.md § Main technical decisions — L25-51 (27 lines; 0.2.0 rows L38-45)
- docs/architecture.md § Open points — L52-58 (7 lines; owner questions at L58)
- docs/architecture-components.md § Components, data flow and interfaces — L1-4 (4 lines)
- docs/architecture-components.md § Components — L5-38 (34 lines)
- docs/architecture-components.md § Data flow — L39-63 (25 lines)
- docs/architecture-components.md § Interfaces — L64-72 (9 lines)
- docs/architecture-components.md § Storage layout — L73-89 (17 lines)
- docs/architecture-components.md § Job model — L90-97 (8 lines)
- docs/architecture-components.md § Start-up — L98-102 (5 lines)
- docs/architecture-security.md § Security model — L1-4 (4 lines)
- docs/architecture-security.md § Assets and trust — L5-15 (11 lines)
- docs/architecture-security.md § Threats and controls — L16-41 (26 lines)
- docs/architecture-security.md § Secrets — L42-49 (8 lines)
- docs/architecture-security.md § Cost safety (technical side of REQ-010..014) — L50-57 (8 lines)
- docs/architecture-security.md § Privacy — L58-63 (6 lines)
- docs/architecture-security.md § Supply chain and licences — L64-69 (6 lines)
- docs/architecture-quality.md § Non-functional requirements and test strategy — L1-4 (4 lines)
- docs/architecture-quality.md § Targets — L5-22 (18 lines)
- docs/architecture-quality.md § Portability — L23-29 (7 lines)
- docs/architecture-quality.md § Maintainability — L30-35 (6 lines)
- docs/architecture-quality.md § Test strategy — L36-51 (16 lines)
- docs/architecture-quality.md § Coverage — L52-57 (6 lines)
- docs/architecture-quality.md § MSRV — L58-61 (4 lines)
- docs/architecture-dependencies.md § Dependencies — L1-4 (4 lines)
- docs/architecture-dependencies.md § Rust crates — L5-48 (44 lines)
- docs/architecture-dependencies.md § Python packages (laptop environment, locked with hashes) — L49-57 (9 lines)
- docs/architecture-dependencies.md § Python packages (rented GPU, installed in the pinned image or by hash) — L58-66 (9 lines)
- docs/architecture-dependencies.md § Models and assets — L67-75 (9 lines)
- docs/architecture-dependencies.md § Build tools and external programs — L76-81 (6 lines)
- docs/architecture-dependencies.md § Rejected engines and models — L82-87 (6 lines)

Refresh with `scripts/doc-index.sh <file>` after any change of a managed file (line counts move).

## AI sub-documents (same owner)
- ai-docs/architecture-plan-0.2.0.md — technical plan 0.2.0 (L1-53): decisions T20-T37 (L5-24), owner answers Q1 (a) and Q2 (b) (L26-29), ordered steps 1-14 with tests (L31-46), NFR and risks R-S8..S12 (L48-53). Archived at release.
- ai-docs/architecture-plan-0.1.0.md — technical plan 0.1.0: decisions T1-T19, risks R-S1..S7, steps 1-18. Archived at release.
- ai-docs/architecture-vast-api.md — Vast.ai endpoints, offer fields, estimate formulas, client design, labels and catch-up (L1-end).

## Requirements mapped to components
- REQ-001 web, main; REQ-002 secrets; REQ-003 settings; REQ-004 python_env, system; REQ-005 python_env, engine; REQ-006 engine; REQ-007 generation.
- REQ-010..016 cost, vast, ssh, training, secrets, rental (see docs/architecture-security.md).
- REQ-014 rental, jobs (catch-up, idle) [0.2.0]; REQ-020..022, 024..026 recording, audio; REQ-023 training readiness; REQ-027..039 training, voices, ssh.
- REQ-040..053 web, text, actors; REQ-060..065 actors, engine, text; REQ-070..079 generation, audio, web, jobs.
- REQ-080..084 cloud_render, cost, vast; REQ-095 cloud_render (render options), training (questions) [0.2.0].
- REQ-085 recording (takes streamed); REQ-086..087 recording (emotion packs, no limit); REQ-088 training (readiness); REQ-089 ssh, training (upload checksums); REQ-090 training, cost (questions, quote); REQ-091 vast (offers); REQ-092 rental, jobs, training (catch-up); REQ-093 secrets, launch; REQ-094 cost, vast (billed).
- Numbering gaps are unused (business rule). Next free ID: REQ-096.

## ADRs (id, choice, alternatives, reason)
- ADR-001 Rust host: axum + tokio single binary. Alt: Tauri/Electron, Python web server. Reason: plan; one program.
- ADR-002 UI: web page on 127.0.0.1, no toolkit. Alt: egui, Tauri. Reason: rich editor needed; plan.
- ADR-003 Editor: CodeMirror 6 (MIT), vendored prebuilt bundle, no Node at build. Alt: Monaco (large), textarea (fails REQ-041/043). Reason: features and offline.
- ADR-004 TTS: Qwen3-TTS 1.7B Base default, 0.6B option (Apache-2.0). Alt: XTTS-v2 (non-commercial), Piper (quality), Chatterbox (fallback, not built). Reason: plan; licence.
- ADR-005 Local engine: official Python on CPU; C runtime not used. Reason: C runtime (MIT) loads LoRA expression packs only (checked 2026-12-11). Consequence: speed risk R-S1.
- ADR-006 Python env: `uv` pinned version + SHA-256, `uv.lock` hashes, Python 3.12, laptop set (CPU torch) and GPU set (image digest). Alt: system pip/venv, conda. Reason: reproducible, no system Python.
- ADR-007 Python boundary: JSON lines over stdio, one worker per actor; trait `TtsEngine`, fake for tests. Reason: one model in RAM; testable.
- ADR-008 Recording in Rust with cpal. Alt: browser getUserMedia. Reason: AGC/NS/echo off guaranteed and channel choice. Consequence: ALSA headers on Linux CI (R-S5).
- ADR-009 Audio crates: hound, rubato, ebur128, mp3lame-encoder 0.3.0 (LGPL-3.0). Alt: ffmpeg subprocess, symphonia. Reason: no external program; GPL-compatible.
- ADR-010 Vast client: reqwest(rustls) REST, base console.vast.ai, fake server in tests. Alt: stop instead of destroy (rejected: bills disk). Reason: plan; documented endpoints (ai-docs/architecture-vast-api.md). Extended in 0.2.0 by ADR-028.
- ADR-011 Rented access: one-off pubkey in onstart; system ssh/scp via argument lists, per-job known_hosts TOFU. Alt: russh; SSH-key attach API (undocumented). Reason: no undocumented endpoint; fewer lines of crypto code.
- ADR-012 Timer on instance uses the instance key to destroy itself. Reason: documented key scope; covers laptop sleep (REQ-013). Consequence: [verify live] owner-approved test later.
- ADR-013 Storage: JSON files + WAV, atomic writes, manifests, data folder 0700. Alt: SQLite (rusqlite). Reason: no query needs; simple resume.
- ADR-014 Secrets: keyring 4.2 else 0600 file; `secrecy`. Reason: REQ-002. Placement guard: ADR-035.
- ADR-015 Parsers: own plain and YAML-layout parser; quick-xml for XML. Alt: serde_yaml (deprecated). Reason: plan's layout is not standard YAML.
- ADR-016 Text: normalisation and splitting in Rust for IT/EN, JSON pronunciation lists. Alt: Python text frontends, num2words. Reason: testable, licence simple.
- ADR-017 Jobs: in-process runner, one per kind, persisted state. Alt: external queue. Reason: single user.
- ADR-018 Quote-then-confirm with quote_id TTL 10 min bound to price and limits. Reason: REQ-010; no price change after click.
- ADR-019 Loopback security: Host and Origin checks, session token, body limits. Reason: CSRF and DNS rebinding on a local server.
- ADR-020 Training code: vendored upstream finetuning scripts (Apache-2.0, notice kept), pinned upstream commit [verify]. Alt: clone on instance (unpinned). Reason: reproducible remote code.
- ADR-021 Description actors: VoiceDesign renders one reference once; Base model clones it afterwards. Alt: VoiceDesign per line. Reason: REQ-065 fixed reference [verify availability].
- ADR-022 Licence policy: MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL-3.0 allowed; non-commercial rejected. Reason: GPL-3.0 and earn-money goal.
- ADR-023 Sleep and notifications: keepawake 0.6.1, notify-rust 4.19.0. Reason: cross-platform, MIT or Apache.
- ADR-024 Packaging: one binary per OS, Python files embedded (rust-embed); Linux tested, others built by CI untested. Reason: plan platform; CI rule 11.
- ADR-025 Audio rates: 48 kHz 24-bit masters; training clips and generation at model rate constant (24 kHz assumed [verify]). Reason: lossless masters; one constant.
- ADR-026 SUPERSEDED by ADR-034 (rust-version 1.89 then 1.95).
- ADR-027 Export: uncompressed tar for voices; WAV always; MP3 optional via LAME. Reason: checkpoints are large; REQ-076 allows WAV or MP3.
- ADR-028 Vast access by REST only; no `vastai` CLI. Alt: vastai Python CLI with `--raw`. Reason: the CLI needs Python on the laptop and the key on a command line (visible in process lists); REST already in ADR-010. Consequence: billing endpoint path to confirm live (T28).
- ADR-029 Takes streamed to WAV (hound) while recorded; 1 s flush; header repaired at start-up from the file length; a take under 0.5 s is dropped. Alt: raw `.part` file then finalise; SQLite. Reason: REQ-085 with WAV kept; no new format.
- ADR-030 Training presets: quick 3, standard 6, detailed 10, maximum 15 epochs; default standard; trial 1 epoch; checkpoints to compare default 2; batch 2, lr 2e-6 as 0.1.0. Alt: free epoch number (less clear for the owner). Reason: D24 presets with effect shown. [estimate of effect]
- ADR-031 Catch-up by label: instances matched to `jobs/<id>.json`; outcomes reconnect, download, flag idle; idle = job not running or status unchanged for 15 min [estimate]; only the instance timer destroys by itself. Alt: timer only (no detection of stuck jobs or forgotten orphans). Reason: REQ-014, REQ-092, D26.
- ADR-032 Resumable download: `ssh` runs `tail -c +<offset+1>` on a fixed file name and appends to `.part`; SHA-256 per file against remote `sha256sum`; 3 attempts. Alt: scp from zero; rsync (not default on Windows). Reason: multi-GB checkpoints; no new dependency.
- ADR-033 Cost: estimate from the offer (formulas in ai-docs/architecture-vast-api.md), billed from Vast.ai charges when the endpoint is confirmed; labels "estimate" or "billed" always. Alt: estimate only; manual invoice import. Reason: REQ-094.
- ADR-034 Rust toolchain: edition 2024; `rust-version` = the stable toolchain that runs the release gate, set at release (1.100 expected for 0.2.0, local rustc 1.100.0 on 2026-12-11); `rustup update` and `cargo update` before release. Alt: keep 1.95 (crates minimum). Reason: owner's request "highest possible version". Replaces ADR-026.
- ADR-035 Key placement: data folder refused inside any folder with a `.git` entry; `vast.key` and `*.key` in `.gitignore`; secret scan in the release gate (64-hex strings, `vast.key` file names, in sources, docs, snapshots, archives). Alt: warn only; keyring only (fails headless). Reason: REQ-093; owner's "keep the key in a secret way".
- ADR-036 Model size fixed per voice (pinned versions), chosen at training only; cloud render chooses the offer only. Alt: render any size (needs a voice per size; not chosen). Reason: REQ-034 and the owner's answer to Q1 (2026-12-11). Consequence: cloud render never switches model size.
- ADR-037 Emotion packs: `src/recording/styles.json`, 11 styles x {it, en}, original sentences, at least 30 per style and language; used as training material and as labels in the manifest. Alt: one txt per style (no structure); style tags as upstream instructions (not verified). Reason: REQ-086, REQ-088. Owner answer Q2 (2026-12-11): emotion tags later; 0.2.0 has no per-line emotion control in the editor; a per-line tag is checked and possibly added in a later version.
- ADR-038 Time: Unix milliseconds from `std`; the page formats; no date crate. Alt: `jiff` 1.1.1, `time` 0.3.55. Reason: needs only "now", deadlines and API date filters.
- ADR-039 Readiness is a pure function over the clip index and the packs, run before any upload and before any quote. Alt: check during upload. Reason: REQ-088; nothing rented or sent when it fails.
- ADR-040 Supply chain gate: `cargo deny check` (licences, advisories) in the release gate; cargo-deny is MIT or Apache-2.0. Alt: none; CI-only. Reason: supply-chain section of the security doc.

## Component map
web → jobs, text, actors, recording, voices, settings, cost, rental (offers, quotes); generation → engine (python_env), audio, text, jobs; training → rental, vast, ssh, cost, voices, audio, jobs, recording (readiness); rental → vast, ssh, cost, jobs (shared by training and cloud_render); cloud_render → rental, ssh, cost, generation pieces; secrets → launch (placement guard); system → keepawake, notify-rust, sysinfo, open. Full table: docs/architecture-components.md.

## NFR targets (full list: docs/architecture-quality.md)
- Speed: ≤5 h processing per audio hour (REQ-007), measured on laptop; planning risk 3-10x [estimate].
- Memory: one model at a time; planning budget ≤10 GB peak [estimate]. Takes are streamed (no memory limit on recording length).
- Recording: no dropped sample in a 2 h session; disk about 144 kB/s per take at 48 kHz 24-bit mono (computed); stop below 5 GB free.
- Disk: ≥35 GB free before install (REQ-004).
- Editor parse of 1,000 turns <50 ms; save within 1 s of pause; API <200 ms.
- Loudness -16 LUFS; clip 3-15 s; peaks -12..-6 dBFS guidance.
- Coverage ≥85% line, 100% feature (rule 7b).

## Crate shortlist (latest at 2026-12-11; exact in Cargo.lock; no new crate in 0.2.0)
axum 0.8.9 (MIT); tokio 1.54.1 (MIT); serde 1.0.230 / serde_json 1.0.157 (MIT/Apache); quick-xml 0.42.0 (MIT); reqwest 0.13.5 rustls (MIT/Apache); keyring 4.2.0 (MIT/Apache, MSRV 1.88); secrecy 0.10.3 (MIT/Apache); cpal 0.18.2 (Apache-2.0, MSRV 1.85); rtrb 0.4.1 (MIT/Apache); hound 3.5.1 (Apache-2.0); rubato 5.1.1 (MIT); ebur128 0.1.11 (MIT); mp3lame-encoder 0.3.0 (LGPL-3.0, MSRV 1.85); rust-embed 8.14.0 (MIT); sysinfo 0.40.5 (MIT); keepawake 0.6.1 (MIT); notify-rust 4.19.0 (MIT/Apache, MSRV 1.89); open 5.4.5 (MIT); dirs 7.0.0 (MIT/Apache); uuid 1.29.3 (MIT/Apache); sha2 0.11.3 (MIT/Apache, MSRV 1.88); tar 0.4.46 (MIT/Apache); flate2 1 (MIT/Apache); tracing 0.1.44 / tracing-subscriber 0.3.23 (MIT); thiserror 2.0.21 (MIT/Apache); tempfile 3.27.0 dev (MIT/Apache).
Dev tools (not in Cargo.toml): cargo-deny (MIT/Apache, gate, ADR-040); cargo-llvm-cov (coverage script).
Python laptop: qwen-tts 0.1.1 (Apache-2.0), torch CPU (BSD-3). Python GPU: + faster-whisper (MIT), vendored upstream finetuning (Apache-2.0).
Not used: serde_yaml (deprecated), symphonia, rusqlite, russh, tower-http, ssh-key, jiff, time, vastai CLI.

## Open items
- Owner questions Q1 (model size for cloud render, ADR-036) and Q2 (emotion control, ADR-037) answered on 2026-12-11; none open.
- [verify live, owner-approved, not in tests] Vast billing endpoint and units (offer memory, disk, storage price); SSH port fields; on-instance timer; scoped keys; prepaid rules; image digest.
- [verify] Qwen fine-tune JSONL, sample rate, 0.6B fine-tune commands, per-clip language, upstream commit to vendor; whether upstream fine-tuning accepts an instruction input (Q2).
- [verify] VoiceDesign checkpoint separate download; weights licences on model pages before first download.
- Speed fallback: C runtime cannot load fine-tuned voices yet (ADR-005).

## Status
- 0.1.0 built and committed (plan: ai-docs/architecture-plan-0.1.0.md).
- 0.2.0 PLAN written (2026-12-11): plan ai-docs/architecture-plan-0.2.0.md; ADR-028..040; human docs updated. REFINE 2026-12-11: owner answers Q1 (model size chosen at training only) and Q2 (emotion tags later) applied to ADR-036, ADR-037 and the plan. Not built.
- Drift found in 0.1.0 notes: ADR-026 said 1.89 while Cargo.toml and docs say 1.95 (fixed by ADR-034 at release).
