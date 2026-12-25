use std::fmt::Write as _;

use clifexp_engine::builtins::{Builtin, Registry};
use clifexp_render::code::CodeStyle;
use clifexp_render::doc::StyledDoc;
use clifexp_render::markdown;

use crate::state::keymap::{Action, KeyContext};
use crate::state::shortcuts::{ShortcutRow, ShortcutScope, ShortcutSection, shortcut_catalogue};
use crate::state::ui_commands::{UI_COMMANDS, UiCommand, lookup};

pub(super) const HELP_TITLE: &str = "Help";
pub(super) const KEYS_HEADING: &str = "Keyboard Shortcuts";
pub(super) const COMMANDS_HEADING: &str = "Commands";
pub(super) const SHELL_HEADING: &str = "Shell Commands";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Surface {
    Desktop,
    Terminal,
}

impl Surface {
    pub(super) const fn of(windows_supported: bool) -> Self {
        if windows_supported {
            Self::Desktop
        } else {
            Self::Terminal
        }
    }

    const fn shows(self, scope: ShortcutScope) -> bool {
        match (self, scope) {
            (_, ShortcutScope::CommandLine) => true,
            (Self::Desktop, ShortcutScope::Keymap(ctx)) => !matches!(ctx, KeyContext::DocumentTab),
            (Self::Desktop, ShortcutScope::Desktop) => true,
            (Self::Terminal, ShortcutScope::Keymap(ctx)) => {
                !matches!(ctx, KeyContext::DocumentWindow | KeyContext::ImageWindow)
            }
            (Self::Terminal, ShortcutScope::Desktop) => false,
        }
    }
}

pub(super) fn shortcut_rows(surface: Surface) -> Vec<ShortcutRow> {
    shortcut_catalogue()
        .into_iter()
        .filter(|row| surface.shows(row.scope))
        .filter(|row| surface == Surface::Desktop || row.action != Some(Action::ImagePopOut))
        .collect()
}

pub(super) fn topic_heading(topic: &str) -> Option<String> {
    let ui_only = topic.starts_with(':');
    let name = topic.strip_prefix(':').unwrap_or(topic);
    if !ui_only && let Some(builtin) = Registry::standard().lookup(name) {
        return Some(builtin.name.to_owned());
    }
    lookup(name).map(|command| format!(":{}", command.name))
}

pub(super) fn render(surface: Surface, width: usize, theme: &str) -> StyledDoc {
    let mut doc = markdown::render(&help_markdown(surface), width, CodeStyle::named(theme));
    doc.meta.title = Some(HELP_TITLE.to_owned());
    doc
}

pub(super) fn help_markdown(surface: Surface) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# CliFExp {HELP_TITLE}\n");
    let _ = writeln!(
        out,
        "Press a key below, or type a command after `:` on the command line. `:help <command>` jumps to that \
         command here; `?` opens this page.\n"
    );
    keys_section(&mut out, surface);
    commands_section(&mut out);
    shell_section(&mut out, Registry::standard());
    out
}

fn keys_section(out: &mut String, surface: Surface) {
    let rows = shortcut_rows(surface);
    let _ = writeln!(out, "## {KEYS_HEADING}\n");
    for section in ShortcutSection::ALL {
        let rows: Vec<&ShortcutRow> = rows.iter().filter(|row| row.section == section).collect();
        if rows.is_empty() {
            continue;
        }
        let _ = writeln!(out, "### {}\n", section.title());
        let _ = writeln!(out, "| Keys | Action | Command |\n| --- | --- | --- |");
        for row in rows {
            let keys: Vec<String> = row.keys.iter().map(|key| code(key)).collect();
            let mut label = escape(row.label);
            if row.coming_soon {
                label.push_str(" (coming soon)");
            }
            let cli = row.cli.map_or_default(code);
            let _ = writeln!(
                out,
                "| {} | {} | {} |",
                cell(&keys.join(" ")),
                cell(&label),
                cell(&cli)
            );
        }
        out.push('\n');
    }
}

fn commands_section(out: &mut String) {
    let _ = writeln!(out, "## {COMMANDS_HEADING}\n");
    let _ = writeln!(
        out,
        "Commands that start with `:` act on CliFExp itself; type them on the command line.\n"
    );
    for command in UI_COMMANDS {
        ui_command(out, command);
    }
}

