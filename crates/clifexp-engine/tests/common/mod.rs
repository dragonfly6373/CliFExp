#![allow(dead_code)]

use clifexp_engine::syntax::{ParseError, Span, Token, TokenKind, Word, WordPart};

pub fn word(word: &Word) -> String {
    word.parts
        .iter()
        .map(|part| match part {
            WordPart::Literal {
                text, quoted: false, ..
            } => text.clone(),
            WordPart::Literal {
                text, quoted: true, ..
            } => format!("[{text}]"),
            WordPart::Var {
                name, quoted: false, ..
            } => format!("${{{name}}}"),
            WordPart::Var {
                name, quoted: true, ..
            } => format!("\"${{{name}}}\""),
            WordPart::Tilde { .. } => "~".to_owned(),
        })
        .collect()
}

pub fn tokens(tokens: &[Token]) -> Vec<String> {
    tokens
        .iter()
        .map(|token| match &token.kind {
            TokenKind::Word(w) => word(w),
            TokenKind::Op(op) => format!("op({op})"),
        })
        .collect()
}

pub fn assert_spans_valid(input: &str, tokens: &[Token]) {
    let mut previous_end = 0;
    for token in tokens {
        assert!(
            token.span.start >= previous_end,
            "{input:?}: overlapping {token:?}"
        );
        assert!(token.span.start < token.span.end, "{input:?}: empty {token:?}");
        assert!(
            input.get(token.span.start..token.span.end).is_some(),
            "{input:?}: bad {token:?}"
        );
        previous_end = token.span.end;
    }
}

pub fn assert_error_valid(input: &str, error: &ParseError) {
    let Span { start, end } = error.span;
    assert!(
        start <= end && end <= input.len(),
        "{input:?}: span out of range {error:?}"
    );
    assert!(
        input.is_char_boundary(start) && input.is_char_boundary(end),
        "{input:?}: {error:?}"
    );
    assert!(error.caret_line(input).ends_with('^'));
    assert!(error.render(input).starts_with("parse error: "));
}
