use std::env;

use clifexp_platform::console::{ConsoleInfo, UTF8_CODE_PAGE, console_info};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorDepth {
    TrueColor,
    Indexed256,
    Ansi16,
    Mono,
}

impl ColorDepth {
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TrueColor => "truecolor",
            Self::Indexed256 => "256 colors",
            Self::Ansi16 => "16 colors",
            Self::Mono => "monochrome",
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TermEnv {
    pub windows: bool,
    pub console: Option<ConsoleInfo>,
    pub term: Option<String>,
    pub colorterm: Option<String>,
    pub lc_all: Option<String>,
    pub lc_ctype: Option<String>,
    pub lang: Option<String>,
    pub wt_session: bool,
    pub term_program: bool,
    pub no_color: bool,
}

impl TermEnv {
    #[must_use]
    pub fn from_env(no_color: bool) -> Self {
        let var = |name: &str| env::var_os(name).map(|value| value.to_string_lossy().into_owned());
        let set = |name: &str| env::var_os(name).is_some_and(|value| !value.is_empty());
        Self {
            windows: cfg!(windows),
            console: console_info(),
            term: var("TERM"),
            colorterm: var("COLORTERM"),
            lc_all: var("LC_ALL"),
            lc_ctype: var("LC_CTYPE"),
            lang: var("LANG"),
            wt_session: set("WT_SESSION"),
            term_program: set("TERM_PROGRAM"),
            no_color,
        }
    }

    fn term_is(&self, name: &str) -> bool {
        self.term
            .as_deref()
            .is_some_and(|term| term.eq_ignore_ascii_case(name))
    }

    const fn legacy_console(&self) -> bool {
        !self.wt_session && !self.term_program
    }

    fn locale(&self) -> Option<&str> {
        [&self.lc_all, &self.lc_ctype, &self.lang]
            .into_iter()
            .filter_map(Option::as_deref)
            .find(|value| !value.is_empty())
    }

    #[must_use]
    pub fn ascii_rule(&self) -> bool {
        if self.term_is("dumb") {
            return true;
        }
        if self.windows {
            return self.console.is_some_and(|console| {
                console.output_code_page != UTF8_CODE_PAGE
                    || (self.legacy_console() && !console.truetype_font)
            });
        }
        !self.locale().is_some_and(is_utf8_locale)
    }

