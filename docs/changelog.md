# Changelog

## 0.7.2 — 2026-12-19 15:50 +0000

- Workflow: `/generate-episode` writes a freer conversation: turns of any length, no fixed limit on interruptions.
- Workflow: the other actors see each turn before it is recorded and may interrupt, talk over it or add something; the speaker decides how to take it.
- Workflow: the loop no longer tells actors what to say or how long to speak; actors get their whole description and are asked to talk, not to recite or invent facts about themselves.
- Workflow: the script splits a turn that was cut into, so the cut-in starts where it was meant.

## 0.7.1 — 2026-12-19 15:15 +0000

### Added
- Copy, paste and cut in the episode editor work, with the usual keyboard shortcuts, Shift+Insert for paste and Ctrl+Insert for copy, and a right-click menu with the same actions (REQ-157); the right-click menu keeps the selection.
- Business scope: standard text actions in the episode text editor (cut, copy, paste, select all, delete, undo and redo, with the usual shortcuts and a right-click menu; pasted text is plain text), REQ-157 (implemented); the details are in `docs/business-editor.md`.

### Changed
- Cut, Copy and Delete are greyed out in the right-click menu when nothing is selected.
- Architecture: the design of the episode editor's standard text actions in `docs/architecture-editor.md` (built): the root cause of copy and paste not working was the missing `clipboard` feature of eframe, now enabled; the Insert-key shortcuts, the right-click menu and plain-text paste are added.
- Dependencies: the `deny.toml` licence list allows BSL-1.0 (permissive, Boost Software Licence) for two Windows-only clipboard libraries pulled in by the `clipboard` feature; the owner approved it.

### Fixed
- Copy and paste did nothing in the episode editor: the window's toolkit had no clipboard access, because the `clipboard` feature of eframe was not enabled.

## 0.7.0 — 2026-12-18 01:02 +0000

### Added
- Business scope: an episode generator for the owner, a `/generate-episode` command that takes the length in minutes, two or more actors and a detailed Italian or English topic, and writes a script file for the app; the host is the first actor named, and each actor is read from its `*.actor.md` file in `podcast_secret_files/` (REQ-149, REQ-150, REQ-151).
- Business scope: the actors search the web on the topic in the way their personality suggests, speak one sentence per turn through the documenter, and the episode ends at about 130 words per minute with a closing moderated by the host; the script is saved in `podcast_secret_files/episodes/` in the script guide format, with the discussion record beside it (REQ-152 to REQ-155).
- Business scope: actor files, the discussion record and the episode stay in the git-ignored folder and are sent only to the model calls and web searches of the episode (REQ-156); the details are in `docs/business-episodes.md`.
- Architecture: the episode generator design in `docs/architecture-episodes.md` (command, actor definitions, helper script, record format, length stages, tests, privacy) and its security note in `docs/architecture-security.md`.

### Workflow
- The `/generate-episode` command (`.claude/commands/generate-episode.md`), its actor agent `episode-actor` (`.claude/agents/episode-actor.md`) and the helper `scripts/episode.sh` are added; they are an owner's tool outside the app, skipped by the clone manifest, and the desktop program is unchanged in 0.7.0.

## 0.6.1 — 2026-12-17 23:40 +0000

### Added
- Business scope: a table of contents in the README and a script guide linked from Usage; an emotion tag in square brackets for a turn in the script, with an example prompt for a text-generation tool to write scripts; a trained voice folder that is portable outside the app and readable only by the owner; a training material guide explaining each training step (REQ-141 to REQ-148).
- Code: a turn may carry one of the eleven emotion tags (`[neutral]` to `[laughing]`, or `emotion="..."` in XML); a tagged turn is rendered in its style for an actor with a trained voice, and an untagged turn as before (REQ-143, REQ-144). For a voice described in words, with no trained model, a tag does not yet change the audio, because that voice is rendered as a copy of its preview clip (known limitation, roadmap).
- Code: a trained voice keeps one reference clip per language and emotional style (`references/<lang>/<style>.wav`, `references.json`), picked from the usable takes of 3 to 10 seconds closest to 6 seconds; its folder gets `how-to-load.txt`, owner-only modes (folder 0700, files 0600) and a SHA-256 per file in `voice.json` (REQ-146, REQ-147).
- Code: the README gets a table of contents and a link to the script guide from Usage; `docs/script-guide.md` and `docs/training-guide.md` are written, and tests read their examples and chapters (REQ-141, REQ-142, REQ-148).
- Architecture: the voice folder design (self-contained, `voice.json` with SHA-256 per file, owner-only modes, no encryption yet) and per-style reference clips that make emotion tags, in a new `docs/architecture-voice-folder.md`.

### Changed
- Business scope: changing the text format rewrites the text automatically into the new format, keeping the same turns and marks (REQ-134).

## 0.6.0 — 2026-12-11 23:45 +0000

