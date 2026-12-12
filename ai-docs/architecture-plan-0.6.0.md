# Technical plan 0.6.0 (PLAN 2026-12-11, owner: architect)

Scope (product-manager): D78..D81, R28, R29, REQ-135..140 (docs/business-voices.md § take cleaning, docs/business-cloud.md § offers). Human design: docs/architecture-cleaning.md (takes) and docs/architecture-offers.md (offers). Decision IDs T81..T91, ADR-075..079. Questions: none (all [TECHNICAL] or the product defaults D78..D81).

## Built today (facts checked 2026-12-11)
- `audio::check` measures a clip (peak, clipped samples, noise floor, longest pause, `SILENT_PEAK_DBFS` -40, `SILENCE_DBFS` -45). Reused, not duplicated.
- `recording::take_file::TakeWriter` writes WAV while recording (hound, 24-bit, 48 kHz mono, ADR-029). `imports` copies, decodes, cuts at pauses (ADR-041 family).
- `recording::folder::count_wavs` counts every `*.wav` recursively: a `.clean.wav` copy would be counted as a take (R-S47, fixed in step 3).
- `training::select_clips` picks the usable clips of the chosen languages; readiness is `training::readiness` (REQ-088, pure, ADR-039).
- `app::cloud::search` (cloud.rs L235) calls `search_offers` for every keyed provider **synchronously** and folds per-provider errors into `notes`; `offer_list` and `training_offers` run it on the caller's thread. Used by the training popup and Check costs.
- `providers/http.rs` and `vast.rs`: `reqwest::blocking`, timeout 30 s, bounded retries (3 attempts) only for reads, `ApiClient::new` refuses non-HTTPS except `http://127.0.0.1:` (tests). `CloudApi: Send + Sync` (vast.rs L94), so trait objects move to threads.
- `jobs`: in-process runner, one job per kind at a time, persisted state (ADR-017). Offer searches are not persisted, so they do not use it (ADR-077).
- ADR-060: jobs request egui repaints; a running job repaints at most once per second (architecture-ui § Threads).
- `choices::build` (src/choices.rs) builds the `Choice<T>` dropdowns from an offer list (ADR-071).
- Cargo.lock: `realfft` 3.5.1 (MIT, MSRV 1.61) and `rustfft` 6.4.1 (MIT/Apache-2.0) are present through `rubato` 5.1.1. Promoting `realfft` to a direct dependency adds no new crate to the tree.

