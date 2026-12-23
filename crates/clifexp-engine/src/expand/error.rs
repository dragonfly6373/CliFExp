use std::fmt;

use crate::syntax::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpandErrorKind {
    NoMatch(String),
    UnboundVariable(String),
    InvalidPattern { pattern: String, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpandError {
    pub kind: ExpandErrorKind,
    pub span: Span,
}

impl ExpandError {
    #[must_use]
    pub const fn new(kind: ExpandErrorKind, span: Span) -> Self {
        Self { kind, span }
    }

    #[must_use]
    pub fn caret_line(&self, input: &str) -> String {
        self.span.caret_line(input)
    }

    #[must_use]
    pub fn render(&self, input: &str) -> String {
        format!("{self}\n{input}\n{}", self.caret_line(input))
    }
}

impl fmt::Display for ExpandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.kind {
            ExpandErrorKind::NoMatch(pattern) => write!(f, "no match: {pattern}"),
            ExpandErrorKind::UnboundVariable(name) => write!(f, "unbound variable: ${name}"),
            ExpandErrorKind::InvalidPattern { pattern, reason } => {
                write!(f, "invalid pattern: {pattern}: {reason}")
            }
        }
    }
}

impl std::error::Error for ExpandError {}
