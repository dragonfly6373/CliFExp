use std::fmt;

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
        self.span.caret_line(input)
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
