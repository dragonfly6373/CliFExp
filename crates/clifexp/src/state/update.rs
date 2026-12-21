use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::event::{AppEvent, Effect};
use crate::state::keymap::{
    Action, KeyContext, PENDING_KEY_TIMEOUT, PendingKey, is_chord_prefix, lookup_chord, lookup_key,
};
use crate::state::types::{
    AppState, CliMode, ConfirmAction, ConfirmState, Focus, MessageLevel, Overlay, TabKind,
};

/// Pure state transition function: consumes an `AppEvent`, mutates `AppState`, and returns `Effect`s.
pub fn update(state: &mut AppState, event: AppEvent) -> Vec<Effect> {
    match event {
        AppEvent::Key(key) => handle_key(state, key),
        AppEvent::Resize(width, height) => {
            state.viewport_size = (width, height);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::Paste(text) => {
            if let Focus::Cli(mode) = state.focus {
                state.cli.paste(&text);
                if mode == CliMode::Filter {
                    state.explorer.filter.clone_from(&state.cli.buffer);
                }
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::Tick => {
            handle_tick(state);
            Vec::new()
        }
        AppEvent::QuitSignal => {
            state.should_quit = true;
            vec![Effect::Quit]
        }
        AppEvent::InputError(msg) => {
            state.fatal_error = Some(msg);
            state.should_quit = true;
            Vec::new()
        }
        AppEvent::WorkerError { message } => {
            state.status.set_error(message);
            state.dirty = true;
            Vec::new()
        }
        AppEvent::DirLoaded { req, path, result } => {
            let applied = state.explorer.dir_req.accept(req, result, |res| match res {
                Ok(entries) => {
                    state.explorer.cwd.path = path;
                    state.explorer.entries = entries;
                    state.explorer.cursor = 0;
                    state.explorer.scroll = 0;
                }
                Err(err) => {
                    state.status.set_error(err);
                }
            });
            if applied {
                state.dirty = true;
            }
            Vec::new()
        }
        AppEvent::ImageDecoded { req, result } => {
            if let Overlay::Image(modal) = &mut state.overlay {
                let applied = modal.decode_req.accept(req, result, |res| match res {
                    Ok(size) => {
                        modal.decoded_size = Some(size);
                    }
                    Err(err) => {
                        state.status.set_error(err);
                    }
                });
                if applied {
                    state.dirty = true;
                }
            }
            Vec::new()
        }
    }
}

fn handle_tick(state: &mut AppState) {
    if state.status.active_jobs > 0 {
        state.status.spinner_tick = state.status.spinner_tick.wrapping_add(1);
        state.dirty = true;
    }
    if let Some(msg) = &state.status.message
        && let Some(expires_at) = msg.expires_at
        && state.clock.now() >= expires_at
    {
        state.status.message = None;
        state.dirty = true;
    }
    if let Some(pending) = state.pending_key
        && state.clock.now() >= pending.expires_at
    {
        state.pending_key = None;
    }
}

fn handle_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    if key.kind != KeyEventKind::Press {
        return Vec::new();
    }

    if let Some(pending) = state.pending_key
        && state.clock.now() >= pending.expires_at
    {
        state.pending_key = None;
    }

    if state
        .status
        .message
        .as_ref()
        .is_some_and(|m| m.level == MessageLevel::Error)
    {
        state.status.message = None;
        state.dirty = true;
    }

    if matches!(state.overlay, Overlay::Confirm(_)) {
        state.pending_key = None;
        return handle_confirm_key(state, key);
    }

    if let Focus::Cli(mode) = state.focus {
        state.pending_key = None;
        return handle_cli_key(state, mode, key);
    }

    handle_viewport_key(state, key)
}

fn handle_confirm_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    match key.code {
        KeyCode::Char('y' | 'Y') if no_ctrl_alt(key.modifiers) => {
            let Overlay::Confirm(confirm) = std::mem::take(&mut state.overlay) else {
                return Vec::new();
            };
            state.dirty = true;
            match confirm.action {
                ConfirmAction::Quit => {
                    state.should_quit = true;
                    vec![Effect::Quit]
                }
            }
        }
        KeyCode::Char('n' | 'N') if no_ctrl_alt(key.modifiers) => {
            state.overlay = Overlay::None;
            state.dirty = true;
            Vec::new()
        }
        KeyCode::Esc => {
            state.overlay = Overlay::None;
            state.dirty = true;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn handle_cli_key(state: &mut AppState, mode: CliMode, key: KeyEvent) -> Vec<Effect> {
    let ctrl_only =
        key.modifiers.contains(KeyModifiers::CONTROL) && !key.modifiers.contains(KeyModifiers::ALT);

    if ctrl_only {
        let mut edited = false;
        let moved = match key.code {
            KeyCode::Char('a' | 'A') => state.cli.move_home(),
            KeyCode::Char('e' | 'E') => state.cli.move_end(),
            KeyCode::Char('w' | 'W') => {
                edited = state.cli.kill_word_back();
                edited
            }
            KeyCode::Char('u' | 'U') => {
                edited = state.cli.kill_to_start();
                edited
            }
            KeyCode::Char('k' | 'K') => {
                edited = state.cli.kill_to_end();
                edited
            }
            _ => false,
        };
        if edited && mode == CliMode::Filter {
            state.explorer.filter.clone_from(&state.cli.buffer);
        }
        if moved {
            state.dirty = true;
        }
        return Vec::new();
    }

    match key.code {
        KeyCode::Esc => {
            state.focus = Focus::Viewport;
            state.cli.clear();
            if mode == CliMode::Filter {
                state.explorer.filter.clear();
            }
            state.dirty = true;
            Vec::new()
        }
        KeyCode::Enter => {
            state.focus = Focus::Viewport;
            state.dirty = true;
            match mode {
                CliMode::Filter => {
                    state.cli.clear();
                    Vec::new()
                }
                CliMode::Command => {
                    let raw = state.cli.buffer.clone();
                    let trimmed = raw.trim().to_owned();
                    state.cli.clear();
                    if trimmed.is_empty() {
                        return Vec::new();
                    }
                    state.cli.push_history(trimmed.clone());
                    let mut effects = dispatch_cli_command(state, &trimmed);
                    effects.push(Effect::RunCommand(raw));
                    effects
                }
            }
        }
        KeyCode::Left => {
            if state.cli.move_left() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Right => {
            if state.cli.move_right() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Home => {
            if state.cli.move_home() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::End => {
            if state.cli.move_end() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Up if mode == CliMode::Command => {
            if state.cli.history_prev() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Down if mode == CliMode::Command => {
            if state.cli.history_next() {
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Backspace => {
            if state.cli.backspace() {
                if mode == CliMode::Filter {
                    state.explorer.filter.clone_from(&state.cli.buffer);
                }
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Delete => {
            if state.cli.delete() {
                if mode == CliMode::Filter {
                    state.explorer.filter.clone_from(&state.cli.buffer);
                }
                state.dirty = true;
            }
            Vec::new()
        }
        KeyCode::Char(ch) if no_ctrl_alt(key.modifiers) => {
            state.cli.push_char(ch);
            if mode == CliMode::Filter {
                state.explorer.filter.clone_from(&state.cli.buffer);
            }
            state.dirty = true;
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn dispatch_cli_command(state: &mut AppState, cmd: &str) -> Vec<Effect> {
    let mut parts = cmd.split_whitespace();
    let Some(verb) = parts.next() else {
        return Vec::new();
    };
    match verb {
        "q" | "quit" => request_quit(state),
        "close" => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            Vec::new()
        }
        "tabclose" => {
            if state.tabs.close_active() {
                state.dirty = true;
            }
            Vec::new()
        }
        "tab" => {
            if let Some(arg) = parts.next()
                && let Ok(num) = arg.parse::<usize>()
                && num >= 1
                && state.tabs.select(num - 1)
            {
                state.dirty = true;
            }
            Vec::new()
        }
        _ => Vec::new(),
    }
}

fn active_key_context(state: &AppState) -> KeyContext {
    if matches!(state.overlay, Overlay::Image(_)) {
        KeyContext::ImageModal
    } else {
        match state.tabs.active_tab().kind {
            TabKind::Explorer => KeyContext::Explorer,
            TabKind::Document(_) => KeyContext::DocumentTab,
        }
    }
}

fn handle_viewport_key(state: &mut AppState, key: KeyEvent) -> Vec<Effect> {
    let ctx = active_key_context(state);

    if let Some(pending) = state.pending_key.take() {
        if let KeyCode::Char(ch) = key.code
            && no_ctrl_alt(key.modifiers)
            && let Some(action) = lookup_chord(ctx, pending.prefix, ch)
        {
            return dispatch_action(state, action);
        }
        return Vec::new();
    }

    if let KeyCode::Char(ch) = key.code
        && no_ctrl_alt(key.modifiers)
        && is_chord_prefix(ctx, ch)
    {
        state.pending_key = Some(PendingKey {
            prefix: ch,
            expires_at: state.clock.now() + PENDING_KEY_TIMEOUT,
        });
        return Vec::new();
    }

    let Some(action) = lookup_key(ctx, key) else {
        return Vec::new();
    };
    dispatch_action(state, action)
}

fn dispatch_action(state: &mut AppState, action: Action) -> Vec<Effect> {
    match action {
        Action::FocusCliCommand => {
            enter_cli(state, CliMode::Command);
            Vec::new()
        }
        Action::FocusCliFilter => {
            enter_cli(state, CliMode::Filter);
            Vec::new()
        }
        Action::NextTab => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.next() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::PrevTab => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.prev() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::GoToTab(num) => {
            let idx = if num == 9 {
                state.tabs.tabs.len().saturating_sub(1)
            } else {
                usize::from(num.saturating_sub(1))
            };
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
                state.dirty = true;
            }
            if state.tabs.select(idx) {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CancelOrClearMessage => {
            if state.status.message.take().is_some() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::OpenHelp => {
            if matches!(state.overlay, Overlay::Image(_)) {
                state.overlay = Overlay::None;
            }
            let _ = state.tabs.open_help();
            state.dirty = true;
            Vec::new()
        }
        Action::ImageNext => cycle_image(state, true),
        Action::ImagePrev => cycle_image(state, false),
        Action::CloseOverlay => {
            state.overlay = Overlay::None;
            state.dirty = true;
            Vec::new()
        }
        Action::Quit => request_quit(state),
        Action::CloseTab => {
            if state.tabs.close_active() {
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorFirst => {
            if state.explorer.cursor != 0 || state.explorer.scroll != 0 {
                state.explorer.cursor = 0;
                state.explorer.scroll = 0;
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorLast => {
            if let Some(last) = state.explorer.entries.len().checked_sub(1)
                && state.explorer.cursor != last
            {
                state.explorer.cursor = last;
                state.dirty = true;
            }
            Vec::new()
        }
        Action::ScrollTop => {
            if let TabKind::Document(doc) = &mut state.tabs.tabs[state.tabs.active].kind
                && doc.scroll != 0
            {
                doc.scroll = 0;
                state.dirty = true;
            }
            Vec::new()
        }
        Action::ToggleHidden => {
            state.explorer.show_hidden = !state.explorer.show_hidden;
            state.dirty = true;
            Vec::new()
        }
        Action::ToggleToc => {
            if let TabKind::Document(doc) = &mut state.tabs.tabs[state.tabs.active].kind {
                doc.toc_visible = !doc.toc_visible;
                state.dirty = true;
            }
            Vec::new()
        }
        Action::CursorDown
        | Action::CursorUp
        | Action::HalfPageDown
        | Action::HalfPageUp
        | Action::PageDown
        | Action::PageUp
        | Action::OpenSelected
        | Action::ParentDir
        | Action::Reload
        | Action::GoHome
        | Action::ScrollDown
        | Action::ScrollUp
        | Action::ScrollBottom
        | Action::SearchNext
        | Action::SearchPrev
        | Action::NextPage
        | Action::PrevPage => Vec::new(),
    }
}

fn cycle_image(state: &mut AppState, forward: bool) -> Vec<Effect> {
    let Overlay::Image(modal) = &mut state.overlay else {
        return Vec::new();
    };
    let moved = if forward {
        modal.next_image()
    } else {
        modal.prev_image()
    };
    if !moved {
        return Vec::new();
    }
    modal.decoded_size = None;
    let req = modal.decode_req.next();
    let Some(path) = modal.current_path().map(ToOwned::to_owned) else {
        return Vec::new();
    };
    state.dirty = true;
    vec![Effect::DecodeImage { req, path }]
}

fn enter_cli(state: &mut AppState, mode: CliMode) {
    state.focus = Focus::Cli(mode);
    state.cli.clear();
    if mode == CliMode::Filter {
        state.cli.push_str(&state.explorer.filter);
    }
    state.dirty = true;
}

fn request_quit(state: &mut AppState) -> Vec<Effect> {
    if state.status.active_jobs > 0 {
        state.overlay = Overlay::Confirm(ConfirmState {
            prompt: "Jobs are running. Quit anyway? (y/n)".to_owned(),
            action: ConfirmAction::Quit,
        });
        state.dirty = true;
        Vec::new()
    } else {
        state.should_quit = true;
        vec![Effect::Quit]
    }
}

fn no_ctrl_alt(modifiers: KeyModifiers) -> bool {
    !modifiers.intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use clifexp_platform::meta::{Entry, EntryKind};
    use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

    use super::*;
    use crate::state::clock::FakeClock;
    use crate::state::req::ReqSlot;
    use crate::state::types::ImageModalState;

    fn key(code: KeyCode) -> AppEvent {
        AppEvent::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn key_mod(code: KeyCode, modifiers: KeyModifiers) -> AppEvent {
        AppEvent::Key(KeyEvent::new(code, modifiers))
    }

    fn type_text(state: &mut AppState, text: &str) {
        for ch in text.chars() {
            let _ = update(state, key(KeyCode::Char(ch)));
        }
    }

    fn new_state() -> AppState {
        AppState::new(PathBuf::from("/tmp"))
    }

    fn dummy_entry(name: &str) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/tmp").join(name),
            kind: EntryKind::File,
            size: Some(42),
            mtime: None,
            perms: None,
            is_hidden: false,
            link_target: None,
            error: None,
        }
    }

    #[test]
    fn focus_transitions_table() {
        struct Case {
            name: &'static str,
            setup: fn(&mut AppState),
            events: Vec<AppEvent>,
            expected_focus: Focus,
            expected_filter: &'static str,
            expected_overlay_is_none: bool,
            expected_active_tab: usize,
        }

        let cases = vec![
            Case {
                name: "explorer -> ':' -> CliCommand",
                setup: |_| {},
                events: vec![key(KeyCode::Char(':'))],
                expected_focus: Focus::Cli(CliMode::Command),
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliCommand -> Esc -> ExplorerNormal",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Esc),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliCommand -> Enter -> ExplorerNormal",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('p')),
                    key(KeyCode::Char('w')),
                    key(KeyCode::Char('d')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "explorer -> '/' -> CliFilter updates live filter",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                ],
                expected_focus: Focus::Cli(CliMode::Filter),
                expected_filter: "rs",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliFilter -> Esc clears filter and returns",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Esc),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "CliFilter -> Enter keeps filter and returns",
                setup: |_| {},
                events: vec![
                    key(KeyCode::Char('/')),
                    key(KeyCode::Char('r')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "rs",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> Esc -> ExplorerNormal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(
                        vec![PathBuf::from("a.png"), PathBuf::from("b.png")],
                        0,
                    ));
                },
                events: vec![key(KeyCode::Esc)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> :close -> ExplorerNormal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("a.png")], 0));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('c')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Char('o')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Char('e')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "ImageModal -> ':' -> Esc preserves ImageModal",
                setup: |s| {
                    s.overlay = Overlay::Image(ImageModalState::new(vec![PathBuf::from("a.png")], 0));
                },
                events: vec![key(KeyCode::Char(':')), key(KeyCode::Esc)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: false,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> Alt+1 -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![key_mod(KeyCode::Char('1'), KeyModifiers::ALT)],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> :tab 1 -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('t')),
                    key(KeyCode::Char('a')),
                    key(KeyCode::Char('b')),
                    key(KeyCode::Char(' ')),
                    key(KeyCode::Char('1')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> :tabclose -> ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![
                    key(KeyCode::Char(':')),
                    key(KeyCode::Char('t')),
                    key(KeyCode::Char('a')),
                    key(KeyCode::Char('b')),
                    key(KeyCode::Char('c')),
                    key(KeyCode::Char('l')),
                    key(KeyCode::Char('o')),
                    key(KeyCode::Char('s')),
                    key(KeyCode::Char('e')),
                    key(KeyCode::Enter),
                ],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
            Case {
                name: "DocumentTab -> q closes tab and returns to ExplorerNormal",
                setup: |s| {
                    s.tabs.open_doc(PathBuf::from("/tmp/readme.md"));
                },
                events: vec![key(KeyCode::Char('q'))],
                expected_focus: Focus::Viewport,
                expected_filter: "",
                expected_overlay_is_none: true,
                expected_active_tab: 0,
            },
        ];

        for case in cases {
            let mut state = new_state();
            (case.setup)(&mut state);
            for ev in case.events {
                let _ = update(&mut state, ev);
            }
            assert_eq!(state.focus, case.expected_focus, "case: {}", case.name);
            assert_eq!(state.explorer.filter, case.expected_filter, "case: {}", case.name);
            assert_eq!(
                matches!(state.overlay, Overlay::None),
                case.expected_overlay_is_none,
                "case: {}",
                case.name
            );
            assert_eq!(state.tabs.active, case.expected_active_tab, "case: {}", case.name);
        }
    }

    #[test]
    fn image_modal_cycles_next_and_prev_with_wrap() {
        let mut state = new_state();
        state.overlay = Overlay::Image(ImageModalState::new(
            vec![
                PathBuf::from("a.png"),
                PathBuf::from("b.png"),
                PathBuf::from("c.png"),
            ],
            0,
        ));

        let eff = update(&mut state, key(KeyCode::Char('n')));
        assert_eq!(eff.len(), 1);
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.index == 1
        ));

        let _ = update(&mut state, key(KeyCode::Char('p')));
        let _ = update(&mut state, key(KeyCode::Char('p')));
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.index == 2
        ));
    }

    #[test]
    fn quit_without_jobs_exits_immediately() {
        let mut state = new_state();
        let effects = update(&mut state, key(KeyCode::Char('q')));
        assert!(state.should_quit);
        assert_eq!(effects, vec![Effect::Quit]);
    }

    #[test]
    fn quit_confirm_y_n_esc() {
        let responses = [
            (KeyCode::Char('y'), true, vec![Effect::Quit]),
            (KeyCode::Char('n'), false, Vec::new()),
            (KeyCode::Esc, false, Vec::new()),
        ];

        for (answer, expect_quit, expect_effects) in responses {
            let mut state = new_state();
            state.status.active_jobs = 1;

            let effects = update(&mut state, key(KeyCode::Char('q')));
            assert!(effects.is_empty());
            assert!(!state.should_quit);
            assert!(matches!(state.overlay, Overlay::Confirm(_)));

            let effects = update(&mut state, key(answer));
            assert_eq!(state.should_quit, expect_quit);
            assert_eq!(effects, expect_effects);
            assert_eq!(state.overlay, Overlay::None);
        }
    }

    #[test]
    fn resize_and_tick_behavior() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(
            PathBuf::from("/tmp"),
            Arc::clone(&clock) as Arc<dyn crate::state::Clock>,
        );

        let _ = update(&mut state, AppEvent::Tick);
        assert!(!state.dirty);

        let _ = update(&mut state, AppEvent::Resize(120, 40));
        assert_eq!(state.viewport_size, (120, 40));
        assert!(state.dirty);

        state.dirty = false;
        state.status.active_jobs = 1;
        let _ = update(&mut state, AppEvent::Tick);
        assert_eq!(state.status.spinner_tick, 1);
        assert!(state.dirty);

        state.status.active_jobs = 0;
        state.set_info("copied");
        state.dirty = false;

        clock.advance(Duration::from_millis(3999));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.status.message.is_some());
        assert!(!state.dirty);

        clock.advance(Duration::from_millis(1));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.status.message.is_none());
        assert!(state.dirty);
    }

    #[test]
    fn req_slot_drops_stale_and_applies_latest() {
        let mut slot = ReqSlot::new();
        assert!(!slot.is_current(slot.latest()));

        let first = slot.next();
        let second = slot.next();
        assert!(first < second);
        assert!(!slot.is_current(first));
        assert!(slot.is_current(second));

        let mut applied = None;
        assert!(!slot.accept(first, "stale", |v| applied = Some(v)));
        assert_eq!(applied, None);
        assert!(slot.accept(second, "latest", |v| applied = Some(v)));
        assert_eq!(applied, Some("latest"));
    }

    #[test]
    fn dir_loaded_drops_stale_request_and_applies_latest() {
        let mut state = new_state();
        let stale_req = state.explorer.dir_req.next();
        let latest_req = state.explorer.dir_req.next();

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: stale_req,
                path: PathBuf::from("/stale"),
                result: Ok(vec![dummy_entry("old.txt")]),
            },
        );
        assert!(!state.dirty);
        assert!(state.explorer.entries.is_empty());

        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req: latest_req,
                path: PathBuf::from("/fresh"),
                result: Ok(vec![dummy_entry("new.txt")]),
            },
        );
        assert!(state.dirty);
        assert_eq!(state.explorer.cwd.path, PathBuf::from("/fresh"));
        assert_eq!(state.explorer.entries.len(), 1);
        assert_eq!(state.explorer.entries[0].name, "new.txt");
    }

    #[test]
    fn image_decoded_drops_stale_request_and_applies_latest() {
        let mut state = new_state();
        let mut modal = ImageModalState::new(vec![PathBuf::from("a.png")], 0);
        let stale_req = modal.decode_req.next();
        let latest_req = modal.decode_req.next();
        state.overlay = Overlay::Image(modal);

        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                req: stale_req,
                result: Ok((100, 100)),
            },
        );
        assert!(!state.dirty);
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.decoded_size.is_none()
        ));

        let _ = update(
            &mut state,
            AppEvent::ImageDecoded {
                req: latest_req,
                result: Ok((800, 600)),
            },
        );
        assert!(state.dirty);
        assert!(matches!(
            &state.overlay,
            Overlay::Image(m) if m.decoded_size == Some((800, 600))
        ));
    }

    #[test]
    fn key_release_and_repeat_events_are_ignored() {
        for kind in [KeyEventKind::Release, KeyEventKind::Repeat] {
            let mut state = new_state();
            let mut ev = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE);
            ev.kind = kind;
            let effects = update(&mut state, AppEvent::Key(ev));
            assert!(effects.is_empty());
            assert!(!state.should_quit);
        }
    }

    #[test]
    fn keymap_global_bindings_and_fallbacks() {
        let ctrl_shift = KeyModifiers::CONTROL | KeyModifiers::SHIFT;
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyEvent::new(KeyCode::Tab, KeyModifiers::CONTROL)
            ),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_key(KeyContext::Explorer, KeyEvent::new(KeyCode::Tab, ctrl_shift)),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(KeyContext::Explorer, KeyEvent::new(KeyCode::BackTab, ctrl_shift)),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyEvent::new(KeyCode::BackTab, KeyModifiers::CONTROL)
            ),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyEvent::new(KeyCode::Char('.'), KeyModifiers::ALT)
            ),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::Explorer,
                KeyEvent::new(KeyCode::Char(','), KeyModifiers::ALT)
            ),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_key(
                KeyContext::DocumentTab,
                KeyEvent::new(KeyCode::Char('1'), KeyModifiers::CONTROL)
            ),
            Some(Action::GoToTab(1))
        );
        for digit in 1u8..=9 {
            let ch = char::from(b'0' + digit);
            assert_eq!(
                lookup_key(
                    KeyContext::Explorer,
                    KeyEvent::new(KeyCode::Char(ch), KeyModifiers::ALT)
                ),
                Some(Action::GoToTab(digit))
            );
        }
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 't'),
            Some(Action::NextTab)
        );
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 'T'),
            Some(Action::PrevTab)
        );
        assert_eq!(
            lookup_chord(KeyContext::Explorer, 'g', 'g'),
            Some(Action::CursorFirst)
        );
        assert_eq!(
            lookup_chord(KeyContext::DocumentTab, 'g', 'g'),
            Some(Action::ScrollTop)
        );
    }

    #[test]
    fn tab_switching_chords_and_fallbacks_in_update() {
        let mut state = new_state();
        state.tabs.open_doc(PathBuf::from("/tmp/a.md"));
        state.tabs.open_doc(PathBuf::from("/tmp/b.md"));
        state.tabs.select(0);

        let _ = update(&mut state, key_mod(KeyCode::Tab, KeyModifiers::CONTROL));
        assert_eq!(state.tabs.active, 1);

        let _ = update(&mut state, key_mod(KeyCode::Char('.'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key(KeyCode::Char('t')));
        assert_eq!(state.tabs.active, 0);

        let _ = update(
            &mut state,
            key_mod(KeyCode::BackTab, KeyModifiers::CONTROL | KeyModifiers::SHIFT),
        );
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key_mod(KeyCode::Char(','), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 1);

        let _ = update(&mut state, key(KeyCode::Char('g')));
        let _ = update(&mut state, key_mod(KeyCode::Char('T'), KeyModifiers::SHIFT));
        assert_eq!(state.tabs.active, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('9'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 2);

        let _ = update(&mut state, key_mod(KeyCode::Char('1'), KeyModifiers::CONTROL));
        assert_eq!(state.tabs.active, 0);
    }

    #[test]
    fn pending_prefix_gg_and_one_second_timeout() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = AppState::with_clock(
            PathBuf::from("/tmp"),
            Arc::clone(&clock) as Arc<dyn crate::state::Clock>,
        );
        state.explorer.entries = vec![dummy_entry("a"), dummy_entry("b"), dummy_entry("c")];
        state.explorer.cursor = 2;

        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        clock.advance(Duration::from_millis(999));
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_none());
        assert_eq!(state.explorer.cursor, 0);

        state.explorer.cursor = 2;
        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        clock.advance(Duration::from_secs(1));
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.pending_key.is_none());

        let _ = update(&mut state, key(KeyCode::Char('g')));
        assert!(state.pending_key.is_some());
        assert_eq!(state.explorer.cursor, 2);
    }

    #[test]
    fn question_mark_opens_help_placeholder_and_dedups() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char('?')));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 1);
        assert_eq!(state.tabs.active_tab().title, "Help");

        let _ = update(&mut state, key_mod(KeyCode::Char('1'), KeyModifiers::ALT));
        assert_eq!(state.tabs.active, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('?'), KeyModifiers::SHIFT));
        assert_eq!(state.tabs.tabs.len(), 2);
        assert_eq!(state.tabs.active, 1);
    }

    #[test]
    fn every_action_has_cli_command_in_registry() {
        const CLI_REGISTRY: &[&str] = &[
            ":",
            "/",
            ":next",
            ":prev",
            ":tab",
            ":cancel",
            ":help",
            ":top",
            ":bottom",
            ":pagedown",
            ":pageup",
            ":open",
            "cd ..",
            ":hidden",
            ":reload",
            "cd",
            ":quit",
            ":close",
            ":search-next",
            ":search-prev",
            ":toc",
            ":page +1",
            ":page -1",
            ":tabclose",
        ];
        for &action in Action::ALL {
            let cmd = action.cli_command();
            assert!(!cmd.is_empty(), "empty CLI command for {action:?}");
            assert!(
                CLI_REGISTRY.contains(&cmd),
                "CLI command `{cmd}` for {action:?} missing from registry"
            );
        }
    }

    #[test]
    fn cli_command_records_history() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "ls -a");
        let effects = update(&mut state, key(KeyCode::Enter));
        assert_eq!(state.cli.history, vec!["ls -a"]);
        assert!(state.cli.buffer.is_empty());
        assert_eq!(effects, vec![Effect::RunCommand("ls -a".to_owned())]);
    }

    #[test]
    fn cli_editing_keys_ascii_and_unicode_graphemes() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "a日🚀");
        state.cli.push_str("e\u{0301}");
        state.cli.push_str("👨‍👩‍👧‍👦");

        assert_eq!(state.cli.cursor, state.cli.buffer.len());
        let end_w = state.cli.cursor_display_width();
        assert!(end_w >= 7);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日🚀e\u{0301}");

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日🚀");
        assert_eq!(state.cli.cursor_display_width(), 5);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日");
        assert_eq!(state.cli.cursor_display_width(), 3);

        let _ = update(&mut state, key(KeyCode::Left));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a");
        assert_eq!(state.cli.cursor_display_width(), 1);

        let _ = update(&mut state, key(KeyCode::Right));
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "a日");

        let _ = update(&mut state, key(KeyCode::Home));
        assert_eq!(state.cli.cursor, 0);
        assert_eq!(state.cli.cursor_display_width(), 0);

        let _ = update(&mut state, key(KeyCode::End));
        assert_eq!(state.cli.cursor, state.cli.buffer.len());

        let _ = update(&mut state, key_mod(KeyCode::Char('a'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.cursor, 0);

        let _ = update(&mut state, key_mod(KeyCode::Char('e'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.cursor, state.cli.buffer.len());

        let _ = update(&mut state, key(KeyCode::Backspace));
        assert_eq!(state.cli.buffer, "a日🚀e\u{0301}");

        let _ = update(&mut state, key(KeyCode::Backspace));
        assert_eq!(state.cli.buffer, "a日🚀");

        let _ = update(&mut state, key(KeyCode::Home));
        let _ = update(&mut state, key(KeyCode::Delete));
        assert_eq!(state.cli.buffer, "日🚀");
        let _ = update(&mut state, key(KeyCode::Delete));
        assert_eq!(state.cli.buffer, "🚀");
    }

    #[test]
    fn cli_kill_keys_w_u_k() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp foo 日本語   ");

        let _ = update(&mut state, key_mod(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp foo ");

        let _ = update(&mut state, key_mod(KeyCode::Char('w'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp ");

        type_text(&mut state, "alpha beta");
        for _ in 0..4 {
            let _ = update(&mut state, key(KeyCode::Left));
        }
        let _ = update(&mut state, key_mod(KeyCode::Char('k'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, "cp alpha ");

        let _ = update(&mut state, key(KeyCode::Left));
        let _ = update(&mut state, key_mod(KeyCode::Char('u'), KeyModifiers::CONTROL));
        assert_eq!(state.cli.buffer, " ");
        assert_eq!(state.cli.cursor, 0);
    }

    #[test]
    fn cli_paste_replaces_newlines_with_spaces() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp  dst");
        for _ in 0..4 {
            let _ = update(&mut state, key(KeyCode::Left));
        }
        let _ = update(&mut state, AppEvent::Paste("a\nb\r\nc\rd".to_owned()));
        assert_eq!(state.cli.buffer, "cp a b c d dst");
        assert_eq!(&state.cli.buffer[..state.cli.cursor], "cp a b c d");
    }

    #[test]
    fn cli_history_dedup_prefix_and_no_mutation() {
        let mut state = new_state();
        for cmd in ["ls -a", "cp a b", "cp a b", "pwd", "cp c d"] {
            let _ = update(&mut state, key(KeyCode::Char(':')));
            type_text(&mut state, cmd);
            let _ = update(&mut state, key(KeyCode::Enter));
        }
        assert_eq!(state.cli.history, vec!["ls -a", "cp a b", "pwd", "cp c d"]);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "cp");

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp c d");

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp a b");

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp a b");

        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(state.cli.buffer, "cp c d");

        let _ = update(&mut state, key(KeyCode::Down));
        assert_eq!(state.cli.buffer, "cp");
        assert_eq!(state.cli.history_idx, None);

        let _ = update(&mut state, key(KeyCode::Up));
        assert_eq!(state.cli.buffer, "cp c d");
        let _ = update(&mut state, key(KeyCode::Backspace));
        type_text(&mut state, "z");
        assert_eq!(state.cli.buffer, "cp c z");
        assert_eq!(state.cli.history, vec!["ls -a", "cp a b", "pwd", "cp c d"]);
    }

    #[test]
    fn cli_enter_emits_run_command_raw_line_and_filter_keeps_query() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "  :cp a b  ");
        let effects = update(&mut state, key(KeyCode::Enter));
        assert_eq!(effects, vec![Effect::RunCommand("  :cp a b  ".to_owned())]);
        assert_eq!(state.focus, Focus::Viewport);

        let _ = update(&mut state, key(KeyCode::Char(':')));
        type_text(&mut state, "   ");
        let empty_effects = update(&mut state, key(KeyCode::Enter));
        assert!(empty_effects.is_empty());

        let _ = update(&mut state, key(KeyCode::Char('/')));
        let _ = update(&mut state, AppEvent::Paste("foo\nbar".to_owned()));
        let filter_effects = update(&mut state, key(KeyCode::Enter));
        assert!(filter_effects.is_empty());
        assert_eq!(state.focus, Focus::Viewport);
        assert_eq!(state.explorer.filter, "foo bar");
    }

    #[test]
    fn state_module_has_no_fs_or_process_usage() {
        let sources = [
            ("cli.rs", include_str!("cli.rs")),
            ("keymap.rs", include_str!("keymap.rs")),
            ("mod.rs", include_str!("mod.rs")),
            ("req.rs", include_str!("req.rs")),
            ("types.rs", include_str!("types.rs")),
            ("update.rs", include_str!("update.rs")),
        ];
        let forbidden = ["std::fs", "std::process", "std::net"];
        for (name, src) in sources {
            let prod = src.split("#[cfg(test)]").next().unwrap_or(src);
            for pat in forbidden {
                assert!(
                    !prod.contains(pat),
                    "forbidden I/O usage `{pat}` found in state/{name}"
                );
            }
        }
    }
}