### Added
- Every training take (recorded or imported) is cleaned with filters only, with no machine-learning model: rumble removed, steady hiss and hum reduced, silence trimmed at both ends, and the level set so that the peak falls between -3 and -1 dBFS. The cleaned copy is used for training; the take as recorded is kept beside it (REQ-135, REQ-136).
- A Settings switch turns the take cleaning on or off (default: on) (REQ-136).
- Silent takes are rejected; clipped or too-quiet takes are marked in the recording step with their reason and are still used (REQ-137).
- The offers of the providers with a key are searched in the background when Train a voice model is clicked, and the lists refresh on every Send to a provider (REQ-138, REQ-139).

### Changed
- The provider choice lists only the four providers with a coded integration (Vast.ai, GPU.ai, Packet.ai, RunPod) whose key is set; the training step becomes "Send to a provider" (REQ-140).
- Each provider shows its own error when its offer search fails; the offers of the other providers stay listed (REQ-140).
- A provider that answers "too many requests" is waited for up to 30 s, then its search fails with its own error (REQ-139).
- An offer list is reused without a new search only for the same filter and when it is under 10 minutes old (REQ-139).
- Architecture (ADR-075 to ADR-079): take cleaning with filters only in `audio::clean` (streaming, bounded memory), the offer board in `app/offers.rs` with per-provider limits, the quote on the shown offer, and `realfft` 3.5.1 as a direct dependency (no new crate).

## 0.5.0 — 2026-12-11 22:27 +0000

### Added
- Training data saved per voice in a `training-data/<voice name>/` folder as each take is recorded, and training can be resumed after the app was closed (REQ-121, REQ-122).
- Redesigned Recording step: one sentence at a time with a completion bar per language, a style row, a sentence panel, a level meter and a histogram (REQ-020, REQ-124 to REQ-126); a collapsed "Record externally" section (REQ-127).
- Voices can be renamed and deleted; a deleted voice keeps its takes, listed as "takes without a voice" until you delete them with a confirmation (REQ-121, REQ-122).
- Clearer "Send to a provider" form with provider dropdowns and the best defaults; Check costs shows the cost and the forecast time (REQ-128 to REQ-132).
- Save text in the editor, and the text is rewritten automatically when the format changes (REQ-133, REQ-134).

### Changed
- The microphone list shows only input devices (REQ-123).
- Training and cloud options (GPU model, memory, disk, price, run time) are dropdowns (REQ-095).
- Encode episode on a provider shows the rental settings.
- The markdown script covers Italian and English, with one `#` heading per emotional style (REQ-117).
- Voice names follow the actor-name rules; existing voice names are migrated. Takes move once from `recordings/<id>/` to `training-data/<voice name>/` at the first 0.5.0 start, so back up the data folder before that start.
- Architecture (ADR-068 to ADR-074): the Choice model for provider options, the Check costs forecast, the training-data folder and the speed setting as `training_speed` with `gpu` and `hours_per_epoch`.

### Fixed
- Batch size and checkpoint counts are sent to the training provider as whole numbers.

### Removed
- The script-as-document section is removed from the recording step.

## 0.4.0 — 2026-12-11 18:09 +0000

### Added
- Business (0.4.0 scope): the recording script shown as one markdown document with a `#` heading per emotional style, opened with a button in a markdown application (REQ-117 to REQ-119); a git-ignored comparison of the GPU providers (REQ-116).
- GPU.ai, Packet.ai and RunPod as cloud providers beside Vast.ai, under the same cost-safety rules: selectable offers, costs shown before renting, destruction as soon as the result is downloaded, catch-up after a restart, keys kept secret (REQ-108 to REQ-115). Not verified on the live services; Packet.ai needs the owner's risk confirmation at each rental.
- Linux desktop entry (`voice-podcast.desktop`), a macOS application bundle and a Windows shortcut zip, built by CI (unsigned, not tested).

### Changed
- Business: the user interface is a native Rust window instead of a web page, with every function kept (REQ-001, REQ-107).
- Architecture: the 0.4.0 design in `docs/architecture.md` and its sub-documents `docs/architecture-ui.md` (native window, markdown script) and `docs/architecture-providers.md` (one deadline per rental, one-off access keys, confirmation before each rental); the provider comparison in the git-ignored `docs/provider-comparison.md`.
- Code: the window (`src/ui*`) replaces the web layer; the providers (`src/providers*`) and the markdown script (`src/recording/script_doc.rs`) are new; `docs/code.md`, `docs/code-modules.md` and `ai-docs/code.md` rewritten.
- Licences: `deny.toml` allows OFL-1.1 and Ubuntu-font-1.0 for the fonts built into the window library.

### Removed
- The local web server, its page, its API and its tests; the app opens no port and no browser. The `axum` and `tokio` crates remain dev-dependencies, for the fake Vast.ai server.

### Workflow
- `scripts/docs-check.sh` skips git-ignored sub-documents; the clone-workflow template and the history in `docs/workflow.md` were updated.

## 0.3.0 — 2026-12-11 16:30 +0000

