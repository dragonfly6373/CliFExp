use crate::input::{KeyCode, KeyModifiers};
use crate::state::keymap::{Action, KeyContext, bindings_for, chords_for};

/// Section of the keyboard shortcut catalogue, in display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShortcutSection {
    /// Moving through folders and items.
    Navigation,
    /// The bottom command line and the search entry.
    CommandLine,
    /// Window layout, hidden files and zoom.
    View,
    /// Tab switching.
    Tabs,
    /// The image modal.
    ImageViewer,
    /// Document tabs.
    Document,
    /// The Settings tab.
    Settings,
    /// The command output panel.
    CommandOutput,
    /// Help, quitting and other app-wide keys.
    General,
}

impl ShortcutSection {
    /// All sections in display order.
    pub const ALL: [Self; 9] = [
        Self::Navigation,
        Self::CommandLine,
        Self::View,
        Self::Tabs,
        Self::ImageViewer,
        Self::Document,
        Self::Settings,
        Self::CommandOutput,
        Self::General,
    ];

    /// Section heading.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Navigation => "Navigation",
            Self::CommandLine => "Command Line",
            Self::View => "View",
            Self::Tabs => "Tabs",
            Self::ImageViewer => "Image Viewer",
            Self::Document => "Document",
            Self::Settings => "Settings",
            Self::CommandOutput => "Command Output",
            Self::General => "General",
        }
    }
}

/// Where the keys of a catalogue row are read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShortcutScope {
    /// A core keymap context (`keymap.rs` tables).
    Keymap(KeyContext),
    /// Line editing while the command line has focus.
    CommandLine,
    /// Desktop-only shell chords handled by the GUI.
    Desktop,
}

/// One row of the shortcut catalogue: every key for one action in one scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRow {
    /// Section the row is listed under.
    pub section: ShortcutSection,
    /// Human-readable description.
    pub label: &'static str,
    /// Alternative keys in display form (`Ctrl+Tab`, `g t`, `Alt+1`).
    pub keys: Vec<String>,
    /// Equivalent CLI command, when there is one.
    pub cli: Option<&'static str>,
    /// Keymap action behind the row; `None` for static extras.
    pub action: Option<Action>,
    /// Where the keys apply.
    pub scope: ShortcutScope,
    /// The feature is not built yet.
    pub coming_soon: bool,
}

/// One piece of a keycap rendering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyToken {
    /// A keycap with this text.
    Key(String),
    /// `+` between keys pressed together.
    Plus,
    /// Gap between keys of a two-key sequence.
    Then,
    /// `/` between alternatives.
    Or,
    /// Marker between the ends of a collapsed range (drawn as `…`).
    Range,
}

const MODIFIER_NAMES: [&str; 4] = ["Ctrl", "Shift", "Alt", "Super"];
const RANGE_MIN: usize = 3;

