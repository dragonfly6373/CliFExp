use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Unix,
    MacOs,
    Windows,
}

impl Platform {
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        {
            Self::Unix
        }
    }

    #[must_use]
    pub const fn is_windows(self) -> bool {
        matches!(self, Self::Windows)
    }

    #[must_use]
    pub const fn separator(self) -> char {
        if self.is_windows() { '\\' } else { '/' }
    }
}

#[must_use]
pub fn normalize_user_path(input: &str, cwd: &Path, home: &Path) -> PathBuf {
    normalize_user_path_for(input, cwd, home, Platform::current())
}

#[must_use]
pub fn normalize_user_path_for(input: &str, cwd: &Path, home: &Path, platform: Platform) -> PathBuf {
    if platform.is_windows() {
        PathBuf::from(normalize_windows(
            input,
            &cwd.to_string_lossy(),
            &home.to_string_lossy(),
        ))
    } else {
        PathBuf::from(normalize_unix(
            input,
            &cwd.to_string_lossy(),
            &home.to_string_lossy(),
        ))
    }
}

#[must_use]
pub fn display_path(path: &Path, home: &Path, max_width: usize) -> String {
    display_path_for(path, home, max_width, Platform::current())
}

#[must_use]
pub fn display_path_for(path: &Path, home: &Path, max_width: usize, platform: Platform) -> String {
    let raw = path.to_string_lossy();
    let home_raw = home.to_string_lossy();
    let (cleaned, cleaned_home) = if platform.is_windows() {
        (
            strip_windows_verbatim(&raw).replace('/', "\\"),
            strip_windows_verbatim(&home_raw).replace('/', "\\"),
        )
    } else {
        (raw.into_owned(), home_raw.into_owned())
    };
    let with_tilde = replace_home_prefix(&cleaned, &cleaned_home, platform);
    elide_middle(&with_tilde, max_width, platform.separator())
}

fn strip_windows_verbatim(s: &str) -> String {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\unc\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_owned()
    } else {
        s.to_owned()
    }
}

fn normalize_unix(input: &str, cwd: &str, home: &str) -> String {
    let expanded = if input.is_empty() {
        cwd.to_owned()
    } else if input == "~" {
        home.to_owned()
    } else if let Some(rest) = input.strip_prefix("~/") {
        let base = home.trim_end_matches('/');
        if base.is_empty() {
            format!("/{rest}")
        } else {
            format!("{base}/{rest}")
        }
    } else if input.starts_with('/') || cwd.is_empty() || cwd == "." {
        input.to_owned()
    } else {
        let base = cwd.trim_end_matches('/');
        if base.is_empty() {
            format!("/{input}")
        } else {
            format!("{base}/{input}")
        }
    };

    clean_unix(&expanded)
}

fn clean_unix(path: &str) -> String {
    let is_abs = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(&last) = parts.last() {
                if last != ".." {
                    parts.pop();
                } else if !is_abs {
                    parts.push("..");
                }
            } else if !is_abs {
                parts.push("..");
            }
        } else {
            parts.push(seg);
        }
    }
    if is_abs {
        if parts.is_empty() {
            "/".to_owned()
        } else {
            format!("/{}", parts.join("/"))
        }
    } else if parts.is_empty() {
        ".".to_owned()
    } else {
        parts.join("/")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum WinRoot {
    Drive(char),
    Unc(String, String),
    Relative,
}

fn extract_drive(s: &str) -> Option<char> {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        Some(char::from(bytes[0]).to_ascii_uppercase())
    } else {
        None
    }
}

