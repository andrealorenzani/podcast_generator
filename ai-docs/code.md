# Code notes

## Index of docs/code*.md

- docs/code.md § Code — L1-8 (8 lines)
- docs/code.md § Build and run — L9-35 (27 lines)
- docs/code.md § Test — L36-59 (24 lines)
- docs/code.md § Conventions — L60-71 (12 lines)
- docs/code.md § Python files — L72-82 (11 lines)
- docs/code-modules.md § Code: modules and patterns — L1-2 (2 lines)
- docs/code-modules.md § Layers — L3-9 (7 lines)
- docs/code-modules.md § Modules — L10-35 (26 lines)
- docs/code-modules.md § Main patterns — L36-127 (92 lines)
- docs/code-modules.md § Text actions in the editor (0.7.1) — L128-137 (10 lines)
- docs/code-modules.md § Emotion tags and the voice folder (0.6.1) — L138-145 (8 lines)
- docs/code-modules.md § No server — L146-151 (6 lines)

## Module map (src/)

- lib.rs (forbid unsafe), main.rs (calls launch::main). launch.rs: Options (`--data-dir`, `--install-launcher`, `--version`, `--help`), real_parts (SystemKeyring::vast() + provider_keyrings for GPU.ai/Packet.ai/RunPod, `cloud: RealProviders`), InstanceLock (File::try_lock; Instance::{First, AlreadyRunning}), run(options, parts, window) = project-folder check, launcher, single instance, ensure_launcher, warn_before_expiry, catch_up thread, then `window(app)` (= ui::run).
- ui.rs (Studio: state + draw + pump; `Pick` for the file dialog; `Areas` of the last frame; run() = eframe). ui/: task.rs (Tasks: worker thread -> apply closure over mpsc, panics caught), util.rs (Value helpers, colours, number parsing), editor.rs (Edit: debounce parse 300 ms / save 700 ms, per-line colours via TextEdit layouter, find/replace, new turn with UTF-16 cursor), home.rs (actors side panel RIGHT, ActorForm, previews), jobs.rs (Machines banners, job cards, costs; destroy takes (provider,id)), settings.rs (provider key fields, limits, pronunciations, disk, quit), voices.rs (tabs Record/Send/Progress/Choose/Voices, script section, imports, missing list), training.rs, rent.rs (Panel: form, offers with Provider column, quote with risks + "I accept this risk"), encode.rs. Server data is `serde_json::Value` (App views serialised). Audio is played by opening the file in the system player (App::open_file -> System::open_path).
- providers.rs: ProviderKind {Vast, GpuAi, PacketAi, RunPod} (serde lowercase, ALL, code, from_code, note), Capabilities {deadline: Deadline::{InstanceKey, Server{shared}, ScriptExit, Nothing}, billing, verified_live, access: Access::{OneOff, Standing}}, needs_risk_confirmation(), risks(). providers/http.rs: ApiClient (https or 127.0.0.1 only, no redirects, retry on idempotent calls, key redaction), numeric_id (sha256 -> < 2^53), rows/as_text/amount/rfc3339. providers/{gpuai,runpod,packetai}.rs: adapters implementing vast::CloudApi, one `BASE_URL`, parse defensively. Vast stays in vast.rs.
- vast.rs: CloudApi trait (search_offers, create_instance(CreateSpec{.., public_key, max_seconds, wait_seconds}), list_instances, destroy_instance, charges, credit, defaults standing_key() and forget(label)), Offer.provider.
- app.rs: Parts (outside traits; provider_keyrings), App (new() recovers .part takes), key_store/set_provider_key/keyed_providers, overview, settings, actors, ensure_launcher, open_file. app/episodes.rs: voices resolution, preview, speed check, encode, lines, export. app/voices.rs: recording, ScriptView/voice_script/reset_script/open_script, import_file (64 KiB pieces, limit-injectable import_file_limited), choose/export. app/cloud.rs: CloudProvider::connect(kind,key), RealProviders, search() over keyed providers (OfferRef{provider,id}), training_offers/quote/start_training(quote,upload,risk), render_offers/cloud_quote/cloud_encode(.., risk), confirm() refuses without accept_risk BEFORE consuming the quote. app/instances.rs: instances/instances_of(kind), destroy_instance(provider,id), catch_up -> catch_up_provider(kind, records) (calls api.forget), costs.
- recording.rs (+ device.rs cpal: Candidate/Direction/Kind -> `microphones()` pure rule, Listing{devices, note}; take_file.rs; scripts.rs: 11 styles x 30 sentences x it/en; folder.rs: training-data scan/locate/create/save/migrate/repair_names/rename/troubles/start_again/orphans/delete_voice/delete_takes, `.index.json` copy of set.json; progress.rs: pure completion/next_missing, MIN_PER_STYLE 30). RecordingSet.deleted (serde default). DataDir::recording(id) = folder::locate (cache `folders` Arc<Mutex<HashMap>>; miss -> scan; none -> `training-data/<uuid>` that does not exist). create_set validates the name with actors::validate_name (no spaces). recording/script_doc.rs: script.md (`## Italiano`/`## English`, `# <Style>: <direction>`, `- sentence`), hand-written line parser, ids built-in if text unchanged else `{lang}-{style}-e{sha256[..8]}`, 4 MB / 400 char caps, write refuses overwrite without flag, sentences(data,set,language) falls back to built-in.
- text/ (parse, overlap/interrupt marks, insert_turn, rename_in_text; plain, yaml (hand written), xml), audio.rs + audio/{check,export,decode,cut,timeline}.rs, engine.rs, generation.rs, imports.rs (Script::new(data,set,language), Upload::with_limit), training.rs (+choices, readiness), rental.rs (onstart(kind, key, max, wait): Vast timer / RunPod ssh+wait+exit 0 / GPU.ai ssh+sleep loop / Packet.ai empty; Rental::run records provider, uses api.standing_key()), rental/{record,transfer}.rs (Record.provider), cost.rs (Quote.deadline_hours, risks, needs_risk_confirmation; GPU.ai worst case = price x ceil(max+wait) hours; QuoteBook::needs_risk_confirmation(id); Ledger), ssh.rs, cloud_render.rs, voices.rs, models.rs, jobs.rs, python_env.rs, store.rs (provider_key_file), secrets.rs (SystemKeyring{service,user}: vast() / of(kind)), settings.rs, actors.rs, episode.rs, system.rs (open_path), error.rs.
- choices.rs: Choice<T>{options, default, source Provider|App, read_only "provider decides: ..."}, Choices, best_offer(offers, last_rental), build(offers, keyed, rental, best). cost.rs: forecast(Work{setup,work,download,upload_bytes,basis}, offer, disk, model_gb) -> Forecast{hours, low/high (0.7/1.5), parts, cost(_low/_high), basis}. settings.rs: Config.training_speed {gpu, hours_per_epoch} (+ legacy training_hours_per_epoch read-only fallback, cleared by remember_speed), last_rental (set in App::confirm). app/cloud.rs: CostCheck, check_costs_training/render (offers read-only, zero creates), Offers.choices. text/render.rs: render(turns, format), reformat(text, from, to, actors). app/voices.rs: StepView, Histogram, TrainingDataView, recording_step (repairs names, bar, next), take_histogram, rename_voice, delete_recording_voice, delete_takes, start_again, download_script (open_script removed). app/episodes.rs: reformat_text, save_text_file (write_atomic). ui/record.rs: recording step (bar painter, style buttons with neon outline, histogram widget, Record externally). ui.rs Pick::{DownloadScript, SaveText} use the save dialog.
- 0.6.0: audio/clean.rs (HighPass, ProfileBuilder -> NoiseProfile, Gate, trim_plan, gain_for, clean_file(raw,out,free)->CleanReport{verdict Ok/Clipped/TooQuiet/Silent/NoPause,...}; side files `.clean.part`/`.clean.tmp`; constants one block, CLEAN_VERSION 1; realfft direct dep). recording.rs: Take.clean Option<CleanRecord>, clean_name, training_path (copy if present), clean_take (updates takes.json under the module LIST lock). App::request_clean/clean_queued (queue Mutex, Kind::Clean job drains it; refused submit is fine), take_files diff after import. settings Config.clean_takes (manual Default = true), SettingsChange.clean_takes. app/offers.rs Board/Run/ProviderLine (pure, `Instant` injected), App.offers, start_offer_search/spawn_search/start_training_search/renew_training_offers/renew_render_offers/provider_lines, cloud.rs search -> provider_offers (cache 600 s, same OfferFilter) , Offers.providers, CostCheck.providers. Error::RateLimited{name,seconds} from providers/http.rs retry_after (+ vast.rs). ui: settings checkbox, record.rs clean_reason, rent.rs provider_notes/Panel::refresh_offers/providers, Studio::follow_offers (offers_seen), home.rs Train click -> start_training_search, show_*_offers renew first. testkit: FakeCloud set_search_delay/fail_search_of/searches, Kinded wrapper per ProviderKind, servers::throttled/Reply.retry_after.
- testkit.rs (+ testkit/cloud.rs FakeCloud + FakeVastServer on axum, testkit/servers.rs: FakeServer on std TcpListener, fakes gpuai()/runpod()/packetai() keyed `good-key`).

