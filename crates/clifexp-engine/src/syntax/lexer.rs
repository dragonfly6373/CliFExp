use std::fmt;

use clifexp_platform::path::Platform;

use super::ast::{Word, WordPart};
use super::error::ParseError;
use super::span::Span;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Operator {
    AndAnd,
    Semi,
    Amp,
    Pipe,
    OrOr,
    Less,
    DLess,
    Great,
    DGreat,
}

const OPERATORS: [(&str, Operator); 9] = [
    ("&&", Operator::AndAnd),
    ("||", Operator::OrOr),
    ("<<", Operator::DLess),
    (">>", Operator::DGreat),
    ("&", Operator::Amp),
    (";", Operator::Semi),
    ("|", Operator::Pipe),
    ("<", Operator::Less),
    (">", Operator::Great),
];

impl Operator {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AndAnd => "&&",
            Self::Semi => ";",
            Self::Amp => "&",
            Self::Pipe => "|",
            Self::OrOr => "||",
            Self::Less => "<",
            Self::DLess => "<<",
            Self::Great => ">",
            Self::DGreat => ">>",
        }
    }

    #[must_use]
    pub const fn is_supported(self) -> bool {
        matches!(self, Self::AndAnd | Self::Semi | Self::Amp)
    }
}

impl fmt::Display for Operator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenKind {
    Word(Word),
    Op(Operator),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub kind: TokenKind,
    pub span: Span,
}

pub fn lex(input: &str, platform: Platform) -> Result<Vec<Token>, ParseError> {
    let mut lexer = Lexer {
        input,
        platform,
        pos: 0,
    };
    let mut tokens = Vec::new();
    while let Some(c) = lexer.peek() {
        let start = lexer.pos;
        if is_blank(c) {
            lexer.bump();
        } else if let Some(op) = lexer.operator() {
            tokens.push(Token {
                kind: TokenKind::Op(op),
                span: Span::new(start, lexer.pos),
            });
        } else {
            let word = lexer.word()?;
            tokens.push(Token {
                span: word.span,
                kind: TokenKind::Word(word),
            });
        }
    }
    Ok(tokens)
}

#[must_use]
pub fn quote(word: &str) -> String {
    if !word.is_empty() && word.chars().all(is_safe) {
        return word.to_owned();
    }
    let mut out = String::with_capacity(word.len() + 2);
    out.push('\'');
    for c in word.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

fn is_safe(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | ':' | ',' | '+' | '=' | '@' | '%')
}

const fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

const fn is_operator_char(c: char) -> bool {
    matches!(c, '&' | ';' | '|' | '<' | '>')
}

const fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

const fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[derive(Default)]
struct Parts(Vec<WordPart>);

impl Parts {
    fn push_char(&mut self, c: char, quoted: bool, span: Span) {
        self.push_literal(c.encode_utf8(&mut [0; 4]), quoted, span);
    }

    fn push_literal(&mut self, value: &str, quoted: bool, span: Span) {
        if let Some(WordPart::Literal {
            text,
            quoted: last_quoted,
            span: last_span,
        }) = self.0.last_mut()
            && *last_quoted == quoted
            && last_span.end == span.start
        {
            text.push_str(value);
            last_span.end = span.end;
            return;
        }
        self.0.push(WordPart::Literal {
            text: value.to_owned(),
            quoted,
            span,
        });
    }
}

struct Lexer<'a> {
    input: &'a str,
    platform: Platform,
    pos: usize,
}

