use std::path::{Path, PathBuf};

use clifexp_engine::complete::{self, CandidateKind, CompletionEnv, DirLister, ListedName, Outcome};
use clifexp_platform::listing::is_dir_like;
use clifexp_platform::path::{Platform, normalize_user_path};
use clifexp_platform::vfs::VPath;

use crate::event::{Effect, ListedEntry};
use crate::input::{KeyCode, KeyInput, KeyModifiers};
use crate::state::cli::{CompletionItem, CompletionView, HistoryMatch};
use crate::state::req::ReqId;
use crate::state::types::{AppState, CliMode, ExplorerState, Focus};
use crate::state::ui_commands::UI_COMMANDS;

pub(super) const HISTORY_MATCHES: usize = 3;

struct StateLister<'a> {
    explorer: &'a ExplorerState,
    listing: Option<&'a (PathBuf, Vec<ListedEntry>)>,
}

impl DirLister for StateLister<'_> {
    fn entries<'a>(
        &'a self,
        dir: &Path,
        hidden: bool,
    ) -> Option<Box<dyn Iterator<Item = ListedName<'a>> + 'a>> {
        if dir == self.explorer.cwd.path && (!hidden || self.explorer.show_hidden) {
            return Some(Box::new(self.explorer.entries.iter().map(|entry| ListedName {
                name: &entry.name,
                is_dir: is_dir_like(entry.kind),
                hidden: entry.is_hidden,
            })));
        }
        let (listed_dir, entries) = self.listing?;
        if listed_dir != dir {
            return None;
        }
        Some(Box::new(entries.iter().map(|entry| ListedName {
            name: &entry.name,
            is_dir: entry.is_dir,
            hidden: entry.hidden,
        })))
    }
}

fn home(state: &AppState) -> PathBuf {
    state.config.home_dir.clone().unwrap_or_default()
}

fn ghost(view: &CompletionView) -> String {
    if view.end != view.line.len() {
        return String::new();
    }
    if view.moved && view.selected >= view.items.len() {
        return view
            .history
            .get(view.selected - view.items.len())
            .and_then(|matched| matched.line.strip_prefix(view.line.as_str()))
            .unwrap_or_default()
            .to_owned();
    }
    let Some(item) = view.items.get(view.selected) else {
        return String::new();
    };
    let target = if !view.moved && view.items.len() > 1 && view.common.len() > view.typed.len() {
        complete::render(&view.common, item.kind, false)
    } else {
        complete::render(&item.value, item.kind, true)
            .trim_end()
            .to_owned()
    };
    target
        .strip_prefix(&view.line[view.start..view.end])
        .unwrap_or_default()
        .to_owned()
}

fn dir_count(state: &AppState, value: &str) -> Option<usize> {
    let path = normalize_user_path(
        value.trim_end_matches(['/', '\\']),
        &state.explorer.cwd.path,
        &home(state),
    );
    if path.parent() != Some(state.explorer.cwd.path.as_path()) {
        return None;
    }
    let name = path.file_name()?.to_str()?;
    state.explorer.child_counts.get(name).copied()
}

fn history_matches(state: &AppState, typed: &str) -> Vec<HistoryMatch> {
    if typed.is_empty() {
        return Vec::new();
    }
    let now = state.clock.now();
    let needle = typed.to_lowercase();
    let mut matches: Vec<HistoryMatch> = Vec::new();
    for (idx, line) in state.cli.history.iter().enumerate().rev() {
        if matches.len() == HISTORY_MATCHES {
            break;
        }
        if line == &state.cli.buffer || matches.iter().any(|m| &m.line == line) {
            continue;
        }
        if line.to_lowercase().contains(&needle) {
            matches.push(HistoryMatch {
                line: line.clone(),
                age: state
                    .cli
                    .history_time(idx)
                    .map(|at| now.saturating_duration_since(at)),
            });
        }
    }
    matches
}