    #[must_use]
    pub fn color_depth(&self) -> ColorDepth {
        if self.no_color || self.term_is("dumb") {
            return ColorDepth::Mono;
        }
        let colorterm = self.colorterm.as_deref().unwrap_or_default();
        if colorterm.eq_ignore_ascii_case("truecolor") || colorterm.eq_ignore_ascii_case("24bit") {
            return ColorDepth::TrueColor;
        }
        if self.windows && self.wt_session {
            return ColorDepth::TrueColor;
        }
        if self.term.as_deref().is_some_and(|term| term.contains("256color")) {
            return ColorDepth::Indexed256;
        }
        ColorDepth::Ansi16
    }
}

#[must_use]
pub fn is_utf8_locale(value: &str) -> bool {
    let Some((_, rest)) = value.split_once('.') else {
        return false;
    };
    let charset = rest.split('@').next().unwrap_or_default();
    charset.eq_ignore_ascii_case("utf-8") || charset.eq_ignore_ascii_case("utf8")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::{Overrides, Protocol, Resolution, Source, resolve};
    use clifexp_platform::config::ImageProtocol;

    fn unix(term: &str, lang: &str) -> TermEnv {
        TermEnv {
            term: Some(term.to_owned()),
            lang: Some(lang.to_owned()),
            ..TermEnv::default()
        }
    }

    fn windows(code_page: u32, truetype_font: bool, wt_session: bool) -> TermEnv {
        TermEnv {
            windows: true,
            console: Some(ConsoleInfo {
                output_code_page: code_page,
                truetype_font,
            }),
            wt_session,
            ..TermEnv::default()
        }
    }

    #[test]
    fn utf8_locales_are_recognised() {
        for value in ["en_US.UTF-8", "C.UTF-8", "de_DE.utf8", "sr_RS.UTF-8@latin"] {
            assert!(is_utf8_locale(value), "{value}");
        }
        for value in ["C", "POSIX", "en_US", "en_US.ISO-8859-1", "ja_JP.eucJP", ""] {
            assert!(!is_utf8_locale(value), "{value}");
        }
    }

    #[test]
    fn unix_rule_follows_term_and_the_first_set_locale_variable() {
        assert!(!unix("xterm-256color", "en_US.UTF-8").ascii_rule());
        assert!(unix("dumb", "en_US.UTF-8").ascii_rule());
        assert!(unix("xterm", "en_US.ISO-8859-1").ascii_rule());
        assert!(unix("xterm", "").ascii_rule());
        assert!(TermEnv::default().ascii_rule());

        let mut env = unix("xterm", "en_US.UTF-8");
        env.lc_all = Some("C".to_owned());
        assert!(env.ascii_rule());
        env.lc_all = Some(String::new());
        env.lc_ctype = Some("C.UTF-8".to_owned());
        env.lang = Some("C".to_owned());
        assert!(!env.ascii_rule());
    }

    #[test]
    fn windows_rule_uses_the_code_page_host_and_font() {
        assert!(windows(437, true, false).ascii_rule());
        assert!(windows(1252, true, true).ascii_rule());
        assert!(!windows(65001, true, false).ascii_rule());
        assert!(windows(65001, false, false).ascii_rule());
        assert!(!windows(65001, false, true).ascii_rule());

        let mut env = windows(65001, false, false);
        env.term_program = true;
        assert!(!env.ascii_rule());

        let no_console = TermEnv {
            windows: true,
            ..TermEnv::default()
        };
        assert!(!no_console.ascii_rule());
        let mut dumb = windows(65001, true, true);
        dumb.term = Some("dumb".to_owned());
        assert!(dumb.ascii_rule());
    }

    #[test]
    fn windows_ignores_unix_locale_variables() {
        let mut env = windows(65001, true, true);
        env.lang = Some("C".to_owned());
        assert!(!env.ascii_rule());
    }

    #[test]
    fn color_depth_rules() {
        let depth = |env: TermEnv| env.color_depth();
        assert_eq!(depth(unix("xterm-256color", "")), ColorDepth::Indexed256);
        assert_eq!(depth(unix("xterm", "")), ColorDepth::Ansi16);
        assert_eq!(depth(unix("dumb", "")), ColorDepth::Mono);
        let mut env = unix("xterm-256color", "");
        env.colorterm = Some("truecolor".to_owned());
        assert_eq!(depth(env.clone()), ColorDepth::TrueColor);
        env.colorterm = Some("24BIT".to_owned());
        assert_eq!(depth(env.clone()), ColorDepth::TrueColor);
        env.no_color = true;
        assert_eq!(depth(env), ColorDepth::Mono);
        assert_eq!(depth(windows(437, false, false)), ColorDepth::Ansi16);
        assert_eq!(depth(windows(65001, true, true)), ColorDepth::TrueColor);
    }

    #[test]
    fn the_ascii_rule_sits_between_tmux_and_detection() {
        let resolved = |config: ImageProtocol, env: Option<&str>, tmux: bool, term_env: &TermEnv| {
            let (overrides, _) =
                Overrides::from_parts(config, env.map(std::ffi::OsStr::new), tmux, term_env.ascii_rule());
            resolve(&overrides)
        };
        let legacy = windows(437, false, false);
        let modern = windows(65001, true, true);
        assert_eq!(
            resolved(ImageProtocol::Auto, None, false, &legacy),
            Resolution::Forced(Protocol::Ascii, Source::AsciiAuto)
        );
        assert_eq!(
            resolved(ImageProtocol::Auto, None, false, &modern),
            Resolution::Detect
        );
        assert_eq!(
            resolved(ImageProtocol::Auto, None, true, &legacy),
            Resolution::Forced(Protocol::Halfblocks, Source::Tmux)
        );
        assert_eq!(
            resolved(ImageProtocol::Sixel, None, false, &legacy),
            Resolution::Forced(Protocol::Sixel, Source::Config)
        );
        assert_eq!(
            resolved(ImageProtocol::Auto, Some("halfblocks"), false, &legacy),
            Resolution::Forced(Protocol::Halfblocks, Source::Env)
        );
    }
}
