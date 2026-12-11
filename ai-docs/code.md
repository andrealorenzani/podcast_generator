# Code notes

## Index of docs/code*.md

- docs/code.md § Code — L1-7 (7 lines)
- docs/code.md § Build and run — L8-23 (16 lines)
- docs/code.md § Test — L24-38 (15 lines)
- docs/code.md § Conventions — L39-48 (10 lines)
- docs/code.md § Python and web files — L49-60 (12 lines)
- docs/code-modules.md § Code: modules and patterns — L1-2 (2 lines)
- docs/code-modules.md § Layers — L3-8 (6 lines)
- docs/code-modules.md § Modules — L9-31 (23 lines)
- docs/code-modules.md § Main patterns — L32-45 (14 lines)
- docs/code-modules.md § Requests — L46-49 (4 lines)

## Module map (src/)

- lib.rs (forbid unsafe), main.rs (calls launch::main). launch.rs: Options, real_parts, single_instance (File::try_lock on the lock file holding the URL), run(options, parts, open, stop).
- web.rs: bind/serve, guard (Host, Origin, x-session-token, headers), embedded assets (src/web/assets). web/api.rs: routes, ApiError (Invalid 400, NotFound 404, Refused/Cancelled 409, Cloud 502, else 500), `call`/`file` run on spawn_blocking.
- app.rs: Parts (all outside traits), App, overview, settings, actors, launcher, resume_job. app/episodes.rs: voices resolution (described voice designed once, reference pinned by sha256), preview, speed check, encode, lines, export. app/voices.rs: recording, choose/import/export. app/cloud.rs: quote/confirm, training, cloud render, leftovers.
- text/ (mod: parse, insert_turn, rename_in_text; plain, yaml (hand written), xml (quick-xml); normalize + numbers; split).
- audio.rs, audio/check.rs, audio/export.rs (EBU R128, mp3lame). engine.rs (JSON-lines worker). generation.rs (Manifest, content-keyed clips).
- recording.rs (+ device.rs cpal, scripts.rs + script-{it,en}.txt: openers x statements x closers).
- cost.rs, vast.rs, ssh.rs, rental.rs, training.rs, cloud_render.rs, voices.rs, models.rs (python/models.json), jobs.rs, python_env.rs, store.rs, secrets.rs, settings.rs, actors.rs, episode.rs, system.rs, error.rs.

## Patterns and why

- Domain code is synchronous (std threads, reqwest::blocking); async only in web. Calling blocking reqwest inside async panics: keep spawn_blocking.
- Every outside effect behind a trait so tests never spend money or need hardware.
- Destroy-and-confirm lives only in rental.rs; never create instances elsewhere.
- Instance label `voice-podcast-<job>` is how lost create answers and leftovers are found.

## Conventions

SPDX header; errors via error::{invalid, refused, failed}; messages tell the owner what to do; write_atomic for every file; ids are UUIDs (store::parse_id) before touching paths.

## Test strategy

- Unit tests in each module; big ones in sibling `tests.rs`. Flows: app/tests.rs; HTTP: web/tests.rs (real server); fakes: testkit.rs + testkit/cloud.rs (FakeCloud, FakeShells simulating the remote job, FakeVastServer).
- recorded_set uses 8 kHz clips to stay fast; 130 clips are needed to pass the 10 minute gate.
- The UI was checked by hand with a headless Chromium (playwright-core outside the repo); there is no automated browser test: web tests only assert on the served assets.
- Run: `scripts/limited.sh cargo test --lib <module>::`.

## Known debt

