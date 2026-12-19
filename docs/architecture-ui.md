# User interface: native window (0.4.0)

Back to the [architecture overview](architecture.md). Requirements: REQ-001 (native program, no web page) and REQ-107 (every function kept), in [business.md](business.md).

## Choice

- **Toolkit: egui 0.38 with eframe 0.38** (MIT or Apache-2.0), immediate mode, pure Rust, OpenGL (`glow`) backend. Linux (X11 and Wayland), macOS and Windows.
- Why: the dialogue editor needs a text area that colours each actor's span (egui's `TextEdit` takes a layouter); the window is one Rust program with no webview; the licence allows commercial use and GPL-3.0 (ADR-022); the build is smaller without `wgpu`; screens can be tested headless (`egui_kittest`).
- Rejected: iced 0.14.0 (MIT; its text editor colours lines through a highlighter, more boilerplate and `wgpu` by default), Slint 1.19.1 (its text input has no per-span colours; the GPL licence option would fit, the editor would not), GPUI 0.3.0 (young, sparse documentation for this use), webview toolkits (Tauri, Dioxus desktop: a web page again, rejected by the owner), GTK or Qt bindings (native libraries to ship and maintain on three systems).
- Look: egui's own widgets, the same on all systems (not the native look). No accessibility tree (screen readers) in 0.4.0: AccessKit's Linux part depends on zbus 5, the advisory stack removed in 0.3.0; to be added when that is resolved.

## Structure

- `ui`: eframe application, navigation between screens, popups, the editor widget, the file dialog (`egui-file-dialog` 0.17.0, MIT), the Italian and English texts (the same as the former web page).
- `app`: typed service calls used by `ui` (the former web handlers without HTTP). No egui type crosses into `app`; the tests call `app` directly.
- Screens: settings (keys of the four providers, limits, checks), main window (actors, dialogue editor, episode actions, status line with diagnostics), recording, voices (training popup, saved voices, imports, script document), rental (offers of every keyed provider, quote, download window), jobs and catch-up (running, finished and leftover machines of every provider), encoding and export.
- Popups keep their content while open; closing one never changes a job (as before).

## Threads and updates

- The UI thread only draws and calls `app` functions that return at once. Long work (generation, training, rental, download, import decode, recording writer) runs on job threads that update a shared job state.
- Jobs ask egui for a repaint when their state changes; a running job also repaints at most once per second. Idle windows do not repaint.
- Recording: the audio callback writes into a ring buffer; a writer thread writes WAV; the level meter is read at 20 Hz while recording.

## Dialogue editor

- A multi-line `TextEdit`; a layouter colours each actor's name and text in the actor's colour, marks diagnostic lines and the overlap and interruption marks (0.3.0).
- Parsing and diagnostics come from `text` only; the layouter caches the coloured paragraph by its text hash, so typing relays out only the changed paragraph.
- Target: keystroke to paint under 16 ms for 1,000 turns (measured by the owner; see [quality](architecture-quality.md)).
- Standard text actions (cut, copy, paste, select all, delete, undo, redo; shortcuts and right-click menu) are designed in [editor](architecture-editor.md) (0.7.1, planned).

## Script as a markdown document (0.4.0)

- When a voice is created, `script.md` is written in the voice folder: one `#` heading per emotional style (`# <style name>: <what to read and in which tone>`), the sentences of that style as list items; Italian and English in one file.
- "Open" starts the file in the owner's markdown application (`open` crate; the path is built from the voice UUID only).
- The app reads the file back when the recording step opens and on "Reload": `pulldown-cmark` (MIT) parses the headings and the top-level list items. A heading without a known style name, or an item outside a heading, is listed as an error (REQ-119). Edits made outside the app are used by recording and training labels.
- The app never overwrites an edited file without asking; "rebuild from the built-in script" is a separate action with confirmation.
- The document is plain text; it is not rendered as HTML and no link or image in it is followed.

## Recording, forms and text (0.5.0, planned)

- Recording step, forms, Check costs and text saving are designed in [recording and training data](architecture-recording.md).
- Save text and the format change use the save dialog of `egui-file-dialog` (save mode) and pure `text` functions; the editor buffer is changed only by a format change (one undoable edit).
- Dropdowns of the rental and training forms come from the `app` choice model; every value shown is one the provider gave or one of the app's fixed lists.
- The script document is downloaded with a save dialog; the 0.4.0 "open" button is removed in 0.5.0.

## Start-up and platform

- No port is opened, no browser is started. The window opens at once.
- Linux: the app writes a launcher entry (`voice-podcast.desktop`, pointing at the running binary) under the user's applications folder, so the program appears in the application menu (REQ-001). macOS: CI builds an application bundle (`Voice Podcast.app`, unsigned, zipped into the release); Windows: CI builds a shortcut (`Voice Podcast.lnk`) beside the executable in the Windows archive; neither is tested by the owner, and per-user installers are a later version (owner's answer Q4).
- Fonts: the egui default fonts are used unless their licences fail the check before release (open point).