- 0.7.1: ui/edit_actions.rs (EditAction, insert_key_action(key, modifiers, windows), handle_insert_keys, run — must be called before the TextEdit is drawn, keeps_selection); ui/editor.rs draw_text_box/draw_text_menu, Edit.action + Edit.menu_selection. Test map REQ-157: ui/edit_actions.rs tests, ui/tests.rs (copy_and_cut.., shift_insert.., paste_inserts.., pasted_unknown.., select_all_and_delete.., undo_and_redo.., context_menu.., clipboard_feature_is_enabled..; helpers frame_with, editing_at, choose_in_menu, painted). Status of REQ-157 stays planned until the owner accepts it (PM).

## Patterns and why

- Domain code is synchronous (std threads, reqwest::blocking). The window thread never waits for the network: slow calls go through ui::task::Tasks.
- Every outside effect behind a trait so tests never spend money or need hardware. All providers share the vast::CloudApi trait (u64 ids; text ids of the new providers become u64 with numeric_id and the adapter lists again to find the real one).
- Per-provider differences live in ONE table (ProviderKind::capabilities) and in rental::onstart; the rest of the flow is common. A provider that lacks the timer, the bill reading or live verification needs the owner's risk confirmation each rental (Quote.needs_risk_confirmation; Vast never).
- Destroy-and-confirm lives only in rental.rs; never create instances elsewhere.
- Instance label `voice-podcast-<job>` is how lost create answers and leftovers are found (also Packet.ai catch-up by name, GPU.ai key name).
- Record (with provider) saved before create_instance, removed only after destroy is confirmed. Success: finished=true saved, then close (catch_up retries the destroy; not for 0.2.0 records, window_hours == 0). Errors destroy, except once the remote job is done (Outlook.results_ready) and now < Record::latest_end(): kept (still_rented). deadline() = ready_at+window once known, else started+max_hours. latest_end() adds the window while ready_at is unknown and uploaded. Past it: expired() closes and sets ledger Entry.lost. Resume: destroys on success, cancel, Outlook.lost or past latest_end. catch_up marks lost when the instance of an uploaded, unfinished record is gone; per provider it calls api.forget(label) (GPU.ai removes the one-off key).
- Timer: rental::timer_script (Vast, with instance key); RunPod exits the script at the end of the window (restarts NEVER, terminateOnExit); GPU.ai relies on `auto_terminate_hours = ceil(max+wait)` shared deadline; Packet.ai has no timer (laptop destroys only). Never `stopAt` on RunPod (stopped pods keep billing disk).
- Owner decision (0.3.0): a finished machine waits the full window, even past max_hours; Quote.worst_case_cost = estimate_total(max_hours + wait); default spending_limit 6 USD.
- App::warn_expiring (30 min, once per job) is run every minute by launch.rs.
- Key never inside a git tree: secrets::inside_project guards the file fallback and launch::run. Keyring entries: Vast `voice-podcast`/`vast-api-key` (unchanged); others `voice-podcast/<code>` user `api-key`; file fallback `<root>/<code>.key`.
- No listener: tests/no_listener.rs scans src/ (not testkit) for TcpListener/axum/hyper; axum+tokio are dev-dependencies only (FakeVastServer).

