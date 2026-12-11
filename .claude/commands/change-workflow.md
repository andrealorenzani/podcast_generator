---
description: Change the agentic workflow (agents, commands, rules, guardrails, skills, hooks) and update docs/workflow.md
argument-hint: <the change to the workflow>
---

# /change-workflow

Requested change:

<change>
$ARGUMENTS
</change>

If the change text is empty, ask the user for it and stop.

## Rules
- Do the work yourself: do **NOT** call any project agent (`product-manager`, `architect`, `principal-engineer`, `documenter`), except the `principal-engineer` for the final gate (step 8).
- You may consult the advisor (a second opinion from a stronger model / the advisor tool, if available) when the change is risky or ambiguous — e.g. it alters ownership, the rule that the documenter always runs, or the order of `/add-feature`.
- `docs/workflow.md` is the source of truth: read it first, and update it last.

## Steps
1. Read `docs/workflow.md`, `AGENTS.md` and the files in `.claude/` touched by the change.
2. If the change conflicts with an existing rule or is ambiguous in a way that changes the result, ask the user (AskUserQuestion) before editing.
3. Apply the change. Where things live:
   - agents: `.claude/agents/<name>.md` (frontmatter: name, description, tools, model, color)
   - commands: `.claude/commands/<name>.md`
   - skills: `.claude/skills/<name>/SKILL.md`
   - rules and guardrails: `AGENTS.md` (`CLAUDE.md` is a symlink, never edit it); enforceable guardrails may also become hooks/permissions in `.claude/settings.json`
   - a new agent also needs its `ai-docs/<file>.md` (private notes) and, if it has one, its `docs/<file>.md`.
4. Keep everything consistent: the agent table in `AGENTS.md`, the command list, and references in other commands/agents.
5. Update `docs/workflow.md`: the relevant section (**Cloning the workflow** if the clone changes) and the **Workflow history** (date + one line).
6. **Keep the clone generic** (every workflow change, and whenever a file is added, renamed or removed under `.claude/`, `scripts/` or `.github/`): list new files in `.claude/skills/clone-workflow/manifest.txt` (`copy` only if generic, otherwise `template` with its generic version under `templates/`, or `skip`); for every changed templated file carry the generic part of the change into its template, then `.claude/skills/clone-workflow/check.sh --ack <file>`; if `/clone-workflow` itself must behave differently, update its `SKILL.md` and `clone.sh`. `.claude/skills/clone-workflow/check.sh` must pass.
7. Bump the version everywhere with `scripts/version.sh set <version>` (the user's version if named, otherwise `scripts/version.sh next-patch`), and add an entry at the top of `docs/changelog.md` with header `## <version> — <date '+%Y-%m-%d %H:%M %z'>` and `Workflow` bullets, since the documenter is not called here. If the change touches what the README shows, update it following the README rules in `AGENTS.md` (no AI/workflow references, versions not dates, leave the coverage badges for step 8 — you never run tests —, keep the poem unless the version is a major one `X.0.0`). If the change postpones something or reveals future work, add it to `docs/roadmap.md` yourself (Roadmap rules in `.claude/agents/documenter.md`). Never touch `releases/`.
8. **Final gate**, after every file is written: call the `principal-engineer` in **VERIFY** mode (model: `opus` if the session model is Opus, otherwise `sonnet`). It runs the whole quality suite, fixes code and reruns until one unfiltered run passes. A failure caused by a document or workflow file, you fix, then call VERIFY again. Never accept a skipped or filtered test; if it cannot pass, do not commit and tell the user. Then write the coverage badges with the numbers it reported and change nothing else.
9. Commit with one human-readable line, no prefixes or body, plus the `Co-Authored-By:` trailer as the only other line. Push only if the user asks.
10. Report to the user what changed, file by file, and the result of the final gate.
