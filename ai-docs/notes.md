# Documentation notes (Documenter, AI only)

## Index of managed docs
- README.md — created at 0.1.0 (code part); badges (build badge added at 0.3.0), what it is, installation, usage, latest changes, known limitations, documentation links, licence, poem (written at 0.3.0 on the owner's request; the POEM step rewrites it when 1.0.0 opens)
  - § What it is L15-24, § Installation L26-39, § Usage L40-57, § Latest changes L58-65, § Known limitations L66-77, § Documentation L79-84, § Licence L86-88, § Poem L90-end (ranges refreshed at the 0.3.0 code part)
- docs/changelog.md — L1-33: § 0.3.0 L3-18 (Added L5-7, Changed L9-13, Fixed L14-15, Workflow L17-18), § 0.2.0 L20-27 (Added L22-23, Changed L25-27), § 0.1.0 L29-33 (Added L31-33)
- docs/roadmap.md — L1-66: § Features L5-18, § Performance L19-26, § Quality L27-52, § Workflow L53-59, § Licence L60-62, § Not planned L64-66 (line ranges approximate, refresh at the next pass)
- docs/workflow.md — not managed here yet (read on `.claude/` changes only)

Docs of other owners changed by the Documenter (accepted deviations of 0.1.0, no line count change):
- docs/architecture-quality.md § MSRV — minimum Rust 1.95 instead of 1.89.
- docs/architecture-dependencies.md § Rust crates — `tar` row mentions `flate2` (gzip, added in 0.1.0); § Models and assets — vendored training script `sft_12hz.py` modified.
- docs/architecture-components.md § Components — `recording` row: takes held in memory (max 60 s), written at stop.
- docs/architecture-security.md (0.2.0) — removed a forbidden agent reference from the key-storage list (line text reworded, no line count change).
  The architect should refresh nothing in its index for these (line counts unchanged).

## Release hand-off: known limitations
None yet (no release). The README section `## Known limitations` (0.1.0) is the draft for it.

## Development log
- 0.3.0 business part (2026-12-11): version set to 0.3.0 (consistent); changelog 0.3.0 entry created (Added: 0.3.0 scope planned, Changed: REQ-012/015/039/081/090/092, Fixed: README badge and poem, planned wording); roadmap: overlap item now planned for 0.3.0, stale-wording item removed (delivered), gained overlap cut-point marks, owner acceptance after 0.3.0, Vast.ai storage check, three unmaintained libraries; README gained the build badge (workflow build.yml) and the poem (owner's explicit request, outside the POEM step); architecture.md 0.2.0 "planned" wording corrected to built; 0.2.0 changelog and 0.1.0 "(planned)" wording corrected; README Latest changes unchanged (0.3.0 not built); docs-check ok. Coverage badge left to the command.
- 0.2.0 code part (2026-12-11): version consistent (0.2.0); changelog 0.2.0 Added bullet (code); README Latest changes gained 0.2.0 and two known limits (60 s take, kept machine after a failed download); roadmap: removed the catch-up state item (delivered), takes-in-memory item replaced by the take length cap, added the cloud estimate, download-crash, browser-check, git home folder and stale-wording items; architecture docs corrected for the kept-machine rule, per-language takes folder, catch-up of cloud renders, advanced questions and optional trial run, the instance routes; README Rust version 1.100 (Cargo rust-version). Badge coverage left to the command.
- 0.2.0 architecture part (2026-12-11): version already 0.2.0 (consistent); changelog 0.2.0 Changed bullet added (architecture); roadmap gained the per-line emotion tag (Features), the estimate constants (Performance), the Vast.ai live checks (Quality), the development tooling access to the key (Workflow); skipped the closed-app loss item (already in Quality); docs-check fixed one forbidden term in docs/architecture-security.md; README not changed (no user-facing change).
- 0.2.0 business part (2026-12-11): version set to 0.2.0 (consistent); changelog 0.2.0 entry created (Changed: planned business scope); roadmap gained 0.2.0 items (training presets, catch-up state, offer fields and cost, closed-app loss risk, owner acceptance, cost of long jobs); README not changed (nothing user-facing delivered); PM's ai-docs/business.md index ranges differ from scripts/doc-index.sh output (reported to the PM, not edited).
- 0.1.0 business part (2026-12-11): changelog entry created, roadmap filled with the business known limitations and the Product Manager's future work; version not applied.
- 0.1.0 architecture part (2026-12-11): changelog bullet added; roadmap gained a Workflow item, the Vast.ai live-check list and the upstream-facts item; version not applied.
- 0.1.0 code part (2026-12-11): version already 0.1.0 (set by the Principal Engineer); changelog code bullet added; README written (stub replaced); roadmap gained the code future work; architecture docs updated for the accepted deviations (Rust 1.95, flate2, takes in memory, vendored script).
- 0.1.0 close part (2026-12-11): version check consistent (0.1.0, no change); README checked against Cargo.toml and left as is; docs-check: only the poem failure remains.
- 0.2.0 close part (2026-12-11): version check consistent (0.2.0, no change); README badges (version, Rust 1.100, dependency versions) checked against Cargo.toml and Cargo.lock; Latest changes (0.2.0, 0.1.0) and Known limitations checked against the 0.2.0 changelog and REQ-012; docs-check: only the poem failure remains; README unchanged otherwise; coverage badge left to the command.

## Consistency checks
- scripts/docs-check.sh: only failure is the README poem (`### Ode to the creator` missing); the poem is written only at the POEM step (rule 5), so it stays missing until the next major version is opened. Decision for the command: either keep it or let the check skip the poem before the first release.
- scripts/version.sh check: consistent 0.2.0.
- Checked at 0.2.0 code part: no document still says takes are held in memory (the 0.1.0 deviation is closed by the take file; the roadmap item was replaced by the take length cap).
- docs/architecture-quality.md § MSRV: now 1.100 expected for 0.2.0 (matches Cargo.toml rust-version).
- business REQ ids: unique across docs/business*.md.
- README: the GitHub Actions build badge is missing: the repository has no git remote in `.git/config`, so the `owner/repo` slug is unknown (`{{REPO_SLUG}}` in AGENTS.md is still a placeholder). Add the badge once the slug is known.

## Open items
- Wording: 18 lines in docs/*.md still say "planned" (e.g. docs/business-voices.md "Planned 0.2.0"), though the 0.2.0 scope is built; the owners reword them at the next pass (not done at the 0.2.0 close).
- README: build badge and poem added at 0.3.0 (owner's request); the poem is rewritten only at the POEM step.
- 0.3.0: built at the code part; the README "Known limitations" overlap wording was updated. Live checks for 0.3.0 are in the roadmap (Quality).
- Workflow decision for the owner (via /change-workflow): deny the development tooling reading the keyring file and the data folder's `vast.key` (roadmap Workflow item).
- Architecture 0.2.0 check items for the owner (roadmap Quality): billing endpoint, offer units, SSH port fields, on-instance timer, secret-scan key format.
- `ai-docs/architecture-plan-0.1.0.md` (architect's file) still names `voice_cloned_podcast_plan.md` as its source; the architect must drop the reference (no document in `docs/` or `README.md` depends on it).
- Roadmap: `.github/workflows/build.yml` hash in the workflow clone manifest may be stale (listed in the roadmap Workflow section).
- Changelog 0.1.0 business and architecture bullets still say "(planned)"; the code bullet describes the program as delivered. Review at the release step.

- 0.3.0 architecture part (Documenter): changelog and roadmap aligned with the no-storage decision; download window future work added; docs/architecture-cloud-storage.md rename left open (linked from the architect index).
- 0.3.0 code part (Documenter, 2026-12-11): version consistent (0.3.0); changelog 0.3.0 gained Code (Added, Changed) and Workflow bullets, and the business and architecture "planned" wording became "built"; roadmap: removed the overlap, overlap cut-point, unmaintained-libraries, clone-manifest and tooling-key items (delivered or closed), CI item now lists the new packages and cargo deny, cost default 6 USD, added live checks for 0.3.0, the download cut item and the download-window document rename; README: download-window wording in What it is, libdbus-1-dev in the Linux build line, Usage (reinstall before import, 6 USD default, import, overlap marks), Latest changes gained 0.3.0, Known limitations rewritten for the 0.3.0 behaviour (download window, start-up destruction, overlap, import, sleep blocking); docs-check ok; coverage badge left to the command. Not changed: docs/architecture-cloud-storage.md (rename is a roadmap item).
- 0.3.0 close part (Documenter, 2026-12-11): version consistent (0.3.0); changelog 0.3.0 entry checked; roadmap: overlap cut-point item restored (marks built, cut position postponed, D42); architecture.md status and architecture-quality.md 0.3.0 'planned' wording became 'built'; README Latest changes checked (0.3.0 listed), Known limitations checked; docs-check ok; coverage badge left to the command.
