---
description: Add a new feature through the agent pipeline (product-manager -> architect -> principal-engineer, the documenter after each part)
argument-hint: <feature description>
---

# /add-feature

Feature requested by the user:

<feature>
$ARGUMENTS
</feature>

If the feature text is empty, ask the user for it and stop.

You are the orchestrator: you call the agents in order and relay **only** three things: the user's questions and answers, file paths, and short counts (coverage, implemented REQ ids, names of failing tests). You never copy an agent's plan or report into another agent's prompt: agents read each other's work from the notes and docs. Keep your own text short.

## Phase 0 — Target version
If the user named a version (e.g. "for 0.3.0"), that is the **target version**. Otherwise it is `scripts/version.sh next-patch`. Pass it to every documenter call.

## Phase 1 — Business (`product-manager`)
1. Call `product-manager` in **PLAN** mode with the feature text.
2. If its `## Questions` is not `none`: ask them with AskUserQuestion (its options; up to 4 per call), then call `product-manager` in **REFINE** mode with the answers.
3. Call `documenter` with the target version, part `business`, and the PM's short return.

## Phase 2 — Architecture (`architect`)
1. Call `architect` in **PLAN** mode with the feature text and the path of the business plan (`ai-docs/business.md`, `docs/business*.md`).
2. If its `## Questions` is not `none`: ask them with AskUserQuestion, then call `architect` in **REFINE** mode with the answers.
3. Call `documenter` with the target version, part `architecture`, and the architect's short return.

## Phase 3 — Implementation (`principal-engineer`)
1. Call `principal-engineer` (implement mode; the model is chosen by the session's selected model: `opus` if it is Opus, otherwise `sonnet` (the default, also when Fable, Haiku or anything else is selected). Pass it in the Agent call's `model` parameter; the agent file defaults to `sonnet`) with the paths of the plans (`docs/business*.md` requirements, `ai-docs/architecture.md`). It implements, runs only the specific tests of what it changes (not the whole suite, which comes at the end), and updates its notes and docs.
2. If its `## Deviations` is not `none`, or a specific test did not pass, tell the user and ask whether to continue or fix first.
3. Call `product-manager` in **STATUS** mode with the implemented `REQ-NNN` ids from the Principal Engineer's result.
4. Call `documenter` with the target version, part `code`, and the `## Future work` items of all agents so far (business, architecture, code), which go to the roadmap.

## Phase 4 — Close (`documenter`)
Call `documenter` with the target version and part `close`. It checks the README (latest changes), the docs consistency and the version.

## Final gate (`principal-engineer`)
Only now, with every document written, call the `principal-engineer` in **VERIFY** mode (same model choice as Phase 3): the whole quality suite, fixed and rerun until one unfiltered run passes (`AGENTS.md`, tests rule).
- If it reports a failure caused by a document it does not own, call that document's owner (usually `documenter`) with the file and the failing test, then call VERIFY again.
- If its fixes change what users see, call `documenter` for the affected docs, then call VERIFY again.
- Never accept a run with a skipped or filtered test. If it cannot pass, do not commit: report to the user.
After the passing run, write the coverage badges with the numbers it reported (`scripts/coverage.sh --badge <rust>`, `--java-badge <java>`). Change nothing else.

## Commit
Run no tests yourself. Run only the static checks `scripts/version.sh check && scripts/release-guard.sh`, then `git add -A` and commit with **one human-readable line** describing the feature for a human (no prefixes, no body, no mention of agents/AI in that line) plus the `Co-Authored-By:` trailer as the only other line. Do not push unless the user asks.

## Finish
Report to the user in a few lines: target version, what was built, files changed, test results with line and feature coverage as reported by the Principal Engineer, decisions taken with defaults, open points, and what went into the roadmap.
