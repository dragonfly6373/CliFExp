use std::fmt;

use unicode_width::UnicodeWidthChar;

use super::lexer::Operator;
use super::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    pub message: String,
    pub span: Span,
}

impl ParseError {
    #[must_use]
    pub fn new(message: impl Into<String>, span: Span) -> Self {
        Self {
            message: message.into(),
            span,
        }
    }

    pub(crate) fn unsupported(op: Operator, span: Span) -> Self {
        let reason = match op {
            Operator::Pipe => ": pipes are not supported",
            Operator::Less | Operator::DLess | Operator::Great | Operator::DGreat => {
                ": redirections are not supported"
            }
            Operator::OrOr => ": only `&&` and `;` chain commands",
            Operator::AndAnd | Operator::Semi | Operator::Amp => "",
        };
        Self::new(format!("unsupported operator `{op}`{reason}"), span)
    }

    #[must_use]
    pub fn caret_line(&self, input: &str) -> String {
        let start = input.floor_char_boundary(self.span.start);
        let end = input.floor_char_boundary(self.span.end).max(start);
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

    #[must_use]
    pub fn render(&self, input: &str) -> String {
        format!("{self}\n{input}\n{}", self.caret_line(input))
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "parse error: {}", self.message)
    }
}

impl std::error::Error for ParseError {}
