# Standard text actions in the episode editor (0.7.1, built)

Business rules: [business-editor.md](business-editor.md), REQ-157. This page is the technical design.

## Why the actions did not work

- The window's toolkit (egui, through eframe) gets the clipboard only when the `clipboard` feature is on. Version 0.7.0 did not enable it, although the design of the window listed it. Without it, paste received no text, copy put nothing on the clipboard, and cut removed the selected text without keeping it.
- Ctrl+Insert and Shift+Insert are copy and paste only on Windows in the toolkit.
- The editor had no right-click menu.
- Undo, select all and delete already worked (the toolkit's text box does them).

## Design

- The fix is in configuration and in one small module of the `ui` layer: `eframe` gets the `clipboard` feature; the Insert keys are mapped by the app on Linux and macOS; a right-click menu with seven actions is added to the text box.
- The menu and the keyboard run the same code: the action pushes the same events the keyboard produces, and focus goes back to the text box first.
- Pasted text is plain text. It is read, underlined and saved like typed text (REQ-041, REQ-042, REQ-043). Formatting from other programs is not kept.
- The actions are: cut, copy, paste, select all, delete, undo, redo.

| Action | Keyboard | Menu |
|---|---|---|
| Cut | Ctrl+X (Cmd+X on macOS); Shift+Delete on Windows | yes |
| Copy | Ctrl+C (Cmd+C), Ctrl+Insert | yes |
| Paste | Ctrl+V (Cmd+V), Shift+Insert | yes |
| Select all | Ctrl+A (Cmd+A) | yes |
| Delete | Delete key | yes |
| Undo | Ctrl+Z (Cmd+Z) | yes |
| Redo | Ctrl+Y or Ctrl+Shift+Z (Cmd+Shift+Z) | yes |

On Windows the toolkit handles the Insert keys and Shift+Delete itself; the app does not add them again.

## What the owner checks

The tests drive the editor headless (they cannot use the real clipboard). Two things need the owner's laptop: paste from and copy to another program, and the Insert keys on his desktop.

## Consequences

- One more clipboard path is not added: the toolkit's own is used (ADR-091).
- Very large pastes are not capped in 0.7.1 (future work).
- The clipboard feature adds the Linux clipboard library (MIT) to the build; see [dependencies](architecture-dependencies.md).

## Built in 0.7.1 (selection and licence)

- Choosing an action from the right-click menu keeps the text selection, so the action applies to the text the owner selected.
- Cut, Copy and Delete are greyed out in the right-click menu when nothing is selected.
- Known limit: after a right click, the selection highlight is not drawn while the menu has focus; the selection itself is kept.
- Licence: `deny.toml` allows BSL-1.0 (permissive) for the two Windows-only clipboard libraries that the `clipboard` feature pulls in; the owner approved it (see [dependencies](architecture-dependencies.md)).
