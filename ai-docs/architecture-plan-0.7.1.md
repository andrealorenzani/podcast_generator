# Technical plan 0.7.1 (PLAN 2026-12-19): standard text actions in the episode editor

Human design: docs/architecture-editor.md. Business: docs/business-editor.md (REQ-157, D100, D101). Decisions ADR-091..094 are in ai-docs/architecture.md.

## Facts checked (source reading, not run; owner check on the laptop stays open)
- Root cause: `Cargo.toml` has `eframe` features `glow`, `x11`, `wayland`, `default_fonts` only. The `clipboard` feature (listed in ADR-049, docs/architecture-dependencies.md, plan 0.4.0 T52) is missing. `eframe` `clipboard` = `egui-winit/clipboard`; without it `egui-winit` 0.38.0 uses a stub clipboard (`src/clipboard.rs`: "If the clipboard feature is off ... returns None"). Effects: Ctrl+V gets no text (no Event::Paste); Ctrl+C/Ctrl+X produce a copy command that does nothing, so Cut deletes the selection and the text is lost.
- Shortcuts that already work in egui 0.38.0 `TextEdit` without our code: Ctrl+Z undo, Ctrl+Y and Ctrl+Shift+Z redo (`widgets/text_edit/builder.rs` ~1355-1400), Ctrl+A select all, Delete, Event::Cut/Copy/Paste handling (~1276-1290). Undo works today.
- Insert shortcuts: `egui-winit` maps Ctrl+Insert (copy) and Shift+Insert (paste) only `cfg!(target_os = "windows")` (`is_copy_command`, `is_paste_command`, lib.rs ~1564-1574). On Linux and macOS they do nothing. REQ-157 asks for them everywhere.
- Right-click menu: egui `TextEdit` has no context menu; `Response::context_menu` (response.rs 1134) must be added by the app.
- Programmatic actions available: `ViewportCommand::RequestCopy` and `RequestPaste` (egui 0.38 viewport.rs 1214-1220; egui-winit lib.rs ~2186-2195) act on the focused TextEdit; `Event::Cut/Copy/Paste` and `Event::Key` can be pushed into `ctx.input_mut`. `TextEditState::undoer()` is public but undo is easiest by key events.
- Crates to add with the feature (Cargo.lock, not built yet): `smithay-clipboard` 0.7.3 (MIT, rust-version 1.85; Linux only); `arboard` 3.7.0 (MIT OR Apache-2.0, rust-version 1.71) already in Cargo.lock (listed under `egui-winit`, not compiled today) and used on macOS and Windows. Both are compiled in when the feature is on. No new licence class, no new network or file access.
- The `ui` module currently: `src/ui/editor.rs` (draw_text_box at ~line 555: `egui::TextEdit::multiline(...).id(id).lock_focus(true).layouter(...)`). Tests: `src/ui/tests.rs` (egui_kittest harness `rig()`, `frame()`, `settle()`).

## Components touched
- `Cargo.toml`: eframe features add `clipboard` (and nothing else). `Cargo.lock` updated by the build.
- `src/ui/edit_actions.rs` (new, in `ui`; pure functions plus one egui driver): `EditAction { Cut, Copy, Paste, SelectAll, Delete, Undo, Redo }` in menu order; `insert_key_action(key, shift, ctrl, windows: bool) -> Option<EditAction>` (pure; Insert keys only when `!windows`); `run(ctx, action, editor_id)` that pushes the same events the shortcuts produce (Cut/Copy as `Event::Cut`/`Event::Copy`, Paste via `ViewportCommand::RequestPaste`, SelectAll/Delete/Undo/Redo as `Event::Key` with Command modifier, Redo with Shift+Command+Z; focus restored to `editor_id` first).
- `src/ui/editor.rs` `draw_text_box`: before the TextEdit, consume Insert key presses when the editor has focus and map them with `insert_key_action`; after it, `output.response.context_menu(...)` lists the seven actions (with their shortcut labels) and calls `run`. Nothing else in the editor changes; `changed()` still drives `touch()` and the reading/autosave.
- `src/app` and `src/text`: unchanged (pasted text is a String like typed text; the parse path is the same).
- `ui` → `app` rule unchanged; no new module edge.

