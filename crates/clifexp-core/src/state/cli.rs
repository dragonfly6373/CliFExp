use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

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
    history_prefix: Option<String>,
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
        if line.is_empty() {
            return;
        }
        if self.history.last().is_some_and(|last| last == &line) {
            return;
        }
        self.history.push(line);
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