impl Action {
    /// Description shown in the Keyboard Shortcuts dialog and the Help tab.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FocusCliCommand => "Focus Command Line",
            Self::FocusCliFilter => "Search Current Folder",
            Self::NextTab => "Next Tab",
            Self::PrevTab => "Previous Tab",
            Self::GoToTab(_) => "Go to Tab (9 = last)",
            Self::CancelOrClearMessage => "Cancel Job or Clear Message",
            Self::OpenHelp => "Help",
            Self::CursorDown => "Next Item",
            Self::CursorUp => "Previous Item",
            Self::CursorFirst => "First Item",
            Self::CursorLast => "Last Item",
            Self::HalfPageDown => "Half Page Down",
            Self::HalfPageUp => "Half Page Up",
            Self::PageDown => "Page Down",
            Self::PageUp => "Page Up",
            Self::OpenSelected => "Open Item",
            Self::ParentDir => "Parent Folder",
            Self::ToggleHidden => "Show Hidden Files",
            Self::Reload => "Reload",
            Self::GoHome => "Home Folder",
            Self::HistoryBack => "Back",
            Self::HistoryForward => "Forward",
            Self::ClearFilter => "Clear Search",
            Self::Quit => "Quit",
            Self::ImageNext => "Next Image",
            Self::ImagePrev => "Previous Image",
            Self::ImageZoomIn => "Zoom In",
            Self::ImageZoomOut => "Zoom Out",
            Self::ImageZoomFit => "Fit to View",
            Self::ImageRotate => "Rotate Clockwise",
            Self::ImageFullscreen => "Fullscreen",
            Self::CloseOverlay => "Close Viewer",
            Self::ImagePopOut => "Open in New Window",
            Self::OpenInWindow => "Open in New Window",
            Self::ScrollDown => "Scroll Down",
            Self::ScrollUp => "Scroll Up",
            Self::ScrollTop => "Top of Document",
            Self::ScrollBottom => "End of Document",
            Self::SearchNext => "Next Match",
            Self::SearchPrev => "Previous Match",
            Self::ToggleToc => "Table of Contents",
            Self::FocusToc => "Focus Contents",
            Self::ToggleView => "Formatted / Source View",
            Self::NextPage => "Next Page",
            Self::PrevPage => "Previous Page",
            Self::DocZoomIn => "Zoom In",
            Self::DocZoomOut => "Zoom Out",
            Self::DocZoomFit => "Cycle Fit Width / Fit Page",
            Self::DocRotate => "Rotate Clockwise",
            Self::CloseTab => "Close Tab",
            Self::OpenFind => "Find in Document",
            Self::ReloadDoc => "Reload Document",
            Self::CloseWindow => "Close Window",
            Self::ClearSearch => "Clear Search",
            Self::OpenLink => "Open Result at Its Line",
            Self::OpenSettings => "Settings",
            Self::SettingNext => "Next Value",
            Self::SettingPrev => "Previous Value",
            Self::TogglePanel => "Show or Leave Command Output",
            Self::ClosePanel => "Clear Selection or Search, Close Output",
            Self::CopyLine => "Copy Line or Selection",
            Self::CopyOutput => "Copy All Output",
            Self::SelectLines => "Select Lines",
            Self::OutputToTab => "Open Output in Tab",
            Self::RerunCommand => "Run Command Again",
            Self::PanelGrow => "Taller Output Panel",
            Self::PanelShrink => "Shorter Output Panel",
            Self::OpenInBrowser => "Open Web Address in Browser",
            Self::ClipboardCut => "Cut",
            Self::ClipboardCopy => "Copy",
            Self::ClipboardPaste => "Paste",
            Self::TrashSelected => "Move to Trash",
            Self::PrintDocument => "Print PDF",
        }
    }

    /// Section the action is listed under when its context does not decide it.
    #[must_use]
    pub const fn section(self) -> ShortcutSection {
        match self {
            Self::FocusCliCommand | Self::FocusCliFilter | Self::ClearFilter | Self::CancelOrClearMessage => {
                ShortcutSection::CommandLine
            }
            Self::NextTab | Self::PrevTab | Self::GoToTab(_) => ShortcutSection::Tabs,
            Self::ToggleHidden | Self::Reload => ShortcutSection::View,
            Self::OpenHelp
            | Self::OpenSettings
            | Self::Quit
            | Self::ClipboardCut
            | Self::ClipboardCopy
            | Self::ClipboardPaste
            | Self::TrashSelected => ShortcutSection::General,
            Self::ImageNext
            | Self::ImagePrev
            | Self::ImageZoomIn
            | Self::ImageZoomOut
            | Self::ImageZoomFit
            | Self::ImageRotate
            | Self::ImageFullscreen
            | Self::CloseOverlay
            | Self::ImagePopOut => ShortcutSection::ImageViewer,
            Self::ScrollDown
            | Self::ScrollUp
            | Self::ScrollTop
            | Self::ScrollBottom
            | Self::SearchNext
            | Self::SearchPrev
            | Self::ToggleToc
            | Self::FocusToc
            | Self::ToggleView
            | Self::NextPage
            | Self::PrevPage
            | Self::DocZoomIn
            | Self::DocZoomOut
            | Self::DocZoomFit
            | Self::DocRotate
            | Self::CloseTab
            | Self::OpenFind
            | Self::ReloadDoc
            | Self::CloseWindow
            | Self::ClearSearch
            | Self::OpenLink
            | Self::PrintDocument => ShortcutSection::Document,
            Self::SettingNext | Self::SettingPrev => ShortcutSection::Settings,
            Self::TogglePanel
            | Self::ClosePanel
            | Self::CopyLine
            | Self::CopyOutput
            | Self::SelectLines
            | Self::OutputToTab
            | Self::RerunCommand
            | Self::PanelGrow
            | Self::PanelShrink
            | Self::OpenInBrowser => ShortcutSection::CommandOutput,
            Self::CursorDown
            | Self::CursorUp
            | Self::CursorFirst
            | Self::CursorLast
            | Self::HalfPageDown
            | Self::HalfPageUp
            | Self::PageDown
            | Self::PageUp
            | Self::OpenSelected
            | Self::OpenInWindow
            | Self::ParentDir
            | Self::GoHome
            | Self::HistoryBack
            | Self::HistoryForward => ShortcutSection::Navigation,
        }
    }
}