fn ui_command(out: &mut String, command: &UiCommand) {
    let _ = writeln!(out, "### :{}\n", command.name);
    let mut line = code(command.usage);
    if !command.aliases.is_empty() {
        let aliases: Vec<String> = command
            .aliases
            .iter()
            .map(|alias| code(&format!(":{alias}")))
            .collect();
        let _ = write!(line, " (also {})", aliases.join(", "));
    }
    let _ = writeln!(out, "{line}: {}.\n", escape(command.summary));
}

fn shell_section(out: &mut String, registry: Registry) {
    let _ = writeln!(out, "## {SHELL_HEADING}\n");
    let _ = writeln!(
        out,
        "Shell commands run in the Explorer folder and write to the Output tab; `<command> --help` prints the full \
         help there.\n"
    );
    for builtin in registry.builtins() {
        shell_command(out, builtin);
    }
}

fn shell_command(out: &mut String, builtin: &Builtin) {
    let _ = writeln!(out, "### {}\n", builtin.name);
    let mut summary = escape(builtin.summary);
    if !builtin.aliases.is_empty() {
        let aliases: Vec<String> = builtin.aliases.iter().map(|alias| code(alias)).collect();
        let _ = write!(summary, " Also {}.", aliases.join(", "));
    }
    let _ = writeln!(out, "{summary}\n");
    let usage = builtin.usage();
    let usage = usage.trim().strip_prefix("Usage:").unwrap_or(&usage).trim();
    let _ = writeln!(out, "Usage: {}\n", code(usage));
    let flags = builtin.arg_spec().flags;
    if flags.is_empty() {
        return;
    }
    for flag in flags {
        let mut name = [
            flag.short.map(|short| format!("-{short}")),
            flag.long.map(|long| format!("--{long}")),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(", ");
        if let Some(value) = flag.value_name {
            let _ = write!(name, " <{value}>");
        }
        let help = flag.help.trim();
        if help.is_empty() {
            let _ = writeln!(out, "- {}", code(&name));
        } else {
            let _ = writeln!(out, "- {}: {}", code(&name), escape(help));
        }
    }
    out.push('\n');
}

fn code(text: &str) -> String {
    if text.contains('`') {
        format!("`` {text} ``")
    } else {
        format!("`{text}`")
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '&' | '#' | '~'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(surface: Surface) -> String {
        render(surface, 4000, "terminal").plain_text()
    }

    #[test]
    fn the_terminal_help_page_matches_its_golden_copy() {
        insta::assert_snapshot!("help_terminal_markdown", help_markdown(Surface::Terminal));
    }

    #[test]
    fn the_desktop_help_lists_window_and_desktop_keys_but_not_tab_keys() {
        let desktop = shortcut_rows(Surface::Desktop);
        let terminal = shortcut_rows(Surface::Terminal);
        assert!(desktop.iter().any(|row| row.scope == ShortcutScope::Desktop));
        assert!(
            desktop
                .iter()
                .all(|row| row.scope != ShortcutScope::Keymap(KeyContext::DocumentTab))
        );
        assert!(terminal.iter().all(|row| row.scope != ShortcutScope::Desktop));
        assert!(
            terminal
                .iter()
                .all(|row| row.scope != ShortcutScope::Keymap(KeyContext::DocumentWindow))
        );
        for row in shortcut_catalogue() {
            assert!(
                desktop.contains(&row) || terminal.contains(&row),
                "{} is in no help page",
                row.label
            );
        }
    }

    #[test]
    fn every_key_command_and_flag_appears_in_the_rendered_help() {
        for surface in [Surface::Terminal, Surface::Desktop] {
            let text = plain(surface);
            for row in shortcut_rows(surface) {
                assert!(text.contains(row.label), "{surface:?} misses {}", row.label);
                for key in &row.keys {
                    assert!(text.contains(key.as_str()), "{surface:?} misses key {key}");
                }
                if let Some(cli) = row.cli {
                    assert!(text.contains(cli), "{surface:?} misses {cli}");
                }
            }
            for command in UI_COMMANDS {
                assert!(text.contains(command.usage), "misses {}", command.usage);
                assert!(text.contains(command.summary), "misses {}", command.summary);
                for alias in command.aliases {
                    assert!(text.contains(&format!(":{alias}")), "misses :{alias}");
                }
            }
            for builtin in Registry::standard().builtins() {
                assert!(text.contains(builtin.summary), "misses {}", builtin.name);
                for flag in builtin.arg_spec().flags {
                    if let Some(long) = flag.long {
                        assert!(
                            text.contains(&format!("--{long}")),
                            "{} misses --{long}",
                            builtin.name
                        );
                    }
                    if let Some(short) = flag.short {
                        assert!(
                            text.contains(&format!("-{short}")),
                            "{} misses -{short}",
                            builtin.name
                        );
                    }
                    assert!(
                        text.contains(flag.help.trim()),
                        "{} misses {}",
                        builtin.name,
                        flag.help
                    );
                }
            }
        }
    }

    #[test]
    fn every_command_has_a_heading_in_the_outline() {
        let doc = render(Surface::Terminal, 80, "terminal");
        let titles: Vec<&str> = doc.outline.iter().map(|item| item.title.as_str()).collect();
        for command in UI_COMMANDS {
            assert!(titles.contains(&format!(":{}", command.name).as_str()));
        }
        for builtin in Registry::standard().builtins() {
            assert!(titles.contains(&builtin.name));
        }
        for heading in [KEYS_HEADING, COMMANDS_HEADING, SHELL_HEADING] {
            assert!(titles.contains(&heading));
        }
    }

    #[test]
    fn topics_resolve_builtins_first_and_colon_names_to_ui_commands() {
        assert_eq!(topic_heading("cp").as_deref(), Some("cp"));
        assert_eq!(topic_heading("page").as_deref(), Some(":page"));
        assert_eq!(topic_heading(":n").as_deref(), Some(":next"));
        assert_eq!(topic_heading("nothing"), None);
    }

    const UPDATE_DOCS: &str = "CLIFEXP_UPDATE_DOCS";

    fn generated(title: &str, source: &str, body: &str) -> String {
        format!(
            "<!-- Generated from {source}. Do not edit: run `{UPDATE_DOCS}=1 cargo test -p clifexp-core reference_docs`. -->\n\n# {title}\n\n{body}"
        )
    }

    fn reference(surface: Surface, title: &str) -> String {
        let help = help_markdown(surface);
        let body = help.split_once("\n\n").map_or(help.as_str(), |(_, rest)| rest);
        generated(
            title,
            "the in-app help (crates/clifexp-core/src/state/help.rs)",
            body,
        )
    }

    fn configuration() -> String {
        let body = format!(
            "Every key with its default value, as `clifexp --print-default-config` prints it. Save it as `config.toml` in \
             the config folder (Linux `~/.config/clifexp/`, macOS `~/Library/Application Support/clifexp/`, Windows \
             `%APPDATA%\\clifexp\\`) or pass `--config <file>`; missing keys keep their defaults.\n\n```toml\n{}```\n",
            clifexp_platform::config::DEFAULT_CONFIG_TOML
        );
        generated(
            "Configuration reference",
            "`DEFAULT_CONFIG_TOML` (crates/clifexp-platform/src/config.rs)",
            &body,
        )
    }

    #[test]
    fn the_reference_docs_match_the_help_pages_and_the_default_config() {
        let docs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs");
        let pages = [
            (
                "reference-desktop.md",
                reference(Surface::Desktop, "Desktop reference (clifexp)"),
            ),
            (
                "reference-terminal.md",
                reference(Surface::Terminal, "Terminal reference (clifexp-tui)"),
            ),
            ("configuration.md", configuration()),
        ];
        let update = std::env::var_os(UPDATE_DOCS).is_some();
        for (name, want) in pages {
            let path = docs.join(name);
            if update {
                std::fs::create_dir_all(&docs).unwrap();
                std::fs::write(&path, &want).unwrap();
            } else {
                let have = std::fs::read_to_string(&path).unwrap_or_default();
                assert!(
                    have == want,
                    "docs/{name} is out of date: run `{UPDATE_DOCS}=1 cargo test -p clifexp-core reference_docs`"
                );
            }
        }
    }

    #[test]
    fn markdown_punctuation_is_escaped_and_pipes_stay_in_their_cell() {
        assert_eq!(escape("a <b> *c*"), "a \\<b\\> \\*c\\*");
        assert_eq!(code("a`b"), "`` a`b ``");
        assert_eq!(cell("`a|b`"), "`a\\|b`");
    }
}
