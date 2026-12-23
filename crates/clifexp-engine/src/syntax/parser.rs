use std::iter::Peekable;
use std::vec;

use clifexp_platform::path::Platform;

use super::ast::{AndOr, Command, Script};
use super::error::ParseError;
use super::lexer::{Operator, Token, TokenKind, lex};
use super::span::Span;

pub fn parse(input: &str, platform: Platform) -> Result<Script, ParseError> {
    let tokens = lex(input, platform)?;
    Parser {
        tokens: tokens.into_iter().peekable(),
    }
    .script()
}

struct Parser {
    tokens: Peekable<vec::IntoIter<Token>>,
}

impl Parser {
    fn peek_op(&mut self) -> Option<(Operator, Span)> {
        match self.tokens.peek() {
            Some(Token {
                kind: TokenKind::Op(op),
                span,
            }) => Some((*op, *span)),
            _ => None,
        }
    }

    fn eat(&mut self, expected: Operator) -> Option<Span> {
        let (op, span) = self.peek_op()?;
        (op == expected).then(|| {
            self.tokens.next();
            span
        })
    }

    fn script(mut self) -> Result<Script, ParseError> {
        let mut script = Script::default();
        while self.tokens.peek().is_some() {
            if !script.lists.is_empty()
                && let Some(span) = self.eat(Operator::Amp)
            {
                script.background = Some(span);
                if let Some(extra) = self.tokens.next() {
                    return Err(ParseError::new("expected end of line after `&`", extra.span));
                }
                break;
            }
            script.lists.push(self.and_or()?);
            if let Some(span) = self.eat(Operator::Semi) {
                script.separators.push(span);
            }
        }
        Ok(script)
    }

    fn and_or(&mut self) -> Result<AndOr, ParseError> {
        let first = self.command(None)?;
        let mut span = first.span;
        let mut commands = vec![first];
        let mut operators = Vec::new();
        while let Some(op_span) = self.eat(Operator::AndAnd) {
            operators.push(op_span);
            let command = self.command(Some(op_span))?;
            span = span.to(command.span);
            commands.push(command);
        }
        Ok(AndOr {
            commands,
            operators,
            span,
        })
    }

    fn command(&mut self, after: Option<Span>) -> Result<Command, ParseError> {
        let mut words = Vec::new();
        while let Some(token) = self
            .tokens
            .next_if(|token| matches!(token.kind, TokenKind::Word(_)))
        {
            if let TokenKind::Word(word) = token.kind {
                words.push(word);
            }
        }
        let next = self.peek_op();
        if let Some((op, span)) = next
            && !op.is_supported()
        {
            return Err(ParseError::unsupported(op, span));
        }
        let span = match (words.first(), words.last()) {
            (Some(first), Some(last)) => first.span.to(last.span),
            _ => {
                return Err(match (next, after) {
                    (Some((op, span)), _) => {
                        ParseError::new(format!("expected a command before `{op}`"), span)
                    }
                    (None, Some(span)) => ParseError::new("expected a command after `&&`", span),
                    (None, None) => ParseError::new("expected a command", Span::default()),
                });
            }
        };
        Ok(Command { words, span })
    }
}
