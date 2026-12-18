# Architecture plan 0.6.1 (AI-only, owner: architect)

Decisions: ADR-080..084 in `ai-docs/architecture.md`. Human design: `docs/architecture-voice-folder.md`.

## Components touched
- `text`: tag parse in the three formats; `Turn.emotion`; the rewrite (REQ-134) keeps the tag.
- `generation`: `Line.emotion`; clip key suffix `-<style>` for tagged lines only.
- `voices`: reference selection from cleaned takes at install; `references/`, `references.json`, `how-to-load.txt`; `files` list with SHA-256 for all; modes; export and import use the list.
- `store`: `set_mode` (exists) applied to the voice folder tree; Unix only.
- `engine` / worker (`src/python/speech.py`): per line, the reference pair (clip path and transcript) or, for description actors, the instruction with the style word.
- `cloud_render`: the manifest carries the line's emotion and the upload includes the references (already part of the voice folder).
- `ui`: no new screen; the editor shows the tag error through the existing REQ-043 path.
- Docs (Documenter): `docs/script-guide.md`, `docs/training-guide.md`, README table of contents and Usage link.

No new crate, no new Python package, no network use.

## Ordered steps for the Principal Engineer
1. `text`: parse `[<style>]` (start of turn, after the colon, after overlap or interruption marks; XML `emotion` attribute); unknown = Error. Tests: `covers: REQ-143` (every format, case, after `[overlap]`/`[interrupt]`, unknown tag error); `covers: REQ-134` (rewrite keeps tags).
2. `generation`: `Line.emotion`; key suffix only when tagged. Test: untagged keys identical to 0.6.0 (`covers: REQ-144`).
3. `voices`: at install, choose clips per style and language (3 to 10 s, closest to 6 s, cleaned copy, transcript present); write `references/<lang>/<style>.wav`, `references.json`, `how-to-load.txt`; list all files with SHA-256 in `voice.json`. Tests: choice rule with fixed durations (`covers: REQ-144`); missing pair falls back and is counted; `how-to-load.txt` has base model, revision, speaker, runtime versions (`covers: REQ-146`).
4. `voices` and `store`: modes 0700 folder, 0600 files after install and import; a failed mode step removes the staged folder and keeps the earlier voice. Test on Unix (`covers: REQ-147`); skipped on Windows with a comment.
5. Export and import: tar built from `voice.json` `files` only; import refuses a file not in the list and checks the modes (`covers: REQ-146`).
6. Engine (`engine.rs`, `speech.py`): per line reference pair for voice-model actors; instruction `<description>, <style>` for description actors; render log counts fallbacks, no text. Tests with the fake engine in `testkit` (records the reference or instruction per line) (`covers: REQ-144`).
7. `cloud_render`: manifest lines carry the emotion; the upload includes the voice folder with the new files; no provider key or model outside the rental (REQ-039). Test with the fake provider (`covers: REQ-144`).
8. Documenter: `docs/script-guide.md` (REQ-142, REQ-145, with the example output in a fenced block marked `example`), `docs/training-guide.md` (REQ-148), README TOC (REQ-141) and Usage link (REQ-142).
9. Principal Engineer: test that parses the script guide's example block with the `text` parser with no error (`covers: REQ-145`).

## Quality targets
- Install adds at most 22 clip copies and one read of each take's header; target under 2 s on the owner's laptop (estimate, not measured).
- Voice folder size: about 25 MB more per voice (estimate). Recorded in the guide as an estimate.
- Feature coverage: REQ-143..148 each with a `// covers:` test (REQ-141, REQ-142 and REQ-145 guides: REQ-145 by the test in step 9).

## Risks and open points
- R30: audible effect of tags (listening only).
- ICL reference with a style clip may drift the voice: check by listening; fallback is the default reference for every style (owner decision).
- Voices made before 0.6.1 have no references: tagged lines use the default reference (future work: use training takes if they still exist).
- Encryption at rest: not in 0.6.1 (D88); future owner choice, see ADR-081.
- Qwen3-TTS reference behaviour with short clips: `[verify live, owner]`, not in tests.