fn parse_win_prefix(s: &str, default_drive: char) -> (WinRoot, &str) {
    let bytes = s.as_bytes();
    if let Some(rest) = s.strip_prefix(r"\\") {
        let mut iter = rest.splitn(3, '\\');
        let server = iter.next().unwrap_or("");
        let share = iter.next().unwrap_or("");
        let tail = iter.next().unwrap_or("");
        if !server.is_empty() && !share.is_empty() {
            return (WinRoot::Unc(server.to_owned(), share.to_owned()), tail);
        }
        return (WinRoot::Drive(default_drive), rest);
    }

    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let drive = char::from(bytes[0]).to_ascii_uppercase();
        let rest = &s[2..];
        let tail = rest.strip_prefix('\\').unwrap_or(rest);
        return (WinRoot::Drive(drive), tail);
    }

    if let Some(rest) = s.strip_prefix(r"\mnt\") {
        let rb = rest.as_bytes();
        if !rb.is_empty() && rb[0].is_ascii_alphabetic() && (rb.len() == 1 || rb[1] == b'\\') {
            let drive = char::from(rb[0]).to_ascii_uppercase();
            let tail = if rb.len() > 1 { &rest[2..] } else { "" };
            return (WinRoot::Drive(drive), tail);
        }
    }

    if let Some(rest) = s.strip_prefix('\\') {
        let rb = rest.as_bytes();
        if !rb.is_empty() && rb[0].is_ascii_alphabetic() && (rb.len() == 1 || rb[1] == b'\\') {
            let drive = char::from(rb[0]).to_ascii_uppercase();
            let tail = if rb.len() > 1 { &rest[2..] } else { "" };
            return (WinRoot::Drive(drive), tail);
        }
        return (WinRoot::Drive(default_drive), rest);
    }

    (WinRoot::Relative, s)
}

fn normalize_windows(input: &str, cwd: &str, home: &str) -> String {
    let clean_cwd = strip_windows_verbatim(cwd).replace('/', "\\");
    let clean_home = strip_windows_verbatim(home).replace('/', "\\");
    let default_drive = extract_drive(&clean_cwd).unwrap_or('C');

    let raw_input = strip_windows_verbatim(input).replace('/', "\\");

    let target = if raw_input.is_empty() {
        clean_cwd.clone()
    } else if raw_input == "~" {
        clean_home
    } else if let Some(rest) = raw_input.strip_prefix(r"~\") {
        let base = clean_home.trim_end_matches('\\');
        format!(r"{base}\{rest}")
    } else {
        raw_input
    };

    let (root, tail) = parse_win_prefix(&target, default_drive);
    match root {
        WinRoot::Drive(d) => format_win_path(&WinRoot::Drive(d), &clean_win_segments(tail, true)),
        WinRoot::Unc(server, share) => {
            format_win_path(&WinRoot::Unc(server, share), &clean_win_segments(tail, true))
        }
        WinRoot::Relative => {
            let (cwd_root, cwd_tail) = parse_win_prefix(&clean_cwd, default_drive);
            let combined = if cwd_tail.is_empty() {
                tail.to_owned()
            } else if tail.is_empty() {
                cwd_tail.to_owned()
            } else {
                format!(r"{cwd_tail}\{tail}")
            };
            let is_abs = !matches!(cwd_root, WinRoot::Relative);
            format_win_path(&cwd_root, &clean_win_segments(&combined, is_abs))
        }
    }
}

fn clean_win_segments(tail: &str, is_abs: bool) -> Vec<&str> {
    let mut parts: Vec<&str> = Vec::new();
    for seg in tail.split('\\') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            if let Some(&last) = parts.last() {
                if last != ".." {
                    parts.pop();
                } else if !is_abs {
                    parts.push("..");
                }
            } else if !is_abs {
                parts.push("..");
            }
        } else {
            parts.push(seg);
        }
    }
    parts
}