pub(super) fn refresh(state: &mut AppState, from_tab: bool) -> Vec<Effect> {
    if state.focus != Focus::Cli(CliMode::Command) || (!from_tab && state.cli.buffer.trim().is_empty()) {
        state.cli.completion = None;
        return Vec::new();
    }
    let home = home(state);
    let ui_commands: Vec<(&str, &str)> = UI_COMMANDS
        .iter()
        .map(|command| (command.name, command.summary))
        .collect();
    let env = CompletionEnv {
        cwd: &state.explorer.cwd.path,
        home: &home,
        platform: Platform::current(),
        ui_commands: &ui_commands,
    };
    let lister = StateLister {
        explorer: &state.explorer,
        listing: state.cli.listing.as_ref(),
    };
    let outcome = complete::complete(&state.cli.buffer, state.cli.cursor, &env, &lister);
    state.dirty = true;
    let completion = match outcome {
        None => {
            state.cli.completion = None;
            return Vec::new();
        }
        Some(Outcome::NeedsListing { dir, .. }) => {
            state.cli.completion = None;
            state.cli.pending_tab = from_tab;
            let req = state.cli.listing_req.next();
            return vec![Effect::ListCompletions {
                req,
                dir: VPath {
                    backend: state.explorer.cwd.backend.clone(),
                    path: dir,
                },
            }];
        }
        Some(Outcome::Ready(completion)) => completion,
    };
    if !from_tab && completion.typed.is_empty() {
        state.cli.completion = None;
        return Vec::new();
    }
    let items: Vec<CompletionItem> = completion
        .candidates
        .into_iter()
        .map(|candidate| CompletionItem {
            count: (candidate.kind == CandidateKind::Dir)
                .then(|| dir_count(state, &candidate.value))
                .flatten(),
            value: candidate.value,
            kind: candidate.kind,
            detail: candidate.detail,
        })
        .collect();
    let mut items = items;
    if !from_tab
        && matches!(items.as_slice(), [only] if only.value == completion.typed
            && matches!(only.kind, CandidateKind::Command | CandidateKind::Flag))
    {
        items.clear();
    }
    let history = history_matches(state, &completion.typed);
    if items.is_empty() && history.is_empty() {
        state.cli.completion = None;
        return Vec::new();
    }
    let mut view = CompletionView {
        line: state.cli.buffer.clone(),
        start: completion.start,
        end: completion.end,
        typed: completion.typed,
        common: completion.common,
        items,
        total: completion.total,
        history,
        selected: 0,
        moved: false,
        ghost: String::new(),
    };
    view.ghost = ghost(&view);
    state.cli.completion = Some(view);
    Vec::new()
}

fn current(state: &AppState) -> Option<&CompletionView> {
    state
        .cli
        .completion
        .as_ref()
        .filter(|view| view.line == state.cli.buffer && view.end == state.cli.cursor)
}

fn set_line(state: &mut AppState, line: &str, cursor: usize) {
    state.cli.clear();
    state.cli.push_str(line);
    state.cli.cursor = cursor.min(state.cli.buffer.len());
}

fn accept(state: &mut AppState, finished_only: bool) -> bool {
    let Some(view) = current(state).cloned() else {
        return false;
    };
    if view.moved && view.selected >= view.items.len() {
        let Some(matched) = view.history.get(view.selected - view.items.len()) else {
            return false;
        };
        let len = matched.line.len();
        set_line(state, &matched.line, len);
        return true;
    }
    let Some(item) = view.items.get(view.selected) else {
        return false;
    };
    let extend =
        !finished_only && !view.moved && view.items.len() > 1 && view.common.len() > view.typed.len();
    let insert = if extend {
        complete::render(&view.common, item.kind, false)
    } else {
        complete::render(&item.value, item.kind, true)
    };
    let (line, cursor) = complete::apply(&view.line, view.start, view.end, &insert);
    set_line(state, &line, cursor);
    true
}

fn ambiguous(view: &CompletionView) -> bool {
    view.items.len() > 1 && !view.moved && view.common.len() <= view.typed.len()
}

pub(super) fn tab(state: &mut AppState) -> Vec<Effect> {
    if current(state).is_none() {
        let effects = refresh(state, true);
        if !effects.is_empty() || current(state).is_none_or(ambiguous) {
            return effects;
        }
    }
    if accept(state, false) {
        return refresh(state, false);
    }
    Vec::new()
}

pub(super) fn listed(
    state: &mut AppState,
    req: ReqId,
    dir: PathBuf,
    result: Result<Vec<ListedEntry>, String>,
) -> Vec<Effect> {
    if !state.cli.listing_req.is_current(req) {
        return Vec::new();
    }
    state.cli.listing = Some((dir, result.unwrap_or_default()));
    let from_tab = std::mem::take(&mut state.cli.pending_tab);
    let effects = refresh(state, from_tab);
    if !effects.is_empty() || !from_tab {
        return effects;
    }
    tab(state)
}

pub(super) fn accept_row(state: &mut AppState, row: usize) -> Vec<Effect> {
    let Some(view) = state.cli.completion.as_mut() else {
        return Vec::new();
    };
    if row >= view.rows() {
        return Vec::new();
    }
    view.selected = row;
    view.moved = true;
    if accept(state, true) {
        return refresh(state, false);
    }
    Vec::new()
}

