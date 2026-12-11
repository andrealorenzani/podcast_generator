# Technical plan 0.4.0 (PLAN 2026-12-11, REFINE 2026-12-11 with the owner's answers; owner's request; AI-only, owner: architect)

Scope: (a) native Rust UI replacing the web page (REQ-001, REQ-107); (b) GPU.ai, Packet.ai, RunPod as providers under the rental rules (REQ-108..116); (c) git-ignored provider comparison; (d) script as one markdown document (REQ-117..119). Provider facts and per-provider rules: ai-docs/architecture-providers.md. ADRs 049-067 in ai-docs/architecture.md.

## Decisions (T52-T71)
- T52 UI toolkit: egui 0.38.0 + eframe 0.38.0 (MIT OR Apache-2.0), `default-features = false`, features `glow`, `x11`, `wayland`, `clipboard`, `links` (names to confirm at build). No `wgpu`, no `accesskit` (ADR-046). Consequence: no screen-reader support in 0.4.0 (R-S22).
- T53 Single window, screens as Rust functions (`ui/` module), no HTTP: the former web routes become typed service calls in `app/`; progress read from shared job state each frame; repaint requested by jobs on change and at most once per second while a job runs; the recording meter at 20 Hz while recording.
- T54 Dialogue editor: `egui::TextEdit::multiline` with a `layouter` that colours each actor's span and marks diagnostic lines; per-paragraph galley cache keyed by text hash; parsed turns from `text` reused.
- T55 File choice: `egui-file-dialog` 0.17.0 (MIT, egui 0.38) for the import and the export folder; the chosen file is copied into the data folder under a UUID with the magic-byte check and the 512 MiB cap (streamed). ADR-051.
- T56 Script document: `script.md` in `voices/<id>/` written when a voice is created; `# <style name>: <instruction>` headings, list items = sentences; read back with `pulldown-cmark` 0.13.6 (MIT, `default-features = false`); overwritten only after confirmation; never HTML-rendered; opened with `open` from a UUID path. ADR-053.
- T57 Launcher (ADR-066, owner's answer Q4): Linux: at start-up the app writes `podcast-generator.desktop` (Exec = running binary path, quoted) under `$XDG_DATA_HOME/applications` (fallback `~/.local/share/applications`) when missing or changed. macOS: CI builds `Podcast Generator.app` (Info.plist with the binary name, unsigned) and zips it into the release. Windows: CI builds `Podcast Generator.lnk` beside `podcast_generator.exe` in the Windows archive (target relative to the shortcut; form checked on Windows by the owner). Neither is tested by the owner in 0.4.0; the README says so. Per-user installers: later version (roadmap).
- T58 Providers (ADR-055): module `providers` with trait `GpuProvider` (kind, capabilities, `offers`, `create`, `get`, `list_labelled`, `destroy`, `confirm_gone`, `billing`, `access`). Capability rows: `DeadlineSupport::{ServerDeadline{shared: bool}, ScriptExit, InstanceKey, None}`, `BillingSupport::{Documented, None}`. Confirmation rule (REQ-112): the rental needs the owner's risk confirmation when the deadline is `None`, when the deadline is `ServerDeadline{shared: true}` (GPU.ai), or when the provider is flagged "not verified live" (RunPod until the owner approves its check). Vast.ai: no confirmation (0.3.0 behaviour kept). `vast.rs` moves into `providers/vast.rs` with no behaviour change.
- T59 Provider keys: one keyring entry per provider: Vast.ai keeps its service name `voice-podcast` (no change for the owner); GPU.ai, Packet.ai, RunPod use `voice-podcast/gpuai`, `voice-podcast/packetai`, `voice-podcast/runpod`; `SecretString` everywhere; a provider is offered only when its key is set (REQ-108).
- T60 RunPod adapter (`providers/runpod.rs`, ADR-056): REST `https://api.runpod.io/v2`, Bearer key; offers `GET /v2/catalog/gpus` (`include=AVAILABILITY`, `product`); create `POST /v2/pods` with `cloud` (SECURE default; COMMUNITY only if the owner picks it), `dataCenterIds`, `gpu {id, count}`, `ports ["22/tcp"]`, `env {PUBLIC_KEY: one-off public key}`, `restarts {policy: "NEVER", terminateOnExit: true}`, `cmd`/`entrypoint` = the start script, `name` = `pg-<job-uuid>`, no `startSsh`, no `stopAt`; billing `GET /v2/billing/pods?podId=` (USD); destroy `DELETE /v2/pods/{id}`; confirm gone `GET /v2/pods/{id}` returns 404 (or status TERMINATED) [verify live]. Flagged: confirmation before each rental (Q3).
- T61 GPU.ai adapter (`providers/gpuai.rs`, ADR-063, owner's answer Q1): `POST /v1/instances` with `gpu_type`, `gpu_count`, `region`, `tier` `on_demand`, `offering_id`, `max_price_per_hour` = the quoted price, `auto_terminate_hours` = ceil(run-time limit + window) in whole hours (1-720), `name` = `pg-<job-uuid>`, `ssh_key_ids` = the one-off key registered on the account as `pg-<job-uuid>`; the key is deleted from the account after destroy is confirmed or at catch-up; cost `GET /v1/usage`; destroy `DELETE /v1/instances/{id}`; confirm gone `GET /v1/instances/{id}` [verify live]. Quote shows the rounded deadline and the worst case price x deadline hours, and warns that a failed or unfinished job keeps billing to that deadline when the laptop is off.
- T62 Packet.ai adapter (`providers/packetai.rs`, ADR-064, owner's answer Q2): `POST /instances` (`product_id`, `region_id`, `name` = `pg-<job-uuid>`, `Idempotency-Key`), `GET /instances/{id}/connection` for the SSH target, `DELETE /instances/{id}` for destroy and confirm gone by `GET /instances` (absent). No deadline, no cost reading: the cost is an estimate labelled as such; the quote says "no upper bound known" when the laptop is off. The job script is copied over SSH with the owner's standing account key (no key written by the app). The job's run-time limit is enforced on the machine by `timeout`; the machine is destroyed by the laptop only. Confirmation before each rental.
- T63 Start script: one template `src/python/remote/run.sh` with deadline arguments `--run-limit`, `--window` (ADR-061). The job runs under `timeout`; `status.json` written; the script waits for the download acknowledgement or the window end. Per provider: Vast.ai the self-destroy loop with the instance key; RunPod the script exits at the window end (container exit terminates) and, on an error, keeps the container alive until the window end (ADR-065); GPU.ai the script stays alive, the server deadline ends the machine; Packet.ai the script is run over SSH and ends at the job end (no machine destroy). Image pinned by digest (ADR-020/024 rules).
- T64 Comparison file: `docs/provider-comparison.md` (git-ignored by a `.gitignore` line; written by the Documenter from ai-docs/architecture-providers.md with "not verified" where a fact is not checked); `ai-docs/architecture-providers.md` also git-ignored. Release snapshots copy `docs/` and `ai-docs/`: collect-release must skip git-ignored files (R-S26).
- T65 Fake servers: a small `std::net::TcpListener` HTTP helper in `testkit` (no axum, no new dev crate); one fake per provider (four); no test reaches the network.
- T66 Dependency gate: `cargo tree -i zbus` must show zbus 6 or nothing for the `podcast_generator` graph (dev-deps included) after the UI change; `cargo deny check` as before (ADR-040). Remove `axum`, the direct `tokio` dependency (tokio stays through `reqwest`) and `reqwest`'s dev `multipart` feature. `open` stays for "open script" (REQ-118).
- T67 Accounts touched by the app (ADR-063, ADR-064): GPU.ai writes one labelled public key to the owner's account per rental and removes it; Packet.ai writes nothing. Stated in the rental screen and in the security model. Reason: the documented APIs give no other access path.
- T68 Reserve rule (ADR-047 extended): the spending ledger reserves price x (run-time limit + window) for each provider, rounded up to whole hours for GPU.ai; for Packet.ai the reserve only gates new rentals and is labelled "not a bound".

## Components (changes; full table in docs/architecture-components.md)
- `main`: runs `ui::run`; single-instance lock; Linux launcher entry.
- `ui` (new): eframe app, navigation, screens and popups, file dialog, strings (Italian and English texts unchanged from the web page), the editor widget. Calls only `app`.
- `app` (was the web handlers): typed service functions; the one place that starts jobs; returns view models.
- `web` removed (routes, assets, CodeMirror bundle and licence file).
- `providers` (new): trait, capability table, confirmation rule; `providers/vast.rs` (moved), `providers/runpod.rs`, `providers/gpuai.rs`, `providers/packetai.rs`.
- `rental`, `cloud_render`, `training`: choose a provider from the keyed ones; use the trait; show the warning and confirmation of REQ-112.
- `cost`: per-provider price units (USD per hour, GPU.ai cents converted only if the currency is confirmed; else shown as cents); reserve rule T68.
- `secrets`: four keys.
- `recording::script_doc` (new): writer and reader of `script.md`.
- `system`: Linux launcher entry; sleep inhibit unchanged.
- `jobs`: `provider` and `deadline_at` fields in job state; catch-up per provider (REQ-113).
- `packaging` (CI only, not in the crate): macOS bundle and Windows shortcut steps in `.github/workflows/build.yml`.

## Ordered steps for the Principal Engineer (each with `cargo check` and the named tests only; the whole suite at the final gate)
1. Remove the web layer: `src/web*`, `src/web/assets/*`, CodeMirror licence; remove `axum` and the dev `multipart` feature. Test `no_listener_is_opened` (covers REQ-001).
2. `ui` skeleton with `eframe` (glow) and the navigation; `app` service calls for the existing functions. Test `window_starts_without_browser_or_port` (kittest harness; covers REQ-001, REQ-107).
3. Settings screen: four provider key fields (masked, "set"/"not set", cleared after save), limits, dependency and disk checks. Tests `settings_keys_are_masked_and_never_shown_back` (REQ-002, REQ-114), `provider_used_only_when_key_set` (REQ-108).
4. Main window and dialogue editor: layouter colours per actor, diagnostics underline, cache. Tests `editor_colours_each_actor_span` (REQ-041, REQ-107), `editor_marks_diagnostic_lines` (REQ-042).
5. Episode and voice screens with the existing actions. Tests `episode_actions_reach_the_same_services` (REQ-107), `voice_export_import_roundtrip_from_ui_actions` (REQ-035).
6. Recording screen: device and channel, level meter, takes, emotion packs, minutes per style; tests `recording_screen_shows_meter_and_missing_minutes` (REQ-020, REQ-101).
7. Imports through `egui-file-dialog`: tests `import_copies_file_under_uuid` (REQ-099), `import_refuses_non_audio_bytes` (REQ-099), `import_over_512_mib_refused` (REQ-099).
8. Script document: tests `script_document_written_on_voice_creation` (REQ-117), `script_document_headings_name_style_and_instruction` (REQ-118, REQ-119), `script_document_edit_by_other_app_is_read_back` (REQ-119), `script_document_unknown_style_is_listed_as_error` (REQ-119), `open_script_uses_uuid_path_only` (REQ-118), `script_document_not_overwritten_without_confirmation` (REQ-117).
9. Training and cloud popups with the same questions, quote and download window: tests `training_popup_lists_every_question_with_default` (REQ-090, REQ-107), `render_popup_shows_window_and_worst_case` (REQ-106).
10. Job and catch-up screens: `jobs_request_repaint_on_progress` (architecture), `catch_up_lists_every_provider_state` (REQ-113).
11. Linux launcher: `launcher_entry_points_to_running_binary` (temporary XDG folder; REQ-001).
12. Provider trait and Vast adapter moved, behaviour unchanged: existing Vast tests keep their names, plus `vast_adapter_reports_instance_key_deadline` (REQ-112 capability).
13. RunPod adapter: tests `runpod_create_sends_terminate_on_exit_and_no_key` (REQ-111, REQ-114), `runpod_public_key_is_one_off_and_env_only` (REQ-105), `runpod_offers_show_price_and_datacentres` (REQ-109), `runpod_billing_read_in_usd_per_bucket` (REQ-110), `runpod_destroy_confirmed_gone` (REQ-111), `runpod_stop_at_is_never_used` (REQ-013), `runpod_script_exit_ends_window` (REQ-104, REQ-013), `runpod_error_keeps_container_until_window_end` (REQ-104).
14. GPU.ai adapter: tests `gpuai_deadline_is_run_limit_plus_window_rounded_up` (REQ-011, REQ-013), `gpuai_create_sends_max_price_and_offering` (REQ-010), `gpuai_reserve_is_price_times_whole_hours` (REQ-011, REQ-106), `gpuai_key_registered_then_removed_after_destroy` (REQ-105, REQ-114), `gpuai_quote_warns_of_billing_to_deadline` (REQ-112), `gpuai_destroy_confirmed_gone` (REQ-111), `gpuai_usage_read_with_unit_shown` (REQ-094).
15. Packet.ai adapter: tests `packetai_rental_needs_confirmation_each_time` (REQ-112), `packetai_quote_says_no_upper_bound` (REQ-112), `packetai_destroy_by_laptop_only` (REQ-111), `packetai_no_key_written_to_account` (REQ-114), `packetai_cost_is_estimate_only` (REQ-094), `packetai_catch_up_by_name` (REQ-113).
16. Rental screen for providers: `rental_lists_offers_of_all_keyed_providers_cheapest_preselected` (REQ-109), `shared_deadline_and_missing_deadline_need_confirmation` (REQ-112), `quote_refused_when_provider_price_changed` (REQ-110, REQ-010), `vast_rental_has_no_extra_confirmation` (REQ-112).
17. Secret scan: `tests/secret_scan.rs` gets the four key formats and the `podcast-generator/*` and `voice-podcast/*` entry names; test `no_provider_key_in_sources_docs_or_archives` (REQ-114).
18. `.gitignore`: `docs/provider-comparison.md`, `ai-docs/architecture-providers.md`; test `comparison_files_are_git_ignored` (REQ-116) reads `.gitignore`; the Documenter checks with `git check-ignore`.
19. Dependencies: `Cargo.toml` changes of T52, T55, T56, T66 with `cargo tree -i axum` empty and `cargo tree -i zbus` clean (T66). CI apt list for eframe (X11, Wayland, xkbcommon, OpenGL headers) plus the existing ALSA and libdbus packages.
20. CI packaging: `.github/workflows/build.yml` builds the macOS `.app` bundle (zipped) and the Windows `.lnk` beside the executable; test `bundle_plist_names_running_binary` and `windows_shortcut_target_is_beside_exe` (scripts run in CI; REQ-001).
21. Measurements for the owner's checklist (not tests): start-up to window, editor keystroke latency with 1,000 turns, memory peak, build time under the 7 GB limit.

## NFR (0.4.0 targets; full list in docs/architecture-quality.md)
- Start-up to first window under 2 s on the owner's laptop [estimate]; no port opened (test).
- Editor: keystroke to paint under 16 ms with 1,000 turns [estimate; measured by the owner, R-S20].
- Idle: no repaint without input or running job; recording meter 20 Hz; job progress at most 1 Hz.
- Memory: the window adds at most 150 MB resident [estimate].
- Portability: Linux tested; macOS and Windows built in CI (glow backend, bundle and shortcut), not tested by the owner (README says so).
- Security: no listener; four keys masked; no provider key on a rented machine or in a file of the snapshot (REQ-114); outbound HTTPS to the four providers only; GPU.ai's account key is one-off and removed.
- Cost: no provider call creates anything before the quote is confirmed (REQ-010); destroy and confirm gone per provider (REQ-111); a deadline the provider does not give, or a shared deadline, needs the owner's confirmation (REQ-112).

## Risks (R-S20 onward)
- R-S20 egui `TextEdit` relayout on each keystroke for very long scripts; mitigation: per-paragraph galley cache; measure; if slow, virtualise the paragraphs or revisit iced (ADR-049 alternative).
- R-S21 glow needs OpenGL 3.x or GLES 3 on the laptop; a machine without it fails to start: the app says so and names the missing driver [TECHNICAL message].
- R-S22 No accessibility tree in 0.4.0 (screen readers); revisit when accesskit's Linux adapter is on zbus 6 or without zbus.
- R-S23 RunPod timer and SSH path are unverified live: each rental needs the owner's confirmation until the live check; a failed destroy keeps the pod on the start-up list; the spending limit covers the reservation.
- R-S24 GPU.ai: a failed or unfinished job bills to the deadline if the laptop is off (accepted, Q1); the deadline timing from `running` and whether billing starts earlier are unverified [verify live].
- R-S25 Bundled fonts: egui default fonts include Ubuntu-Light (Ubuntu Font Licence) and emoji fonts; the licence check is open (verify before release); fallback: ship Hack or Noto under OFL/Apache with a notice.
- R-S26 Release snapshots copy `docs/` and `ai-docs/`: the git-ignored comparison would enter `releases/` if those are committed; collect-release must skip ignored files.
- R-S27 Build time and memory of eframe on the 7 GB limit; measure at step 2; no `wgpu`.
- R-S28 More Linux build packages (X11, Wayland, xkbcommon, GL, ALSA, dbus); CI breaks if a package name differs; test in the CI run.
- R-S29 Provider API drift: the adapters carry the API version in one constant each.
- R-S30 The owner edits `script.md` in another application; lists of other shapes are read as sentences only when they are top-level list items; the rest is listed as an error (REQ-119).
- R-S31 Packet.ai: no deadline, no cost reading, no key field in the create API: the machine bills until the owner destroys it if the laptop is off (accepted, Q2); the SSH access schema and `name` in the list are unverified; if SSH cannot be reached the rental fails at start and the machine is destroyed.
- R-S32 GPU.ai account key: an entry on the owner's account while a rental runs; left behind if the laptop never returns (public key only; removed at next catch-up).
- R-S33 Packet.ai standing account key on rented machines (not one-off): REQ-105 wording must say so; owner to be told.
- R-S34 Unsigned macOS bundle and Windows shortcut built by CI: Gatekeeper and SmartScreen warnings; not tested on those systems.

## Open questions (answered 2026-12-11; no open question left for 0.4.0)
- Q1 GPU.ai: answered B (one deadline = run-time limit + window; warned in the quote).
- Q2 Packet.ai: answered B (rental with the REQ-112 confirmation each time; no bound).
- Q3 RunPod: answered A (offered, flagged; confirmation until the live check).
- Q4 Launcher: answered C (Linux desktop entry; macOS bundle and Windows shortcut built by CI; installer later).
- Owner to be told (command's report): GPU.ai writes one public key to the owner's account per rental; Packet.ai uses the owner's standing key (REQ-105 wording).

## Future work
- Per-user installers for macOS and Windows (owner: "later"; roadmap).
- Accessibility (AccessKit) when its Linux adapter is free of zbus 5.
- Per-sentence tone mark (business: later).
- Live checks for each provider with the owner's approval; then drop the confirmation flags of RunPod and GPU.ai (REQ-112).
- Provider comparison refresh before each rental decision.
- Fuzzing of the markdown reader and the media decoder (carried from 0.3.0).
- Snapshot exclusion of git-ignored files (R-S26).
- Code signing and notarisation for macOS and Windows (cost; owner decision later).
