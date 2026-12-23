use unicode_width::UnicodeWidthChar;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

impl Span {
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.len() == 0
    }

    #[must_use]
    pub fn to(self, other: Self) -> Self {
        Self::new(self.start.min(other.start), self.end.max(other.end))
    }

    #[must_use]
    pub fn slice(self, input: &str) -> &str {
        input.get(self.start..self.end).unwrap_or("")
    }

    #[must_use]
    pub fn caret_line(self, input: &str) -> String {
        let start = input.floor_char_boundary(self.start);
        let end = input.floor_char_boundary(self.end).max(start);
        let mut line = String::new();
        for c in input[..start].chars() {
            if c == '\t' {
                line.push('\t');
            } else {
                line.extend(std::iter::repeat_n(' ', c.width().unwrap_or(0)));
            }
        }
        let carets: usize = input[start..end].chars().map(|c| c.width().unwrap_or(1)).sum();
        line.extend(std::iter::repeat_n('^', carets.max(1)));
        line
    }
}
