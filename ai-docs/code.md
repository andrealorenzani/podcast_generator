# Code notes

## Index of docs/code*.md

- docs/code.md § Code — L1-7 (7 lines)
- docs/code.md § Build and run — L8-25 (18 lines)
- docs/code.md § Test — L26-45 (20 lines)
- docs/code.md § Conventions — L46-56 (11 lines)
- docs/code.md § Python and web files — L57-68 (12 lines)
- docs/code-modules.md § Code: modules and patterns — L1-2 (2 lines)
- docs/code-modules.md § Layers — L3-8 (6 lines)
- docs/code-modules.md § Modules — L9-32 (24 lines)
- docs/code-modules.md § Main patterns — L33-69 (37 lines)
- docs/code-modules.md § Requests — L70-74 (5 lines)

## Module map (src/)

- lib.rs (forbid unsafe), main.rs (calls launch::main). launch.rs: Options, real_parts, single_instance (File::try_lock on the lock file holding the URL), run(options, parts, open, stop).
- web.rs: bind/serve, guard (Host, Origin, x-session-token, headers), embedded assets (src/web/assets). web/api.rs: routes, ApiError (Invalid 400, NotFound 404, Refused/Cancelled 409, Cloud 502, else 500), `call`/`file` run on spawn_blocking.
- 0.3.0: text::Link (Turn.link; Segment/Line.turn_start, serde default, not part of the clip key). audio/export.rs `assemble(Clip{audio,pause_ms,turn_start})` -> audio/timeline.rs. audio/decode.rs (sniff by magic; symphonia mp3 / hound -> mono WAV on disk, MAX 2 h), audio/cut.rs (20 ms levels, pauses < -40 dBFS >= 250 ms, picks the first of the longest pauses). imports.rs: Upload (consent checked at begin), Import::run job (Kind::Import, target = item id), Levenshtein >= 0.80 unique best, imports.json, missing_list; recording::adopt_take. engine::Transcriber (worker cmd "transcribe", faster-whisper base).
- app.rs: Parts (all outside traits), App (new() recovers .part takes), overview, settings, actors, launcher, resume_job. app/episodes.rs: voices resolution (described voice designed once, reference pinned by sha256), preview, speed check, encode, lines, export. app/voices.rs: recording, choose/import/export. app/cloud.rs: training_offers/training_quote/start_training, render_offers/cloud_quote/cloud_encode, voices_model (render uses the voice's size). app/instances.rs: instances (working|idle; idle after 900 s without status change), destroy_instance (only ours, never a working one), catch_up (also run by launch in a thread), costs.
- text/ (mod: parse, overlap/interrupt marks, insert_turn, rename_in_text; plain, yaml (hand written), xml (quick-xml); normalize + numbers; split).
- audio.rs, audio/check.rs, audio/export.rs (EBU R128, mp3lame). engine.rs (JSON-lines worker). generation.rs (Manifest, content-keyed clips).
- recording.rs (+ device.rs cpal, take_file.rs streamed .part + repair, scripts.rs: general script script-{it,en}.txt (openers x statements x closers, style neutral) + styles.json, 11 styles x 30 sentences x it/en, ids `{lang}-{style}-{nnn}`).
- training.rs (+ training/choices.rs: TrainingInput -> Plan, estimates; training/readiness.rs: pure check, 30/20 min per language and STYLE_MINUTES=2 per style). TrainingRun::{run,resume} share fetch/finish; TrainingTask is saved in the rental record.
- rental.rs (+ rental/record.rs: Record, Task; rental/transfer.rs: upload_checked, download_checked). Session::{start,follow,download}.
- cost.rs (RentalInput -> RentalOptions with Needs per job kind, estimate_total, QuoteBook, Ledger), vast.rs, ssh.rs, cloud_render.rs, voices.rs, models.rs (python/models.json), jobs.rs, python_env.rs, store.rs, secrets.rs, settings.rs, actors.rs, episode.rs, system.rs, error.rs.

## Patterns and why

- Domain code is synchronous (std threads, reqwest::blocking); async only in web. Calling blocking reqwest inside async panics: keep spawn_blocking.
- Every outside effect behind a trait so tests never spend money or need hardware.
- Destroy-and-confirm lives only in rental.rs; never create instances elsewhere.
- Instance label `voice-podcast-<job>` is how lost create answers and leftovers are found.
- Record saved before create_instance, removed only after destroy is confirmed. Success: finished=true saved, then close (catch_up retries the destroy; not for 0.2.0 records, window_hours == 0). Errors destroy, except once the remote job is done (Outlook.results_ready) and now < Record::latest_end(): kept (still_rented). deadline() = ready_at+window once known, else started+max_hours (the job bound). latest_end() adds the window while ready_at is unknown and uploaded: never destroy as expired before it; follow() applies the job bound only when the machine answers "still running". Past it: expired() closes and sets ledger Entry.lost. Resume: destroys on success, cancel, Outlook.lost or past latest_end. catch_up marks lost when the instance of an uploaded, unfinished record is gone.
- Timer: rental::timer_script, written by onstart through a heredoc; reads /workspace/job/ready (written by remote status.py / run.sh); tested by running it with stub date/sleep/python3. ready_at is computed from the age asked over ssh (clock independent).
- Owner decision (0.3.0): a finished machine waits the full window, even past max_hours; Quote.worst_case_cost = estimate_total(max_hours + wait) is therefore the real bound; default spending_limit 6 USD (a saved config keeps its own value).
- App::warn_expiring (30 min, once per job, in memory) is run every minute by launch.rs.
- Key never inside a git tree: secrets::inside_project guards the file fallback and launch::run.

## Conventions

SPDX header; errors via error::{invalid, refused, failed}; messages tell the owner what to do; write_atomic for every file; ids are UUIDs (store::parse_id) before touching paths.

## Test strategy

- Unit tests in each module; big ones in sibling `tests.rs`. Flows: app/tests.rs; HTTP: web/tests.rs (real server); fakes: testkit.rs + testkit/cloud.rs (FakeCloud, FakeShells simulating the remote job, FakeVastServer).
- testkit::recorded_set (N neutral IT clips, not ready) and ready_set (122 clips at 4 kHz that pass readiness for Italian only: choose languages [It]). `[profile.test] opt-level = 2` is what keeps these fast (16 s -> 2 s per training).
- FakeShells behaviour: stall + finish_job(), damaged_uploads, cut_downloads, damaged_downloads, fetched_offsets(). Catch-up tests: app/tests.rs close_during() copies the data folder of a stalled job into a second App.
- tests/secret_scan.rs scans the whole project folder (releases included).
- No automated browser test. Manual smoke: headless Firefox over WebDriver BiDi, app started with --data-dir outside the repo and DBUS_SESSION_BUS_ADDRESS pointing nowhere (so the real keyring is not read).
- Run: `scripts/limited.sh cargo test --lib <module>::`.

## Known debt

- Never run against real things: Qwen3-TTS (worker.py/speech.py), remote/*.py, pip install in the pinned image (requirements compiled for Python 3.11; the `sox` binary may be needed), live Vast.ai (credit endpoint, CONTAINER_API_KEY self-destroy timer, offer filter fields, units of cpu_ram/storage_cost/inet_down_cost, start_date, and the billing endpoint vast::CHARGES_PATH), a real sound card.
- Estimates are guesses: training::ASSUMED_HOURS_PER_EPOCH (replaced by Config.training_hours_per_epoch after a run), model_gb, setup/download hours.
- A panic while fetching still destroys the machine (Guard).
- macOS/Windows sleep blocking uses helper programs (caffeinate, PowerShell): never compiled or run there. keepawake was dropped because it kept zbus 5 in the lock file.
- Import: PAUSE_DBFS, PAUSE_SECONDS, MATCH_RATIO are estimates; never tried with the real recogniser or a real recording. An MP3 cut short between frames imports as a shorter file.
- A download still running at the end of the wait is cut (no extension).
- inside_project refuses a data folder if the home folder itself is a git repository.
- EncodeOptions' rough cloud estimate uses the Settings model size, not the voice's (offers and quote use the voice's).
- Windows: no speech installation (uv zip not unpacked), no desktop launcher; never compiled locally.
- Device list shows every ALSA pseudo device.
- Speed check uses fixed English sentences; preview is always Italian.
- web/api.rs, imports.rs, rental.rs and app/cloud.rs are the largest files.

## Gotchas

- rust-version 1.100 = toolchain of the quality gate (ADR-034). matchit held at 0.8.4 by axum.
- Json bodies of offers/quote routes must be an object (`{}` for defaults), not null.
- Linux build needs libasound2-dev and libdbus-1-dev; CI installs them.
- `keyring` crate cannot be used without zbus (needs feature v1 or cli): secrets.rs uses keyring-core + one store crate per OS. `cargo deny check` (deny.toml) runs in CI. Windows CI sets AWS_LC_SYS_PREBUILT_NASM.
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
- REQ-012: app/tests.rs, cloud_render/tests.rs, rental/tests.rs, training/tests.rs, vast/tests.rs
- REQ-013: rental/tests.rs
- REQ-014: app/tests.rs, rental/tests.rs, vast/tests.rs, web/tests.rs
- REQ-015: app/tests.rs
- REQ-016: app/tests.rs, vast/tests.rs, web/tests.rs
- REQ-020: app/tests.rs, recording.rs, web/tests.rs
- REQ-021: app/tests.rs, audio.rs, recording.rs, recording/device.rs
- REQ-022: audio/check.rs
- REQ-023: recording.rs, recording/scripts.rs, training/readiness.rs
- REQ-024: audio/check.rs, recording/scripts.rs, training/tests.rs
- REQ-025: recording/scripts.rs
- REQ-026: audio/check.rs, training/tests.rs
- REQ-027: app/tests.rs, rental/tests.rs, ssh.rs, training/choices.rs, training/tests.rs, vast/tests.rs
- REQ-028: app/tests.rs
- REQ-029: rental/transfer.rs, training/tests.rs
- REQ-030: training/tests.rs
- REQ-031: app/tests.rs, jobs.rs, web/tests.rs
- REQ-032: app/tests.rs, training/tests.rs, web/tests.rs
- REQ-033: app/tests.rs
- REQ-034: models.rs, training/tests.rs, voices.rs
- REQ-035: voices.rs, web/tests.rs
- REQ-036: app/tests.rs, recording.rs, training/tests.rs
- REQ-037: app/tests.rs, training/tests.rs
- REQ-038: imports/tests.rs, recording.rs, voices.rs, web/tests.rs
- REQ-039: app/tests.rs, cloud_render/tests.rs, voices.rs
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
- REQ-072: generation.rs, text/split.rs
- REQ-073: app/tests.rs, generation.rs, jobs.rs
- REQ-074: audio/check.rs, generation.rs
- REQ-075: audio/export.rs, generation.rs
- REQ-076: audio/export.rs
- REQ-077: jobs.rs, system.rs
- REQ-078: app/tests.rs, generation.rs, jobs.rs
- REQ-079: audio/export.rs
- REQ-080: app/tests.rs
- REQ-081: app/tests.rs, cloud_render/tests.rs, rental/tests.rs, web/tests.rs
- REQ-082: app/tests.rs, cloud_render/tests.rs, generation.rs
- REQ-083: app/tests.rs, cloud_render/tests.rs
- REQ-084: app/tests.rs, cloud_render/tests.rs, vast/tests.rs
- REQ-085: recording.rs, recording/take_file.rs
- REQ-086: recording.rs, recording/scripts.rs, training/tests.rs, web/tests.rs
- REQ-087: app/tests.rs, recording.rs, recording/scripts.rs, training/readiness.rs, web/tests.rs
- REQ-088: app/tests.rs, training/readiness.rs, training/tests.rs, web/tests.rs
- REQ-089: rental/transfer.rs, training/tests.rs
- REQ-090: app/tests.rs, cost.rs, rental/tests.rs, training/choices.rs, training/tests.rs, web/tests.rs
- REQ-091: app/tests.rs, cost.rs, vast/tests.rs, web/tests.rs
- REQ-092: app/tests.rs, rental/tests.rs, rental/transfer.rs, training/tests.rs
- REQ-093: launch.rs, secrets.rs, tests/secret_scan.rs
- REQ-094: app/tests.rs, cost.rs, rental/tests.rs, vast/tests.rs, web/tests.rs
- REQ-095: app/tests.rs, cloud_render/tests.rs, cost.rs, training/choices.rs, vast/tests.rs
- REQ-096: generation.rs, text/tests.rs
- REQ-097: audio/timeline.rs, generation.rs
- REQ-098: text/tests.rs
- REQ-099: app/tests.rs, audio/decode.rs, imports/tests.rs, web/tests.rs
- REQ-100: app/tests.rs, audio/cut.rs, engine.rs, imports/tests.rs, web/tests.rs
- REQ-101: imports/tests.rs, web/tests.rs
- REQ-102: app/tests.rs, rental/tests.rs
- REQ-103: app/tests.rs, rental/tests.rs
- REQ-104: app/tests.rs, cost.rs, rental/tests.rs, web/tests.rs
- REQ-105: app/tests.rs
- REQ-106: cost.rs, rental/tests.rs
