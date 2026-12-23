use super::error::ParseError;
use super::span::Span;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordPart {
    Literal { text: String, quoted: bool, span: Span },
    Var { name: String, quoted: bool, span: Span },
    Tilde { span: Span },
}

impl WordPart {
    #[must_use]
    pub const fn span(&self) -> Span {
        match self {
            Self::Literal { span, .. } | Self::Var { span, .. } | Self::Tilde { span } => *span,
        }
    }

    #[must_use]
    pub const fn is_quoted(&self) -> bool {
        match self {
            Self::Literal { quoted, .. } | Self::Var { quoted, .. } => *quoted,
            Self::Tilde { .. } => false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    pub parts: Vec<WordPart>,
    pub span: Span,
}

impl Word {
    #[must_use]
    pub fn text(&self) -> String {
        let mut out = String::new();
        for part in &self.parts {
            match part {
                WordPart::Literal { text, .. } => out.push_str(text),
                WordPart::Var { name, .. } => {
                    out.push('$');
                    out.push_str(name);
                }
                WordPart::Tilde { .. } => out.push('~'),
            }
        }
        out
    }

    #[must_use]
    pub fn literal(&self) -> Option<String> {
        self.parts
            .iter()
            .all(|part| matches!(part, WordPart::Literal { .. }))
            .then(|| self.text())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub words: Vec<Word>,
    pub span: Span,
}

impl Command {
    #[must_use]
    pub fn name(&self) -> Option<&Word> {
        self.words.first()
    }

    #[must_use]
    pub fn args(&self) -> &[Word] {
        self.words.get(1..).unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AndOr {
    pub commands: Vec<Command>,
    pub operators: Vec<Span>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Script {
    pub lists: Vec<AndOr>,
    pub separators: Vec<Span>,
    pub background: Option<Span>,
}

impl Script {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lists.is_empty()
    }

    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.lists.iter().flat_map(|list| &list.commands)
    }

    pub fn single_command(&self) -> Result<Option<&Command>, ParseError> {
        let chaining = self
            .separators
            .iter()
            .chain(self.lists.iter().flat_map(|list| &list.operators))
            .min_by_key(|span| span.start);
        if let Some(span) = chaining {
            return Err(ParseError::new("chaining is available in v1.5", *span));
        }
        if let Some(span) = self.background {
            return Err(ParseError::new("background jobs are available in v2.0", span));
        }
        Ok(self.commands().next())
    }
}
