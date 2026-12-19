# Architecture

This is the technical overview of the voice-cloned podcast app. The business side is in [business.md](business.md).

Status: 0.1.0 to 0.7.1 are built (see the [changelog](changelog.md)). Since 0.4.0 a native window replaces the web page, and four GPU providers (Vast.ai, GPU.ai, Packet.ai, RunPod) are used under the same cost rules, each with the risk confirmation its deadline requires. The module architecture of the built code is in `docs/code-architecture.md` (written by the principal engineer).

## Overview

- One local Rust program (`podcast_generator`, edition 2024) with its own native window (egui/eframe, 0.4.0). It opens no network port, keeps all data on the laptop, runs jobs, talks to the GPU providers over HTTPS and runs `ssh`/`scp` for rented machines.
- The dialogue editor is an egui text area that colours each actor's text; the file dialog is in-app; the recording is captured in Rust (`cpal`).
- Machine learning runs in Python, in an environment the app installs with a pinned `uv` and a locked dependency set. Rust does not replace this part: it starts Python workers and reads their results.
- Two Python sides: the **laptop worker** (voice cloning, reference-voice design, transcript match of imports, CPU) and the **rented GPU scripts** (fine-tuning, transcript check, cloud rendering).
- Local rendering is the default. A rented GPU is used only after the owner's click, for one episode or one training run, on a provider the owner chose.
- Every rental is preceded by a quote with its options, estimate, worst case and download window; a rented machine left running is found at the next start (catch-up); the billed cost is read from the provider when its billing data is confirmed.
- A marked turn overlaps or interrupts the previous one in all three text formats; recordings made outside the app are imported, decoded and matched to sentences on the laptop.
- The script of a voice is also one markdown document (`script.md`) that the owner can record from in any markdown application and that the app reads back (0.4.0).

## Sub-documents

- [architecture-components.md](architecture-components.md): components, data flow, interfaces, storage layout, job model, start-up.
- [architecture-ui.md](architecture-ui.md): native window: toolkit choice, structure, threads, editor, script document, platform launchers (0.4.0).
- [architecture-providers.md](architecture-providers.md): GPU providers: trait, deadlines, confirmations, access, status (0.4.0). The comparison itself is in the git-ignored `docs/provider-comparison.md`.
- [architecture-recording.md](architecture-recording.md): 0.5.0 design of the training data folder, the recording step, the rental and training forms, Check costs and text saving (planned).
- [architecture-cleaning.md](architecture-cleaning.md): 0.6.0 take cleaning with filters only: steps, files, reports, how it runs (planned).
- [architecture-offers.md](architecture-offers.md): 0.6.0 background offer searches: triggers, threads, stale results, rate limits (planned).
- [architecture-security.md](architecture-security.md): threat model, controls, secrets, cost safety, privacy, supply chain.
- [architecture-quality.md](architecture-quality.md): non-functional targets (speed, memory, reliability, portability), test strategy, MSRV.
- [architecture-dependencies.md](architecture-dependencies.md): Rust crates and Python packages with licence, version and reason; rejected options.
- [architecture-cloud-storage.md](architecture-cloud-storage.md): results on the rented machine and the download window (0.3.0): why no storage, the window, its cost.
- [architecture-voice-folder.md](architecture-voice-folder.md): 0.6.1 portable voice folder, owner-only storage, emotion tags and their rendering, the guides (planned).
- [architecture-editor.md](architecture-editor.md): 0.7.1 standard text actions in the episode editor: why copy and paste failed (clipboard feature off), Insert keys, right-click menu, plain-text paste (built).
- [architecture-episodes.md](architecture-episodes.md): 0.7.0 episode generator, a development-environment tool outside the app: command, actor definitions, record format, length stages, tests and privacy (planned).

The module architecture of the code: `docs/code-architecture.md` (written by the principal engineer).

## Main technical decisions