## Decisions (ADR-091..094 in ai-docs/architecture.md)
- ADR-091 (T110): enable eframe `clipboard`; egui's own paths are the one clipboard path.
- ADR-092 (T111): Insert shortcuts mapped by the app on non-Windows platforms through `insert_key_action`.
- ADR-093 (T112): menu and shortcuts share `edit_actions::run`; the menu restores focus first.
- ADR-094 (T113, D101): pasted text is plain text; no rich text, no HTML, no size limit in 0.7.1 (R-X5).

## NFR and security
- Paste of a 1,000-turn script: the existing parse budget (<50 ms, docs/architecture-quality.md) applies after the paste; measured by the owner [estimate].
- Clipboard data is untrusted input: accepted as text only (arboard/egui give `String`); parsed by the same `text` code as typed input (REQ-043, REQ-050 unchanged).
- No new file, network or key access. Clipboard contents are not logged.

## Risks
- R-X1: the context menu takes focus; an action run without restoring focus does nothing. Mitigation: `request_focus(editor_id)` before pushing events; test `context_menu_runs_the_same_actions`.
- R-X2: double handling on Windows (egui already maps Insert there). Mitigation: `insert_key_action` returns None when `windows` is true; test `windows_keeps_its_own_insert_mapping`.
- R-X3: Wayland clipboard without a compositor clipboard manager: the text disappears when the app closes (normal clipboard behaviour). Owner check.
- R-X4: programmatic text changes (format change, replace all) may not enter the undo stack the same way; existing behaviour, not changed in 0.7.1. Owner check of undo after a format change.
- R-X5: very large paste (tens of MB) freezes the editor; no cap in 0.7.1. Future work.

## Ordered steps for the Principal Engineer (tests named, `// covers: REQ-157` on each)
1. `Cargo.toml`: add `clipboard` to the eframe features; `cargo check` (specific build only, memory limit script).
2. `src/ui/edit_actions.rs`: `EditAction`, `insert_key_action`, `run`, the menu label list. Unit tests: `insert_keys_map_to_copy_and_paste_off_windows` (Ctrl+Insert copy, Shift+Insert paste, plain Insert none) and `windows_keeps_its_own_insert_mapping` (None on Windows) — covers REQ-157.
3. `src/ui/editor.rs`: wire `insert_key_action` (consume the key) and `context_menu` in `draw_text_box`. Keep the file under the size the principal engineer already uses; split if it grows past ~150 lines of new code.
4. `src/ui/tests.rs` (egui_kittest): `copy_and_cut_put_the_selection_in_the_copy_output` (checks `PlatformOutput` copy command; cut removes the selection); `paste_inserts_plain_text_and_it_is_read_and_saved` (Event::Paste with `Beatrice: [cheerful] Hello`; text, turn count, autosave flag; REQ-157, D101); `pasted_unknown_actor_is_underlined_as_typed` (REQ-043); `select_all_and_delete_clear_the_text`; `undo_and_redo_restore_the_text_after_a_paste`; `context_menu_runs_the_same_actions` (secondary click, pick Paste, text changes; focus restored); `clipboard_feature_is_enabled_in_cargo_toml` (text test reads `Cargo.toml`, asserts `clipboard` in the eframe line; guards R-X root cause). All annotated `// covers: REQ-157`.
5. Feature coverage: `scripts/feature-coverage.sh` must show REQ-157 with tests (the PE's VERIFY). Line coverage stays ≥85%.
6. Owner check (not a test): on the laptop, Ctrl/Cmd and Insert shortcuts, right-click menu, copy into another program, paste from another program, undo after paste (R-X3, R-X4). The status in docs/business-editor.md stays "planned" until the owner accepts it; the PM decides the STATUS wording.

## Future work
- R-X5 paste size cap; drag and drop (roadmap); rich text (out of scope, D101).
- Architecture drift check: `docs/architecture-dependencies.md` and ADR-049 listed `clipboard` while Cargo.toml did not have it; the architect verifies feature lists against Cargo.toml at each PLAN (added as a check in step 19 style).
- The same drift lists `keyring-core` 1.0.0 vs 1.1.0 (from plan 0.3.0 step 19) remains open; not part of this development.
