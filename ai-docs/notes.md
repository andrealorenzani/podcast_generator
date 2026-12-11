# Documentation notes (Documenter, AI only)

## Index of managed docs
- README.md — created at 0.1.0 (code part); badges, what it is, installation, usage, latest changes, known limitations, documentation links, licence; poem: none yet (first poem at the POEM step, when 1.0.0 opens)
  - § What it is L14-23, § Installation L25-38, § Usage L39-50, § Latest changes L51-56, § Known limitations L57-64, § Documentation L65-71, § Licence L72-74
- docs/changelog.md — L1-8: § 0.1.0 L3-8 (Added L5-8)
- docs/roadmap.md — L1-49: § Features L5-15, § Performance L16-21, § Quality L22-36, § Workflow L37-42, § Licence L43-46, § Not planned L47-49
- docs/workflow.md — not managed here yet (read on `.claude/` changes only)

Docs of other owners changed by the Documenter (accepted deviations of 0.1.0, no line count change):
- docs/architecture-quality.md § MSRV — minimum Rust 1.95 instead of 1.89.
- docs/architecture-dependencies.md § Rust crates — `tar` row mentions `flate2` (gzip, added in 0.1.0); § Models and assets — vendored training script `sft_12hz.py` modified.
- docs/architecture-components.md § Components — `recording` row: takes held in memory (max 60 s), written at stop.
  The architect should refresh nothing in its index for these (line counts unchanged).

## Release hand-off: known limitations
None yet (no release). The README section `## Known limitations` (0.1.0) is the draft for it.

## Development log
- 0.1.0 business part (2026-12-11): changelog entry created, roadmap filled with the business known limitations and the Product Manager's future work; version not applied.
- 0.1.0 architecture part (2026-12-11): changelog bullet added; roadmap gained a Workflow item, the Vast.ai live-check list and the upstream-facts item; version not applied.
- 0.1.0 code part (2026-12-11): version already 0.1.0 (set by the Principal Engineer); changelog code bullet added; README written (stub replaced); roadmap gained the code future work (disk space gate, first real runs, browser test, audio list, preview language, takes in memory, vendored script, credit endpoint, owner acceptance, Windows/macOS CI builds, workflow clone manifest, more languages, recording repeats); architecture docs updated for the accepted deviations (Rust 1.95, flate2, takes in memory, vendored script).
- 0.1.0 close part (2026-12-11): version check consistent (0.1.0, no change); no new changelog bullet; README checked against Cargo.toml (rust-version 1.95, dependency badges, CLI flags) and left as is; no doc links to voice_cloned_podcast_plan.md (only the architect's ai-docs/architecture-plan-0.1.0.md does, reported); docs-check: only the poem failure remains.

## Consistency checks
- scripts/docs-check.sh: only failure is the README poem (`### Ode to the creator` missing); the poem is written only at the POEM step (rule 5), so it stays missing until the next major version is opened. Decision for the command: either keep it or let the check skip the poem before the first release.
- scripts/version.sh check: consistent 0.1.0.
- business REQ ids: unique across docs/business*.md.
- README: the GitHub Actions build badge is missing: the repository has no git remote in `.git/config`, so the `owner/repo` slug is unknown (`{{REPO_SLUG}}` in AGENTS.md is still a placeholder). Add the badge once the slug is known.

## Open items
- README: add the GitHub Actions build badge (needs the repository slug); add the poem at the first POEM step.
- docs/architecture.md and the architect's ai-docs index are unchanged by this development.
- `ai-docs/architecture-plan-0.1.0.md` (architect's file, line 3) still names `voice_cloned_podcast_plan.md` as its source; that file is deleted after this commit, so the architect must drop the reference (no document in `docs/` or `README.md` depends on it).
- Roadmap: `.github/workflows/build.yml` hash in the workflow clone manifest may be stale (listed in the roadmap Workflow section).
- Changelog 0.1.0 business and architecture bullets still say "(planned)"; the code bullet describes the program as delivered. Review at the release step.