## Conventions

SPDX header; errors via error::{invalid, refused, failed}; messages tell the owner what to do; write_atomic for every file; ids are UUIDs (store::parse_id) before touching paths. New provider code never logs or serialises a key (Secret).

## Test strategy

- Unit tests in each module; big ones in sibling `tests.rs`. Flows: app/tests.rs; UI: ui/tests.rs runs egui frames headlessly (`ctx.run_ui`, `output.textures_delta.clear()`), calls the Studio methods a click would call, `Tasks::wait()` for workers; providers: providers/tests.rs against testkit::servers fakes (loopback), http.rs unit tests; fakes: testkit.rs + testkit/cloud.rs (FakeCloud used for any provider: SharedCloud.connect ignores the kind), FakeSystem.opened().
- testkit::recorded_set and ready_set (122 clips, Italian only: set `training.english = false` in UI tests). `[profile.test] opt-level = 2` keeps them fast.
- FakeShells behaviour: stall + finish_job(), damaged_uploads, cut_downloads, damaged_downloads, fetched_offsets().
- tests/secret_scan.rs (scans the whole folder; also provider-key shapes, REQ-114; .gitignore names, REQ-116), tests/no_listener.rs (REQ-001).
- Run: `scripts/limited.sh cargo test --lib -- <module>::`. Last full run (0.4.0): 264 lib tests, 91.6% lines. 0.5.0 specific runs only (no full run yet): app::, ui::tests, recording::, imports::, text::, audio::, training::, cost::, choices::, cloud_render:: pass; fmt and clippy -D warnings clean.
- Test files added in 0.5.0: src/app/recording_tests.rs, src/app/cost_tests.rs; folder tests in recording/folder.rs; progress in recording/progress.rs; choices.rs; text/tests.rs (render/reformat); ui/tests.rs (recording screen, popups).