### Added
- Business (0.3.0 scope, built): the 0.3.0 scope in `docs/business.md`, `docs/business-editor.md`, `docs/business-voices.md` and `docs/business-cloud.md`: overlapping turns and interruptions in the three text formats (REQ-096 to REQ-098); recordings made outside the app imported as training clips and matched to script sentences (REQ-099 to REQ-101); no long-living storage: training results and cloud renders stay on the rented machine until the laptop downloads them and their SHA-256 checks pass, then the machine is destroyed at once; a download window asked per job (preset 3 hours) destroys the machine when it ends, if the laptop is off or the app closed (REQ-102 to REQ-106).
- Code: overlapping turns and interruptions in the plain, YAML and XML readers (`[overlap]` and `[interrupt]` marks, `overlap="yes"` and `interrupt="yes"` in XML) placed on a timeline (`src/audio/timeline.rs`, `src/audio/cut.rs`); recordings made outside the app imported as WAV or MP3 training clips (`src/imports.rs`); a download window per rented job (1 to 24 hours, default 3) and the machine destroyed right after a verified download; the Linux keyring and sleep-blocking libraries; `deny.toml` and `cargo deny check` in CI.

### Changed
- Business (0.3.0 scope, built): REQ-012, REQ-015, REQ-039, REQ-081, REQ-090 and REQ-092 changed for the storage rule and the catch-up of the new steps; the 0.2.0 behaviour is replaced.
- Architecture (0.3.0 design, built): the 0.3.0 design in `docs/architecture.md` and `docs/architecture-cloud-storage.md`: no Vast.ai volume or bucket, results downloaded and checked on the laptop, the rented machine destroyed at once or when its download window ends; the Linux keyring and sleep-inhibit libraries in `docs/architecture-dependencies.md`, the security rules in `docs/architecture-security.md`.
- Code: a finished rented machine waits the full chosen download window (1 to 24 hours) even past the maximum run time; the default spending limit is 6 USD; an existing speech installation must be reinstalled from Settings before importing audio. Accepted deviations: overlap lowers the earlier voice only while both voices are heard; long imported files are cut at their longest pauses; at start-up a machine whose results are already downloaded is destroyed without asking; sleep blocking does not run on macOS (caffeinate) or Windows (PowerShell).

### Fixed
- Documentation: the README gained the build badge and its poem; "planned" wording about built 0.2.0 features corrected in the architecture overview, the changelog and the roadmap.

### Workflow
- The workflow-cloning check passes again (`.claude/skills/clone-workflow/check.sh`); agents are denied reading the stored Vast.ai key and the system keyring (`.claude/settings.json`); the repository address is filled in (`AGENTS.md`).

## 0.2.0 — 2026-12-11 14:59 +0000

### Added
- Code: the 0.2.0 program: the emotional recording script (`src/recording/styles.json`) with each take written to disk as it is recorded (`take_file.rs`, at most 60 s per take, no limit on the total); training readiness per style and language (`readiness.rs`), the training questions and quote (`training/choices.rs`), the rented-machine record and catch-up after the app is closed (`rental/record.rs`), the resumable transfer (`transfer.rs`), the instance routes (`app/instances.rs`, replacing `/leftovers`) and the Vast.ai key kept off the project, refused inside a git project; a rented machine whose finished result cannot be downloaded is kept, and billed, until the owner retries or destroys it (at most to the run-time limit) instead of being destroyed on error; a Rust test scans the sources for secrets (`tests/secret_scan.rs`); the test profile is optimised, and `rust-version` is 1.100.

### Changed
- Business (0.2.0 scope, built): the 0.2.0 scope in `docs/business.md`, `docs/business-voices.md` and `docs/business-cloud.md`: an emotional recording script with takes written to disk and no recording length limit (REQ-085 to REQ-089, REQ-023); training questions before each rental, offers with GPU, memory, disk and price, catch-up after the app is closed and idle machines flagged (REQ-090 to REQ-092, REQ-014, REQ-027); the Vast.ai key kept off the project (REQ-093); the cost read from Vast.ai (REQ-094); selectable cloud rendering options (REQ-095, REQ-084 changed).
- Architecture (0.2.0 design, built): the 0.2.0 design in `docs/architecture.md` and its sub-documents: the Vast.ai key kept in the system keyring or in a `0600` file in the data folder, with `--data-dir` and a refusal to write it inside a project (REQ-093); offers, training questions, catch-up after the app is closed and the cost read from Vast.ai as cloud components; the 0.2.0 quality targets, security notes and dependency list; the live checks the owner must approve before the first rental.

## 0.1.0 — 2026-12-11 13:15 +0000

### Added
- Business: product purpose, owner and users, problems solved, requirements REQ-001 to REQ-084, key decisions, scope and delivery phases of the first version, in `docs/business.md` with its sub-documents on voices, cloud use and the editor.
- Architecture: technical overview, components and data flow, security model, quality targets and test strategy, and dependency list with rejected options, in `docs/architecture.md` with its sub-documents.
- Code: the first Rust program (edition 2024, Rust 1.95 or newer): a local web server on 127.0.0.1 with its page, the editor, voice recording and training, cloud rentals with cost limits, local rendering, saved episodes and voices, and the Python speech scripts embedded in the executable; the build workflow in `.github/workflows/build.yml`; the code documents in `docs/code.md` and `docs/code-modules.md`.