## Decisions
- T81 (ADR-075) Filters only, no model. Crates: none new; `realfft` 3.5.1 becomes a direct dependency (already locked; MIT; `cargo deny` unchanged). High-pass biquad (RBJ cookbook) written in `audio::clean`. Alt: `biquad` 0.6.0 (rejected: about 30 lines own code), `nnnoiseless` (RNN model, rejected by D78), `fundsp`/`dasp` (rejected: large for the need).
- T82 Pipeline and constants, in this order, one `const` block in `audio::clean` (tuned by listening, R28): (1) high-pass 80 Hz, Q 0.707; (2) spectral gate: STFT Hann 2048, hop 512, noise profile = per-bin mean magnitude of the 2000 quietest frames, a frame is kept when its bin is above noise x 2 (+6 dB); bins below are lowered to -12 dB (floor, not zero), gains smoothed over 3 frames; steady hum is a steady bin and is handled by the same gate (no separate notch); (3) trim frames below -45 dBFS at both ends keeping 150 ms; (4) gain to target peak -2 dBFS (window -3..-1) with a maximum gain of +30 dB.
- T83 (ADR-076) Streaming, three passes, bounded memory: pass 1 measures (peak, clipped count, frame energies, quietest-frame reservoir, first and last non-silent frame) reading the raw file with hound; pass 2 applies gate and trim and writes `<take>.clean.part` as 24-bit at unit gain, tracking the peak; pass 3 copies with the gain to `<take>.clean.wav` through a temp name and an atomic rename. Peak memory <= 64 MB [estimate], independent of take length. Before starting, free disk must be at least raw size + 5 GB (stop rule), else the job reports "not enough disk" and leaves no partial file.
- T84 Files and manifest: the copy sits beside the raw take. The raw take is never written again. A take record gains `clean: Option<CleanRecord>` (serde default None): `file`, `version` (CLEAN_VERSION = 1), `report` (`Ok`, `Clipped`, `TooQuiet`, `Silent`, `NoPause`), `peak_before_dbfs`, `peak_after_dbfs`, `gain_db`, `trimmed_start_ms`, `trimmed_end_ms`. `recording::folder::count_wavs` skips `*.clean.wav` and `*.clean.part`. Takes saved before 0.6.0 have `clean: None` and are not reprocessed (REQ-136).
- T85 Reports (REQ-137): silent (peak < -40 dBFS): no copy, the raw take stays, reported as silent. Clipped (any raw sample at full scale): copy made, reported, not repaired. Too quiet (gain needed > +30 dB): copy made at +30 dB, reported. No pause for the gate (quietest frames above -45 dBFS): gate skipped, copy made, reported `NoPause`. Readiness and clip length are evaluated on the file that will be uploaded; a clip that falls under 3 s after trimming is listed as a problem, never silently replaced by the raw take.
- T86 Where it runs: a job kind `Clean` in `jobs` (one at a time, ADR-017) submitted by `app` when a take is saved (recording writer end, import copy end) and only when `Config.clean_takes` (new field, serde default true, Settings switch, REQ-136). Recording is not delayed: the job reads the saved file, never the live writer. Input must be 48 kHz mono; any other rate is refused with a message (imports already convert to 48 kHz).
- T87 (ADR-077) Offer board in `app`: `src/app/offers.rs`, state behind a `Mutex` in `App`: one slot per `ProviderKind` (the four coded integrations): `state` (`Idle`, `Searching`, `Ready{offers, at_ms}`, `Failed{message}`), `updating: bool`, `generation: u64`, `pending: Option<Filter>`, `last_start: Option<Instant>`. Not persisted, not a job, no async runtime. Alt: jobs runner (rejected: persisted state for data that goes stale), tokio tasks (rejected: ADR-049 removed tokio as a direct dependency).
- T88 Triggers (REQ-138, REQ-139): `app::start_offer_search(filter)` returns at once. Train a voice model click: filter from the stored form values (the last rental, else defaults), only providers with a key. Send to a provider click (training popup and encoding popup): renewal with the current form filter. Each request increments the generation of each keyed provider and starts a thread, unless the provider has a search running; then it only sets `pending` (one search per provider at a time, the newest filter wins). A finished search stores its result only when its generation is still current; otherwise it is dropped (stale). Cancellation is cooperative: an HTTP call cannot be aborted, so the result is dropped and the 30 s client timeout bounds the thread.
- T89 (ADR-078) Rate limit and errors (R29): at least 5 s between two search starts of one provider [estimate]; HTTP 429 or `Retry-After` honoured up to 30 s, then the slot is `Failed` with "rate limited by <provider>, try again in N s"; other errors become `Failed` with the provider's own message (redacted, no key). The existing 3-attempt retry stays for reads only. Other providers' offers are kept.
- T90 (ADR-079) The quote uses the list the owner sees: Send takes the chosen offer from the shown `Ready` list (updating or not); a vanished offer gives the existing "that offer is gone" message. Renewal never changes a quote already issued (ADR-018). Searches only call `search_offers`; no create, reserve or quote call (REQ-010, REQ-138).
- T91 Choice list (REQ-140): the provider dropdown lists the providers with a coded integration and a key; the dropdown data comes from the `Ready` slots through `choices::build`; a `Failed` or `Searching` slot shows its own line in the form, others stay. The encoding popup label "Send to Vast.ai" stays in 0.6.0 (D80, rename in Future work).

## NFR targets 0.6.0
- Cleaning: <= 0.1 x take duration on the laptop (2 h take within 12 min) [estimate, owner measures]; peak memory <= 64 MB [estimate]; cleaning never blocks recording (separate job thread).
- Disk: free space >= raw size + 5 GB before cleaning (stop rule, REQ-085 family); transient extra space <= raw size (the 24-bit `.part`).
- Offers: Train a voice model click returns to the UI thread in < 50 ms with a slow fake (test); renewal spacing >= 5 s per provider [estimate]; repaint only when a slot changes (no polling; ADR-060).
- Storage: a cleaned copy about as large as its raw take (24-bit mono 48 kHz, about 0.5 GB/h); total training-data disk up to 2x takes (owner-visible in Storage notes, not a cap).

## Security and privacy
- Cleaning is local: no network, the copy inherits the training-data folder permissions (0700, ADR-013); names generated from take UUIDs, never from user text.
- Input: the cleaner reads WAV with the existing magic-byte and size rules (imports 512 MiB cap); refuses non 48 kHz mono.
- Offers: read-only calls over HTTPS only (ApiClient rule); keys never in slot messages or logs (existing redaction, test `offer_error_never_contains_key`); no provider other than Vast.ai is called live without the owner's approval (D81); tests use fake servers and the `127.0.0.1` rule (REQ-115).
- Supply chain: `realfft` promoted (no version change, MIT); `cargo deny check` and `cargo tree -d` run in the gate.