## Known debt

- Never run against real things: Qwen3-TTS, remote/*.py, pip install in the pinned image, live Vast.ai, **live GPU.ai, Packet.ai and RunPod** (every field name, path and unit in providers/*.rs comes from public API pages, not a live answer: GPU.ai cost_cents assumed USD; RunPod billing path and fields; Packet.ai launch-options shape; hence needs_risk_confirmation), a real sound card, a real window with a GPU (tests draw frames without painting).
- macOS .app zip and Windows .lnk zip built by CI only, untested, unsigned (the .lnk target is the file name only). Installers later.
- Estimates are guesses: training::ASSUMED_HOURS_PER_EPOCH, model_gb, setup/download hours.
- A panic while fetching still destroys the machine (Guard).
- macOS/Windows sleep blocking uses helper programs; never compiled or run there.
- Import thresholds PAUSE_DBFS, PAUSE_SECONDS, MATCH_RATIO are estimates.
- A download still running at the end of the wait is cut (no extension).
- Packet.ai: no bill reading (estimate only), no timer; needs the owner's `~/.ssh/id_ed25519` registered in its console.
- Markdown reader is hand-written (no pulldown-cmark): list items `- ` only, no nesting, no numbered lists.
- Desktop file name stays `voice-podcast.desktop` (plan said podcast-generator.desktop).
- UI: no real audio output (opens the system player); huge episode texts re-laid out each frame by the TextEdit layouter.
- Largest files: ui/voices.rs, app/cloud.rs, imports.rs, rental.rs.

## Gotchas

- egui 0.38 TextEdit collapses its selection on every frame it is not focused (click on a menu), and any pointer button press moves the cursor; egui's redo is dropped by any cursor change (state = cursor + text). Changes within ~1 s are one undo step (headless tests advance 1/60 s per frame).
- Events pushed after the TextEdit is drawn are lost: queue them and run at the next frame, before it.
- eframe `clipboard` feature off = stub clipboard (paste empty, cut loses text); guarded by a test reading Cargo.toml. It pulls arboard/smithay-clipboard; clipboard-win is BSL-1.0 (deny.toml).

- rust-version 1.100 = toolchain of the quality gate (ADR-034).
- eframe 0.38: `App::ui(&mut self, ui, frame)` (not update), `Panel::right/bottom/top`, `ctx.run_ui(RawInput, |ui| ..)`; a headless frame must call `output.textures_delta.clear()` or the drop panics. `egui::Rect` has no Default.
- Linux build needs libasound2-dev, libdbus-1-dev and the window libraries (libxkbcommon, wayland, X11, GL); CI installs them.
- `keyring` crate cannot be used without zbus: secrets.rs uses keyring-core + one store crate per OS. `cargo deny check` (deny.toml) runs in CI. Windows CI sets AWS_LC_SYS_PREBUILT_NASM.
- Python files are embedded from src/python; remote bundle takes only models.json, speech.py, remote/, finetuning/ (training::write_remote_scripts).
- quick-xml 0.42 names are &str.
- A shell `cd` into the cargo registry with a glob can be blocked by the auto-mode deny rule on keyrings: use explicit paths.

## Requirement -> test files

- REQ-001: app/tests.rs, launch.rs, tests/no_listener.rs, ui/tests.rs
- REQ-002: rental/tests.rs, secrets.rs, ui/tests.rs, vast/tests.rs
- REQ-003: app/tests.rs, settings.rs
- REQ-004: python_env.rs
- REQ-005: app/episodes.rs, app/tests.rs, engine.rs
- REQ-006: models.rs, settings.rs
- REQ-007: app/episodes.rs, generation.rs
- REQ-008: recording/scripts.rs, text/normalize.rs
- REQ-010: app/tests.rs, cost.rs, providers/tests.rs
- REQ-011: app/tests.rs, cost.rs, providers/tests.rs, rental/tests.rs, settings.rs, vast/tests.rs
- REQ-012: app/tests.rs, cloud_render/tests.rs, rental/tests.rs, training/tests.rs, vast/tests.rs
- REQ-013: providers/tests.rs, rental/tests.rs
- REQ-014: app/tests.rs, rental/tests.rs, vast/tests.rs
- REQ-015: app/tests.rs
- REQ-016: app/tests.rs, vast/tests.rs
- REQ-020: app/tests.rs, recording.rs, ui/tests.rs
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
- REQ-031: app/tests.rs, jobs.rs
- REQ-032: app/tests.rs, training/tests.rs
- REQ-033: app/tests.rs
- REQ-034: models.rs, training/tests.rs, voices.rs
- REQ-035: ui/tests.rs, voices.rs
- REQ-036: app/tests.rs, recording.rs, training/tests.rs
- REQ-037: app/tests.rs, training/tests.rs
- REQ-038: imports/tests.rs, recording.rs, voices.rs
- REQ-039: app/tests.rs, cloud_render/tests.rs, voices.rs
- REQ-040: ui/tests.rs
- REQ-041: episode.rs, text/tests.rs, ui/tests.rs
- REQ-042: text/tests.rs, ui/tests.rs
- REQ-043: text/tests.rs
- REQ-044: text/tests.rs
- REQ-045: text/tests.rs
- REQ-046: text/tests.rs
- REQ-047: text/tests.rs
- REQ-048: text/tests.rs
- REQ-049: text/tests.rs
- REQ-050: text/tests.rs
- REQ-051: actors.rs
- REQ-052: app/tests.rs
- REQ-053: episode.rs, text/normalize.rs, text/split.rs
- REQ-060: actors.rs
- REQ-061: actors.rs
- REQ-062: actors.rs, app/tests.rs
- REQ-063: actors.rs, text/tests.rs
- REQ-064: actors.rs, engine.rs
- REQ-065: app/tests.rs, engine.rs
- REQ-070: app/tests.rs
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
- REQ-081: app/tests.rs, cloud_render/tests.rs, rental/tests.rs
- REQ-082: app/tests.rs, cloud_render/tests.rs, generation.rs
- REQ-083: app/tests.rs, cloud_render/tests.rs
- REQ-084: app/tests.rs, cloud_render/tests.rs, vast/tests.rs
- REQ-085: recording.rs, recording/take_file.rs
- REQ-086: recording.rs, recording/scripts.rs, training/tests.rs
- REQ-087: app/tests.rs, recording.rs, recording/scripts.rs, training/readiness.rs
- REQ-088: app/tests.rs, training/readiness.rs, training/tests.rs
- REQ-089: rental/transfer.rs, training/tests.rs
- REQ-090: app/tests.rs, cost.rs, rental/tests.rs, training/choices.rs, training/tests.rs, ui/tests.rs
- REQ-091: app/tests.rs, cost.rs, vast/tests.rs
- REQ-092: app/tests.rs, rental/tests.rs, rental/transfer.rs, training/tests.rs
- REQ-093: launch.rs, secrets.rs, tests/secret_scan.rs
- REQ-094: app/tests.rs, cost.rs, providers/tests.rs, rental/tests.rs, vast/tests.rs
- REQ-095: app/tests.rs, cloud_render/tests.rs, cost.rs, training/choices.rs, vast/tests.rs
- REQ-096: generation.rs, text/tests.rs
- REQ-097: audio/timeline.rs, generation.rs
- REQ-098: text/tests.rs
- REQ-099: app/tests.rs, audio/decode.rs, imports/tests.rs, ui/tests.rs
- REQ-100: app/tests.rs, audio/cut.rs, engine.rs, imports/tests.rs
- REQ-101: imports/tests.rs, ui/tests.rs
- REQ-102: app/tests.rs, rental/tests.rs
- REQ-103: app/tests.rs, rental/tests.rs
- REQ-104: app/tests.rs, cost.rs, providers/tests.rs, rental/tests.rs
- REQ-105: app/tests.rs, providers/tests.rs
- REQ-106: cost.rs, providers/tests.rs, rental/tests.rs, ui/tests.rs
- REQ-107: ui/tests.rs
- REQ-108: app/tests.rs, providers/tests.rs
- REQ-109: providers/tests.rs
- REQ-110: providers/tests.rs
- REQ-111: providers/tests.rs
- REQ-112: app/tests.rs, providers/tests.rs
- REQ-113: app/tests.rs, providers/tests.rs, ui/tests.rs
- REQ-114: providers/tests.rs, tests/secret_scan.rs, ui/tests.rs
- REQ-115: providers/tests.rs
- REQ-116: tests/secret_scan.rs
- REQ-117: recording/script_doc.rs, ui/tests.rs
- REQ-118: ui/tests.rs
- REQ-119: recording/script_doc.rs, ui/tests.rs
- REQ-120: ui/tests.rs

## 0.5.0 requirement -> test map

- REQ-020: app::recording_tests::recording_step_reports_bar_and_panel, ui::tests::recording_screen_shows_bar_style_row_and_panel (+ older ui::tests::recording_screen_shows_meter_and_missing_minutes)
- REQ-095, REQ-130: choices::tests (default_prefers_last_settings_that_fit, options_come_from_the_offers, provider_without_a_field_follows_q1), app::cost_tests (rental_uses_quoted_values_only, offers_start_from_the_last_rental_and_fill_the_dropdowns)
- REQ-117, REQ-118, REQ-127: ui::tests (script_document_written_at_voice_creation, external_download_uses_chosen_path, record_externally_offers_download_only)
- REQ-121: recording::folder::tests (found by id, migration x2, missing, duplicates), recording::progress::tests::resume_starts_at_first_sentence_without_take, app::recording_tests::old_takes_folders_move_at_start_and_no_take_is_lost, script_edits_outside_the_app_count (Q3)
- REQ-122: folder tests (safe names, rename x3, deleted voice), app::recording_tests (rename, takes without a voice), ui::tests::rename_and_delete_voice_from_the_recording_step
- REQ-123: recording::device::tests (3). REQ-124/125: recording::progress::tests. REQ-126: audio::check::tests::histogram_bins_and_peak_of_a_take + the screen test
- REQ-128, REQ-129: ui::tests::training_popup_has_one_line_of_options, advanced_options_have_hover_text. REQ-131: cost::tests::forecast_has_parts_and_range, app::cost_tests (check_costs_creates_nothing, assumed_speed_label..., measured_speed_used_only_for_same_gpu, the_old_speed_key_is_read_once_and_replaced). REQ-132: ui::tests::render_popup_shows_window_and_worst_case, app::tests::a_half_done_episode...
- REQ-133: app::recording_tests::save_is_atomic, ui::tests::save_text_writes_current_format_and_keeps_buffer. REQ-134: text::tests (render_round_trips_each_format, reformat_keeps_turns_and_marks_only, unreadable_text_is_not_changed), ui::tests::a_format_change_rewrites_the_text_or_shows_the_problem

## 0.5.0 debt and gotchas

- Deviations from the plan: Choice is generic but the form (ui) reads it as JSON; text::reformat takes the actor names (plain text needs them); Check costs is its own button next to "Show offers and cost"; render upload is 100 MB per voice (estimate); resumed trainings (take_up) write the speed with the GPU of the last confirmed rental.
- Migration names: a 0.4.0 voice name that breaks the actor rules is made valid (`My voice!` -> `My_voice_`) and set.json is rewritten; a taken name leaves the old folder and lists a problem.
- Test helpers recorded_set/ready_set both create "Andrea": one set per DataDir (names are unique ignoring case).
- R-S37 done: raw ALSA names (hw:, plughw:, sysdefault:, front:, surround, dsnoop:, iec958:, hdmi:, usbstream:) are moved to Listing.hidden when a named microphone is listed; the default stays; the UI re-adds a hidden one only if it was the chosen device. Not tried on real hardware.
- Layout of the new screens was never seen on a screen; headless frames only (R-S39).
- ui/voices.rs was split: the recording step is ui/record.rs.

## 0.6.0 requirement -> test map and debt

- REQ-135: audio::clean::tests (highpass, gate, trim, gain, reservoir, raw_take_untouched, other_rates), recording::folder::tests::count_wavs_ignores_clean_copies, training::tests::training_uses_clean_copy_when_present, app::tests::take_saved_starts_one_clean_job_and_recording_is_not_delayed
- REQ-136: settings::tests::cleaning_is_on_by_default_also_in_an_old_config, app::tests::switch_off_makes_no_copy, training::tests::old_take_without_clean_record_loads, audio::clean::tests::no_partial_file_left_on_disk_full, ui::tests::settings_switch_shows_default_on
- REQ-137: audio::clean::tests (silent, clipped, too_quiet, gain_capped, no_pause), training::tests::a_clip_trimmed_under_three_seconds..., ui::tests::recording_step_shows_quiet_take_reason
- REQ-138: app::offers_tests (train_click_starts_search_in_background, search_creates_nothing, a_search_with_the_same_choices_is_not_repeated), app::offers::tests::one_search_per_provider_at_a_time, ui::tests::train_click_starts_search_in_the_background_and_the_form_follows
- REQ-139: app::offers::tests (stale_result_dropped, renewal_keeps_last_list_updating, two_searches_are_spaced), app::offers_tests (send_renews_and_keeps_quote_valid, vanished_offer_gives_gone_message), providers::tests::rate_limit_honours_retry_after_capped, ui::tests::dropdown_shows_updating_marker
- REQ-140: app::offers_tests (failing_provider_shows_own_error_others_listed, no_key_no_search), ui::tests::failed_provider_line_others_listed
- Debt 0.6.0: filter constants never heard on real voices (R28, owner listens); the cleaning speed/memory is not measured (R-S49); the verdict is one of five (a take both clipped and too quiet shows the first); the UI does not show a progress/stop for Clean jobs beyond the job card; "Send to Vast.ai" label in the encoding popup stays (D80); selected takes use the copy whenever it exists, even if the switch is turned off later; no full-suite run yet (specific runs only: audio::, recording::, training::, settings::, app::, ui::tests, providers::, vast::, rental::, cloud_render::, choices::, cost::, jobs::, imports::, fmt, clippy clean).

## 0.6.1 requirement -> test map, notes and debt

- REQ-143: text::tests (an_emotion_tag_is_read_in_the_three_formats, an_unknown_or_doubled_emotion_tag_is_an_error). REQ-134: text::tests::rewriting_the_format_keeps_the_emotion_tags.
- REQ-144: generation::tests::a_tagged_line_gets_its_style_clip_and_untagged_keys_do_not_change, voices::tests::the_reference_clip_is_the_take_nearest_to_six_seconds, cloud_render::tests::tagged_lines_carry_..., training::tests (choose: no clip for 14.9 s takes).
- REQ-146: voices::tests (the_folder_holds_the_style_clips_and_a_note..., export_and_import_carry_the_listed_files_only). REQ-147: voices::tests::the_voice_folder_is_readable_only_by_the_owner (unix only).
- REQ-141, 142, 148: tests/guides.rs (README TOC first chapter + anchors, Usage link, script guide needles, training guide `## Step 1..8` and the word "estimate"). REQ-145, 142: text::tests::the_script_guide_examples_... (blocks opened by ```example parse with no diagnostics, every `[tag]` is in the guide).
- Code: text/mod.rs (Leading, take_marks, emotion_tag(s)), text/xml.rs (emotion attr), render.rs (tag), voices.rs (Candidate, choose_references, install_with_references, StyleSet, make_private, how_to_load, FileSum.size), engine.rs (Emotion, StyleReference; render has a 4th argument), generation.rs (ResolvedVoice.styles, .emotion()), speech.py (styled(), speak(style=)), remote/render.py.
- Deviations/debt: description actors are resolved as cloned voices from their preview clip, so a tag changes nothing for them (the design instruction is applied only when the Design voice is loaded directly); trained-voice tags load the base model lazily next to the checkpoint (memory use not measured, [verify live, owner]); voices made before 0.6.1 have no clips (default reference). Windows: modes skipped.

## 0.7.0 episode generator (outside src/)
- Files: `.claude/commands/generate-episode.md` (documenter loop), `.claude/agents/episode-actor.md` (haiku, WebSearch/WebFetch only), `scripts/episode.sh` (inputs, actors, slug, append, words, status, script, check-script, check-privacy; exit 0/1/2), `tests/episodes.rs` (cfg unix), fixtures `tests/fixtures/episodes/` (fake Alice/Bob, `script-*-bad.txt`). Record = tab-separated `n speaker to kind emotion sentence`; bracket tags live in their own field, so `words` never counts them.
- REQ-149: inputs_refuse_missing_or_invalid_input. REQ-150: actors_come_only_from_the_actor_folder_and_the_first_is_host. REQ-151/152: text checks of the command and actor files. REQ-153: append_accepts_one_sentence_per_turn_and_records_interrupts. REQ-154: status_wraps_at_90_and_forces_close_at_110_percent. REQ-155: script_is_written_with_the_guide_rules_and_passes_the_app_parser, slug_summarises_topic_and_never_overwrites. REQ-156: private_folder_is_git_ignored_and_actor_files_are_not_in_repository.
- Debt: live run (resumable actors via SendMessage, cost) not verified; helper `kind` adds `overlap` (not in ADR-087) so the script can carry `[overlap]`; check-script also rejects any bracket inside the text (stricter than the app).