| Area | Decision | Reason |
|---|---|---|
| Host and UI (0.4.0) | Rust, one native window: egui 0.38 with eframe (`glow`), no web page, no port | Owner's correction: the UI must be native Rust (ADR-049, ADR-050) |
| Editor (0.4.0) | egui multi-line text area with a layouter that colours each actor; parsing in `text` | Per-actor colours need per-span control; no webview (ADR-052) |
| Import files (0.4.0) | In-app file dialog (`egui-file-dialog`, MIT); the file is copied under a UUID | Same on all systems; no GTK or portal stack (ADR-051) |
| Script document (0.4.0) | `script.md` per voice, `#` heading per style, list items = sentences; read back with `pulldown-cmark` | One document to record from outside the app (ADR-053) |
| Launchers (0.4.0) | Linux: the app writes a desktop entry; macOS: application bundle and Windows: shortcut, both built by CI and untested by the owner; installers later | REQ-001; owner's answer Q4 (ADR-066) |
| GPU providers (0.4.0) | One trait `GpuProvider` with a capability table; Vast.ai moved behind it; RunPod, GPU.ai and Packet.ai added, each with its own deadline rule | Four different APIs; the deadline decides what is safe (ADR-055) |
| GPU.ai deadline (0.4.0) | One server deadline = run-time limit + download window, rounded up to whole hours; warned in the quote | Owner's answer Q1 (ADR-063) |
| Packet.ai (0.4.0) | No deadline, no cost reading: rental only with the owner's confirmation each time; the laptop destroys the machine | Owner's answer Q2 (ADR-064) |
| RunPod (0.4.0) | Container exit ends the machine; offered, flagged as unverified live, confirmation until the live check | Owner's answer Q3 (ADR-056, ADR-065) |
| Comparison (0.4.0) | Git-ignored `docs/provider-comparison.md`, sources and dates listed in it | Owner's request (REQ-116); ADR-058 |
| TTS model | Qwen3-TTS 1.7B Base (default), 0.6B Base (option), Apache-2.0 | Plan's first choice; Italian and English supported |
| Local engine | Official Python code on CPU | The C runtime (MIT) loads only LoRA expression packs, not fine-tuned voices (checked 2026-12-11) |
| Python | `uv` pinned by version and SHA-256, locked dependencies with hashes | Reproducible installs, no system Python needed |
| Recording | Rust capture (`cpal`) | Echo cancellation, noise suppression and gain can be switched off; the channel can be chosen |
| Rented GPU (0.1.0 to 0.3.0) | Vast.ai REST API; instance destroyed when its work ends; a finished result stays on the machine until downloaded and checked, at most for the download window (preset 3 hours, asked per job) | Plan; destroy, not stop (stopped instances still bill disk); owner answer 2026-12-11 |
| Rented access | One-off SSH public key in the start script (Vast.ai, RunPod); GPU.ai: one-off key registered on the owner's account per rental; Packet.ai: the owner's standing key; system `ssh`/`scp` | The documented APIs; see [providers](architecture-providers.md#access-to-the-rented-machine) |
| Storage | JSON files and WAV files in `~/.local/share/voice-podcast/`, atomic writes | No database needed; resume from per-sentence manifests |
| Secrets | System keyring, else a `0600` file per provider in the data folder; the data folder is refused inside a git project; a redacting type | REQ-002, REQ-093, REQ-114 |
| Portable voice (0.6.1) | The voice folder is self-contained (`voice.json` lists its files with SHA-256; `how-to-load.txt`), owner-only modes, no encryption; per-style reference clips make emotion tags | REQ-143..147; [voice folder](architecture-voice-folder.md) |
| Recording to disk | Each take is a WAV file written while recorded; a crash repairs its header at the next start | A crash loses at most the take in progress (REQ-085) |
| Downloads | `ssh` with a byte offset (`tail -c`), resumed after a cut; SHA-256 per file | Checkpoints are gigabytes; no new dependency |
| Training estimate | Presets quick, standard, detailed, maximum set the epochs; the estimate is replaced by the measured trial | The owner sees time and cost before any click |
| Cost figures | Estimate from the offer, labelled "estimate"; "billed" only from the provider's billing data | REQ-094: no invented figure |
| Rust | Latest stable toolchain at release; `rust-version` set to it; `cargo update` before release | Owner's request; ADR-034 |
| Time | Unix milliseconds from `std`; no date crate | One crate fewer |
| Parsers | Own parser for plain text and the YAML layout, `quick-xml` for XML; no `serde_yaml` | `serde_yaml` is marked deprecated on crates.io |
| Audio | `hound` (WAV), `rubato` (resampling), `ebur128` (loudness), `mp3lame-encoder` (MP3, LGPL-3.0), `symphonia` (MP3 decode, MPL-2.0) | Pure Rust where possible; no ffmpeg dependency |
| Models licence | Only commercial-use licences shipped | Owner wants to earn money (REQ rules in business docs) |
| Overlaps | Turn marks `[overlap]` / `[interrupt]` (plain, YAML) and `overlap="yes"` / `interrupt="yes"` (XML); the overlap starts at the middle of the previous turn, the previous voice is lowered by 6 dB while both play; an interruption cuts it with a 20 ms fade; mixed at assembly only | Owner's request; business D42; clips are not re-rendered |
| Import matching | Transcript on the laptop with `faster-whisper` `base` (CPU); match by normalised text | Recordings stay on the laptop; no rental for matching (ADR-044) |
| Linux keyring and sleep | `keyring-core` with the D-Bus store and `dbus` for the sleep inhibit on Linux; no `keepawake`: `caffeinate` on macOS and a PowerShell helper on Windows (ADR-048) | Removes the zbus 5 stack flagged by the audit (ADR-046) |
| Window toolkit dependencies (0.4.0) | `eframe` without `accesskit`; `cargo tree -i zbus` checked in the gate | `accesskit_unix` brings zbus 5 (ADR-046 policy, T66) |
| Results on the rented machine | No storage; download and SHA-256 check, then destroy; the machine ends itself at its deadline (the window end, or the run-time limit plus window for GPU.ai) | Owner's answers (2026-12-11); see [download window](architecture-cloud-storage.md) |
| Training data folder (0.5.0, planned) | `training-data/<voice name>/` in the data folder; a voice is found by its identifier inside the folder; one-time move from `recordings/`; no take is deleted by the app | Owner's wording of REQ-121/122; a hand-renamed folder is still found (ADR-068) |
| Recording step (0.5.0, planned) | Completion bar, style row, sentence panel with histogram; microphones only, from the input direction and device type of `cpal` | Pure progress and histogram functions, tested headless (ADR-069, ADR-070) |
| Rental and training forms (0.5.0, planned) | One dropdown model: provider values from the offers, app values fixed; default from the last settings that fit, else the cheapest; the quote's values are used at rental | Owner's REQ-130 and the best-default rule D72 (ADR-071) |
| Check costs (0.5.0, planned) | Existing formulas plus upload time; forecast shown as a range, speed measured per GPU model; creates nothing | REQ-131 and R7 (ADR-072) |
| Text saving (0.5.0, planned) | Save writes the current format atomically; format change reformats with pure functions and refuses when the text has errors | REQ-133, REQ-134 (ADR-073) |
| Take cleaning (0.6.0, planned) | Filters only, no model: 80 Hz high-pass, spectral gate on the quietest frames, silence trim, peak to -2 dBFS (window -3..-1); a `.clean.wav` copy beside the raw take; three streaming passes | Owner's request (D78, REQ-135); R28 artefacts, switch as fallback (ADR-075, ADR-076) |
| Take reports (0.6.0, planned) | Silent, clipped, too quiet and no-pause takes are reported with their reason and kept; no copy for a silent take | REQ-137 (T85) |
| Offer search (0.6.0, planned) | Background search per provider on Train a voice model and renewed on every Send; one search per provider at a time, stale results dropped, per-provider errors | REQ-138..140, D79..D80 (ADR-077) |
| Offer limits (0.6.0, planned) | At least 5 s between searches of one provider; HTTP 429 honoured up to 30 s; the quote uses the offer the owner sees | R29; ADR-078, ADR-079 |

Full decision records (context, alternatives, reasons) are in the architect's notes; the table above is the public summary.

## Open points

- 0.6.0 (no owner question open; defaults D78..D81 are minor): acceptance by the owner listening to cleaned takes against the raw ones and tuning the window (R28); one live offer search with approval (D81); the cleaning speed and memory on the owner's laptop (R-S49).
- 0.5.0 owner answers (settled): Q1 a provider field with no choice is read-only ("provider decides"), the app's own fields stay dropdowns (REQ-130); Q2 takes of a deleted voice are kept and listed as "takes without a voice", deleted only with "Delete takes" and a confirmation; Q3 edits made to `script.md` outside the app are read when the recording step opens, at training and at import matching (REQ-119). No open question remains for 0.5.0.
- 0.4.0 owner answers (2026-12-11): Q1 GPU.ai: one deadline = run-time limit + window, warned in the quote; Q2 Packet.ai: rental with the risk confirmation each time, no upper bound when the laptop is off; Q3 RunPod: offered, flagged, confirmation until the live check; Q4 launchers: Linux desktop entry, macOS application bundle and Windows shortcut built by CI, installers later.
- 0.4.0 [verify live, owner-approved, not in tests]: RunPod container-exit termination and the `PUBLIC_KEY` path; GPU.ai deadline timing from `running`, billing start, SSH fields and cost currency, and the registration and removal of the account key; Packet.ai access details (`connection`), the standing key and any timer; Vast.ai billing endpoint and units; scoped keys.
- 0.4.0 [verify]: bundled font licences (R-S25); the window's Linux packages in CI (R-S28); the macOS bundle and the Windows shortcut on their systems (R-S34); measured editor latency and window start on the owner's laptop.
- The Vast.ai API page does not document SSH-key attachment, scoped keys or an instance timer endpoint. The design avoids the first; the timer uses the per-instance key documented on that page. All are to be confirmed against the live service by the owner, not by tests (no live rental in development).
- Qwen3-TTS output and training sample rates are not stated in the official README: the code keeps the rate as one constant, to be confirmed in the upstream code.
- The rented-GPU image must be pinned by digest; the digest is chosen during implementation.
- 0.2.0 [verify live, owner-approved]: the units of offer memory and disk fields, the billing endpoint, and the storage price unit. Until confirmed, the app labels costs as estimates.
- 0.2.0 owner answers (2026-12-11): (1) model size is chosen at training only; a voice keeps the model size it was trained with, so cloud render cannot switch size; (2) emotion tags later: 0.2.0 records the emotion styles as training material and manifest labels; a per-line emotion tag in the editor is checked and possibly added in a later version.
- 0.3.0 owner answers (2026-12-11): (1) no long-living storage; results stay on the rented machine until downloaded, and the machine is destroyed right after the checksum check; the money risk of keeping it alive is accepted; (2) if the laptop is off, the machine waits for a download window asked per job (preset 3 hours), then destroys itself. A finished machine always waits the full window, even past the maximum run time; the maximum run time bounds only an unfinished job. Default spending limit: 6 USD per job (0.60 USD per hour, 6 hours; owner, 2026-12-11). Details in [download window](architecture-cloud-storage.md).
- 0.3.0 [verify]: `base` transcript model size and CPU speed on the laptop; `dbus` and `symphonia` maintenance at release (cargo-deny gate).
- 0.3.0 accepted deviations (owner, 2026-12-11; ADR-048): (1) keyring: `keyring-core` plus one store crate per system, not `keyring`; (2) sleep: `keepawake` removed, macOS `caffeinate` and Windows PowerShell helper, neither run yet on those systems; (3) overlap: the earlier voice is lowered by 6 dB only while both voices are heard; (4) long imported files are cut at the longest pauses; (5) at start-up the app destroys, without asking, a machine whose results are already downloaded.