## Ordered implementation steps (Principal Engineer)
1. `audio::clean` pure DSP: `HighPass`, `Gate` (noise profile from a bounded reservoir), `trim_plan`, `gain_for`, constants. Tests: `highpass_removes_rumble_keeps_voice`, `gate_lowers_steady_hiss_keeps_speech`, `gate_is_skipped_without_a_pause`, `trim_keeps_150ms_padding`, `gain_targets_minus_2_dbfs`, `gain_capped_at_30_db` (REQ-135, REQ-137).
2. `audio::clean::clean_file(raw, out, cfg) -> CleanReport` streaming, three passes, temp and rename, disk stop rule. Tests: `clean_file_streams_ten_minute_take` (reservoir bounded), `raw_take_untouched_by_cleaning`, `silent_take_gets_no_copy`, `clipped_take_reported_and_kept`, `too_quiet_take_reported_at_capped_gain`, `no_partial_file_left_on_disk_full` (REQ-135, REQ-136, REQ-137).
3. Manifest `CleanRecord` (serde default), `count_wavs` skips copies, `training::select_clips` uses the copy when present, readiness on the used file. Tests: `count_wavs_ignores_clean_copies`, `training_uses_clean_copy_when_present`, `old_take_without_clean_record_loads` (REQ-135, REQ-088).
4. `Config.clean_takes` (default true), job kind `Clean`, submission at take save and import end. Tests: `switch_off_makes_no_copy`, `take_saved_starts_one_clean_job`, `recording_not_delayed_by_clean_job` (REQ-136).
5. `ui`: Settings switch; recording step shows the report per take; training popup lists problem takes. Test (egui_kittest): `settings_switch_shows_default_on`, `recording_step_shows_quiet_take_reason` (REQ-136, REQ-137).
6. `app::offers` board: slots, generation, pending, spacing, 429 handling with an injected clock. Tests: `search_returns_at_once` (REQ-138), `stale_result_dropped` (REQ-139), `renewal_keeps_last_list_updating` (REQ-139), `one_search_per_provider_at_a_time` (R29), `rate_limit_honours_retry_after_capped` (R29).
7. Split `app::cloud::search` into per-provider results (ok or own error); `offer_list` and Check costs read the board, no network on the UI thread. Tests: `failing_provider_shows_own_error_others_listed` (REQ-140), `no_key_no_search` (REQ-108, REQ-140), `search_creates_nothing` (REQ-138, REQ-010; fake creates = 0), `offer_error_never_contains_key` (REQ-093).
8. Wire triggers: Train click (REQ-138), Send click in training and encoding popups (REQ-139), quote from the shown list (T90). Tests: `train_click_starts_search_in_background`, `send_renews_and_keeps_quote_valid`, `vanished_offer_gives_gone_message`.
9. `ui`: updating marker on the dropdowns, per-provider error line, provider list of coded integrations only (REQ-140). Tests (egui_kittest): `dropdown_shows_updating_marker`, `failed_provider_line_others_listed`.
10. Tests annotated `// covers: REQ-135` .. `REQ-140`; `scripts/feature-coverage.sh` 100%.
11. Documenter: changelog, README latest changes, `docs/architecture-cleaning.md`, `docs/architecture-offers.md`, `docs/architecture-components.md` rows (audio::clean, app::offers, jobs Clean kind), `docs/architecture-dependencies.md` (realfft direct).

## Risks (0.6.0)
- R-S42 Filter artefacts colour or damage the voice (R28): constants in one place; the switch is the fallback; owner listens before the release.
- R-S43 Gate without a real pause learns speech as noise: skipped and reported (`NoPause`).
- R-S44 Disk: a 2 h take needs up to raw size transient plus the copy; stop rule at raw + 5 GB.
- R-S45 Provider rate limits unknown (R29): spacing, Retry-After, failures shown per provider; live check only with owner approval (D81).
- R-S46 Stale results overwrite newer offers: generation check plus tests.
- R-S47 `count_wavs` counts copies as takes (existing code): fixed in step 3 with a test.
- R-S48 Trimmed clips under 3 s fail readiness: reported as problems, not hidden (T85).
- R-S49 The cleaning pass takes longer than 0.1 x take on slow laptops: measured by the owner; the job shows progress and can be stopped (Future work if needed).

## Future work (architect)
- Rename "Send to Vast.ai" in the encoding popup to "Send to a provider" (D80).
- Cleaning of older takes on request (REQ-136 excludes them in 0.6.0).
- Live check of provider search rate limits (D81, owner approval).
- Measured cleaning speed and memory on the owner's laptop (R-S49, NFR above).
