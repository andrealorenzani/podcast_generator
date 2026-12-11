# Changelog

## 0.2.0 — 2026-12-11 14:59 +0000

### Added
- Code: the 0.2.0 program: the emotional recording script (`src/recording/styles.json`) with each take written to disk as it is recorded (`take_file.rs`, at most 60 s per take, no limit on the total); training readiness per style and language (`readiness.rs`), the training questions and quote (`training/choices.rs`), the rented-machine record and catch-up after the app is closed (`rental/record.rs`), the resumable transfer (`transfer.rs`), the instance routes (`app/instances.rs`, replacing `/leftovers`) and the Vast.ai key kept off the project, refused inside a git project; a rented machine whose finished result cannot be downloaded is kept, and billed, until the owner retries or destroys it (at most to the run-time limit) instead of being destroyed on error; a Rust test scans the sources for secrets (`tests/secret_scan.rs`); the test profile is optimised, and `rust-version` is 1.100.

### Changed
- Business (planned, not yet built): the 0.2.0 scope in `docs/business.md`, `docs/business-voices.md` and `docs/business-cloud.md`: an emotional recording script with takes written to disk and no recording length limit (REQ-085 to REQ-089, REQ-023); training questions before each rental, offers with GPU, memory, disk and price, catch-up after the app is closed and idle machines flagged (REQ-090 to REQ-092, REQ-014, REQ-027); the Vast.ai key kept off the project (REQ-093); the cost read from Vast.ai (REQ-094); selectable cloud rendering options (REQ-095, REQ-084 changed).
- Architecture (planned, not yet built): the 0.2.0 design in `docs/architecture.md` and its sub-documents: the Vast.ai key kept in the system keyring or in a `0600` file in the data folder, with `--data-dir` and a refusal to write it inside a project (REQ-093); offers, training questions, catch-up after the app is closed and the cost read from Vast.ai as cloud components; the 0.2.0 quality targets, security notes and dependency list; the live checks the owner must approve before the first rental.

## 0.1.0 — 2026-12-11 13:15 +0000

### Added
- Business: product purpose, owner and users, problems solved, requirements REQ-001 to REQ-084 (planned), key decisions, scope and delivery phases of the first version, in `docs/business.md` with its sub-documents on voices, cloud use and the editor.
- Architecture: technical overview, components and data flow, security model, quality targets and test strategy, and dependency list with rejected options (planned), in `docs/architecture.md` with its sub-documents.
- Code: the first Rust program (edition 2024, Rust 1.95 or newer): a local web server on 127.0.0.1 with its page, the editor, voice recording and training, cloud rentals with cost limits, local rendering, saved episodes and voices, and the Python speech scripts embedded in the executable; the build workflow in `.github/workflows/build.yml`; the code documents in `docs/code.md` and `docs/code-modules.md`.
