# Technical plan 0.5.0 (architect, PLAN 2026-12-11, target version 0.5.0)

Owner: architect. Scope: product-manager D67-D72, REQ-020, 095, 117, 118, 121..134 (docs/business-voices.md, docs/business-cloud.md, docs/business-editor.md). Risks R25-R27 (business) and R-S35..R-S41 (here). Human summary: docs/architecture-recording.md. Decision IDs: T69..T80, ADR-068..074.

## Built today (verified in src/ at PLAN)
- Takes already stream to disk: `recordings/<voice-id>/set.json`, per language `takes.json` + WAV (`recording.rs`, `take_file.rs`); takes are never deleted by the app.
- `voices::remove` deletes `voices/<id>` only; takes stay (today's delete behaviour).
- Device list: `recording/device.rs` `SoundCard::devices()` = cpal `input_devices()` filtered by a 48 kHz input config with >=1 channel.
- Forecast code exists: `training::estimated_hours` (SETUP 0.25 h + DOWNLOAD 0.1 h + epochs x audio h x hours/epoch x size 1.0 large / 0.6 small), `cloud_render::estimated_hours` (SETUP 0.25 + audio/3600 x 0.8 large / 0.5 small), `cost::estimate_total`, `RentalOptions::resolve` (cheapest fitting offer). Speed: one global `config.training_hours_per_epoch` (measured) else `training::ASSUMED_HOURS_PER_EPOCH`.
- `recording/script_doc.rs` writes/reads `voices/<id>/script.md`; the recording step shows it today (0.4.0).
- cpal 0.18.2 offers `DeviceTrait::description()` with `DeviceDirection` (Input/Output/Duplex/Unknown) and `DeviceType` (Speaker, Microphone, Headphones, Headset, Virtual, Unknown, ...) (registry source checked).
- egui-file-dialog 0.17.0 has a save mode ("Save a file", registry source checked).

## Decisions
### T69 Training data folder (ADR-068, REQ-121, REQ-122, D68)
- Folder: `training-data/<voice name>/` in the data folder (mode 0700 as the data folder; outside git by REQ-093 rule). One folder per voice; name = voice name, valid under REQ-051 rules (letter first; letters, digits, `-`, `_`), compared ignoring case, so it is always a safe single path component; validated before any file operation (`Path` component check as second guard).
- Identity: the voice UUID in `set.json` inside the folder, not the folder name. Start-up and every open of the recording step scan `training-data/*/set.json` and map UUID -> folder. A folder renamed by hand is found again (R26).
- Layout inside: `set.json`, `<lang>/takes.json`, `<lang>/*.wav` (48 kHz 24-bit), `<lang>/imports/` (0.3.0), unchanged except the parent.
- Migration (one time, at start-up, idempotent): each `recordings/<id>/` moves to `training-data/<name>/` by `fs::rename` (same volume). A folder is moved only when its target name is free; any failure keeps the old folder, lists the problem, deletes nothing. The app never copies and never deletes takes.
- Missing folder (no folder with the UUID): the voice shows "no takes folder (moved or deleted outside the app)" with the expected name; recording is blocked until the owner restores the folder or confirms "start again without the old takes" (creates an empty folder, old one kept under `training-data/<name> (old-<short id>)`). No crash, no silent loss.
- Two folders with the same UUID (copied by hand): both refused, listed; no take is read from either until the owner removes one.
- Resume (REQ-121): next sentence = first script sentence without a usable take in the language, in script order (`progress::next_missing`).

### T70 Rename (REQ-122)
- Input trimmed, validated (REQ-051 rules), refused when the name equals another voice's name ignoring case (index and folder scan).
- Order: rename folder (`fs::rename`), then atomic write of `set.json` name, then `voices/<id>/voice.json` name if trained. A crash between steps leaves a consistent state because the UUID identifies the folder and the set name is re-read; the scan repairs the folder name to the set name at next open (log line).

### T71 Voice delete and its takes (REQ-122 scope; Q2 settled = A)
- Takes kept when a voice is deleted; they appear under "takes without a voice" with a "Delete takes" action and a confirmation.

### T72 Completion bar and style row (ADR-069, REQ-124, REQ-125, D69)
- Pure module `recording::progress`: per language and style: `recorded` (usable takes whose sentence is in the style), `total` (sentences of the style in the built-in script), state: red `recorded < MIN_PER_STYLE` (30, REQ-023, D30), yellow `>= 30 and < total`, green `recorded == total`.
- Bar sections weighted by sentence count of each state; hover text = recorded / total of the language.
- Style selection shows the first missing sentence of that style in script order (deterministic; not random).
- Caching: recomputed only when a take is added, redone or deleted (app keeps the result), so it is not recomputed each frame.

### T73 Histogram of a take (ADR-069, REQ-126)
- `audio::check::level_histogram(samples) -> [u32; 12]` over 5 dB bins from -60 to 0 dBFS, plus peak dBFS; one pass; computed once per take shown; not stored on disk.

### T74 Microphone list (ADR-070, REQ-123, R27)
- Listed: devices from cpal default host `input_devices()` where `description().direction()` is Input or Duplex and the device type is Microphone, Headset or Unknown, and that have a 48 kHz input config with >=1 channel (existing check).
- Excluded: Speaker, Headphones, Virtual (ALSA/Pulse/PipeWire virtual routes), outputs.
- Fallback: if a `description()` call fails, the device stays in the list on the input-config rule alone; if the rule leaves no device, all input devices are shown with a note.
- Duplicate names shown once. The device in use (saved choice, else host default) is marked "(in use)".
- Known gap to verify on the owner's laptop: ALSA raw `hw:`/`plughw:` entries may still show as Unknown; if so, hide them when a named entry of the same card exists (R-S37).

### T75 Form choices: provider-filled dropdowns and best default (ADR-071, REQ-095, REQ-130, D72)
- One `Choice<T>` model in `app`: `options` (provider list from the offers shown, or the app's own list), `default`, `source` (provider or app).
- Provider fields (GPU model, memory, disk, provider, price offers): options are the distinct values of the offers of that provider and kept in the quote.
- App fields (max price per hour, max run time, waiting time, detail level, passes, speech model, batch size, learning rate): the app's own fixed lists (values as in the business and ADR-030); not provider choices. Reading of REQ-130 to confirm (Q1).
- Default (D72): among offers that fit (GPU memory >= need of the model (`cost` resolve), disk >= need, price <= limit, provider keyed), the owner's last settings for that provider are kept when they still fit; otherwise the cheapest; ties by reliability then price. Implemented with the existing `RentalOptions::resolve`, plus the "previous settings" step (config key `last_rental`).
- At rental the create call uses exactly the values of the quote; a value no longer offered refuses the rental (quote TTL 10 min, ADR-018); nothing is rented.

### T76 Check costs and forecast time (ADR-072, REQ-131, REQ-010, R7)
- New pure function `cost::forecast(kind, options, files) -> Forecast { hours, low_hours, high_hours, parts: {setup, upload, work, download}, cost_estimate, basis: Measured | Assumed }`.
- Hours: training: `training::estimated_hours` (setup + download included) + upload hours; render: `cloud_render::estimated_hours` + upload hours.
- Upload hours = bundle bytes / 2.5 MB/s [estimate: 20 Mbit/s uplink], shown as a part.
- Range: low = 0.7 x hours, high = 1.5 x hours [estimate]; the screen says "estimate" and shows the range.
- Speed: T80 (measured on the same GPU model, else `ASSUMED_HOURS_PER_EPOCH`, label "assumed for this GPU").
- Check costs calls offers (read-only) and never creates, reserves or quotes; the Confirm button then issues the quote (REQ-010). Test: zero create calls on the fake servers.

### T77 Script document (ADR-073, REQ-117, REQ-118, REQ-127, D71; Q3 settled = A)
- `script.md` still written at voice creation (`recording::script_doc`), now shown nowhere in the recording step.
- Record externally section: "Download script" copies the file to a path chosen in a save dialog (no overwrite without the dialog's confirmation); the 0.4.0 "open" action is removed (the `open` crate stays for the export folder).
- Read-back (REQ-119): settled by the owner as Q3 = A (edits are read at opening of the recording step and at training/import matching; errors listed under Record externally).

### T78 Save text and automatic reformat (ADR-073, REQ-133, REQ-134, D70)
- `text::render(turns, format) -> String` (pure, UTF-8, the same turns and overlap/interrupt marks; comments and layout not kept, D70).
- `text::reformat(text, from, to) -> Result<String, Vec<Diagnostic>>`: refuses when any error diagnostic exists (REQ-043); the editor keeps the text and shows the problem.
- Format change: reformat is applied as one edit to the editor buffer (undoable in one step).
- Save text: egui-file-dialog save mode; atomic write (temp file in the same folder, `fsync`, rename); writes the current format; the buffer is not changed; the chosen path is not stored.

### T79 Encode episode options (ADR-074, REQ-132, REQ-095)
- The render form shows the same Choice model for: provider, GPU, memory, disk, max price per hour, max run time, waiting time, Check costs.
- Not shown for render (they apply to training only): passes, languages, trial run, speech model (the voice keeps its own model, REQ-095), batch size, learning rate. Interpretation of REQ-132 "same list as training" recorded for the product manager to confirm in its next pass.

### T80 Measured speed per GPU (ADR-072)
- Config key `training_speed: { gpu: String, hours_per_epoch: f64 }` replaces the single global `training_hours_per_epoch` (read the old key once as a fallback and write the new one). Set after a finished training (as `remember_speed`), used only for the same GPU model name.

## ADR summary (full text in architecture.md)
- ADR-068 training-data folder by voice name, identity by UUID; one-time move; no delete.
- ADR-069 progress and histogram as pure functions; MIN 30; cache per take change.
- ADR-070 microphone rule by cpal description and input config.
- ADR-071 Choice model; provider fields from offers; default D72; create uses quoted values.
- ADR-072 forecast = existing formulas + upload, range x0.7..x1.5; per-GPU speed; Check costs never rents.
- ADR-073 Save text (atomic) and reformat (pure, refuses on errors); script document download replaces open.
- ADR-074 render form shares the rental Choice model; training-only options not shown.

## NFR targets (0.5.0)
- Recording screen repaint: meter 20 Hz as 0.4.0; bar and style row recomputed only on take change; <1 ms for 1,000 sentences [estimate].
- Histogram of a 60 s take: one pass, <10 ms [estimate].
- Start-up scan of training-data: <100 ms for 100 voices [estimate].
- Save text of 1,000 turns: <100 ms [estimate]; reformat <50 ms for 1,000 turns (same as parse target).
- Check costs: pure calculation <1 ms; offers call bounded by the 0.4.0 provider timeouts.
- Reliability: no take lost by rename, migration or missing folder (tests); migration never deletes; renames atomic per step.
- Privacy: takes are the owner's voice; they stay in the data folder (0700), outside git; never sent except to the rented machine of the training they belong to (unchanged).
- Portability: Save dialog and Microphone rule tested headless; real behaviour checked on the owner's laptop (Linux) and by CI build on macOS and Windows (untested there, R-S38).
- Supply chain: no new crate. MSRV unchanged (1.100). `cargo deny` gate unchanged.

## Risks
- R-S35 Migration moves the owner's takes; mitigation: move not copy, per voice, atomic rename, verified by file count in a test; owner backs up before the first 0.5.0 start (owner note).
- R-S36 Hand renames or copies of folders: found by UUID; duplicates refused (tests).
- R-S37 Microphone rule on ALSA virtual entries (T74) unproven on the laptop.
- R-S38 Save dialog and open behaviour on macOS and Windows untested (CI build only).
- R-S39 Layout of the new recording step not seen on screen (R24); egui_kittest checks sizes and labels headless only.
- R-S40 Forecast wrong (R7): range shown, "estimate" label, measured speed per GPU after first training.
- R-S41 Provider lists change between offer and rental: quote binds the values; a changed value refuses the rental (no spend).

## Ordered implementation steps (for the Principal Engineer)
1. `store`: `training_data()` path; voice-name validation reuse of REQ-051 rule (`actors` name rule shared). Test: `voice_names_are_safe_path_components` (REQ-122).
2. `recording::folder` (new): scan by UUID, migration `recordings/` -> `training-data/`, missing and duplicate handling. Tests: `takes_folder_is_found_by_voice_id_after_a_hand_rename` (REQ-121), `migration_moves_each_voice_once_and_keeps_takes` (REQ-121), `missing_folder_is_reported_not_crashed` (REQ-121), `duplicate_voice_folders_are_refused` (REQ-121).
3. `recording::folder` rename with refusal of used names. Tests: `rename_keeps_takes_and_updates_set_name` (REQ-122), `rename_refuses_name_used_ignoring_case` (REQ-122), `interrupted_rename_is_repaired_at_next_scan` (REQ-122).
4. `recording::progress` (pure): buckets, bar sections, `next_missing`. Tests: `bar_sections_follow_minimum_and_completion` (REQ-124), `style_colours_red_yellow_green` (REQ-125), `resume_starts_at_first_sentence_without_take` (REQ-121).
5. `audio::check::level_histogram`. Test: `histogram_bins_and_peak_of_a_take` (REQ-126).
6. `recording::device`: microphone rule with the `Capture` trait fake. Tests: `only_microphones_are_listed` (REQ-123), `device_in_use_is_marked_and_listed_once` (REQ-123), `empty_rule_falls_back_to_all_inputs` (REQ-123).
7. `app::voices`: services for the new recording step (bars, style row, sentence panel, rename, external download). Tests: `recording_step_reports_bar_and_panel` (REQ-020), `rename_through_app_service` (REQ-122).
8. `ui` recording step: bar, style row, sentence panel, histogram, Record externally section (collapsed), no open button. Tests (egui_kittest, headless): `recording_screen_shows_bar_style_row_and_panel` (REQ-020, REQ-124, REQ-125, REQ-126), `record_externally_offers_download_only` (REQ-127), `download_copies_script_document` (REQ-118).
9. Script document: stop showing in the recording step; keep writing at creation; read-back per Q3. Tests: `script_document_written_at_voice_creation` (REQ-117), `external_download_uses_chosen_path` (REQ-118).
10. Form model (`app`): `Choice<T>`, provider lists from offers, D72 default, `last_rental` memory. Tests: `default_prefers_last_settings_that_fit` (REQ-130), `options_come_from_the_offers` (REQ-130), `provider_without_a_field_follows_Q1` (REQ-130), `rental_uses_quoted_values_only` (REQ-130).
11. `cost::forecast` and Check costs service; `training_speed` per GPU (T80). Tests: `forecast_has_parts_and_range` (REQ-131), `assumed_speed_label_for_unmeasured_gpu` (REQ-131), `measured_speed_used_only_for_same_gpu` (REQ-131), `check_costs_creates_nothing` (REQ-131, REQ-010; fake servers count zero creates).
12. Training and render popups (`ui/training.rs`, `ui/encode.rs`): one line of training options (REQ-128), model and advanced options line with hover text (REQ-129), dropdowns and Check costs (REQ-095, REQ-132). Tests: `training_popup_has_one_line_of_options` (REQ-128), `advanced_options_have_hover_text` (REQ-129), `render_form_shows_rental_options` (REQ-132).
13. `text::render` and `text::reformat`. Tests: `reformat_keeps_turns_and_marks_only` (REQ-134, REQ-046), `unreadable_text_is_not_changed` (REQ-134, REQ-043), `render_round_trips_each_format` (REQ-046).
14. Save text: save dialog, atomic write, buffer unchanged. Tests: `save_text_writes_current_format_and_keeps_buffer` (REQ-133), `save_is_atomic` (REQ-133).
15. Fake servers (testkit) count creates for the Check costs and form tests; no network. Test: covered by 11.
16. Gate (Principal Engineer VERIFY): fmt, clippy, coverage >= 85 %, feature coverage 100 % (every new `implemented` REQ needs `// covers:`).

## Open questions: settled by the owner (REFINE)
- Q1 SETTLED = A: REQ-130 provider field with no choice shows read-only "provider decides: <stated value or not stated>"; the quote names the value. App-owned fields (max price, max run time, waiting time, detail, passes, speech model) stay the app's own dropdowns (T75). Reading kept for the product manager.
- Q2 SETTLED = A: takes of a deleted voice stay in training-data, listed as "takes without a voice" with a "Delete takes" action and confirmation (T71).
- Q3 SETTLED = A: edits made to `script.md` outside the app count: read when the recording step opens, at training and at import matching; errors listed under Record externally (T77).
- No open owner question remains for 0.5.0.

## Owner checks (not testable here)
- R24/R27 screen check of the recording and training screens on the laptop; microphone list (T74).
- One Check costs estimate compared with the billed amount (REQ-131) after a real run.
- Back up `~/.local/share/voice-podcast/recordings/` before the first 0.5.0 start (migration, R-S35).

## Future work (architect, PLAN)
- Per-GPU speed table (only one measured GPU per laptop in 0.5.0).
- Bundled upload speed measurement (2.5 MB/s is an estimate).
- Accessibility tree for the recording step (R-S22, unchanged).
- Product manager to confirm the reading of REQ-132 (render form shows rental options only, T79) and of REQ-130 (app-owned fields are not provider choices, T75).
