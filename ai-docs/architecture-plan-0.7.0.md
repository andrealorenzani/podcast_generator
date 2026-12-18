# Technical plan 0.7.0 (PLAN 2026-12-18): episode generator

Human design: docs/architecture-episodes.md. Business: docs/business-episodes.md (REQ-149..156, D93..D99). Owner's request: `/add-feature`, not `/change-workflow` (answer given). Decisions ADR-085..090 are in ai-docs/architecture.md.

## Facts checked
- Nothing in the Rust app changes; no module, no crate. `podcast_generator::text::parse(text, format, actors) -> Parsed` is public (`src/lib.rs` exports `text`); `Parsed.diagnostics` with `Severity::Error`; `has_errors()`.
- `.gitignore` already lists `podcast_secret_files/`. The folder holds `andrea.actor.md` and `simona.actor.md` (private; never in tests or fixtures).
- `tests/guides.rs` is the model for doc-reading tests (`read`, `// covers:`).
- Clone manifest (`.claude/skills/clone-workflow/manifest.txt`): the three new project files are `skip` (podcast-specific, the actor files are private). `docs/workflow.md` and `AGENTS.md` are `template` lines: their hash changes, so the template is reviewed and `check.sh --ack` runs.
- `.claude/settings.json`: deny rules unchanged; PreToolUse memory-guard only blocks builds and tests.

## Components (all outside src/)
- `.claude/commands/generate-episode.md`: command; `allowed-tools`: Agent, SendMessage, Read, Write, Bash(scripts/episode.sh:*). Main session = documenter loop.
- `.claude/agents/episode-actor.md`: frontmatter `model: haiku`, `tools: WebSearch, WebFetch`, color cyan (free colour, not used by another agent). No Read/Write/Edit/Bash.
- `scripts/episode.sh` subcommands: `inputs`, `actors`, `slug`, `append`, `status`, `words`, `script`, `check-script`, `check-privacy`. Exit 0 ok, 1 refusal (message names the input), 2 usage. `inputs` rules [TECHNICAL]: minutes = whole number 1..180 (sanity bound, owner may change); actors >= 2, distinct case-insensitively, each with `<Name>.actor.md` in the actors folder, name per script guide; topic >= 30 words. Language (IT or EN) is judged by the command, not the helper.
- `tests/episodes.rs` (`#![cfg(unix)]`), fixtures `tests/fixtures/episodes/` (`actors/Alice.actor.md`, `actors/Bob.actor.md` fake; `script-ok.txt`, `script-*-bad.txt`, `record-ok.md`).

## Decisions (ADR-085..090 in ai-docs/architecture.md)
- ADR-085 generator outside the app (tools, not src/); no new crate, no Python. Alt: Rust bin calling an LLM API (rejected: new client and key handling, D93).
- ADR-086 actors are resumable subagents: spawned once (Agent, `episode-actor`), continued with SendMessage on the same agent id until END; the documenter never re-spawns. Fallback if resume is not available: stop and tell the owner (no silent re-spawn). R-E1.
- ADR-087 message protocol: D->A `FLOOR n=<turn>`, `HEARD n=<turn> <speaker> -> <to> [<kind>]: <sentence>`, `WRAP n=<turn>`, `CLOSE`, `END`, `FACTS: <text>` (answer to an actor's SEARCH). A->D one line: `SPEAK to=<name|all>: [emotion] <sentence>`, `INTERRUPT: <sentence>`, `PASS`, `SEARCH: <query>`, `BRIEF: <text>` (<=150 words with sources, research only). A malformed reply is asked again once, then PASS.
- ADR-088 turn order and interrupts: host first; `to=<name>` gives the next floor to that actor; `to=all` gives it to the actor with fewest turns (ties by list order, host last); at most one interrupt granted per turn (host > addressee > others); an actor interrupts at most once in 4 turns; granted sentence becomes the next turn with `[interrupt]`. Sentence <= 60 words (helper refuses longer, documenter asks again).
- ADR-089 length: `words` = words of speak/interrupt/close sentences without bracket tags; target = minutes x 130; `status`: continue < 0.90 target, wrap >= 0.90, force-close >= 1.10. Output file: plain text, `<slug>.txt` (`slug` from the topic, lowercase ASCII, hyphens, <=60 chars, suffix -2, -3 on collision; never overwrite); record `<slug>.record.md`.
- ADR-090 tests: shell-driven Rust tests (cfg unix) for the helper; `text::parse` cross-checks the script rules; text tests for the command and actor files (rule phrases) are the accepted check for REQ-151..153; live run = owner acceptance (R35).

## Ordered steps for the Principal Engineer
1. `scripts/episode.sh` (chmod +x), subcommands as above; `usage` on bad args.
2. Fixtures under `tests/fixtures/episodes/` (fake names only).
3. `tests/episodes.rs` tests, each annotated: `inputs_refuse_missing_or_invalid_input` (REQ-149); `actors_come_only_from_the_actor_folder_and_the_first_is_host` (REQ-150); `actor_contexts_are_kept_by_resume_rules_in_command` (REQ-151, text); `search_queries_are_topic_terms_only_in_the_rules` (REQ-152, text); `append_accepts_one_sentence_per_turn_and_records_interrupts` (REQ-153); `status_wraps_at_90_and_forces_close_at_110_percent` (REQ-154); `script_is_written_with_the_guide_rules_and_passes_the_app_parser` (REQ-155: `text::parse` zero errors on script-ok.txt, errors on each bad fixture); `slug_summarises_topic_and_never_overwrites` (REQ-155); `private_folder_is_git_ignored_and_actor_files_are_not_in_repository` (REQ-156, reads .gitignore and checks no `*.actor.md` outside the fixtures is tracked).
4. Write `.claude/agents/episode-actor.md` and `.claude/commands/generate-episode.md`.
5. Documenter: docs/workflow.md (command, agent, helper; "development-environment tool, not in the app"), AGENTS.md scripts list (`episode.sh`), docs/business-episodes.md statuses only after tests pass.
6. Clone: manifest `skip` lines for the command, the agent and `scripts/episode.sh`; review `templates/docs/workflow.md` and `templates/AGENTS.md`; `check.sh --ack docs/workflow.md AGENTS.md` after the templates are reviewed; `check.sh` must pass.
7. Final gate (fmt, clippy, coverage 85, feature coverage 100%), then commit.

## NFR and targets
- No timing target. Helper steps are O(lines) and run in < 1 s on a 400-turn record [estimate].
- Cost: messages per episode = sentences x (actors - 1) + replies [estimate ~1,000 for 3 actors, 20 min]; counted in the record footer; not measured (R33).
- Context per actor: grows with the record; the documenter never re-reads the whole record (R32).

## Risks
- R-E1 resumable subagents (SendMessage on a spawned agent id) may not behave as assumed; verify live by the owner (dry run, 3 turns). Fallback is stop, not silent re-spawn.
- R-E2 cost of broadcasting every sentence to every actor; cap not in 0.7.0 (D97).
- R-E3 long episodes fill actor contexts (R32); cap after measurement.
- R-E4 a session crash loses the run (no resume, D99).
- R-E5 the main session runs the loop, so its model is the documenter's cost.
- R-E6 interrupt timing depends on reply order; the documenter is sequential, so the record order is the spoken order.
- R-E7 reply formats not followed by the model: one retry, then PASS.

## Future work
- Resume an unfinished episode (D99); cost and length caps (R32, R33); measured words-per-minute (D95); YAML/XML output (plain text in 0.7.0); fact checking (out of scope).
