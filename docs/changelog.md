# Changelog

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
