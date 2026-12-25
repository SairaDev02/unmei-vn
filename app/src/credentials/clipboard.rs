//! Clipboard port, paste sanitization, and key-field UI markers for the
//! Decisions key row.

use bevy::clipboard::Clipboard;
use bevy::prelude::*;
use bevy::text::TextEdit;

/// How long `Copy path` reads `Copied` after an activation.
pub const COPIED_LABEL_SECONDS: f32 = 1.5;

/// Marks the built-in `EditableText` field the Decisions key row owns. There is
/// at most one, and only the Settings view builds it.
#[derive(Component)]
pub struct KeyField;

/// The key row's `Copy path` label countdown. `remaining > 0.0` renders
/// `Copied`; the presentation ticks it back to zero.
#[derive(Resource, Debug, Default)]
pub struct CopyPathLabel {
    pub remaining: f32,
}

/// The clipboard backend the key row uses. Production installs [`System`] so
/// `Copy path` and paste reach the real OS clipboard through the existing
/// `bevy_clipboard::Clipboard` resource; every test world keeps the default
/// [`Memory`] buffer, so no test ever reads or writes the developer's OS
/// clipboard.
///
/// [`System`]: ClipboardPort::System
/// [`Memory`]: ClipboardPort::Memory
#[derive(Resource, Debug, PartialEq, Eq)]
pub enum ClipboardPort {
    /// An in-process buffer. The default, so a world that never opts in cannot
    /// reach the OS clipboard.
    Memory(Option<String>),
    /// The real system clipboard, through the `Clipboard` resource.
    System,
}

impl Default for ClipboardPort {
    fn default() -> Self {
        ClipboardPort::Memory(None)
    }
}

/// Read text through the port: the memory buffer in tests, `fetch_text` on the
/// OS clipboard in production.
pub fn clipboard_read(port: &ClipboardPort, clipboard: Option<&mut Clipboard>) -> Option<String> {
    match port {
        ClipboardPort::Memory(buffer) => buffer.clone(),
        ClipboardPort::System => clipboard
            .and_then(|clipboard| clipboard.fetch_text().poll_result())
            .and_then(Result::ok),
    }
}

/// Write text through the port: the memory buffer in tests, `set_text` on the
/// OS clipboard in production. A failed write is silent — `Copy path` is a
/// convenience, and no key value is ever involved.
pub fn clipboard_write(port: &mut ClipboardPort, clipboard: Option<&mut Clipboard>, text: &str) {
    match port {
        ClipboardPort::Memory(buffer) => *buffer = Some(text.to_string()),
        ClipboardPort::System => {
            if let Some(clipboard) = clipboard {
                let _ = clipboard.set_text(text);
            }
        }
    }
}

/// Surrounding **ASCII** whitespace, and only that — a trailing newline a key
/// paste carries is removed before the widget's all-or-nothing filter sees it
/// (`docs/title-and-menu.md` § Decisions settings §4.2).
pub fn trim_ascii_whitespace(text: &str) -> &str {
    text.trim_matches(|character: char| character.is_ascii_whitespace())
}

/// Replace every queued [`TextEdit::Paste`] with an `Insert` of the clipboard
/// text trimmed of surrounding ASCII whitespace. The widget's filter would drop
/// a whole paste for one rejected newline; trimming first means a `…\n` paste
/// survives. An empty result inserts nothing.
pub fn substitute_paste_edits(edits: &mut Vec<TextEdit>, clipboard: Option<&str>) {
    if !edits.iter().any(|edit| matches!(edit, TextEdit::Paste)) {
        return;
    }
    let trimmed = clipboard.map(trim_ascii_whitespace).unwrap_or("");
    let mut replaced = Vec::with_capacity(edits.len());
    for edit in edits.drain(..) {
        match edit {
            TextEdit::Paste => {
                if !trimmed.is_empty() {
                    replaced.push(TextEdit::Insert(trimmed.to_string().into()));
                }
            }
            other => replaced.push(other),
        }
    }
    *edits = replaced;
}
