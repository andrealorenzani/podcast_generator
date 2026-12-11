# Architecture notes (AI-only, owner: architect)

## Index of human docs
- docs/architecture.md § Architecture — L1-6 (6 lines)
- docs/architecture.md § Overview — L7-17 (11 lines)
- docs/architecture.md § Sub-documents — L18-29 (12 lines)
- docs/architecture.md § Main technical decisions — L30-68 (39 lines; 0.4.0 rows: launchers, GPU providers, GPU.ai deadline, Packet.ai, RunPod, rented access)
- docs/architecture.md § Open points — L69-81 (13 lines; 0.4.0 owner answers L71)
- docs/architecture-components.md § Components, data flow and interfaces — L1-4 (4 lines)
- docs/architecture-components.md § Components — L5-45 (41 lines; providers/gpuai, providers/packetai rows)
- docs/architecture-components.md § Data flow — L46-82 (37 lines)
- docs/architecture-components.md § Interfaces — L83-92 (10 lines)
- docs/architecture-components.md § Storage layout — L93-110 (18 lines)
- docs/architecture-components.md § Job model — L111-118 (8 lines)
- docs/architecture-components.md § Start-up — L119-124 (6 lines)
- docs/architecture-ui.md § User interface: native window (0.4.0) — L1-4 (4 lines)
- docs/architecture-ui.md § Choice — L5-11 (7 lines)
- docs/architecture-ui.md § Structure — L12-18 (7 lines)
- docs/architecture-ui.md § Threads and updates — L19-24 (6 lines)
- docs/architecture-ui.md § Dialogue editor — L25-30 (6 lines)
- docs/architecture-ui.md § Script as a markdown document (0.4.0) — L31-38 (8 lines)
- docs/architecture-ui.md § Start-up and platform — L39-43 (5 lines; launcher per OS L42)
- docs/architecture-providers.md § GPU providers: design (0.4.0) — L1-4 (4 lines)
- docs/architecture-providers.md § Design — L5-14 (10 lines)
- docs/architecture-providers.md § Status in 0.4.0 — L15-25 (11 lines; table with the deadline and confirmation per provider)
- docs/architecture-providers.md § Access to the rented machine — L26-32 (7 lines)
- docs/architecture-providers.md § Why the deadline matters — L33-36 (4 lines)
- docs/architecture-providers.md § Consequences — L37-41 (5 lines)
- docs/architecture-security.md § Security model — L1-4 (4 lines)
- docs/architecture-security.md § Assets and trust — L5-17 (13 lines)
- docs/architecture-security.md § Attack surface (0.4.0) — L18-23 (6 lines)
- docs/architecture-security.md § Threats and controls — L24-52 (29 lines)
- docs/architecture-security.md § Secrets — L53-60 (8 lines; provider accounts bullet L59)
- docs/architecture-security.md § Cost safety (technical side of REQ-010..014, REQ-106, REQ-110..112) — L61-69 (9 lines)
- docs/architecture-security.md § Privacy — L70-76 (7 lines)
- docs/architecture-security.md § Supply chain and licences — L77-86 (10 lines)
- docs/architecture-quality.md § Non-functional requirements and test strategy — L1-4 (4 lines)
- docs/architecture-quality.md § Targets — L5-28 (24 lines)
- docs/architecture-quality.md § Portability — L29-36 (8 lines)
- docs/architecture-quality.md § Maintainability — L37-43 (7 lines)
- docs/architecture-quality.md § Test strategy — L44-62 (19 lines)
- docs/architecture-quality.md § Coverage — L63-68 (6 lines)
- docs/architecture-quality.md § MSRV — L69-72 (4 lines)
- docs/architecture-dependencies.md § Dependencies — L1-4 (4 lines)
- docs/architecture-dependencies.md § Rust crates — L5-64 (60 lines)
- docs/architecture-dependencies.md § Python packages (laptop environment, locked with hashes) — L65-73 (9 lines)
- docs/architecture-dependencies.md § Python packages (rented GPU, installed in the pinned image or by hash) — L74-83 (10 lines)
- docs/architecture-dependencies.md § Models and assets — L84-92 (9 lines)
- docs/architecture-dependencies.md § Build tools and external programs — L93-100 (8 lines)
- docs/architecture-dependencies.md § Rejected engines and models — L101-106 (6 lines)
- docs/architecture-cloud-storage.md § Results on the rented machine: download window (0.3.0) — L1-4 (4 lines)
- docs/architecture-cloud-storage.md § Decision — L5-10 (6 lines)
- docs/architecture-cloud-storage.md § Download window — L11-19 (9 lines)
- docs/architecture-cloud-storage.md § Why this shape — L20-25 (6 lines)
- docs/architecture-cloud-storage.md § Consequences for the rest of the design — L26-32 (7 lines)

