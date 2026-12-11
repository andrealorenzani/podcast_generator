# Changelog

## 0.1.0 — 2026-12-11 13:15 +0000

### Added
- Business: product purpose, owner and users, problems solved, requirements REQ-001 to REQ-084 (planned), key decisions, scope and delivery phases of the first version, in `docs/business.md` with its sub-documents on voices, cloud use and the editor.
- Architecture: technical overview, components and data flow, security model, quality targets and test strategy, and dependency list with rejected options (planned), in `docs/architecture.md` with its sub-documents.
- Code: the first Rust program (edition 2024, Rust 1.95 or newer): a local web server on 127.0.0.1 with its page, the editor, voice recording and training, cloud rentals with cost limits, local rendering, saved episodes and voices, and the Python speech scripts embedded in the executable; the build workflow in `.github/workflows/build.yml`; the code documents in `docs/code.md` and `docs/code-modules.md`.
