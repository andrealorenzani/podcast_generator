# Technical plan 0.3.0 (architect, PLAN 2026-12-11, REFINE 2026-12-11)

Scope: owner's requests (overlaps and interruptions REQ-096..098; recordings made outside the app REQ-099..101; results kept on the rented machine until downloaded, with a download window REQ-102..106) and the dependency audit fix (business D44, R13). Owner answers Q-S (2026-12-11): no long-living storage; the machine stays alive until the download is checked (money risk accepted); when the laptop is off the machine waits for a download window asked per job (preset 3 hours), then destroys itself. Details: docs/architecture-cloud-storage.md, ADR-047.

## Decisions (T38-T51)
- T38 Turn link: `text` turns carry `link` = Sequential | Overlap | Interrupt. Plain and YAML: `[overlap]` or `[interrupt]` at the start of the text (after spaces); XML: `overlap="yes"` or `interrupt="yes"` on the actor tag; both marks together is an error. A mark on the first turn is a diagnostic (REQ-043 style). Same dialogue gives the same turns in all three formats (REQ-046). Status line counts overlaps and interruptions (REQ-098).
- T39 Timeline (`audio::timeline`, pure function over clip lengths and links, no I/O): Sequential start = cursor + pause (as now). Overlap start = previous.start + previous.len / 2. Interrupt: same start; previous voice is cut there with a linear 20 ms fade-out, then silent. Cursor = max(cursor, end of the turn). Overlap: previous voice gain 0.5 (-6 dB) over [start, previous end] with 10 ms ramps at both edges [TECHNICAL: ramps avoid clicks].
- T40 Clips are not changed by overlaps: each sentence stays one WAV (no re-render, REQ-072); mixing happens only at assembly. Mixed sum: if its peak exceeds 0.98 of full scale the whole episode is scaled down before the -16 LUFS step (REQ-074), never clipped.
- T41 Import upload: the page has a file input (`accept` WAV, MP3) and sends multipart to `POST /api/voices/{id}/imports/{lang}`; body limit 512 MiB per file on that route only; streamed to `recordings/<voice>/<lang>/imports/<uuid>.<ext>`; extension and type from magic bytes (RIFF/WAVE, MP3 frame or ID3), never from the file name. Browser picker chosen over a native dialog (ADR-042).
- T42 Decode: WAV with `hound` (existing); MP3 with `symphonia` 0.6.1, `default-features = false`, feature `mp3` (MPL-2.0, ADR-043), packet by packet to mono f32; limits 2 h decoded and 512 MiB input; then the normal master path (rubato to 48 kHz, 24-bit master) so clip checks (REQ-026) and readiness (REQ-088) apply unchanged.
- T43 Cut: 20 ms RMS frames; a file over 15 s is cut in pieces of 3-15 s at the quietest pause of at least 250 ms [estimate thresholds, tuned on test files]; a file with no such pause in range is listed as not cut (REQ-100).
- T44 Transcript match (ADR-044): laptop worker gets a `transcribe` request (faster-whisper, MIT, CPU, int8, multilingual `base` [verify size and speed]); the text is normalised with the existing text module (case, punctuation, numbers spelled); best sentence of the same language by normalised Levenshtein ratio >= 0.80 [estimate threshold]; a tie or no match lists the file for manual assignment. Weights downloaded once through the existing model path, pinned revision and SHA-256.
- T45 Missing list (REQ-101): computed by the readiness function (T23 of 0.2.0) extended with imported clips; export as UTF-8 text through `GET /api/voices/{id}/missing`.
- T46 Job kind `import` (decode, cut, transcribe) in `jobs`: one at a time, never at the same time as `generation` (CPU and memory on the laptop).
- T47 Dependency fix, Linux: `keyring` with default features off and one store per OS: Linux `dbus-secret-service-keyring-store` (uses the `dbus` crate, libdbus); macOS `apple-native-keyring-store` (keychain feature); Windows `windows-native-keyring-store`. The zbus-based store (default feature `v1`) is removed. Recorded result: `cargo tree -i zbus` finds nothing on each release target (principal-engineer checks).
- T48 `keepawake` only on non-Linux targets (`cfg(not(target_os = "linux"))`). Linux sleep inhibit moves to `system`: `org.freedesktop.login1.Manager.Inhibit` ("sleep" and "idle", mode block) through the `dbus` crate, the file descriptor held while a job runs. If the call fails the job runs and the page says so (REQ-077). Behind a trait `SleepInhibitor` with a fake in tests.
- T49 Advisory gate: `deny.toml` with `[graph] targets` = the three release triples; no `ignore` entry for RUSTSEC-2026-0370, 0371, 0372. Back to the default `keepawake` for Linux only when an upstream release drops zbus 5.
- T50 Download window (ADR-047, owner answer 2026-12-11): no storage component. The `rental` component holds the window: asked per rented job (1-24 h, preset 3 h) and passed to the start script as an environment value with the run-time limit. When the result is complete on the machine the start script writes a `ready` marker with the Unix time; its loop (the existing timer with the instance key) destroys the instance at ready + window, even past the run-time limit; if the result is not ready, at the run-time limit. The laptop downloads with the resumable `ssh` path (ADR-032); a download running at the window end stops and the page says so [TECHNICAL: no heartbeat extension; a longer window is the owner's choice].
- T51 Destroy order and expiry: every file's SHA-256 equals the remote `sha256sum` -> `vast` destroys -> lists until absent (REQ-103). Any failed check: retry (three attempts), then the machine is kept only until the window ends (REQ-012 exception). Quote and ledger: reserve price x (run-time limit + window). Warning: desktop notification 30 min before the window ends while the app runs (`system`) [TECHNICAL]. Start-up: an expired result is listed as lost with its cost (`rental` catch-up, REQ-092).

## Components touched
`text` (T38), `audio` (timeline, decode, cut, T39-T43), `imports` (new: upload, decode, cut, transcribe call, missing list, T41-T45), `engine` (`transcribe` message), `jobs` (kind `import`), `generation` (assembly with timeline), `web` (upload route, overlap counts, missing list, window in the quote), `system` (sleep inhibit T48, window warning T51), `rental` (download window T50-T51, catch-up of expired results), `training` and `cloud_render` (download before destroy), `cost` (window in the reservation and the quote). No `remote_store` component: removed by ADR-047.

## Ordered implementation steps (tests annotated `// covers:`)
1. Dependency fix (T47-T49): `Cargo.toml`, `system` sleep backend, `deny.toml`. Tests: `sleep_inhibit_falls_back_when_bus_missing` (REQ-077). Check: `cargo tree` per target, `cargo deny check advisories`.
2. Turn links in `text` (T38): `overlap_mark_same_turns_in_all_formats` (REQ-096, REQ-046), `mark_on_first_turn_is_error` and `status_counts_overlaps` (REQ-098).
3. Timeline (T39, T40): `overlap_starts_at_middle_of_previous_turn`, `overlap_lowers_previous_six_db_while_both_play`, `interrupt_cuts_previous_with_20ms_fade`, `timeline_never_clips` (REQ-097).
4. Generation assembly uses the timeline: `episode_with_overlap_is_shorter_and_keeps_clips` (REQ-096, REQ-072).
5. Upload route (T41): `import_rejects_oversize_and_non_audio`, `import_stores_under_uuid_name` (REQ-099).
6. Decode (T42): `mp3_written_by_lame_decodes_to_master` (encoder from `mp3lame-encoder` in the test, no binary fixture), `truncated_mp3_is_error_not_panic`, `decode_stops_at_two_hours` (REQ-099).
7. Cut (T43): `long_file_cut_at_pauses_within_3_15s`, `file_without_pause_is_listed` (REQ-100).
8. Transcript match (T44): `import_matched_by_transcript` and `unmatched_import_listed` with a fake transcriber (REQ-100); `non_owner_import_needs_consent` (REQ-099, REQ-038).
9. Missing list (T45): `missing_list_counts_imports` (REQ-101); `import_job_never_overlaps_generation` (REQ-031).
10. Download window (T50-T51), fake server and fake clock: `window_reserved_in_ledger` (REQ-011, REQ-106 as worded by the product manager), `machine_destroyed_after_verified_download` (REQ-103), `machine_kept_when_download_check_fails_until_window` (REQ-012), `window_end_destroys_unattended_result` (REQ-102, REQ-104), `expired_result_listed_at_start_with_cost` (REQ-104, REQ-092), `warning_30_minutes_before_window_end` (REQ-104), `download_cut_at_window_end_is_reported`, `rented_machine_gets_only_instance_key` (REQ-105). Each REQ number follows the product manager's final text; the architect aligns the annotations at the release check.
11. Documenter after each part; final gate (VERIFY) once at the end.

## NFR targets 0.3.0 (estimates until measured)
- Overlap assembly: one hour of episode in under 30 s on the laptop; memory of one clip plus the output buffer.
- Import: 512 MiB per file cap; MP3 decode of one hour at 128 kbps under 60 s; memory streamed, no whole-file copy in RAM.
- Transcript check on CPU: under 1 min per 10 min of imported audio [verify].
- Result download: 100% of downloaded files verified by SHA-256 before the machine is destroyed; no machine destroyed by the app before its result is checked; worst-case cost of a job = price x (run-time limit + window), reserved before the start.

## Risks (technical, 0.3.0)
- R-S13 Overlap may sound unnatural or too loud; judged by listening (business R15).
- R-S14 Laptop transcript check slow or inaccurate on 3-15 s clips and noisy imports; the threshold is an estimate.
- R-S15 Decoding untrusted media in-process: caps, streaming and pure-Rust decoder; no fuzzing in the gate yet (future work).
- R-S16 Result lost when the laptop is off past the window: accepted by the owner (window preset 3 h, per-job choice, warnings, expired list); the money risk is the owner's.
- R-S17 Linux build needs libdbus-1 development files (CI and source builds); runtime library present on desktop systems.
- R-S18 The on-instance window timer and destroy with the instance key are not verified live (ADR-012 open point); tests use a fake server only.
- R-S19 A download longer than the window is cut at the window end (no heartbeat extension in 0.3.0); mitigated by the per-job window and the size shown in the popup.

## Future work
- Explicit cut-point marks for overlaps (business D42).
- Fuzzing of the media decoder.
- Replacing the zbus-based stack upstream when keepawake or keyring release zbus 6.
- Download heartbeat that extends the window while a download runs (needs a cap on cost).
- Rename docs/architecture-cloud-storage.md to match its content (download window); a git move needs the owner.
