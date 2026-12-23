use std::fmt;
use std::path::Path;

use clifexp_platform::meta::EntryKind;
use clifexp_platform::path::Platform;
use clifexp_platform::vfs::VirtualFs;
use globset::{GlobBuilder, GlobMatcher};

use super::field::literal_component;
use super::normalize_operand as normalize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GlobError(pub String);

impl fmt::Display for GlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for GlobError {}

pub trait GlobProvider {
    fn glob(&self, pattern: &str, cwd: &Path, platform: Platform) -> Result<Vec<String>, GlobError>;
}

pub struct FsGlob<'a> {
    fs: &'a dyn VirtualFs,
}

impl<'a> FsGlob<'a> {
    #[must_use]
    pub fn new(fs: &'a dyn VirtualFs) -> Self {
        Self { fs }
    }
}

enum Component {
    Literal(String),
    Recursive,
    Pattern { matcher: GlobMatcher, dot: bool },
}

impl Component {
    fn compile(text: &str, platform: Platform) -> Result<Self, GlobError> {
        if text == "**" {
            return Ok(Self::Recursive);
        }
        if let Some(literal) = literal_component(text) {
            return Ok(Self::Literal(literal));
        }
        let glob = GlobBuilder::new(text)
            .literal_separator(true)
            .backslash_escape(false)
            .case_insensitive(!matches!(platform, Platform::Unix))
            .build()
            .map_err(|error| GlobError(error.kind().to_string()))?;
        Ok(Self::Pattern {
            matcher: glob.compile_matcher(),
            dot: text.starts_with('.'),
        })
    }
}

struct Walk<'a> {
    fs: &'a dyn VirtualFs,
    dirs_only: bool,
    sep: char,
    out: Vec<String>,
}

impl GlobProvider for FsGlob<'_> {
    fn glob(&self, pattern: &str, cwd: &Path, platform: Platform) -> Result<Vec<String>, GlobError> {
        let is_sep = |c: char| c == '/' || (c == '\\' && platform.is_windows());
        let prefix_len = prefix_len(pattern, is_sep);
        let rest = &pattern[prefix_len..];
        let mut components = rest
            .split(is_sep)
            .filter(|component| !component.is_empty())
            .map(|component| Component::compile(component, platform))
            .collect::<Result<Vec<_>, _>>()?;
        if matches!(components.last(), Some(Component::Recursive)) {
            components.push(Component::compile("*", platform)?);
        }
        let prefix = literal_component(&pattern[..prefix_len]).unwrap_or_default();
        let base = if prefix.is_empty() {
            cwd.to_path_buf()
        } else {
            normalize(&prefix, cwd, platform)
        };
        let mut walk = Walk {
            fs: self.fs,
            dirs_only: rest.ends_with(is_sep),
            sep: if platform.is_windows() && pattern.contains('\\') {
                '\\'
            } else {
                '/'
            },
            out: Vec::new(),
        };
        walk.visit(&base, "", &components);
        let mut matches: Vec<String> = walk.out.into_iter().map(|rel| format!("{prefix}{rel}")).collect();
        matches.sort();
        matches.dedup();
        Ok(matches)
    }
}

fn prefix_len(pattern: &str, is_sep: impl Fn(char) -> bool) -> usize {
    let mut start = 0;
    let mut last_start = 0;
    for (i, c) in pattern
        .char_indices()
        .chain(std::iter::once((pattern.len(), '/')))
    {
        if i == pattern.len() || is_sep(c) {
            let component = &pattern[start..i];
            if !component.is_empty() {
                if component == "**" || literal_component(component).is_none() {
                    return start;
                }
                last_start = start;
            }
            start = i + c.len_utf8();
        }
    }
    last_start
}

impl Walk<'_> {
    fn visit(&mut self, dir: &Path, rel: &str, components: &[Component]) {
        let Some((first, rest)) = components.split_first() else {
            if !self.dirs_only {
                self.out.push(rel.to_owned());
            } else if self.is_dir(dir) {
                self.out.push(format!("{rel}{}", self.sep));
            }
            return;
        };
        match first {
            Component::Literal(name) => {
                let path = dir.join(name);
                if rest.is_empty() && self.fs.symlink_metadata(&path).is_err() {
                    return;
                }
                self.visit(&path, &self.join(rel, name), rest);
            }
            Component::Pattern { matcher, dot } => {
                for (name, path) in self.entries(dir, *dot) {
                    if matcher.is_match(&name) {
                        self.visit(&path, &self.join(rel, &name), rest);
                    }
                }
            }
            Component::Recursive => {
                self.visit(dir, rel, rest);
                for (name, path) in self.entries(dir, false) {
                    let is_real_dir = self
                        .fs
                        .symlink_metadata(&path)
                        .is_ok_and(|m| m.kind == EntryKind::Dir);
                    if is_real_dir {
                        self.visit(&path, &self.join(rel, &name), components);
                    }
                }
            }
        }
    }

    fn entries(&self, dir: &Path, dot: bool) -> Vec<(String, std::path::PathBuf)> {
        let Ok(iter) = self.fs.read_dir(dir) else {
            return Vec::new();
        };
        iter.filter_map(Result::ok)
            .filter(|entry| dot || !entry.name.starts_with('.'))
            .map(|entry| (entry.name, entry.path))
            .collect()
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.fs.metadata(path).is_ok_and(|m| {
            matches!(
                m.kind,
                EntryKind::Dir
                    | EntryKind::Link {
                        target_is_dir: true,
                        ..
                    }
            )
        })
    }

    fn join(&self, rel: &str, name: &str) -> String {
        if rel.is_empty() {
            name.to_owned()
        } else {
            format!("{rel}{}{name}", self.sep)
        }
    }
}