impl Lexer<'_> {
    fn rest(&self) -> &str {
        &self.input[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn peek_second(&self) -> Option<char> {
        self.rest().chars().nth(1)
    }

    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }

    fn operator(&mut self) -> Option<Operator> {
        let rest = self.rest();
        let (text, op) = OPERATORS.iter().find(|(text, _)| rest.starts_with(text))?;
        self.pos += text.len();
        Some(*op)
    }

    fn word(&mut self) -> Result<Word, ParseError> {
        let start = self.pos;
        let mut parts = Parts::default();
        if self.peek() == Some('~') && self.ends_tilde(self.peek_second()) {
            self.bump();
            parts.0.push(WordPart::Tilde {
                span: Span::new(start, self.pos),
            });
        }
        while let Some(c) = self.peek() {
            if is_blank(c) || is_operator_char(c) {
                break;
            }
            match c {
                '\'' => self.single_quoted(&mut parts)?,
                '"' => self.double_quoted(&mut parts)?,
                '\\' => self.escape(&mut parts)?,
                '$' => self.dollar(&mut parts),
                _ => {
                    let at = self.pos;
                    self.bump();
                    parts.push_char(c, false, Span::new(at, self.pos));
                }
            }
        }
        Ok(Word {
            parts: parts.0,
            span: Span::new(start, self.pos),
        })
    }

    fn ends_tilde(&self, next: Option<char>) -> bool {
        next.is_none_or(|c| {
            is_blank(c) || is_operator_char(c) || c == '/' || (c == '\\' && self.platform.is_windows())
        })
    }

    fn single_quoted(&mut self, parts: &mut Parts) -> Result<(), ParseError> {
        let start = self.pos;
        self.bump();
        let content_start = self.pos;
        let Some(len) = self.rest().find('\'') else {
            self.pos = self.input.len();
            return Err(ParseError::new(
                "unterminated single quote",
                Span::new(start, self.pos),
            ));
        };
        self.pos = content_start + len + 1;
        parts.push_literal(
            &self.input[content_start..content_start + len],
            true,
            Span::new(start, self.pos),
        );
        Ok(())
    }

    fn double_quoted(&mut self, parts: &mut Parts) -> Result<(), ParseError> {
        let start = self.pos;
        self.bump();
        let mut text = String::new();
        let mut segment_start = start;
        let mut has_var = false;
        loop {
            let Some(c) = self.peek() else {
                return Err(ParseError::new(
                    "unterminated double quote",
                    Span::new(start, self.input.len()),
                ));
            };
            match c {
                '"' => {
                    self.bump();
                    break;
                }
                '\\' if matches!(self.peek_second(), Some('"' | '\\' | '$')) => {
                    self.bump();
                    text.extend(self.bump());
                }
                '$' if self.peek_second().is_some_and(is_name_start) => {
                    if !text.is_empty() {
                        parts.push_literal(
                            &std::mem::take(&mut text),
                            true,
                            Span::new(segment_start, self.pos),
                        );
                    }
                    let var = self.variable(true);
                    parts.0.push(var);
                    has_var = true;
                    segment_start = self.pos;
                }
                _ => {
                    self.bump();
                    text.push(c);
                }
            }
        }
        if !text.is_empty() || !has_var {
            parts.push_literal(&text, true, Span::new(segment_start, self.pos));
        }
        Ok(())
    }

    fn escape(&mut self, parts: &mut Parts) -> Result<(), ParseError> {
        let start = self.pos;
        let escapes =
            !self.platform.is_windows() || matches!(self.peek_second(), Some(' ' | '\'' | '"' | '$' | '\\'));
        self.bump();
        if !escapes {
            parts.push_literal("\\", false, Span::new(start, self.pos));
            return Ok(());
        }
        let Some(c) = self.bump() else {
            return Err(ParseError::new("unterminated escape", Span::new(start, self.pos)));
        };
        parts.push_char(c, true, Span::new(start, self.pos));
        Ok(())
    }

    fn dollar(&mut self, parts: &mut Parts) {
        if self.peek_second().is_some_and(is_name_start) {
            let var = self.variable(false);
            parts.0.push(var);
        } else {
            let at = self.pos;
            self.bump();
            parts.push_literal("$", false, Span::new(at, self.pos));
        }
    }

    fn variable(&mut self, quoted: bool) -> WordPart {
        let start = self.pos;
        self.bump();
        let name_start = self.pos;
        while self.peek().is_some_and(is_name_char) {
            self.bump();
        }
        WordPart::Var {
            name: self.input[name_start..self.pos].to_owned(),
            quoted,
            span: Span::new(start, self.pos),
        }
    }
}
