use std::path::PathBuf;
use std::time::{Duration, Instant};

use clifexp_engine::complete::CandidateKind;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

use crate::event::ListedEntry;
use crate::state::req::ReqSlot;

/// Bottom CLI line editing and history state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CliState {
    /// Current input text.
    pub buffer: String,
    /// Cursor byte offset in `buffer`.
    pub cursor: usize,
    /// Session command history.
    pub history: Vec<String>,
    /// Active history index while browsing.
    pub history_idx: Option<usize>,
    /// Command line of the last parse or expansion error, with the byte span to underline.
    pub error_caret: Option<CliErrorCaret>,
    /// Completion candidates for the word at the cursor (Desktop popup, TUI status line).
    pub completion: Option<CompletionView>,
    history_prefix: Option<String>,
    history_at: Vec<Option<Instant>>,
    pub(super) listing: Option<(PathBuf, Vec<ListedEntry>)>,
    pub(super) listing_req: ReqSlot,
    pub(super) pending_tab: bool,
}

/// Completion candidates and history matches for the word at the CLI cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionView {
    /// Command line the candidates were computed for.
    pub line: String,
    /// Byte offset where the completed word starts.
    pub start: usize,
    /// Byte offset where the completed word ends (the cursor).
    pub end: usize,
    /// The word as typed, without quotes.
    pub typed: String,
    /// Longest common prefix of every match, without quotes.
    pub common: String,
    /// Matching commands, flags or paths, at most `clifexp_engine::complete::MAX_CANDIDATES`.
    pub items: Vec<CompletionItem>,
    /// Number of matches before the list was capped.
    pub total: usize,
    /// Earlier command lines containing the typed word, newest first.
    pub history: Vec<HistoryMatch>,
    /// Highlighted row, counting `items` first and then `history`.
    pub selected: usize,
    /// Whether the user moved the highlight with the arrow keys.
    pub moved: bool,
    /// Text drawn weak after the cursor: what Tab would insert next.
    pub ghost: String,
}

impl CompletionView {
    /// Total number of selectable rows (`items` and `history`).
    #[must_use]
    pub fn rows(&self) -> usize {
        self.items.len() + self.history.len()
    }
}

/// One completion candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionItem {
    /// Full word value without quotes (directories end with a separator).
    pub value: String,
    /// What the candidate is.
    pub kind: CandidateKind,
    /// Command summary or flag help; empty for paths.
    pub detail: String,
    /// Item count of a directory when the Explorer already knows it.
    pub count: Option<usize>,
}

/// A history line offered by the completion popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryMatch {
    /// The command line.
    pub line: String,
    /// Time since it ran, when it ran in this session.
    pub age: Option<Duration>,
}