fn select(state: &mut AppState, forward: bool) {
    let Some(view) = state.cli.completion.as_mut() else {
        return;
    };
    let rows = view.rows();
    if rows == 0 {
        return;
    }
    view.selected = if !view.moved && forward {
        if view.items.is_empty() { 0 } else { 1 % rows }
    } else if forward {
        (view.selected + 1) % rows
    } else {
        (view.selected + rows - 1) % rows
    };
    view.moved = true;
    view.ghost = ghost(view);
    state.dirty = true;
}

pub(super) fn handle_key(state: &mut AppState, key: KeyInput) -> Option<Vec<Effect>> {
    if key
        .modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
    {
        return None;
    }
    let visible = current(state).is_some();
    match key.code {
        KeyCode::Tab => Some(tab(state)),
        KeyCode::Down if visible => {
            select(state, true);
            Some(Vec::new())
        }
        KeyCode::Up if visible => {
            select(state, false);
            Some(Vec::new())
        }
        KeyCode::Esc if state.cli.completion.is_some() => {
            state.cli.completion = None;
            state.cli.pending_tab = false;
            state.dirty = true;
            Some(Vec::new())
        }
        KeyCode::Enter => {
            if current(state).is_some_and(|view| view.moved) {
                let _ = accept(state, true);
            }
            state.cli.completion = None;
            None
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use clifexp_platform::meta::{Entry, EntryKind};

    use super::*;
    use crate::event::AppEvent;
    use crate::state::clock::{Clock, FakeClock};
    use crate::state::relative_age;
    use crate::state::update::update;

    fn entry(name: &str, kind: EntryKind) -> Entry {
        Entry {
            name: name.to_owned(),
            path: PathBuf::from("/tmp").join(name),
            kind,
            size: Some(1),
            mtime: None,
            perms: None,
            is_hidden: name.starts_with('.'),
            link_target: None,
            error: None,
        }
    }

    fn state_with(entries: Vec<Entry>) -> AppState {
        let mut state = AppState::new(PathBuf::from("/tmp"));
        state.config.home_dir = Some(PathBuf::from("/tmp"));
        let Effect::LoadDir { req, .. } = state.explorer.request_load(VPath::local("/tmp"), None) else {
            panic!("expected LoadDir");
        };
        let _ = update(
            &mut state,
            AppEvent::DirLoaded {
                req,
                path: VPath::local("/tmp"),
                result: Ok(entries),
            },
        );
        let _ = update(
            &mut state,
            AppEvent::Action(crate::state::Action::FocusCliCommand),
        );
        state
    }

    fn sample() -> AppState {
        state_with(vec![
            entry("my file.txt", EntryKind::File),
            entry("notes.md", EntryKind::File),
            entry("projects", EntryKind::Dir),
            entry("projects-archive", EntryKind::Dir),
            entry("prototypes", EntryKind::Dir),
        ])
    }

    fn press(state: &mut AppState, code: KeyCode) -> Vec<Effect> {
        update(state, AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE)))
    }

    fn type_text(state: &mut AppState, text: &str) -> Vec<Effect> {
        let mut effects = Vec::new();
        for ch in text.chars() {
            effects = press(state, KeyCode::Char(ch));
        }
        effects
    }

    fn items(state: &AppState) -> Vec<&str> {
        state.cli.completion.as_ref().map_or_else(Vec::new, |view| {
            view.items.iter().map(|item| item.value.as_str()).collect()
        })
    }

    fn ghost_text(state: &AppState) -> &str {
        state
            .cli
            .completion
            .as_ref()
            .map_or("", |view| view.ghost.as_str())
    }

    #[test]
    fn command_word_lists_cd_and_cp_and_tab_accepts_the_highlight() {
        let mut state = sample();
        let _ = type_text(&mut state, "c");
        assert_eq!(items(&state), vec!["cd", "cp"]);
        assert_eq!(ghost_text(&state), "d");
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cd ");
        assert!(state.cli.completion.is_none());
    }

    #[test]
    fn tab_on_an_empty_word_lists_without_inserting() {
        let mut state = sample();
        let _ = type_text(&mut state, "cp ");
        assert!(state.cli.completion.is_none());
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cp ");
        assert_eq!(items(&state).len(), 5);
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cp projects/");
        let _ = press(&mut state, KeyCode::Esc);
        let _ = press(&mut state, KeyCode::Esc);
        let _ = update(
            &mut state,
            AppEvent::Action(crate::state::Action::FocusCliCommand),
        );
        let _ = type_text(&mut state, "cp n");
        assert_eq!(items(&state), vec!["notes.md"]);
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cp notes.md ");
    }

    #[test]
    fn first_tab_without_a_popup_only_lists_ambiguous_commands() {
        let mut state = sample();
        let _ = type_text(&mut state, "c");
        let _ = press(&mut state, KeyCode::Esc);
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "c");
        assert_eq!(items(&state), vec!["cd", "cp"]);
    }

    #[test]
    fn flags_are_listed_for_the_current_builtin() {
        let mut state = sample();
        let _ = type_text(&mut state, "cp -");
        let flags = items(&state);
        assert!(flags.contains(&"-r") && flags.contains(&"--force"), "{flags:?}");
        let view = state.cli.completion.as_ref().expect("view");
        assert!(view.items.iter().all(|item| item.kind == CandidateKind::Flag));
        assert!(view.items.iter().any(|item| !item.detail.is_empty()));
    }

    #[test]
    fn paths_with_spaces_are_completed_with_quoting() {
        let mut state = sample();
        let _ = type_text(&mut state, "cp my");
        assert_eq!(items(&state), vec!["my file.txt"]);
        assert_eq!(ghost_text(&state), "");
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cp 'my file.txt' ");
        assert_eq!(state.cli.cursor, state.cli.buffer.len());
    }

    #[test]
    fn common_prefix_extends_before_accepting() {
        let mut state = sample();
        let _ = type_text(&mut state, "cd p");
        assert_eq!(
            items(&state),
            vec!["projects/", "projects-archive/", "prototypes/"]
        );
        assert_eq!(ghost_text(&state), "ro");
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cd pro");
        assert_eq!(ghost_text(&state), "jects/");
        let _ = press(&mut state, KeyCode::Down);
        assert_eq!(ghost_text(&state), "jects-archive/");
        let _ = press(&mut state, KeyCode::Tab);
        assert_eq!(state.cli.buffer, "cd projects-archive/");
    }

    #[test]
    fn home_relative_directories_show_known_item_counts() {
        let mut state = sample();
        state.explorer.child_counts.insert("projects".to_owned(), 6);
        let _ = type_text(&mut state, "cp notes.md ~/pro");
        let view = state.cli.completion.as_ref().expect("view");
        let values: Vec<_> = view
            .items
            .iter()
            .map(|item| (item.value.as_str(), item.count))
            .collect();
        assert_eq!(
            values,
            vec![
                ("~/projects/", Some(6)),
                ("~/projects-archive/", None),
                ("~/prototypes/", None)
            ]
        );
        assert_eq!(view.ghost, "jects/");
    }

    #[test]
    fn hidden_files_need_a_dot_prefix_and_a_listing_when_the_explorer_hides_them() {
        let mut state = sample();
        let _ = type_text(&mut state, "cp n");
        assert!(!items(&state).iter().any(|value| value.starts_with('.')));
        let _ = press(&mut state, KeyCode::Backspace);
        let effects = type_text(&mut state, ".");
        let [Effect::ListCompletions { req, dir }] = effects.as_slice() else {
            panic!("expected ListCompletions, got {effects:?}");
        };
        assert_eq!(dir.path, Path::new("/tmp"));
        let effects = press(&mut state, KeyCode::Tab);
        let [Effect::ListCompletions { req: tab_req, .. }] = effects.as_slice() else {
            panic!("expected ListCompletions, got {effects:?}");
        };
        let stale = update(
            &mut state,
            AppEvent::CompletionsListed {
                req: *req,
                dir: PathBuf::from("/tmp"),
                result: Ok(Vec::new()),
            },
        );
        assert!(stale.is_empty());
        assert!(state.cli.completion.is_none());
        let _ = update(
            &mut state,
            AppEvent::CompletionsListed {
                req: *tab_req,
                dir: PathBuf::from("/tmp"),
                result: Ok(vec![
                    ListedEntry {
                        name: ".env".to_owned(),
                        is_dir: false,
                        hidden: true,
                    },
                    ListedEntry {
                        name: "notes.md".to_owned(),
                        is_dir: false,
                        hidden: false,
                    },
                ]),
            },
        );
        assert_eq!(state.cli.buffer, "cp .env ");
    }

    #[test]
    fn other_directories_are_listed_off_thread() {
        let mut state = sample();
        let effects = type_text(&mut state, "cat /etc/ho");
        let [Effect::ListCompletions { req, dir }] = effects.as_slice() else {
            panic!("expected ListCompletions, got {effects:?}");
        };
        assert_eq!(dir.path, Path::new("/etc/"));
        let _ = update(
            &mut state,
            AppEvent::CompletionsListed {
                req: *req,
                dir: dir.path.clone(),
                result: Ok(vec![ListedEntry {
                    name: "hosts".to_owned(),
                    is_dir: false,
                    hidden: false,
                }]),
            },
        );
        assert_eq!(items(&state), vec!["/etc/hosts"]);
        let _ = type_text(&mut state, "s");
        assert_eq!(items(&state), vec!["/etc/hosts"]);
    }

    #[test]
    fn history_matches_carry_their_age_and_can_be_run() {
        let clock = Arc::new(FakeClock::new(Instant::now()));
        let mut state = sample();
        state.clock = clock.clone();
        state
            .cli
            .push_history_at("cp notes.md ~/projects/app/docs/".to_owned(), clock.now());
        clock.advance(Duration::from_secs(2 * 3_600));
        state.cli.push_history("ls".to_owned());
        let _ = type_text(&mut state, "cp a ~/pro");
        let view = state.cli.completion.as_ref().expect("view");
        assert_eq!(view.history.len(), 1);
        assert_eq!(view.history[0].line, "cp notes.md ~/projects/app/docs/");
        assert_eq!(view.history[0].age.map(relative_age).as_deref(), Some("2 h ago"));
        for _ in 0..3 {
            let _ = press(&mut state, KeyCode::Down);
        }
        assert_eq!(state.cli.completion.as_ref().map(|view| view.selected), Some(3));
        let effects = press(&mut state, KeyCode::Enter);
        let [Effect::RunCommand(request)] = effects.as_slice() else {
            panic!("expected RunCommand, got {effects:?}");
        };
        assert_eq!(request.line, "cp notes.md ~/projects/app/docs/");
    }

    #[test]
    fn enter_with_a_moved_highlight_applies_it_then_runs() {
        let mut state = sample();
        let _ = type_text(&mut state, "c");
        let _ = press(&mut state, KeyCode::Down);
        assert_eq!(ghost_text(&state), "p");
        let effects = press(&mut state, KeyCode::Enter);
        let [Effect::RunCommand(request)] = effects.as_slice() else {
            panic!("expected RunCommand, got {effects:?}");
        };
        assert_eq!(request.line, "cp ");
    }

    #[test]
    fn clicking_a_row_accepts_it() {
        let mut state = sample();
        let _ = type_text(&mut state, "cd p");
        let _ = update(&mut state, AppEvent::AcceptCompletion(2));
        assert_eq!(state.cli.buffer, "cd prototypes/");
        let _ = update(&mut state, AppEvent::AcceptCompletion(99));
        assert_eq!(state.cli.buffer, "cd prototypes/");
    }

    #[test]
    fn esc_closes_the_popup_before_leaving_the_cli() {
        let mut state = sample();
        let _ = type_text(&mut state, "c");
        let _ = press(&mut state, KeyCode::Esc);
        assert!(state.cli.completion.is_none());
        assert_eq!(state.focus, Focus::Cli(CliMode::Command));
        assert_eq!(state.cli.buffer, "c");
        let _ = press(&mut state, KeyCode::Esc);
        assert_eq!(state.focus, Focus::Viewport);
    }

    #[test]
    fn arrows_browse_history_when_no_popup_is_shown() {
        let mut state = sample();
        state.cli.push_history("pwd".to_owned());
        let _ = press(&mut state, KeyCode::Up);
        assert_eq!(state.cli.buffer, "pwd");
        assert!(state.cli.completion.is_none());
    }

    #[test]
    fn completion_in_a_10k_cwd_is_synchronous_and_fast() {
        let entries = (0..10_000)
            .map(|i| entry(&format!("file{i:05}.txt"), EntryKind::File))
            .collect();
        let mut state = state_with(entries);
        let _ = type_text(&mut state, "cp fil");
        assert_eq!(state.cli.completion.as_ref().map(|view| view.total), Some(10_000));
        let mut best = Duration::MAX;
        for _ in 0..5 {
            let started = Instant::now();
            let effects = refresh(&mut state, false);
            best = best.min(started.elapsed());
            assert!(effects.is_empty());
        }
        let budget = Duration::from_millis(if cfg!(debug_assertions) { 50 } else { 5 });
        assert!(best < budget, "completion took {best:?}");
    }

    #[test]
    fn relative_ages_read_naturally() {
        assert_eq!(relative_age(Duration::from_secs(5)), "just now");
        assert_eq!(relative_age(Duration::from_secs(5 * 60)), "5 min ago");
        assert_eq!(relative_age(Duration::from_secs(2 * 3_600)), "2 h ago");
        assert_eq!(relative_age(Duration::from_secs(30 * 3_600)), "Yesterday");
        assert_eq!(relative_age(Duration::from_secs(3 * 86_400)), "3 days ago");
    }
}
