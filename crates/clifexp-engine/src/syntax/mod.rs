mod ast;
mod error;
mod lexer;
mod parser;
mod span;

pub use ast::{AndOr, Command, Script, Word, WordPart};
pub use clifexp_platform::path::Platform;
pub use error::ParseError;
pub use lexer::{Operator, Token, TokenKind, lex, quote};
pub use parser::parse;
pub use span::Span;
