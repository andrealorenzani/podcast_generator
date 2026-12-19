// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The usual actions on text in the episode editor (REQ-157). The keyboard and the
//! right-click menu go through [`run`], which sends the text box the same events a key
//! press would, so the two cannot differ and undo stays in the toolkit.

use egui::text::CCursorRange;
use egui::{Event, Id, Key, Modifiers, ViewportCommand};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
    Delete,
    Undo,
    Redo,
}

impl EditAction {
    /// In the order of the menu.
    pub const ALL: [EditAction; 7] = [
        EditAction::Cut,
        EditAction::Copy,
        EditAction::Paste,
        EditAction::SelectAll,
        EditAction::Delete,
        EditAction::Undo,
        EditAction::Redo,
    ];

    pub fn label(self) -> &'static str {
        match self {
            EditAction::Cut => "Cut",
            EditAction::Copy => "Copy",
            EditAction::Paste => "Paste",
            EditAction::SelectAll => "Select all",
            EditAction::Delete => "Delete",
            EditAction::Undo => "Undo",
            EditAction::Redo => "Redo",
        }
    }

    /// The keys shown next to the entry of the menu; `mac` chooses Cmd.
    pub fn shortcut(self, mac: bool) -> String {
        let command = if mac { "Cmd" } else { "Ctrl" };
        match self {
            EditAction::Cut => format!("{command}+X"),
            EditAction::Copy => format!("{command}+C"),
            EditAction::Paste => format!("{command}+V"),
            EditAction::SelectAll => format!("{command}+A"),
            EditAction::Delete => "Del".into(),
            EditAction::Undo => format!("{command}+Z"),
            EditAction::Redo if mac => "Cmd+Shift+Z".into(),
            EditAction::Redo => "Ctrl+Y".into(),
        }
    }

    /// Whether the action works on the selected text only.
    pub fn needs_selection(self) -> bool {
        matches!(
            self,
            EditAction::Cut | EditAction::Copy | EditAction::Delete
        )
    }
}

/// Ctrl+Insert copies and Shift+Insert pastes. The toolkit does this itself on Windows
/// only, so there the app adds nothing (a second paste otherwise).
pub fn insert_key_action(key: Key, modifiers: Modifiers, windows: bool) -> Option<EditAction> {
    if windows || key != Key::Insert || modifiers.alt {
        return None;
    }
    match (modifiers.ctrl, modifiers.shift) {
        (true, false) => Some(EditAction::Copy),
        (false, true) => Some(EditAction::Paste),
        _ => None,
    }
}

/// Takes the Insert shortcuts out of the input of this frame and runs them.
pub fn handle_insert_keys(ctx: &egui::Context, editor: Id) {
    let mut actions = Vec::new();
    ctx.input_mut(|input| {
        input.events.retain(|event| {
            let Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } = event
            else {
                return true;
            };
            match insert_key_action(*key, *modifiers, cfg!(target_os = "windows")) {
                Some(action) => {
                    actions.push(action);
                    false
                }
                None => true,
            }
        });
    });
    for action in actions {
        run(ctx, action, editor);
    }
}

/// Gives the focus back to the text box and sends it what the keyboard would. It must be
/// called before the text box is drawn, in the same frame.
pub fn run(ctx: &egui::Context, action: EditAction, editor: Id) {
    ctx.memory_mut(|m| m.request_focus(editor));
    let event = match action {
        EditAction::Cut => Event::Cut,
        EditAction::Copy => Event::Copy,
        EditAction::Paste => {
            // The window reads the clipboard and sends the text in the next frame.
            ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
            return;
        }
        EditAction::SelectAll => key_press(Key::A, Modifiers::COMMAND),
        EditAction::Delete => key_press(Key::Delete, Modifiers::NONE),
        EditAction::Undo => key_press(Key::Z, Modifiers::COMMAND),
        EditAction::Redo => key_press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT),
    };
    ctx.input_mut(|input| input.events.push(event));
}

fn key_press(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Whether a right click at character `at` keeps the selection (it is inside it); a
/// click elsewhere moves the cursor there.
pub fn keeps_selection(selection: CCursorRange, at: usize) -> bool {
    let [from, to] = selection.sorted_cursors();
    from.index.0 < to.index.0 && (from.index.0..=to.index.0).contains(&at)
}

#[cfg(test)]
mod tests {
    use egui::text::CCursor;

    use super::*;

    // covers: REQ-157
    #[test]
    fn insert_keys_map_to_copy_and_paste_off_windows() {
        let map = |modifiers| insert_key_action(Key::Insert, modifiers, false);
        assert_eq!(map(Modifiers::CTRL), Some(EditAction::Copy));
        assert_eq!(map(Modifiers::SHIFT), Some(EditAction::Paste));
        assert_eq!(map(Modifiers::NONE), None);
        assert_eq!(map(Modifiers::CTRL | Modifiers::SHIFT), None);
        assert_eq!(map(Modifiers::ALT | Modifiers::SHIFT), None);
        assert_eq!(insert_key_action(Key::V, Modifiers::SHIFT, false), None);
    }

    // covers: REQ-157
    #[test]
    fn windows_keeps_its_own_insert_mapping() {
        for modifiers in [Modifiers::CTRL, Modifiers::SHIFT] {
            assert_eq!(insert_key_action(Key::Insert, modifiers, true), None);
        }
    }

    // covers: REQ-157
    #[test]
    fn the_menu_lists_the_seven_actions_with_their_keys() {
        let labels: Vec<_> = EditAction::ALL.iter().map(|a| a.label()).collect();
        assert_eq!(
            labels,
            [
                "Cut",
                "Copy",
                "Paste",
                "Select all",
                "Delete",
                "Undo",
                "Redo"
            ]
        );
        assert_eq!(EditAction::Paste.shortcut(false), "Ctrl+V");
        assert_eq!(EditAction::Paste.shortcut(true), "Cmd+V");
        assert_eq!(EditAction::Redo.shortcut(true), "Cmd+Shift+Z");
    }

    // covers: REQ-157
    #[test]
    fn a_right_click_inside_the_selection_keeps_it() {
        let selection = CCursorRange::two(CCursor::new(8), CCursor::new(3));
        assert!(keeps_selection(selection, 3));
        assert!(keeps_selection(selection, 8));
        assert!(!keeps_selection(selection, 9));
        assert!(!keeps_selection(CCursorRange::one(CCursor::new(3)), 3));
    }
}