- Never run against real things: Qwen3-TTS (worker.py/speech.py), remote/*.py, pip install in the pinned image (requirements compiled for Python 3.11; the `sox` binary may be needed), live Vast.ai (credit endpoint, CONTAINER_API_KEY self-destroy timer, offer filter fields), a real sound card.
- Recorder keeps a take (max 60 s) in memory and writes it at stop.
- Windows: no speech installation (uv zip not unpacked), no desktop launcher; never compiled locally.
- Device list shows every ALSA pseudo device.
- Speed check uses fixed English sentences; preview is always Italian.
- web/api.rs and generation.rs are the largest files.

## Gotchas

- rust-version 1.95 (sysinfo 0.40).
- Linux build needs libasound2-dev; CI installs it. Windows CI sets AWS_LC_SYS_PREBUILT_NASM.
- New files under src/python or src/web/assets are embedded automatically; remote bundle takes only models.json, speech.py, remote/, finetuning/ (training::write_remote_scripts).
- codemirror.js: rebuild recipe and SHA-256 in codemirror.LICENSE.txt.
- quick-xml 0.42 names are &str.

## Requirement -> test files

- REQ-001: app/tests.rs, launch.rs, web/tests.rs
- REQ-002: rental/tests.rs, secrets.rs, vast/tests.rs, web/tests.rs
- REQ-003: app/tests.rs, settings.rs, web/tests.rs
- REQ-004: python_env.rs
- REQ-005: app/episodes.rs, app/tests.rs, engine.rs
- REQ-006: models.rs, settings.rs, web/tests.rs
- REQ-007: app/episodes.rs, generation.rs
- REQ-008: recording/scripts.rs, text/normalize.rs
- REQ-010: app/tests.rs, cost.rs, web/tests.rs
- REQ-011: cost.rs, rental/tests.rs, settings.rs, vast/tests.rs
- REQ-012: cloud_render/tests.rs, rental/tests.rs, training/tests.rs, vast/tests.rs
- REQ-013: rental/tests.rs
- REQ-014: app/tests.rs, rental/tests.rs, vast/tests.rs, web/tests.rs
- REQ-015: app/tests.rs
- REQ-016: app/tests.rs, vast/tests.rs, web/tests.rs
- REQ-020: app/tests.rs, recording.rs, web/tests.rs
- REQ-021: app/tests.rs, audio.rs, recording.rs, recording/device.rs
- REQ-022: audio/check.rs
- REQ-023: recording.rs, recording/scripts.rs
- REQ-024: audio/check.rs, recording/scripts.rs, training/tests.rs
- REQ-025: recording/scripts.rs
- REQ-026: audio/check.rs, training/tests.rs
- REQ-027: rental/tests.rs, ssh.rs, training/tests.rs, vast/tests.rs
- REQ-028: app/tests.rs
- REQ-029: training/tests.rs
- REQ-030: training/tests.rs
- REQ-031: app/tests.rs, web/tests.rs
- REQ-032: app/tests.rs, training/tests.rs, web/tests.rs
- REQ-033: app/tests.rs
- REQ-034: models.rs, training/tests.rs, voices.rs
- REQ-035: voices.rs, web/tests.rs
- REQ-036: app/tests.rs, recording.rs, training/tests.rs
- REQ-037: app/tests.rs, training/tests.rs
- REQ-038: recording.rs, voices.rs, web/tests.rs
- REQ-039: cloud_render/tests.rs, voices.rs
- REQ-040: web/tests.rs
- REQ-041: episode.rs, text/tests.rs, web/tests.rs
- REQ-042: text/tests.rs, web/tests.rs
- REQ-043: text/tests.rs, web/tests.rs
- REQ-044: text/tests.rs, web/tests.rs
- REQ-045: text/tests.rs, web/tests.rs
- REQ-046: text/tests.rs
- REQ-047: text/tests.rs
- REQ-048: text/tests.rs
- REQ-049: text/tests.rs
- REQ-050: text/tests.rs
- REQ-051: actors.rs
- REQ-052: app/tests.rs, web/tests.rs
- REQ-053: episode.rs, text/normalize.rs, text/split.rs, web/tests.rs
- REQ-060: actors.rs
- REQ-061: actors.rs
- REQ-062: actors.rs, app/tests.rs
- REQ-063: actors.rs, text/tests.rs, web/tests.rs
- REQ-064: actors.rs, engine.rs
- REQ-065: app/tests.rs, engine.rs
- REQ-070: app/tests.rs, web/tests.rs
- REQ-071: settings.rs, text/normalize.rs
- REQ-072: text/split.rs
- REQ-073: app/tests.rs, generation.rs, jobs.rs
- REQ-074: audio/check.rs, generation.rs
- REQ-075: audio/export.rs, generation.rs
- REQ-076: audio/export.rs
- REQ-077: jobs.rs
- REQ-078: app/tests.rs, generation.rs, jobs.rs
- REQ-079: audio/export.rs
- REQ-080: app/tests.rs
- REQ-081: app/tests.rs, cloud_render/tests.rs, web/tests.rs
- REQ-082: app/tests.rs, cloud_render/tests.rs, generation.rs
- REQ-083: app/tests.rs, cloud_render/tests.rs
- REQ-084: app/tests.rs, cloud_render/tests.rs, vast/tests.rs