const CONTEXTS: [KeyContext; 8] = [
    KeyContext::Global,
    KeyContext::Explorer,
    KeyContext::ImageModal,
    KeyContext::DocumentTab,
    KeyContext::DocumentWindow,
    KeyContext::ImageWindow,
    KeyContext::Settings,
    KeyContext::OutputPanel,
];

struct Extra {
    section: ShortcutSection,
    scope: ShortcutScope,
    label: &'static str,
    keys: &'static [&'static str],
    cli: Option<&'static str>,
}

const fn extra(
    section: ShortcutSection,
    scope: ShortcutScope,
    label: &'static str,
    keys: &'static [&'static str],
    cli: Option<&'static str>,
) -> Extra {
    Extra {
        section,
        scope,
        label,
        keys,
        cli,
    }
}

const EXTRAS: &[Extra] = &[
    extra(
        ShortcutSection::Navigation,
        ShortcutScope::Desktop,
        "Edit Location",
        &["Ctrl+L"],
        Some("cd"),
    ),
    extra(
        ShortcutSection::Navigation,
        ShortcutScope::Desktop,
        "Search Home",
        &["Ctrl+Shift+F"],
        Some(":search-home"),
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Run Command or Keep Search",
        &["Enter"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Leave Command Line",
        &["Esc"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Complete Path or Command",
        &["Tab"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Older / Newer Command",
        &["Up", "Down"],
        Some(":history"),
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Start of Line",
        &["Ctrl+A", "Home"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "End of Line",
        &["Ctrl+E", "End"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Delete Word Before Cursor",
        &["Ctrl+W"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Delete to Start of Line",
        &["Ctrl+U"],
        None,
    ),
    extra(
        ShortcutSection::CommandLine,
        ShortcutScope::CommandLine,
        "Delete to End of Line",
        &["Ctrl+K"],
        None,
    ),
    extra(
        ShortcutSection::View,
        ShortcutScope::Desktop,
        "Toggle Sidebar",
        &["F9"],
        None,
    ),
    extra(
        ShortcutSection::View,
        ShortcutScope::Desktop,
        "Properties",
        &["Alt+Enter"],
        None,
    ),
    extra(
        ShortcutSection::View,
        ShortcutScope::Desktop,
        "Zoom In",
        &["Ctrl++", "Ctrl+="],
        None,
    ),
    extra(
        ShortcutSection::View,
        ShortcutScope::Desktop,
        "Zoom Out",
        &["Ctrl+-"],
        None,
    ),
    extra(
        ShortcutSection::View,
        ShortcutScope::Desktop,
        "Reset Zoom",
        &["Ctrl+0"],
        None,
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "New Folder",
        &["Ctrl+Shift+N"],
        Some("mkdir"),
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "Cut",
        &["Ctrl+X"],
        Some(":cut"),
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "Paste",
        &["Ctrl+V"],
        Some(":paste"),
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "Move to Trash",
        &["Delete"],
        Some(":trash"),
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "Keyboard Shortcuts",
        &["Ctrl+?"],
        None,
    ),
    extra(
        ShortcutSection::General,
        ShortcutScope::Desktop,
        "Preferences",
        &["Ctrl+,"],
        Some(":settings"),
    ),
];

/// Every keyboard shortcut, generated from the keymap tables plus the static extras, grouped by section.
#[must_use]
pub fn shortcut_catalogue() -> Vec<ShortcutRow> {
    let mut rows: Vec<ShortcutRow> = Vec::new();
    for ctx in CONTEXTS {
        let scope = ShortcutScope::Keymap(ctx);
        let chords = chords_for(ctx)
            .iter()
            .map(|c| (c.action, chord_label(c.prefix, c.second)));
        let keys = bindings_for(ctx)
            .iter()
            .map(|b| (b.action, key_label(b.code, b.modifiers)))
            .chain(chords);
        for (action, key) in keys {
            let action = row_action(action);
            let existing = rows
                .iter_mut()
                .find(|row| row.scope == scope && row.action == Some(action));
            if let Some(row) = existing {
                if !row.keys.contains(&key) {
                    row.keys.push(key);
                }
            } else {
                rows.push(ShortcutRow {
                    section: section_in(ctx, action),
                    label: label_in(ctx, action),
                    keys: vec![key],
                    cli: cli_in(ctx, action),
                    action: Some(action),
                    scope,
                    coming_soon: false,
                });
            }
        }
    }
    rows.extend(EXTRAS.iter().map(|e| ShortcutRow {
        section: e.section,
        label: e.label,
        keys: e.keys.iter().map(|k| (*k).to_owned()).collect(),
        cli: e.cli,
        action: None,
        scope: e.scope,
        coming_soon: false,
    }));
    rows.sort_by_key(|row| row.section);
    rows
}

const fn row_action(action: Action) -> Action {
    match action {
        Action::GoToTab(_) => Action::GoToTab(1),
        other => other,
    }
}

const fn label_in(ctx: KeyContext, action: Action) -> &'static str {
    match (ctx, action) {
        (KeyContext::Settings, Action::ScrollDown) => "Next Setting",
        (KeyContext::Settings, Action::ScrollUp) => "Previous Setting",
        (KeyContext::Settings, Action::ScrollTop) => "First Setting",
        (KeyContext::Settings, Action::ScrollBottom) => "Last Setting",
        (KeyContext::OutputPanel, Action::ScrollDown) => "Next Line",
        (KeyContext::OutputPanel, Action::ScrollUp) => "Previous Line",
        (KeyContext::OutputPanel, Action::ScrollTop) => "First Line",
        (KeyContext::OutputPanel, Action::ScrollBottom) => "Last Line",
        (KeyContext::OutputPanel, Action::OpenLink) => "Open Result (File at Line, Folder or Web Address)",
        (KeyContext::ImageWindow, Action::CloseWindow) => "Close Image Window",
        _ => action.label(),
    }
}

const fn cli_in(ctx: KeyContext, action: Action) -> Option<&'static str> {
    match (ctx, action) {
        (
            KeyContext::Settings,
            Action::ScrollDown | Action::ScrollUp | Action::ScrollTop | Action::ScrollBottom,
        ) => None,
        (
            KeyContext::OutputPanel,
            Action::ScrollDown | Action::ScrollUp | Action::HalfPageDown | Action::HalfPageUp,
        ) => None,
        _ => Some(action.cli_command()),
    }
}

const fn section_in(ctx: KeyContext, action: Action) -> ShortcutSection {
    match ctx {
        KeyContext::ImageModal | KeyContext::ImageWindow => ShortcutSection::ImageViewer,
        KeyContext::DocumentTab | KeyContext::DocumentWindow => ShortcutSection::Document,
        KeyContext::Settings => ShortcutSection::Settings,
        KeyContext::OutputPanel => ShortcutSection::CommandOutput,
        KeyContext::Global | KeyContext::Explorer => action.section(),
    }
}

/// Display form of a key with modifiers (`Ctrl+Shift+Tab`, `Alt+Left`, `G`).
#[must_use]
pub fn key_label(code: KeyCode, modifiers: KeyModifiers) -> String {
    let mut parts: Vec<String> = Vec::new();
    let shift = modifiers.contains(KeyModifiers::SHIFT) || code == KeyCode::BackTab;
    if modifiers.contains(KeyModifiers::CONTROL) {
        parts.push("Ctrl".to_owned());
    }
    if shift {
        parts.push("Shift".to_owned());
    }
    if modifiers.contains(KeyModifiers::ALT) {
        parts.push("Alt".to_owned());
    }
    if modifiers.contains(KeyModifiers::SUPER) {
        parts.push("Super".to_owned());
    }
    parts.push(key_name(code));
    parts.join("+")
}

/// Display form of a two-key sequence (`g t`).
#[must_use]
pub fn chord_label(prefix: char, second: char) -> String {
    format!("{prefix} {second}")
}

fn key_name(code: KeyCode) -> String {
    match code {
        KeyCode::Char(' ') => "Space".to_owned(),
        KeyCode::Char(ch) => ch.to_string(),
        KeyCode::Enter => "Enter".to_owned(),
        KeyCode::Esc => "Esc".to_owned(),
        KeyCode::Tab | KeyCode::BackTab => "Tab".to_owned(),
        KeyCode::Backspace => "Backspace".to_owned(),
        KeyCode::Delete => "Delete".to_owned(),
        KeyCode::Insert => "Insert".to_owned(),
        KeyCode::Left => "Left".to_owned(),
        KeyCode::Right => "Right".to_owned(),
        KeyCode::Up => "Up".to_owned(),
        KeyCode::Down => "Down".to_owned(),
        KeyCode::Home => "Home".to_owned(),
        KeyCode::End => "End".to_owned(),
        KeyCode::PageUp => "Page Up".to_owned(),
        KeyCode::PageDown => "Page Down".to_owned(),
        KeyCode::F(n) => format!("F{n}"),
        KeyCode::Unidentified => "?".to_owned(),
    }
}

/// Splits a display key into its modifier names and the final key (`Ctrl++` → `["Ctrl"]`, `+`).
#[must_use]
pub fn split_key(key: &str) -> (Vec<&str>, &str) {
    let mut modifiers = Vec::new();
    let mut rest = key;
    'outer: loop {
        for name in MODIFIER_NAMES {
            if let Some(tail) = rest.strip_prefix(name).and_then(|r| r.strip_prefix('+'))
                && !tail.is_empty()
            {
                modifiers.push(name);
                rest = tail;
                continue 'outer;
            }
        }
        break;
    }
    (modifiers, rest)
}

/// Keycap tokens for a row's alternatives, with runs of three or more consecutive digits under the same
/// modifiers collapsed into a range (`Alt+1` … `Alt+9` → `Alt + 1 … 9`).
#[must_use]
pub fn key_tokens(keys: &[String]) -> Vec<KeyToken> {
    let mut tokens = Vec::new();
    let mut idx = 0;
    while idx < keys.len() {
        if idx > 0 {
            tokens.push(KeyToken::Or);
        }
        let run = digit_run(keys, idx);
        if run >= RANGE_MIN {
            let (modifiers, first) = split_key(&keys[idx]);
            let (_, last) = split_key(&keys[idx + run - 1]);
            push_modifiers(&mut tokens, &modifiers);
            tokens.push(KeyToken::Key(first.to_owned()));
            tokens.push(KeyToken::Range);
            tokens.push(KeyToken::Key(last.to_owned()));
            idx += run;
            continue;
        }
        push_key(&mut tokens, &keys[idx]);
        idx += 1;
    }
    tokens
}

fn digit_run(keys: &[String], start: usize) -> usize {
    let Some((modifiers, mut prev)) = digit_key(&keys[start]) else {
        return 0;
    };
    let mut len = 1;
    for key in &keys[start + 1..] {
        match digit_key(key) {
            Some((m, d)) if m == modifiers && d == prev + 1 => {
                prev = d;
                len += 1;
            }
            _ => break,
        }
    }
    len
}

fn digit_key(key: &str) -> Option<(Vec<&str>, u32)> {
    let (modifiers, rest) = split_key(key);
    let mut chars = rest.chars();
    match (chars.next(), chars.next()) {
        (Some(ch), None) => ch.to_digit(10).map(|d| (modifiers, d)),
        _ => None,
    }
}

fn push_modifiers(tokens: &mut Vec<KeyToken>, modifiers: &[&str]) {
    for name in modifiers {
        tokens.push(KeyToken::Key((*name).to_owned()));
        tokens.push(KeyToken::Plus);
    }
}

fn push_key(tokens: &mut Vec<KeyToken>, key: &str) {
    if let Some((first, second)) = key.split_once(' ')
        && first.chars().count() == 1
        && second.chars().count() == 1
    {
        tokens.push(KeyToken::Key(first.to_owned()));
        tokens.push(KeyToken::Then);
        tokens.push(KeyToken::Key(second.to_owned()));
        return;
    }
    let (modifiers, rest) = split_key(key);
    push_modifiers(tokens, &modifiers);
    tokens.push(KeyToken::Key(rest.to_owned()));
}

/// Whether a row matches a search query (case-insensitive, by description, key or CLI command).
#[must_use]
pub fn row_matches(row: &ShortcutRow, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    if query.is_empty() {
        return true;
    }
    row.label.to_lowercase().contains(&query)
        || row.keys.iter().any(|k| k.to_lowercase().contains(&query))
        || row.cli.is_some_and(|c| c.to_lowercase().contains(&query))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::keymap::lookup_key;

    #[test]
    fn every_binding_and_chord_is_in_the_catalogue() {
        let rows = shortcut_catalogue();
        for ctx in CONTEXTS {
            let scope = ShortcutScope::Keymap(ctx);
            for binding in bindings_for(ctx) {
                let key = key_label(binding.code, binding.modifiers);
                let action = row_action(binding.action);
                assert!(
                    rows.iter()
                        .any(|r| r.scope == scope && r.action == Some(action) && r.keys.contains(&key)),
                    "{ctx:?} {key} {action:?}"
                );
            }
            for chord in chords_for(ctx) {
                let key = chord_label(chord.prefix, chord.second);
                assert!(
                    rows.iter()
                        .any(|r| r.scope == scope && r.action == Some(chord.action) && r.keys.contains(&key)),
                    "{ctx:?} {key}"
                );
            }
        }
    }

    #[test]
    fn every_action_has_a_label_and_rows_keep_section_order() {
        for action in Action::ALL {
            assert!(!action.label().is_empty(), "{action:?}");
        }
        let rows = shortcut_catalogue();
        assert!(rows.windows(2).all(|w| w[0].section <= w[1].section));
        assert!(rows.iter().all(|r| !r.keys.is_empty() && !r.label.is_empty()));
        let sections: Vec<ShortcutSection> = ShortcutSection::ALL
            .into_iter()
            .filter(|s| rows.iter().any(|r| r.section == *s))
            .collect();
        assert_eq!(sections, ShortcutSection::ALL);
    }

    #[test]
    fn no_key_is_shown_twice_in_one_scope() {
        let rows = shortcut_catalogue();
        let mut seen: Vec<(ShortcutScope, &str)> = Vec::new();
        for row in &rows {
            for key in &row.keys {
                assert!(
                    !seen.contains(&(row.scope, key.as_str())),
                    "{key} twice in {:?}",
                    row.scope
                );
                seen.push((row.scope, key.as_str()));
            }
        }
    }

    #[test]
    fn rows_merge_alternatives_for_one_action() {
        let rows = shortcut_catalogue();
        let next_tab = rows
            .iter()
            .find(|r| r.action == Some(Action::NextTab))
            .expect("next tab");
        assert_eq!(next_tab.keys, ["Ctrl+Tab", "Alt+.", "g t"]);
        assert_eq!(next_tab.section, ShortcutSection::Tabs);
        let prev_tab = rows
            .iter()
            .find(|r| r.action == Some(Action::PrevTab))
            .expect("prev tab");
        assert_eq!(prev_tab.keys, ["Ctrl+Shift+Tab", "Alt+,", "g T"]);
        let go_to = rows
            .iter()
            .find(|r| r.action == Some(Action::GoToTab(1)))
            .expect("go to tab");
        assert_eq!(go_to.keys.len(), 10);
        assert_eq!(go_to.cli, Some(":tab"));
        let doc = rows
            .iter()
            .find(|r| r.scope == ShortcutScope::Keymap(KeyContext::DocumentTab))
            .expect("document row");
        assert!(!doc.coming_soon);
        assert_eq!(doc.section, ShortcutSection::Document);
        let window = rows
            .iter()
            .find(|r| {
                r.scope == ShortcutScope::Keymap(KeyContext::DocumentWindow)
                    && r.action == Some(Action::CloseWindow)
            })
            .expect("window row");
        assert_eq!(window.keys, ["q", "Ctrl+w"]);
        assert_eq!(window.section, ShortcutSection::Document);
    }

    #[test]
    fn desktop_extras_do_not_shadow_keymap_bindings() {
        let rows = shortcut_catalogue();
        for row in rows.iter().filter(|r| r.scope == ShortcutScope::Desktop) {
            for key in &row.keys {
                let (modifiers, rest) = split_key(key);
                if modifiers.is_empty() || rest.chars().count() != 1 {
                    continue;
                }
                let mut mods = KeyModifiers::NONE;
                for name in modifiers {
                    mods |= match name {
                        "Ctrl" => KeyModifiers::CONTROL,
                        "Shift" => KeyModifiers::SHIFT,
                        "Alt" => KeyModifiers::ALT,
                        _ => KeyModifiers::SUPER,
                    };
                }
                let ch = rest.chars().next().expect("one char").to_ascii_lowercase();
                let input = crate::input::KeyInput::new(KeyCode::Char(ch), mods);
                for ctx in CONTEXTS {
                    assert_eq!(lookup_key(ctx, input), None, "{key} in {ctx:?}");
                }
            }
        }
    }

    #[test]
    fn keys_tokenize_into_chips() {
        let key = |s: &str| KeyToken::Key(s.to_owned());
        assert_eq!(
            key_tokens(&["Ctrl+Shift+Tab".to_owned()]),
            [
                key("Ctrl"),
                KeyToken::Plus,
                key("Shift"),
                KeyToken::Plus,
                key("Tab")
            ]
        );
        assert_eq!(
            key_tokens(&["Ctrl++".to_owned(), "Ctrl+=".to_owned()]),
            [
                key("Ctrl"),
                KeyToken::Plus,
                key("+"),
                KeyToken::Or,
                key("Ctrl"),
                KeyToken::Plus,
                key("=")
            ]
        );
        assert_eq!(
            key_tokens(&["g t".to_owned()]),
            [key("g"), KeyToken::Then, key("t")]
        );
        assert_eq!(key_tokens(&["+".to_owned()]), [key("+")]);
        assert_eq!(key_tokens(&["Page Down".to_owned()]), [key("Page Down")]);
    }

    #[test]
    fn digit_runs_collapse_into_ranges() {
        let key = |s: &str| KeyToken::Key(s.to_owned());
        let mut keys: Vec<String> = (1..=9).map(|n| format!("Alt+{n}")).collect();
        keys.push("Ctrl+1".to_owned());
        assert_eq!(
            key_tokens(&keys),
            [
                key("Alt"),
                KeyToken::Plus,
                key("1"),
                KeyToken::Range,
                key("9"),
                KeyToken::Or,
                key("Ctrl"),
                KeyToken::Plus,
                key("1")
            ]
        );
        let short = ["Alt+1".to_owned(), "Alt+2".to_owned()];
        assert_eq!(key_tokens(&short).len(), 7);
    }

    #[test]
    fn search_matches_label_key_and_cli() {
        let rows = shortcut_catalogue();
        let hits = |q: &str| rows.iter().filter(|r| row_matches(r, q)).count();
        assert_eq!(hits(""), rows.len());
        assert!(
            rows.iter()
                .any(|r| row_matches(r, "HIDDEN") && r.action == Some(Action::ToggleHidden))
        );
        assert!(
            rows.iter()
                .any(|r| row_matches(r, "ctrl+l") && r.label == "Edit Location")
        );
        assert!(
            rows.iter()
                .any(|r| row_matches(r, ":reload") && r.action == Some(Action::Reload))
        );
        assert_eq!(hits("no such shortcut"), 0);
    }
}