/// Formats an elapsed time as `just now`, `5 min ago`, `2 h ago`, `Yesterday` or `3 days ago`.
#[must_use]
pub fn relative_age(elapsed: Duration) -> String {
    let secs = elapsed.as_secs();
    match secs {
        0..60 => "just now".to_owned(),
        60..3_600 => format!("{} min ago", secs / 60),
        3_600..86_400 => format!("{} h ago", secs / 3_600),
        86_400..172_800 => "Yesterday".to_owned(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

/// Failed command line shown with a caret under the offending span until the next key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliErrorCaret {
    /// Command line as typed.
    pub line: String,
    /// Byte offset where the span starts.
    pub start: usize,
    /// Byte offset where the span ends.
    pub end: usize,
}

impl CliState {
    /// Clears the input buffer and resets the cursor and history selection.
    pub fn clear(&mut self) {
        self.buffer.clear();
        self.cursor = 0;
        self.history_idx = None;
        self.history_prefix = None;
        self.completion = None;
        self.pending_tab = false;
    }

    fn reset_history_nav(&mut self) {
        self.history_idx = None;
        self.history_prefix = None;
    }

    /// Inserts a character at the cursor position.
    pub fn push_char(&mut self, ch: char) {
        self.buffer.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
        self.reset_history_nav();
    }

    /// Inserts a string slice at the cursor position.
    pub fn push_str(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.buffer.insert_str(self.cursor, text);
        self.cursor += text.len();
        self.reset_history_nav();
    }

    /// Inserts bracketed paste text with newlines replaced by spaces.
    pub fn paste(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let mut sanitized = String::with_capacity(text.len());
        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            match ch {
                '\r' => {
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    sanitized.push(' ');
                }
                '\n' => sanitized.push(' '),
                _ => sanitized.push(ch),
            }
        }
        self.push_str(&sanitized);
    }

    /// Moves the cursor left by one grapheme cluster.
    pub fn move_left(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let prev = UnicodeSegmentation::grapheme_indices(&self.buffer[..self.cursor], true)
            .next_back()
            .map_or(0, |(idx, _)| idx);
        self.cursor = prev;
        true
    }

    /// Moves the cursor right by one grapheme cluster.
    pub fn move_right(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        let step = UnicodeSegmentation::graphemes(&self.buffer[self.cursor..], true)
            .next()
            .map_or(0, str::len);
        self.cursor += step;
        step > 0
    }

    /// Moves the cursor to the start of the buffer.
    pub fn move_home(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.cursor = 0;
        true
    }

    /// Moves the cursor to the end of the buffer.
    pub fn move_end(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        self.cursor = self.buffer.len();
        true
    }

    /// Deletes the grapheme cluster immediately before the cursor.
    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let prev = UnicodeSegmentation::grapheme_indices(&self.buffer[..self.cursor], true)
            .next_back()
            .map_or(0, |(idx, _)| idx);
        self.buffer.drain(prev..self.cursor);
        self.cursor = prev;
        self.reset_history_nav();
        true
    }

    /// Deletes the grapheme cluster at the cursor.
    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        let len = UnicodeSegmentation::graphemes(&self.buffer[self.cursor..], true)
            .next()
            .map_or(0, str::len);
        if len == 0 {
            return false;
        }
        self.buffer.drain(self.cursor..self.cursor + len);
        self.reset_history_nav();
        true
    }

    /// Deletes the word immediately before the cursor.
    pub fn kill_word_back(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let mut iter = UnicodeSegmentation::grapheme_indices(&self.buffer[..self.cursor], true).rev();
        let mut start = self.cursor;
        let mut seen_non_ws = false;
        for (idx, g) in &mut iter {
            let is_ws = g.chars().all(char::is_whitespace);
            if !seen_non_ws {
                if !is_ws {
                    seen_non_ws = true;
                }
                start = idx;
            } else if is_ws {
                break;
            } else {
                start = idx;
            }
        }
        self.buffer.drain(start..self.cursor);
        self.cursor = start;
        self.reset_history_nav();
        true
    }

    /// Deletes from the start of the buffer to the cursor.
    pub fn kill_to_start(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        self.buffer.drain(..self.cursor);
        self.cursor = 0;
        self.reset_history_nav();
        true
    }

    /// Deletes from the cursor to the end of the buffer.
    pub fn kill_to_end(&mut self) -> bool {
        if self.cursor >= self.buffer.len() {
            return false;
        }
        self.buffer.truncate(self.cursor);
        self.reset_history_nav();
        true
    }

    /// Appends a command to session history, skipping empty lines and consecutive duplicates.
    pub fn push_history(&mut self, line: String) {
        self.record_history(line, None);
    }

    /// Appends `line` to history as run at `at`, skipping consecutive duplicates (whose time is refreshed).
    pub fn push_history_at(&mut self, line: String, at: Instant) {
        self.record_history(line, Some(at));
    }

    fn record_history(&mut self, line: String, at: Option<Instant>) {
        if line.is_empty() {
            return;
        }
        self.history_at.resize(self.history.len(), None);
        if self.history.last().is_some_and(|last| last == &line) {
            if let Some(last) = self.history_at.last_mut() {
                *last = at;
            }
            return;
        }
        self.history.push(line);
        self.history_at.push(at);
    }

    /// Time at which history entry `idx` was recorded, when known.
    #[must_use]
    pub fn history_time(&self, idx: usize) -> Option<Instant> {
        self.history_at.get(idx).copied().flatten()
    }

    /// Recalls the previous history entry matching the current prefix.
    pub fn history_prev(&mut self) -> bool {
        let end = self.history_idx.unwrap_or(self.history.len());
        let prefix = self.history_prefix.as_deref().unwrap_or(&self.buffer);
        let found = (0..end).rev().find(|&idx| self.history[idx].starts_with(prefix));
        let Some(idx) = found else {
            return false;
        };
        if self.history_prefix.is_none() {
            self.history_prefix = Some(self.buffer.clone());
        }
        self.history_idx = Some(idx);
        self.buffer = self.history[idx].clone();
        self.cursor = self.buffer.len();
        true
    }

    /// Recalls the next matching history entry, or restores the original draft.
    pub fn history_next(&mut self) -> bool {
        let Some(cur_idx) = self.history_idx else {
            return false;
        };
        let prefix = self.history_prefix.as_deref().unwrap_or("");
        let found = (cur_idx + 1..self.history.len()).find(|&idx| self.history[idx].starts_with(prefix));
        if let Some(idx) = found {
            self.history_idx = Some(idx);
            self.buffer = self.history[idx].clone();
            self.cursor = self.buffer.len();
        } else {
            self.buffer = self.history_prefix.take().unwrap_or_default();
            self.history_idx = None;
            self.cursor = self.buffer.len();
        }
        true
    }

    /// Returns the display column width of text before the cursor.
    #[must_use]
    pub fn cursor_display_width(&self) -> usize {
        let end = self.cursor.min(self.buffer.len());
        UnicodeWidthStr::width(&self.buffer[..end])
    }
}