fn format_win_path(root: &WinRoot, parts: &[&str]) -> String {
    match root {
        WinRoot::Drive(d) => {
            if parts.is_empty() {
                format!(r"{d}:\")
            } else {
                format!(r"{d}:\{}", parts.join(r"\"))
            }
        }
        WinRoot::Unc(server, share) => {
            if parts.is_empty() {
                format!(r"\\{server}\{share}")
            } else {
                format!(r"\\{server}\{share}\{}", parts.join(r"\"))
            }
        }
        WinRoot::Relative => {
            if parts.is_empty() {
                ".".to_owned()
            } else {
                parts.join(r"\")
            }
        }
    }
}

fn replace_home_prefix(path: &str, home: &str, platform: Platform) -> String {
    let sep = platform.separator();
    let trimmed_home = home.trim_end_matches(sep);
    if trimmed_home.is_empty() {
        return path.to_owned();
    }
    if platform.is_windows() {
        let lower_path = path.to_ascii_lowercase();
        let lower_home = trimmed_home.to_ascii_lowercase();
        if lower_path == lower_home {
            return "~".to_owned();
        }
        let prefix = format!("{lower_home}{sep}");
        if lower_path.starts_with(&prefix) {
            let suffix = &path[trimmed_home.len()..];
            return format!("~{suffix}");
        }
    } else {
        if path == trimmed_home {
            return "~".to_owned();
        }
        if let Some(rest) = path.strip_prefix(trimmed_home)
            && rest.starts_with(sep)
        {
            return format!("~{rest}");
        }
    }
    path.to_owned()
}

fn elide_middle(path: &str, max_width: usize, sep: char) -> String {
    let total_chars = path.chars().count();
    if max_width == 0 || total_chars <= max_width {
        return path.to_owned();
    }
    if max_width == 1 {
        return "…".to_owned();
    }

    let (prefix, rest) = if sep == '\\' {
        if let Some(stripped) = path.strip_prefix(r"\\") {
            let mut it = stripped.splitn(3, '\\');
            let server = it.next().unwrap_or("");
            let share = it.next().unwrap_or("");
            let tail = it.next().unwrap_or("");
            if !server.is_empty() && !share.is_empty() {
                (format!(r"\\{server}\{share}"), tail)
            } else {
                (String::new(), path)
            }
        } else if path.len() >= 2 && path.as_bytes()[1] == b':' {
            let p = &path[..2];
            let r = path[2..].trim_start_matches('\\');
            (p.to_owned(), r)
        } else {
            (String::new(), path)
        }
    } else if let Some(stripped) = path.strip_prefix('/') {
        ("/".to_owned(), stripped)
    } else {
        (String::new(), path)
    };

    let comps: Vec<&str> = rest.split(sep).filter(|s| !s.is_empty()).collect();

    if comps.len() >= 3 {
        let first = if prefix.is_empty() {
            comps[0].to_owned()
        } else if prefix == "/" {
            format!("/{}", comps[0])
        } else {
            format!("{prefix}{sep}{}", comps[0])
        };
        let last_two = format!("{}{sep}{}", comps[comps.len() - 2], comps[comps.len() - 1]);
        let candidate = format!("{first}{sep}…{sep}{last_two}");
        if candidate.chars().count() <= max_width {
            return candidate;
        }
    }

    if comps.len() >= 2 {
        let first = if prefix.is_empty() {
            comps[0].to_owned()
        } else if prefix == "/" {
            format!("/{}", comps[0])
        } else {
            format!("{prefix}{sep}{}", comps[0])
        };
        let last = comps[comps.len() - 1];
        let candidate = format!("{first}{sep}…{sep}{last}");
        if candidate.chars().count() <= max_width {
            return candidate;
        }
    }

    let keep_tail = max_width - 1;
    let tail_chars: String = path
        .chars()
        .rev()
        .take(keep_tail)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    format!("…{tail_chars}")
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn norm(input: &str, cwd: &str, home: &str, platform: Platform) -> String {
        normalize_user_path_for(input, Path::new(cwd), Path::new(home), platform)
            .to_string_lossy()
            .into_owned()
    }

    #[test]
    fn normalization_table_cases() {
        let unix_cwd = "/home/alice/work";
        let unix_home = "/home/alice";
        let win_cwd = r"C:\Users\alice\work";
        let win_home = r"C:\Users\alice";

        let cases: &[(&str, &str, &str, Platform, &str)] = &[
            ("~", unix_cwd, unix_home, Platform::Unix, "/home/alice"),
            ("~/docs", unix_cwd, unix_home, Platform::Unix, "/home/alice/docs"),
            ("~/a/../b", unix_cwd, unix_home, Platform::Unix, "/home/alice/b"),
            (
                "~bob/file",
                unix_cwd,
                unix_home,
                Platform::Unix,
                "/home/alice/work/~bob/file",
            ),
            ("", unix_cwd, unix_home, Platform::Unix, "/home/alice/work"),
            (".", unix_cwd, unix_home, Platform::Unix, "/home/alice/work"),
            ("..", unix_cwd, unix_home, Platform::Unix, "/home/alice"),
            ("../..", unix_cwd, unix_home, Platform::Unix, "/home"),
            ("../../../../..", unix_cwd, unix_home, Platform::Unix, "/"),
            ("/", unix_cwd, unix_home, Platform::Unix, "/"),
            ("///a//b/./c/..", unix_cwd, unix_home, Platform::Unix, "/a/b"),
            (
                "foo/bar",
                unix_cwd,
                unix_home,
                Platform::Unix,
                "/home/alice/work/foo/bar",
            ),
            (
                "foo\\bar",
                unix_cwd,
                unix_home,
                Platform::Unix,
                "/home/alice/work/foo\\bar",
            ),
            ("/a/b\\c/d", unix_cwd, unix_home, Platform::Unix, "/a/b\\c/d"),
            (
                "~/docs",
                "/Users/alice/p",
                "/Users/alice",
                Platform::MacOs,
                "/Users/alice/docs",
            ),
            (
                "../x",
                "/Users/alice/p",
                "/Users/alice",
                Platform::MacOs,
                "/Users/alice/x",
            ),
            ("~", win_cwd, win_home, Platform::Windows, r"C:\Users\alice"),
            (
                "~/docs",
                win_cwd,
                win_home,
                Platform::Windows,
                r"C:\Users\alice\docs",
            ),
            (
                r"~\docs\a",
                win_cwd,
                win_home,
                Platform::Windows,
                r"C:\Users\alice\docs\a",
            ),
            (r"C:\x", win_cwd, win_home, Platform::Windows, r"C:\x"),
            ("C:/x", win_cwd, win_home, Platform::Windows, r"C:\x"),
            ("c:/x/y\\z", win_cwd, win_home, Platform::Windows, r"C:\x\y\z"),
            ("c:x", win_cwd, win_home, Platform::Windows, r"C:\x"),
            ("d:foo/bar", win_cwd, win_home, Platform::Windows, r"D:\foo\bar"),
            ("d:", win_cwd, win_home, Platform::Windows, r"D:\"),
            (r"C:\", win_cwd, win_home, Platform::Windows, r"C:\"),
            (r"C:\a\..\b", win_cwd, win_home, Platform::Windows, r"C:\b"),
            (r"C:\a\..\..\..", win_cwd, win_home, Platform::Windows, r"C:\"),
            (
                r"\\server\share\dir\file",
                win_cwd,
                win_home,
                Platform::Windows,
                r"\\server\share\dir\file",
            ),
            (
                r"\\server\share\a\..\b",
                win_cwd,
                win_home,
                Platform::Windows,
                r"\\server\share\b",
            ),
            (
                r"\\server\share\..\..\x",
                win_cwd,
                win_home,
                Platform::Windows,
                r"\\server\share\x",
            ),
            (
                r"\\?\C:\Users\alice",
                win_cwd,
                win_home,
                Platform::Windows,
                r"C:\Users\alice",
            ),
            (
                r"\\?\UNC\server\share\sub",
                win_cwd,
                win_home,
                Platform::Windows,
                r"\\server\share\sub",
            ),
            ("/c/Users", win_cwd, win_home, Platform::Windows, r"C:\Users"),
            (
                "/d/projects/app",
                win_cwd,
                win_home,
                Platform::Windows,
                r"D:\projects\app",
            ),
            ("/c", win_cwd, win_home, Platform::Windows, r"C:\"),
            ("/mnt/c/Users", win_cwd, win_home, Platform::Windows, r"C:\Users"),
            (
                "/mnt/e/data/file.txt",
                win_cwd,
                win_home,
                Platform::Windows,
                r"E:\data\file.txt",
            ),
            ("/mnt/c", win_cwd, win_home, Platform::Windows, r"C:\"),
            ("/", win_cwd, win_home, Platform::Windows, r"C:\"),
            ("/", r"D:\work", win_home, Platform::Windows, r"D:\"),
            (
                "/Windows/System32",
                r"D:\work",
                win_home,
                Platform::Windows,
                r"D:\Windows\System32",
            ),
            (
                "sub/dir",
                win_cwd,
                win_home,
                Platform::Windows,
                r"C:\Users\alice\work\sub\dir",
            ),
            (
                r"..\other",
                win_cwd,
                win_home,
                Platform::Windows,
                r"C:\Users\alice\other",
            ),
            ("", win_cwd, win_home, Platform::Windows, r"C:\Users\alice\work"),
        ];

        assert!(cases.len() >= 40);
        for &(input, cwd, home, platform, expected) in cases {
            assert_eq!(
                norm(input, cwd, home, platform),
                expected,
                "input={input:?} platform={platform:?}"
            );
        }
    }

    #[test]
    fn display_path_tilde_and_elision() {
        let home = Path::new("/home/alice");
        let p = Path::new("/home/alice/projects/evolus/clifexp/crates/platform/src");
        assert_eq!(display_path_for(home, home, 40, Platform::Unix), "~");
        assert_eq!(
            display_path_for(p, home, 100, Platform::Unix),
            "~/projects/evolus/clifexp/crates/platform/src"
        );

        let w40 = display_path_for(p, home, 40, Platform::Unix);
        assert!(w40.chars().count() <= 40, "w40={w40}");
        assert!(w40.starts_with("~/…/"));
        assert!(w40.ends_with("platform/src"));

        let w20 = display_path_for(p, home, 20, Platform::Unix);
        assert!(w20.chars().count() <= 20, "w20={w20}");
        assert!(w20.contains('…'));

        let w10 = display_path_for(p, home, 10, Platform::Unix);
        assert!(w10.chars().count() <= 10, "w10={w10}");
        assert!(w10.contains('…'));

        let win_home = Path::new(r"C:\Users\alice");
        let win_p = Path::new(r"\\?\C:\Users\alice\docs\report.pdf");
        assert_eq!(
            display_path_for(win_p, win_home, 80, Platform::Windows),
            r"~\docs\report.pdf"
        );
    }

    proptest! {
        #[test]
        fn normalize_is_idempotent_unix(input in "[a-zA-Z0-9_./~ -]{0,40}") {
            let cwd = Path::new("/home/alice/work");
            let home = Path::new("/home/alice");
            let once = normalize_user_path_for(&input, cwd, home, Platform::Unix);
            let twice = normalize_user_path_for(&once.to_string_lossy(), cwd, home, Platform::Unix);
            prop_assert_eq!(once, twice);
        }

        #[test]
        fn normalize_is_idempotent_windows(input in "[a-zA-Z0-9_./\\\\:~ -]{0,40}") {
            let cwd = Path::new(r"C:\Users\alice\work");
            let home = Path::new(r"C:\Users\alice");
            let once = normalize_user_path_for(&input, cwd, home, Platform::Windows);
            let twice = normalize_user_path_for(&once.to_string_lossy(), cwd, home, Platform::Windows);
            prop_assert_eq!(once, twice);
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_std_path_compat() {
        let cwd = Path::new(r"C:\Users\alice");
        let home = Path::new(r"C:\Users\alice");
        let normalized = normalize_user_path("sub/file.txt", cwd, home);
        assert!(normalized.is_absolute());
        assert_eq!(normalized, PathBuf::from(r"C:\Users\alice\sub\file.txt"));
    }
}
