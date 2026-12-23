mod error;
mod field;
mod glob;
mod vars;

use std::path::{Path, PathBuf};

use clifexp_platform::path::{Platform, normalize_user_path_for};

use crate::syntax::{Command, Span, Word, WordPart};

pub use error::{ExpandError, ExpandErrorKind};
use field::Field;
pub use glob::{FsGlob, GlobError, GlobProvider};
pub use vars::{VarValue, Vars};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arg {
    pub text: String,
    pub span: Span,
}

pub struct Expander<'a> {
    pub platform: Platform,
    pub cwd: &'a Path,
    pub home: &'a Path,
    pub vars: &'a Vars,
    pub glob: &'a dyn GlobProvider,
}

impl Expander<'_> {
    pub fn command(&self, command: &Command) -> Result<Vec<Arg>, ExpandError> {
        let mut args = Vec::new();
        for word in &command.words {
            args.extend(self.word(word)?);
        }
        Ok(args)
    }

    pub fn word(&self, word: &Word) -> Result<Vec<Arg>, ExpandError> {
        let mut fields = vec![Field::default()];
        for part in &word.parts {
            match part {
                WordPart::Literal { text, quoted, .. } => last(&mut fields).push(text, !quoted),
                WordPart::Tilde { .. } => last(&mut fields).push(&self.home.to_string_lossy(), false),
                WordPart::Var { name, span, .. } => match self.lookup(name) {
                    Some(VarValue::Scalar(value)) => last(&mut fields).push(&value, false),
                    Some(VarValue::Array(items)) => {
                        for (i, item) in items.iter().enumerate() {
                            if i > 0 {
                                fields.push(Field::default());
                            }
                            last(&mut fields).push(item, false);
                        }
                    }
                    None => {
                        return Err(ExpandError::new(
                            ExpandErrorKind::UnboundVariable(name.clone()),
                            *span,
                        ));
                    }
                },
            }
        }
        let mut args = Vec::new();
        for field in fields.into_iter().filter(|field| field.real) {
            if field.has_glob() {
                let matches = self
                    .glob
                    .glob(&field.pattern(), self.cwd, self.platform)
                    .map_err(|error| {
                        ExpandError::new(
                            ExpandErrorKind::InvalidPattern {
                                pattern: field.text(),
                                reason: error.0,
                            },
                            word.span,
                        )
                    })?;
                if matches.is_empty() {
                    return Err(ExpandError::new(
                        ExpandErrorKind::NoMatch(field.text()),
                        word.span,
                    ));
                }
                args.extend(matches.into_iter().map(|text| Arg {
                    text,
                    span: word.span,
                }));
            } else {
                args.push(Arg {
                    text: field.text(),
                    span: word.span,
                });
            }
        }
        Ok(args)
    }

    #[must_use]
    pub fn path(&self, arg: &str) -> PathBuf {
        normalize_operand(arg, self.cwd, self.platform)
    }

    fn lookup(&self, name: &str) -> Option<VarValue> {
        match name {
            "HOME" => Some(VarValue::Scalar(self.home.to_string_lossy().into_owned())),
            "PWD" => Some(VarValue::Scalar(self.cwd.to_string_lossy().into_owned())),
            _ => self.vars.get(name, self.platform).cloned(),
        }
    }
}

fn last(fields: &mut Vec<Field>) -> &mut Field {
    if fields.is_empty() {
        fields.push(Field::default());
    }
    let index = fields.len() - 1;
    &mut fields[index]
}

#[must_use]
pub fn normalize_operand(text: &str, cwd: &Path, platform: Platform) -> PathBuf {
    if text.starts_with('~') {
        normalize_user_path_for(&format!(".{}{text}", platform.separator()), cwd, cwd, platform)
    } else {
        normalize_user_path_for(text, cwd, cwd, platform)
    }
}