Refresh with `scripts/doc-index.sh <file>` after any change of a managed file (line counts move). The index above was regenerated on 2026-12-11 after the 0.4.0 REFINE (owner's answers Q1-Q4); re-run it after any further edit.

## AI sub-documents (same owner)
- ai-docs/architecture-plan-0.4.0.md — technical plan 0.4.0 (PLAN and REFINE 2026-12-11): decisions T52-T68, ordered steps 1-21 with test names, NFR, risks R-S20..R-S34, owner answers, future work.
- ai-docs/architecture-providers.md — GPU provider facts with sources and dates (2026-12-11), 0.4.0 decision table per provider, and the obligations passed to the product manager (REQ-105, REQ-111, REQ-112 wording per provider). Git-ignored; source of docs/provider-comparison.md (Documenter).
- ai-docs/architecture-vast-api.md — Vast.ai endpoints, offer fields, estimate formulas, client design, labels and catch-up (L1-end).
- ai-docs/architecture-vast-storage.md — Vast.ai storage facts 2026-12-11 and the closed decision Q-S (no storage).
- Archived at release (in the latest `releases/<version> - <name>/docs/ai-docs/`): ai-docs/architecture-plan-0.1.0.md, ai-docs/architecture-plan-0.2.0.md, ai-docs/architecture-plan-0.3.0.md, ai-docs/architecture-plan-0.4.0.md (plans are not indexed further).

## Requirements mapped to components
- REQ-001 ui, main, system (launcher); REQ-107 ui, app; REQ-002 secrets; REQ-003 settings; REQ-004 python_env, system; REQ-005 python_env, engine; REQ-006 engine; REQ-007 generation.
- REQ-010..016 cost, providers (vast, gpuai, packetai, runpod), ssh, training, secrets, rental (see docs/architecture-security.md).
- REQ-014 rental, jobs (catch-up, idle) [0.2.0]; REQ-020..022, 024..026 recording, audio; REQ-023 training readiness; REQ-027..039 training, voices, ssh.
- REQ-040..053 ui, text, actors (0.4.0: the screens; the window replaces the page); REQ-060..065 actors, engine, text; REQ-070..079 generation, audio, ui, jobs.
- REQ-080..084 cloud_render, cost, providers; REQ-095 cloud_render (render options), training (questions) [0.2.0].
- REQ-085 recording (takes streamed); REQ-086..087 recording (emotion packs, no limit); REQ-088 training (readiness); REQ-089 ssh, training (upload checksums); REQ-090 training, cost (questions, quote); REQ-091 providers (offers); REQ-092 rental, jobs, training (catch-up); REQ-093 secrets, launch; REQ-094 cost, providers (billed).
- 0.3.0 (built): REQ-096 text, audio; REQ-097 audio; REQ-098 text, ui (status count); REQ-099 imports, audio, ui (file dialog); REQ-100 imports, audio, engine; REQ-101 imports; REQ-102..106 rental (download window), training, cloud_render, cost, system (30-min warning); REQ-077 system (Linux sleep inhibit, D-Bus).
- 0.4.0 (planned): REQ-001, REQ-107 ui and app (window, no web page; launchers: Linux entry, macOS bundle and Windows shortcut from CI); REQ-108 providers (four providers, key per provider); REQ-109 providers, ui (offers of all keyed providers); REQ-110 cost, providers (price, estimate, billed, limits for each provider); REQ-111 rental, providers (destroy rules per provider: ADR-063..065); REQ-112 providers, ui (per-provider warning and confirmation; ADR-055); REQ-113 rental, jobs (catch-up per provider); REQ-114 secrets, providers, tests (no provider key on machine, log, archive); REQ-115 testkit (fake servers only); REQ-116 docs/provider-comparison.md (git-ignored); REQ-117..119 recording::script_doc, ui (markdown document).
- Numbering gaps are unused (business rule). Next free ID: REQ-120 [check after the product manager's rewrite].

## Component map
ui → app (only). app → jobs, text, actors, recording, voices, settings, cost, rental, imports, providers, secrets. generation → engine (python_env), audio (timeline), text, jobs; imports → audio, engine (transcribe), voices, jobs; training → rental, providers, ssh, cost, voices, audio, jobs, recording (readiness); rental → providers, ssh, cost, jobs; cloud_render → rental, ssh, cost, generation pieces; providers → trait GpuProvider with capability rows; providers/vast (built), providers/runpod, providers/gpuai, providers/packetai (0.4.0); secrets → launch (placement guard); system → Linux: dbus sleep inhibit and launcher entry; macOS/Windows: caffeinate and PowerShell helper; notify-rust, sysinfo, open. CI only: macOS bundle and Windows shortcut (`.github/workflows/build.yml`). Full table: docs/architecture-components.md. No web, no axum, no storage component (ADR-047).

## NFR targets (full list: docs/architecture-quality.md)
- Speed: ≤5 h processing per audio hour (REQ-007), measured on laptop; planning risk 3-10x [estimate].
- Memory: one model at a time; planning budget ≤10 GB peak [estimate]. Takes are streamed (no memory limit on recording length). 0.4.0: window adds ≤150 MB [estimate]; build under the 7 GB limit (R-S27).
- Recording: no dropped sample in a 2 h session; disk about 144 kB/s per take at 48 kHz 24-bit mono (computed); stop below 5 GB free.
- Disk: ≥35 GB free before install (REQ-004).
- Editor parse of 1,000 turns <50 ms; keystroke to paint <16 ms with 1,000 turns [estimate, owner measures; 0.4.0]; save within 1 s of pause.
- 0.4.0 window: first window <2 s [estimate]; no port opened (test); idle no repaint; running job repaint ≤1 Hz; recording meter 20 Hz.
- Loudness -16 LUFS; clip 3-15 s; peaks -12..-6 dBFS guidance.
- 0.3.0 [estimate]: overlap assembly 1 h of episode <30 s; MP3 decode 1 h <60 s; import cap 512 MiB per file; transcript match <1 min CPU per 10 min; 100% downloaded results SHA-256 checked before destroy; worst-case job cost = price x (run-time limit + download window), window 1-24 h, preset 3 h; 0.4.0 GPU.ai: deadline = whole hours of (run-time limit + window).
- Coverage ≥85% line, 100% feature (rule 7b).

## Crate shortlist (latest at 2026-12-11; exact in Cargo.lock)
0.4.0 changes: eframe 0.38.0 (MIT/Apache-2.0; default-features off; glow, x11, wayland, clipboard, links; MSRV 1.95; no accesskit, no wgpu); egui 0.38.0 (via eframe, MIT/Apache); egui-file-dialog 0.17.0 (MIT, egui 0.38); pulldown-cmark 0.13.6 (MIT, default-features off); egui_kittest 0.38.0 dev (MIT/Apache, default-features off, check zbus); removed: axum 0.8.9 (and its multipart feature), tokio as direct dependency (stays via reqwest 0.13.5 and hyper); `open` 5.4.5 and `notify-rust` 4.19.0 kept (notify-rust uses zbus 6.6.0, not the advisory version). No crate added for the providers (REST via reqwest, SSH via system `ssh`/`scp`, JSON via serde_json); no crate for the macOS bundle or Windows shortcut (CI scripts). Rejected 0.4.0: iced 0.14.0, slint 1.19.1, gpui 0.3.0, webview toolkits, egui_commonmark (not needed), rfd, accesskit (zbus 5 via accesskit_unix 0.24.2), wgpu (build size).
Kept from 0.3.0: serde 1.0.230 / serde_json 1.0.157 (MIT/Apache); quick-xml 0.42.0 (MIT); reqwest 0.13.5 rustls (MIT/Apache); keyring-core 1.1.0 and store crates (MIT/Apache, ADR-048; MSRV 1.88; Linux `dbus-secret-service-keyring-store`); secrecy 0.10.3 (MIT/Apache); cpal 0.18.2 (Apache-2.0, MSRV 1.85); rtrb 0.4.1 (MIT/Apache); hound 3.5.1 (Apache-2.0); rubato 5.1.1 (MIT); ebur128 0.1.11 (MIT); mp3lame-encoder 0.3.0 (LGPL-3.0, MSRV 1.85); symphonia 0.6.1 (MPL-2.0, MSRV 1.85, feature `mp3` only); dbus 0.9.12 (Apache-2.0/MIT, Linux only; needs libdbus-1-dev); rust-embed 8.14.0 (MIT); sysinfo 0.40.5 (MIT); notify-rust 4.19.0 (MIT/Apache, MSRV 1.89); open 5.4.5 (MIT); dirs 7.0.0 (MIT/Apache); uuid 1.29.3 (MIT/Apache); sha2 0.11.3 (MIT/Apache, MSRV 1.88); tar 0.4.46 (MIT/Apache); flate2 1 (MIT/Apache); tracing 0.1.44 / tracing-subscriber 0.3.23 (MIT); thiserror 2.0.21 (MIT/Apache); tempfile 3.27.0 dev (MIT/Apache). Removed in 0.3.0: keepawake, keyring 4.2 (ADR-046, ADR-048).
Dev tools (not in Cargo.toml): cargo-deny (MIT/Apache, gate, ADR-040); cargo-llvm-cov (coverage script).
Python laptop: qwen-tts 0.1.1 (Apache-2.0), torch CPU (BSD-3), faster-whisper + CTranslate2 (MIT, `base` model). Python GPU: + faster-whisper (MIT), vendored upstream finetuning (Apache-2.0).
Not used: serde_yaml (deprecated), rusqlite, russh, tower-http, ssh-key, jiff, time, vastai CLI, zbus 5 (advisories), rfd (GTK/portal stack), minimp3 (C code), secret-service 6 direct, cloud storage SDKs (ADR-047), iced, slint, gpui, tauri/dioxus (webview), wiremock/httpmock (ADR-059), packet.ai and gpu.ai SDKs (none published as needed; REST only).
Drift to fix at step 19: Cargo.toml has `keyring-core = "1.0.0"` while ADR-048 and the dependency doc say 1.1.0; `Cargo.toml` `rust-version` 1.100 is the release rule (ADR-034).

## ADRs (id, choice, alternatives, reason)
- ADR-001 Rust host: one binary. 0.4.0: the axum/tokio host is replaced by the native window (ADR-049). Alt: Tauri/Electron, Python web server. Reason: plan; one program.
- ADR-002 SUPERSEDED by ADR-049 (0.4.0): the web page on loopback is removed (owner's correction: the UI is native Rust).
- ADR-003 SUPERSEDED by ADR-052 (0.4.0): CodeMirror 6 removed with the web page.
- ADR-004 TTS: Qwen3-TTS 1.7B Base default, 0.6B option (Apache-2.0). Alt: XTTS-v2 (non-commercial), Piper (quality), Chatterbox (fallback, not built). Reason: plan; licence.
- ADR-005 Local engine: official Python on CPU; C runtime not used. Reason: C runtime (MIT) loads LoRA expression packs only (checked 2026-12-11). Consequence: speed risk R-S1.
- ADR-006 Python env: `uv` pinned version + SHA-256, `uv.lock` hashes, Python 3.12, laptop set (CPU torch) and GPU set (image digest). Alt: system pip/venv, conda. Reason: reproducible, no system Python.
- ADR-007 Python boundary: JSON lines over stdio, one worker per actor; trait `TtsEngine`, fake for tests. Reason: one model in RAM; testable.
- ADR-008 Recording in Rust with cpal. Alt: browser getUserMedia. Reason: AGC/NS/echo off guaranteed and channel choice. Consequence: ALSA headers on Linux CI (R-S5).
- ADR-009 Audio crates: hound, rubato, ebur128, mp3lame-encoder 0.3.0 (LGPL-3.0). Alt: ffmpeg subprocess. Reason: no external program; GPL-compatible. (Decoding: ADR-043.)
- ADR-010 Vast client: reqwest(rustls) REST, base console.vast.ai, fake server in tests. Alt: stop instead of destroy (rejected: bills disk). Reason: plan; documented endpoints. Extended by ADR-028; moved behind the provider trait (ADR-055).
- ADR-011 Rented access: one-off pubkey in onstart; system ssh/scp via argument lists, per-job known_hosts TOFU. Alt: russh; SSH-key attach API. Reason: no undocumented endpoint; fewer lines of crypto code. 0.4.0 exceptions by provider: GPU.ai registers the one-off key on the owner's account per rental (ADR-063); Packet.ai uses the owner's standing key (ADR-064); RunPod one-off `PUBLIC_KEY` (ADR-065).
- ADR-012 Timer on instance uses the instance key to destroy itself. Reason: documented key scope; covers laptop sleep (REQ-013). Extended by ADR-047 (download window). Consequence: [verify live].
- ADR-013 Storage: JSON files + WAV, atomic writes, manifests, data folder 0700. Alt: SQLite (rusqlite). Reason: no query needs; simple resume.
- ADR-014 Secrets: keyring else 0600 file; `secrecy`. Reason: REQ-002. Placement guard: ADR-035. 0.3.0: store per OS (ADR-046/048). 0.4.0: one entry per provider (ADR-055, T59).
- ADR-015 Parsers: own plain and YAML-layout parser; quick-xml for XML. Alt: serde_yaml (deprecated). Reason: plan's layout is not standard YAML.
- ADR-016 Text: normalisation and splitting in Rust for IT/EN, JSON pronunciation lists. Alt: Python text frontends, num2words. Reason: testable, licence simple.
- ADR-017 Jobs: in-process runner, one per kind, persisted state. Alt: external queue. Reason: single user. 0.4.0: jobs request repaints instead of being polled (ADR-060).
- ADR-018 Quote-then-confirm with quote_id TTL 10 min bound to price, window and limits. Reason: REQ-010; no price change after click. 0.4.0: the quote also carries the deadline and the risk confirmation where REQ-112 needs it.
- ADR-019 SUPERSEDED by ADR-050 (0.4.0): Host/Origin/token checks and body limits exist only with a listener; none is opened now.
- ADR-020 Training code: vendored upstream finetuning scripts (Apache-2.0, notice kept), pinned upstream commit [verify]. Alt: clone on instance (unpinned). Reason: reproducible remote code.
- ADR-021 Description actors: VoiceDesign renders one reference once; Base model clones it afterwards. Alt: VoiceDesign per line. Reason: REQ-065 fixed reference [verify availability].
- ADR-022 Licence policy: MIT, Apache-2.0, BSD, ISC, Zlib, MPL-2.0, LGPL-3.0 allowed; non-commercial rejected. Reason: GPL-3.0 and earn-money goal.
- ADR-023 Sleep and notifications: notify-rust 4.19.0. Sleep inhibit changed by ADR-046/048 (keepawake removed).
- ADR-024 Packaging: one binary per OS, Python files embedded (rust-embed); Linux tested, others built by CI untested. 0.4.0: the Linux launcher entry (ADR-054); the macOS bundle and Windows shortcut (ADR-066); the window's Linux packages added to CI (R-S28).
- ADR-025 Audio rates: 48 kHz 24-bit masters; training clips and generation at model rate constant (24 kHz assumed [verify]). Reason: lossless masters; one constant.
- ADR-026 SUPERSEDED by ADR-034 (rust-version 1.89 then 1.95).
- ADR-027 Export: uncompressed tar for voices; WAV always; MP3 optional via LAME. Reason: checkpoints are large; REQ-076 allows WAV or MP3.
- ADR-028 Vast access by REST only; no `vastai` CLI. Alt: vastai Python CLI with `--raw`. Reason: the CLI needs Python on the laptop and the key on a command line. Consequence: billing endpoint path to confirm live (T28).
- ADR-029 Takes streamed to WAV (hound) while recorded; 1 s flush; header repaired at start-up from the file length; a take under 0.5 s is dropped. Alt: raw `.part` file then finalise; SQLite. Reason: REQ-085 with WAV kept.
- ADR-030 Training presets: quick 3, standard 6, detailed 10, maximum 15 epochs; default standard; trial 1 epoch; checkpoints to compare default 2; batch 2, lr 2e-6. Alt: free epoch number. Reason: D24 presets with effect shown. [estimate of effect]
- ADR-031 Catch-up by label: instances matched to `jobs/<id>.json`; outcomes reconnect, download, flag idle; idle = job not running or status unchanged for 15 min [estimate]; only the instance timer destroys by itself. Alt: timer only. Reason: REQ-014, REQ-092, D26. 0.4.0: per provider (REQ-113); Packet.ai matched by `name`, the job file otherwise.
- ADR-032 Resumable download: `ssh` runs `tail -c +<offset+1>` on a fixed file name and appends to `.part`; SHA-256 per file against remote `sha256sum`; 3 attempts. Alt: scp from zero; rsync. Reason: multi-GB checkpoints; no new dependency.
- ADR-033 Cost: estimate from the offer, billed from provider charges when the endpoint is confirmed; labels "estimate" or "billed" always. Alt: estimate only; manual invoice import. Reason: REQ-094.
- ADR-034 Rust toolchain: edition 2024; `rust-version` = the stable toolchain that runs the release gate, set at release (1.100 for 0.4.0, local rustc 1.100.1 on 2026-12-11); `rustup update` and `cargo update` before release. Replaces ADR-026.
- ADR-035 Key placement: data folder refused inside any folder with a `.git` entry; `vast.key` and `*.key` in `.gitignore`; secret scan in the release gate (64-hex strings, key file names, in sources, docs, snapshots, archives). Alt: warn only; keyring only. Reason: REQ-093. 0.4.0: the scan also covers the three new key formats (test in step 17).
- ADR-036 Model size fixed per voice (pinned versions), chosen at training only; cloud render chooses the offer only. Reason: REQ-034 and owner's answer Q1 (2026-12-11).
- ADR-037 Emotion packs: `src/recording/styles.json`, 11 styles x {it, en}, original sentences, at least 30 per style and language; used as training material and as labels in the manifest. Reason: REQ-086, REQ-088. Owner answer Q2 (2026-12-11): emotion tags later.
- ADR-038 Time: Unix milliseconds from `std`; the window formats. Alt: `jiff`, `time`. Reason: needs only "now", deadlines and API date filters.
- ADR-039 Readiness is a pure function over the clip index and the packs, run before any upload and before any quote. Reason: REQ-088; nothing rented or sent when it fails. 0.3.0: imports counted in the same index (T45).
- ADR-040 Supply chain gate: `cargo deny check` (licences, advisories) in the release gate. Reason: supply-chain section of the security doc.
- ADR-041 (0.3.0) Overlaps: turn link in `text` (Sequential, Overlap, Interrupt); timeline in `audio` (pure, at assembly): overlap start = previous start + previous length / 2; previous voice -6 dB over the overlap with 10 ms ramps; interrupt cuts the previous voice with a 20 ms linear fade; sum never clipped (episode scaled down if its peak exceeds 0.98). Reason: business D42, REQ-096..097. Deviation: ADR-048 (3).
- ADR-042 (0.3.0) SUPERSEDED by ADR-051 (0.4.0): the browser file input and upload route are replaced by the in-app file dialog; the 512 MiB cap, magic-byte check and UUID name stay.
- ADR-043 (0.3.0) Decoding: `symphonia` 0.6.1 with `default-features = false` and feature `mp3` for MP3 imports (MPL-2.0, pure Rust, MSRV 1.85); `hound` for WAV; decode limit 2 h and 512 MiB input. Alt: `minimp3` (bundles C); ffmpeg (rejected by ADR-009). Reason: pure Rust, licence allowed (ADR-022).
- ADR-044 (0.3.0) Transcript match on the laptop: `faster-whisper` `base` (multilingual, CPU, int8) through a `transcribe` message of the laptop worker; normalised text, sentence of the same language with normalised Levenshtein ratio >= 0.80 [estimate]; tie or no match lists the clip. Alt: match on the rented GPU (rejected: uploads recordings, costs a rental); match against the script only. Reason: REQ-100, privacy; [verify model size and speed].
- ADR-045 (0.3.0) SUPERSEDED by ADR-047 (no long-living storage).
- ADR-046 (0.3.0) Advisory fix (zbus 5 flagged as unmaintained, RUSTSEC-2026-0370, 0371, 0372; no vulnerability): keyring-core with one store crate per OS (ADR-048); keepawake removed; Linux sleep inhibit through `org.freedesktop.login1` via the `dbus` crate 0.9.12 behind trait `SleepInhibitor`; `deny.toml` with the three release targets, no ignore entries. Alt: upgrade to zbus 6 (no upstream release used it at that time); ignore the advisories; drop Linux sleep inhibit. Consequence: libdbus-1-dev needed on Linux (R-S17). 0.4.0: the rule extends to the window toolkit (T66).
- ADR-047 (0.3.0) Results wait on the rented machine; no long-living storage. Owner answers Q-S (2026-12-11): (1) keep the machine alive until the result is downloaded, money risk accepted; (2) if the laptop is off, a download window asked per job, preset 3 h, then the machine destroys itself. Choice: no storage component, credential or account. Download by ADR-032, SHA-256 per file, then destroy and confirm gone. Window 1-24 h [TECHNICAL]; a finished machine waits the full window even past the run-time limit; an unfinished job is destroyed at the run-time limit; a download running at the window end stops; quote and ledger reserve price x (run-time limit + window); desktop warning 30 min before the end; expired results listed as lost at start-up. Alt: Vast volume (rejected); owner's bucket (rejected); Vast Cloud Sync (rejected); no window (rejected: unbounded cost). Consequence: result lost if the laptop is off past the window (R-S16). 0.4.0: applies to every provider with the deadlines of ADR-063..065; reserve rule T68.
- ADR-048 (0.3.0, accepted deviations, owner, 2026-12-11) Built differently from ADR-046 and T38-T51 in five points: (1) keyring: `keyring-core` 1.1.0 plus one store crate per system (Linux `dbus-secret-service-keyring-store` 1.1.0, macOS `apple-native-keyring-store` 1.0.3, Windows `windows-native-keyring-store` 1.1.0), not `keyring` 4.2.0; (2) sleep: `keepawake` removed, macOS runs `caffeinate` and Windows a PowerShell helper for the life of a job; neither has been run on those systems; (3) overlap: the earlier voice is lowered by 6 dB only while both voices are heard; (4) imports: a file over 15 s is cut at its longest pauses; (5) start-up: a machine whose results are already downloaded and checked is destroyed without asking. Consequence: [verify live] sleep inhibition on macOS and Windows.
- ADR-049 (0.4.0) Native window: egui 0.38 with eframe 0.38 (`glow`, `default-features = false`, features `x11`, `wayland`, `clipboard`, `links`; no `accesskit`, no `wgpu`); immediate mode; screens as Rust functions in `ui`. Supersedes ADR-002 and the web part of ADR-001. Alt: iced 0.14.0 (MIT; text editor colours by highlighter; wgpu default); Slint 1.19.1 (text input without per-span colours); GPUI 0.3.0 (young, sparse docs); webview (Tauri, Dioxus desktop: rejected by owner); GTK/Qt bindings (native libraries on three systems). Reason: per-actor colours in the editor; one Rust program; MIT/Apache licences; headless screen tests (`egui_kittest`); smaller build. Consequence: no accessibility tree (R-S22); egui look on all systems; build packages on Linux (R-S28).
- ADR-050 (0.4.0) No network listener: axum, Host/Origin/session token, body limits and the upload route are removed; the window calls `app` functions. Supersedes ADR-019. Reason: no browser to protect; less attack surface; the owner's correction. Consequence: tests call `app` and the window directly.
- ADR-051 (0.4.0) Import files chosen in the window with `egui-file-dialog` 0.17.0 (MIT, egui 0.38); the file is copied under a UUID with the magic-byte check, 512 MiB cap, streamed. Supersedes ADR-042. Alt: `rfd` (GTK or portal and zbus on Linux: rejected); typed path (poor). Reason: same on all systems; no GTK stack.
- ADR-052 (0.4.0) Dialogue editor: `egui::TextEdit::multiline` with a layouter colouring actor spans and diagnostics; per-paragraph galley cache keyed by text hash. Supersedes ADR-003 (CodeMirror). Alt: iced text_editor; own painter-based editor (too much work for 0.4.0); webview editor (rejected). Reason: per-actor colours; no JavaScript. Risk R-S20.
- ADR-053 (0.4.0) Script document: `voices/<id>/script.md`, written at voice creation; `# <style name>: <instruction>` headings; sentences as top-level list items; read back with `pulldown-cmark` 0.13.6 (default features off); never rendered as HTML; overwritten only after confirmation; opened with `open` from a UUID path. Alt: one file per style (rejected: owner's question answered by one document); own parser (rejected: other apps write standard markdown). Reason: REQ-117..119; ADR-022 licence OK (MIT).
- ADR-054 (0.4.0) Launcher, Linux: desktop entry `podcast-generator.desktop` written at start-up (Exec = running binary, quoted) into the user's applications folder when missing or changed. macOS and Windows: ADR-066. Alt: .deb/.rpm/.msi packages (later, roadmap). Reason: REQ-001 on the owner's platform.
- ADR-055 (0.4.0) Provider trait `GpuProvider` in `providers`; capability rows `DeadlineSupport::{ServerDeadline{shared}, ScriptExit, InstanceKey, None}` and `BillingSupport::{Documented, None}`; confirmation rule (REQ-112): the rental needs the owner's risk confirmation when the deadline is `None`, or `ServerDeadline{shared: true}` (GPU.ai), or the provider is flagged not verified live (RunPod until the owner approves the live check). Vast.ai: no confirmation (as 0.3.0). Vast.ai moved to `providers/vast.rs` with no behaviour change; one keyring entry per provider (T59). Alt: one generic REST client (rejected: four different APIs); provider branches in `rental` (rejected). Reason: REQ-108..112, one rule set.
- ADR-056 (0.4.0) RunPod adapter: REST `https://api.runpod.io/v2`, Bearer; offers `GET /v2/catalog/gpus`; create `POST /v2/pods` with `restarts {policy: NEVER, terminateOnExit: true}`, the start script as command, `env.PUBLIC_KEY` = the one-off public key, `ports` `22/tcp`, `cloud` SECURE (COMMUNITY only if chosen), `dataCenterIds`, name `pg-<job-uuid>` as label; billing `GET /v2/billing/pods` (USD, per bucket, `podId` filter); destroy `DELETE /v2/pods/{id}` (204), confirm gone by `GET /v2/pods/{id}`. No `stopAt` (stop only; volume disk keeps billing), no `startSsh` (needs account keys), no account key write. Alt: `stopAt` (rejected); account SSH key registration (rejected); GraphQL (legacy). Reason: documented endpoints. Offered flagged (owner's answer Q3, ADR-065).
- ADR-057 (0.4.0) SUPERSEDED by ADR-063 (GPU.ai) and ADR-064 (Packet.ai) after the owner's answers Q1 and Q2 (2026-12-11): both are rented.
- ADR-058 (0.4.0) Comparison: `docs/provider-comparison.md` (git-ignored; written by the Documenter from ai-docs/architecture-providers.md; "not verified" where a fact is not checked) and `ai-docs/architecture-providers.md` (git-ignored) via `.gitignore` lines (test step 18). Alt: tracked comparison (against REQ-116); outside the repository (not versioned). Reason: REQ-116. Consequence: release snapshots copy docs/ and ai-docs/: collect-release must skip ignored files (R-S26).
- ADR-059 (0.4.0) Test fakes: a small `std::net::TcpListener` HTTP helper in `testkit` (no axum, no new dev crate), one fake per provider (four), no network. Alt: wiremock or httpmock (heavier dev dependencies, async). Reason: small surface, no new crate.
- ADR-060 (0.4.0) Repaint model: no polling endpoint; jobs request a repaint on state change; a running job repaints at most once per second; the recording meter at 20 Hz; idle windows do not repaint. Alt: polling every frame (idle CPU). Reason: idle CPU and battery.
- ADR-061 (0.4.0) One start-script template with deadline arguments (`--run-limit`, `--window`): the job runs under `timeout`, `status.json` written; the end of the machine by provider: Vast.ai the instance key destroys it; RunPod the container exits at the window end (`terminateOnExit`); GPU.ai the server deadline ends it and the script stays alive; Packet.ai the script runs over SSH and the laptop destroys the machine. Image pinned by digest. Alt: one script per provider (more code to review). Reason: one reviewed template.
- ADR-062 (0.4.0) Data folder stays `~/.local/share/voice-podcast/` (no migration); key files `vast.key` (as before), `gpuai.key`, `packetai.key`, `runpod.key` when no keyring exists; Linux desktop entry name `podcast-generator.desktop`. Alt: rename the folder (data migration; no benefit). Reason: owner's data is not moved.
- ADR-063 (0.4.0, owner's answer Q1 2026-12-11) GPU.ai rental: one server deadline `auto_terminate_hours` = ceil(run-time limit + download window) in whole hours (API 1-720), countdown from `running`; `max_price_per_hour` = quoted price and `offering_id` pins it; the one-off public key is registered on the owner's account as `pg-<job-uuid>`, attached with `ssh_key_ids`, removed after destroy is confirmed or at catch-up; cost by `GET /v1/usage` (unit shown). Quote shows the rounded deadline, the worst case price x hours, and warns that a failed or unfinished job bills to the deadline if the laptop is off; the owner confirms the risk (REQ-112). A finished machine waits at least the window (its deadline is later than finish + window). Alt: rental with run limit only (rejected by owner); account key only without removal (rejected). Reason: owner's choice; `PUBLIC_KEY` env is reserved and refused by the API, so the account key is the only SSH path. Consequence: [verify live] countdown start, billing before `running`, SSH host and port fields, currency; account write (owner to be told).
- ADR-064 (0.4.0, owner's answer Q2 2026-12-11) Packet.ai rental: capability `None`/`None`; `POST /instances` with `product_id`, `region_id`, `name` = `pg-<job-uuid>`, `Idempotency-Key`; access by `GET /instances/{id}/connection`, job script copied over SSH (`scp`) using the owner's standing account key, set up once by the owner (the app writes nothing to the account; the create API has no key or script field); run-time limit enforced on the machine by `timeout`; destroy by the laptop only (`DELETE /instances/{id}`), confirmed gone by the list; cost is an estimate only; reserve price x (run-time limit + window) gates new rentals but is not a bound; quote says "no upper bound known" when the laptop is off; confirmation each rental. Alt: wait for documentation (rejected by owner); account key write (no documented endpoint). Reason: owner's choice; the only documented access. Consequence: REQ-105 one-off wording does not hold for this provider; owner to be told; [verify live] SSH schema.
- ADR-065 (0.4.0, owner's answer Q3 2026-12-11) RunPod offered and flagged: capability `ScriptExit` and `BillingSupport::Documented`, not verified live: confirmation each rental until the owner approves the live check; the rental screen names the two unverified facts (container exit termination, `PUBLIC_KEY` SSH path). The start script keeps the container alive after an error until the window end, so a crash does not end the machine before the download; the end of the job is the only exit path (`terminateOnExit`). Alt: held back until the live check (rejected by owner). Reason: owner's choice; the risk is stated.
- ADR-066 (0.4.0, owner's answer Q4 2026-12-11) Launchers: Linux desktop entry (ADR-054) written by the app; macOS: CI builds `Podcast Generator.app` (Info.plist, binary, unsigned), zipped into the release; Windows: CI builds `Podcast Generator.lnk` beside `podcast_generator.exe` in the Windows archive; neither tested by the owner; per-user installers later (roadmap); no code signing (cost; later owner decision). Alt: the app writes the bundle and shortcut at start-up (rejected by owner's choice of CI); installers (later). Reason: REQ-001 on each platform with the least app code. Consequence: R-S34.
- ADR-067 (0.4.0, T68) Ledger and reserve rule: reserve = price x (run-time limit + window) for every provider, whole hours for GPU.ai; Packet.ai reserve is labelled "not a bound"; spending limit gates new rentals on the reserve; real amount replaces the reserve after the destroy (or the estimate for Packet.ai). Alt: reserve only the run-time limit (rejected: window unbounded). Reason: REQ-011 and REQ-106 with one formula.

## Open items
- Owner answers 2026-12-11 closed Q1-Q4 (ADR-063, ADR-064, ADR-065, ADR-066). Owner to be told in the command's report: (a) GPU.ai writes one public key to the owner's account per rental (ADR-063); (b) Packet.ai uses the owner's standing account key, not a one-off key (ADR-064, REQ-105 wording).
- [verify live, owner-approved, not in tests] Vast.ai billing endpoint and units (offer memory, disk); SSH port fields; on-instance timer and the download-window destroy (ADR-012, ADR-047); scoped keys; prepaid rules; image digest. 0.4.0: RunPod container-exit terminate and `PUBLIC_KEY` path (ADR-065); GPU.ai countdown start, billing before `running`, account key registration and removal, SSH host and port fields, currency of `cost_cents` (ADR-063); Packet.ai `connection` schema, `name` in the list, standing key, no timer (ADR-064).
- [verify] Qwen fine-tune JSONL, sample rate, 0.6B fine-tune commands, per-clip language, upstream commit to vendor.
- [verify] VoiceDesign checkpoint separate download; weights licences on model pages before first download.
- [verify 0.3.0] faster-whisper `base` size and CPU speed on the laptop; `dbus` 0.9.12 and `symphonia` 0.6.1 maintenance at each release.
- [verify 0.4.0] bundled font licences (R-S25); eframe feature names at build (`glow`, `x11`, `wayland`, `clipboard`, `links`); `egui_kittest` default features without zbus; RunPod catalog `price` unit (USD per hour); macOS bundle and Windows shortcut on their systems (R-S34).
- Speed fallback: C runtime cannot load fine-tuned voices yet (ADR-005).
- Closed: Q-S (owner, 0.3.0) answered 2026-12-11 → ADR-047. 0.4.0 Q1-Q4 answered 2026-12-11 → ADR-063..066.
- Obligations for the product manager (REQ-105, REQ-111, REQ-112 wording per provider): ai-docs/architecture-providers.md § Obligations passed to the product manager.

## Status
- 0.1.0 built and committed (plan: ai-docs/architecture-plan-0.1.0.md).
- 0.2.0 built and committed (plan: ai-docs/architecture-plan-0.2.0.md); ADR-028..040.
- 0.3.0 built and committed (plan and REFINE: ai-docs/architecture-plan-0.3.0.md); ADR-041..048; ADR-045 superseded by ADR-047.
- 0.4.0 PLAN (2026-12-11, target version 0.4.0): plan ai-docs/architecture-plan-0.4.0.md; ADR-049..062; ADR-002, 003, 019, 042 superseded.
- 0.4.0 REFINE (2026-12-11, owner's answers): ADR-057 superseded by ADR-063 (GPU.ai rental, Q1 B), ADR-064 (Packet.ai rental, Q2 B), ADR-065 (RunPod offered and flagged, Q3 A), ADR-066 (launchers, Q4 C); ADR-067 (reserve rule); plan updated (T52-T68, steps 1-21, R-S31..S34). Not built. No open owner question.
- Drift found in notes: ADR-026 said 1.89 while Cargo.toml and docs said 1.95 (fixed by ADR-034 at release); `keyring-core` version drift (see crate shortlist). Vast.ai notes in architecture-vast-api.md unchanged.
