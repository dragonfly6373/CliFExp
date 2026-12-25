use std::path::PathBuf;

use clifexp_engine::exec::{Choice, CommandOutcome, ExecConfig, OutputLink, PromptRequest, UiEffect};

use crate::command::{CommandRequest, ReplyTx};
use crate::event::Effect;
use crate::state::cli::CliErrorCaret;
use crate::state::history::NavMove;
use crate::state::output_panel;
use crate::state::req::ReqId;
use crate::state::types::{
    AppState, ConfirmAction, ConfirmState, MessageLevel, Overlay, RunningCommand, TabKind,
};
use crate::state::update::{navigate_to, reload_explorer};

const HINT_PREFIX: &str = "Try '";

pub(super) fn start_command(state: &mut AppState, line: String) -> Vec<Effect> {
    let req = state.commands.req.next();
    state.commands.running.push(RunningCommand {
        req,
        line: line.clone(),
    });
    state.status.active_jobs = state.commands.running.len();
    state.dirty = true;
    let home = state.config.home_dir.clone().unwrap_or_default();
    vec![Effect::RunCommand(CommandRequest {
        req,
        line,
        cwd: state.explorer.cwd.clone(),
        home,
        show_hidden: state.explorer.show_hidden,
        config: ExecConfig::from(&state.config.file),
        oldpwd: state
            .explorer
            .history
            .peek(NavMove::Back)
            .map(|previous| previous.path.clone()),
        utc_offset_secs: state.config.utc_offset_secs,
    })]
}

pub(super) fn cancel_commands(state: &mut AppState) -> Option<Vec<Effect>> {
    if state.commands.running.is_empty() {
        return None;
    }
    state.set_warn("cancelling…");
    state.dirty = true;
    Some(vec![Effect::CancelCommands])
}

pub(super) fn confirm_request(state: &mut AppState, req: ReqId, request: PromptRequest, reply: ReplyTx) {
    if !state.commands.running.iter().any(|run| run.req == req) {
        reply.send(Choice::Cancel);
        return;
    }
    if let Overlay::Confirm(ConfirmState {
        action: ConfirmAction::Command { reply: previous, .. },
        ..
    }) = &state.overlay
    {
        previous.send(Choice::Cancel);
    }
    state.overlay = Overlay::Confirm(ConfirmState {
        prompt: request.prompt,
        action: ConfirmAction::Command {
            req,
            reply,
            allow_all: request.allow_all,
        },
    });
    state.dirty = true;
}

pub(super) fn command_done(
    state: &mut AppState,
    req: ReqId,
    line: String,
    outcome: CommandOutcome,
) -> Vec<Effect> {
    state.commands.running.retain(|run| run.req != req);
    state.status.active_jobs = state.commands.running.len();
    if let Overlay::Confirm(ConfirmState {
        action: ConfirmAction::Command { req: asking, .. },
        ..
    }) = &state.overlay
        && *asking == req
    {
        state.overlay = Overlay::None;
    }
    state.dirty = true;
    if let Some(span) = outcome.error_span {
        state.cli.error_caret = Some(CliErrorCaret {
            line,
            start: span.start,
            end: span.end,
        });
    }
    route_output(state, &outcome);
    let mut reload = false;
    if let Some(transaction) = outcome.journal {
        let _ = state.journal.record(transaction);
        reload = true;
    }
    let mut change_dir: Option<PathBuf> = None;
    for effect in outcome.effects {
        match effect {
            UiEffect::ChangeDir(path) => change_dir = Some(path),
            UiEffect::Reload => reload = true,
            UiEffect::SetShowHidden(show) => {
                state.explorer.show_hidden = show;
                reload = true;
            }
        }
    }
    if let Some(path) = change_dir {
        navigate_to(state, &path)
    } else if reload {
        reload_explorer(state)
    } else {
        Vec::new()
    }
}

fn route_output(state: &mut AppState, outcome: &CommandOutcome) {
    let errors: Vec<&String> = outcome
        .stderr
        .iter()
        .filter(|line| !line.starts_with(HINT_PREFIX))
        .collect();
    if outcome.help {
        show_output(state, outcome, outcome.stdout.clone());
        return;
    }
    if !outcome.status.is_ok() || !errors.is_empty() {
        let first = errors
            .first()
            .map(|line| (*line).clone())
            .or_else(|| outcome.stderr.first().cloned())
            .unwrap_or_else(|| format!("{}: failed", outcome.command_line));
        for error in &errors {
            state.messages.push((MessageLevel::Error, (*error).clone()));
        }
        if errors.len() >= 2 || outcome.stdout.len() >= 2 {
            let mut lines = outcome.stdout.clone();
            lines.extend(outcome.stderr.iter().cloned());
            show_output(state, outcome, lines);
        }
        state.status.set_error(first);
        return;
    }
    for warning in &outcome.warnings {
        state.messages.push((MessageLevel::Warn, warning.clone()));
    }
    match outcome.stdout.as_slice() {
        [] => state.set_info(format!("✓ {}", outcome.command_line)),
        [line] => state.set_info(line.clone()),
        _ => {
            let mut lines = outcome.stdout.clone();
            lines.extend(outcome.warnings.iter().cloned());
            show_output(state, outcome, lines);
        }
    }
    if let Some(warning) = outcome.warnings.first() {
        state.set_warn(warning.clone());
    }
}

fn show_output(state: &mut AppState, outcome: &CommandOutcome, body: Vec<String>) {
    if matches!(state.overlay, Overlay::Image(_)) {
        state.overlay = Overlay::None;
    }
    let command = outcome.command_line.clone();
    if body.len() > output_panel::PANEL_LINE_LIMIT {
        let count = body.len();
        output_panel::open_in_tab(state, command, body, &outcome.links, None);
        state.set_info(format!("{count} lines: opened in the Output tab"));
    } else {
        output_panel::show(state, command, body, outcome.links.clone());
    }
}

pub(super) fn answer_confirm(action: ConfirmAction, choice: Choice) -> Vec<Effect> {
    if let ConfirmAction::Command { reply, .. } = action {
        reply.send(choice);
    }
    Vec::new()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use clifexp_engine::exec::Status;
    use clifexp_engine::journal::{FsOp, NodeKind, Transaction};
    use clifexp_engine::syntax::Span;

    use super::*;
    use crate::event::AppEvent;
    use crate::input::{KeyCode, KeyInput, KeyModifiers};
    use crate::state::{Focus, TabKind, update};

    fn key(code: KeyCode) -> AppEvent {
        AppEvent::Key(KeyInput::new(code, KeyModifiers::NONE))
    }

    fn submit(state: &mut AppState, line: &str) -> ReqId {
        let _ = update(state, key(KeyCode::Char(':')));
        for ch in line.chars() {
            let _ = update(state, key(KeyCode::Char(ch)));
        }
        let effects = update(state, key(KeyCode::Enter));
        let [Effect::RunCommand(request)] = effects.as_slice() else {
            panic!("expected one RunCommand, got {effects:?}");
        };
        assert_eq!(request.line, line);
        assert_eq!(request.cwd, state.explorer.cwd);
        request.req
    }

    fn outcome(line: &str, stdout: &[&str]) -> CommandOutcome {
        let mut outcome = CommandOutcome::new(line);
        outcome.stdout = stdout.iter().map(|s| (*s).to_owned()).collect();
        outcome
    }

    fn failed(line: &str, code: i32, stderr: &[&str]) -> CommandOutcome {
        CommandOutcome::error(line, code, stderr.iter().map(|s| (*s).to_owned()).collect(), None)
    }

    fn done(state: &mut AppState, req: ReqId, outcome: CommandOutcome) -> Vec<Effect> {
        let line = state
            .commands
            .running
            .iter()
            .find(|run| run.req == req)
            .map_or_else(|| outcome.command_line.clone(), |run| run.line.clone());
        update(state, AppEvent::CommandDone { req, line, outcome })
    }

    fn panel_lines(state: &AppState) -> Option<Vec<String>> {
        state.output_panel.shown().map(|out| out.lines.clone())
    }

    fn new_state() -> AppState {
        let mut state = AppState::new(PathBuf::from("/w"));
        state.viewport_size = (120, 40);
        state
    }

    #[test]
    fn submit_tracks_the_running_job_and_done_clears_it() {
        let mut state = new_state();
        let req = submit(&mut state, "echo hi");
        assert_eq!(state.status.active_jobs, 1);
        assert_eq!(state.commands.running.len(), 1);
        assert!(done(&mut state, req, outcome("echo hi", &["hi"])).is_empty());
        assert_eq!(state.status.active_jobs, 0);
        assert!(state.commands.running.is_empty());
    }

    #[test]
    fn ui_commands_never_reach_the_engine() {
        let mut state = new_state();
        let _ = update(&mut state, key(KeyCode::Char(':')));
        for ch in "reload".chars() {
            let _ = update(&mut state, key(KeyCode::Char(ch)));
        }
        let effects = update(&mut state, key(KeyCode::Enter));
        assert!(matches!(effects.as_slice(), [Effect::LoadDir { .. }]));
        assert!(state.commands.running.is_empty());
    }

    #[test]
    fn output_links_keep_their_lines_in_the_panel_and_follow_the_header_in_the_tab() {
        let mut state = new_state();
        let req = submit(&mut state, "grep -rn x");
        let mut found = outcome("grep -rn x", &["a:1:x", "b:2:x"]);
        found.links = vec![OutputLink {
            line: 1,
            path: PathBuf::from("/w/b"),
            line_number: Some(2),
        }];
        let _ = done(&mut state, req, found);
        let out = state.output_panel.shown().expect("panel");
        assert_eq!(out.lines[1], "b:2:x");
        assert_eq!(out.links[0].line, 1);

        let _ = update(&mut state, AppEvent::Action(crate::state::Action::OutputToTab));
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected the Output tab");
        };
        assert_eq!(out.lines[2], "b:2:x");
        assert_eq!(out.links[0].line, 2);
        assert_eq!(out.links[0].line_number, Some(2));

        let req = submit(&mut state, "ls -1");
        let _ = done(&mut state, req, outcome("ls -1", &["a", "b"]));
        assert!(state.output_panel.shown().expect("panel").links.is_empty());
    }

    #[test]
    fn very_large_results_go_to_the_output_tab() {
        let mut state = new_state();
        let req = submit(&mut state, "find /");
        let lines: Vec<String> = (0..=output_panel::PANEL_LINE_LIMIT)
            .map(|n| n.to_string())
            .collect();
        let mut big = CommandOutcome::new("find /");
        big.stdout = lines;
        let _ = done(&mut state, req, big);
        assert!(state.output_panel.shown().is_none());
        let TabKind::Output(out) = &state.tabs.active_tab().kind else {
            panic!("expected the Output tab");
        };
        assert_eq!(out.lines.len(), output_panel::PANEL_LINE_LIMIT + 2);
        assert_eq!(
            state.status.message.clone().unwrap().text,
            "10001 lines: opened in the Output tab"
        );
    }

    #[test]
    fn warnings_override_the_success_message_and_reach_messages() {
        let mut state = new_state();
        let req = submit(&mut state, "rm a");
        let mut warned = outcome("rm a", &[]);
        warned.warnings = vec!["rm: trash unavailable; permanently deleted 'a'".to_owned()];
        let _ = done(&mut state, req, warned);
        let message = state.status.message.clone().unwrap();
        assert_eq!(message.level, MessageLevel::Warn);
        assert_eq!(message.text, "rm: trash unavailable; permanently deleted 'a'");
        assert_eq!(
            state.messages.last().map(|(level, text)| (*level, text.as_str())),
            Some((
                MessageLevel::Warn,
                "rm: trash unavailable; permanently deleted 'a'"
            ))
        );

        let req = submit(&mut state, "rm -v a b");
        let mut warned = outcome("rm -v a b", &["removed 'a'", "removed 'b'"]);
        warned.warnings = vec!["rm: w".to_owned()];
        let _ = done(&mut state, req, warned);
        assert_eq!(
            panel_lines(&state).unwrap(),
            vec!["removed 'a'", "removed 'b'", "rm: w"]
        );
        assert_eq!(state.status.message.clone().unwrap().level, MessageLevel::Warn);
    }

    #[test]
    fn zero_one_and_many_lines_route_to_status_or_output_panel() {
        let mut state = new_state();
        let req = submit(&mut state, "touch a");
        let _ = done(&mut state, req, outcome("touch a", &[]));
        let message = state.status.message.clone().unwrap();
        assert_eq!(
            (message.level, message.text.as_str()),
            (MessageLevel::Info, "✓ touch a")
        );
        assert!(message.expires_at.is_some());
        assert!(state.tabs.is_explorer_active());

        let req = submit(&mut state, "pwd");
        let _ = done(&mut state, req, outcome("pwd", &["/w"]));
        assert_eq!(state.status.message.clone().unwrap().text, "/w");
        assert!(state.tabs.is_explorer_active());

        assert!(state.output_panel.shown().is_none());

        let req = submit(&mut state, "ls -l");
        let _ = done(&mut state, req, outcome("ls -l", &["a", "b"]));
        assert_eq!(panel_lines(&state).unwrap(), vec!["a", "b"]);
        assert_eq!(state.output_panel.result.as_ref().unwrap().command, "ls -l");
        assert!(state.output_panel.focused);
        assert!(state.tabs.is_explorer_active());
        let req = submit(&mut state, "ls -1");
        let _ = done(&mut state, req, outcome("ls -1", &["x", "y", "z"]));
        assert_eq!(panel_lines(&state).unwrap(), vec!["x", "y", "z"]);
        assert_eq!(state.tabs.len(), 1);
    }

    #[test]
    fn help_always_goes_to_the_output_panel() {
        let mut state = new_state();
        let req = submit(&mut state, "echo --help");
        let mut help = outcome("echo --help", &["Usage: echo"]);
        help.help = true;
        let _ = done(&mut state, req, help);
        assert_eq!(panel_lines(&state).unwrap(), vec!["Usage: echo"]);
        assert!(state.tabs.is_explorer_active());
    }

    #[test]
    fn errors_are_sticky_until_the_next_key() {
        let mut state = new_state();
        let req = submit(&mut state, "echo --x");
        let _ = done(
            &mut state,
            req,
            failed(
                "echo --x",
                2,
                &[
                    "echo: unrecognized option '--x'",
                    "Try 'echo --help' for more information.",
                ],
            ),
        );
        let message = state.status.message.clone().unwrap();
        assert_eq!(message.level, MessageLevel::Error);
        assert_eq!(message.text, "echo: unrecognized option '--x'");
        assert_eq!(message.expires_at, None);
        assert!(state.tabs.is_explorer_active());
        assert_eq!(
            state.messages.last().unwrap().1,
            "echo: unrecognized option '--x'"
        );
        let _ = update(&mut state, AppEvent::Tick);
        assert!(state.status.message.is_some());
        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert!(state.status.message.is_none());
    }

    #[test]
    fn several_errors_append_details_to_the_output_panel() {
        let mut state = new_state();
        let req = submit(&mut state, "rm a b c");
        let mut out = failed(
            "rm a b c",
            1,
            &["rm: a: permission denied", "rm: b: permission denied"],
        );
        out.stdout = vec!["removed c".to_owned()];
        let _ = done(&mut state, req, out);
        assert_eq!(
            state.status.message.clone().unwrap().text,
            "rm: a: permission denied"
        );
        assert_eq!(
            panel_lines(&state).unwrap(),
            vec![
                "removed c",
                "rm: a: permission denied",
                "rm: b: permission denied"
            ]
        );
    }

    #[test]
    fn error_span_shows_a_caret_until_the_next_key() {
        let mut state = new_state();
        let line = "  echo a && b";
        let req = submit(&mut state, line);
        let mut out = failed("echo a && b", 2, &["parse error: chaining is available in v1.5"]);
        out.error_span = Some(Span::new(9, 11));
        let _ = done(&mut state, req, out);
        assert_eq!(
            state.cli.error_caret,
            Some(CliErrorCaret {
                line: line.to_owned(),
                start: 9,
                end: 11,
            })
        );
        let _ = update(&mut state, key(KeyCode::Char('j')));
        assert_eq!(state.cli.error_caret, None);
    }

    #[test]
    fn mutating_command_reloads_the_explorer_exactly_once_and_journals() {
        let mut state = new_state();
        let req = submit(&mut state, "touch a");
        let mut out = outcome("touch a", &[]);
        out.journal = Some(Transaction::new(
            "touch a",
            vec![FsOp::Create {
                path: PathBuf::from("/w/a"),
                kind: NodeKind::File,
            }],
            SystemTime::UNIX_EPOCH,
        ));
        out.effects = vec![UiEffect::Reload, UiEffect::Reload];
        let effects = done(&mut state, req, out);
        let loads: Vec<_> = effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::LoadDir { path, .. } => Some(path.path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(loads, vec![PathBuf::from("/w")]);
        assert_eq!(effects.len(), 1);
        assert_eq!(state.journal.len(), 1);
        assert_eq!(state.journal.transactions()[0].id, 1);

        let req = submit(&mut state, "echo hi");
        assert!(done(&mut state, req, outcome("echo hi", &["hi"])).is_empty());
    }

    #[test]
    fn change_dir_loads_the_target_once() {
        let mut state = new_state();
        let req = submit(&mut state, "cd sub");
        let mut out = outcome("cd sub", &[]);
        out.effects = vec![UiEffect::ChangeDir(PathBuf::from("/w/sub")), UiEffect::Reload];
        let effects = done(&mut state, req, out);
        let [Effect::LoadDir { path, .. }] = effects.as_slice() else {
            panic!("expected one LoadDir, got {effects:?}");
        };
        assert_eq!(path.path, PathBuf::from("/w/sub"));
    }

    #[test]
    fn show_hidden_effect_and_oldpwd_round_trip() {
        let mut state = new_state();
        let req = submit(&mut state, "ls -a");
        let mut out = outcome("ls -a", &[]);
        out.effects = vec![UiEffect::SetShowHidden(true)];
        let effects = done(&mut state, req, out);
        assert!(state.explorer.show_hidden);
        let [Effect::LoadDir { opts, .. }] = effects.as_slice() else {
            panic!("expected one LoadDir, got {effects:?}");
        };
        assert!(opts.show_hidden);

        state
            .explorer
            .history
            .commit(ReqId::default(), clifexp_platform::vfs::VPath::local("/w"));
        let effects = command_flow_start(&mut state, "cd -");
        let [Effect::RunCommand(request)] = effects.as_slice() else {
            panic!("expected RunCommand");
        };
        assert_eq!(request.oldpwd, Some(PathBuf::from("/w")));
    }

    fn command_flow_start(state: &mut AppState, line: &str) -> Vec<Effect> {
        start_command(state, line.to_owned())
    }

    #[test]
    fn ctrl_c_cancels_running_commands_otherwise_clears_the_message() {
        let mut state = new_state();
        let ctrl_c = AppEvent::Key(KeyInput::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
        state.set_info("hello");
        assert!(update(&mut state, ctrl_c.clone()).is_empty());
        assert!(state.status.message.is_none());

        let req = submit(&mut state, "grep -r x");
        assert_eq!(update(&mut state, ctrl_c.clone()), vec![Effect::CancelCommands]);
        let _ = done(&mut state, req, failed("grep -r x", 130, &["grep: cancelled"]));
        assert_eq!(state.status.message.clone().unwrap().text, "grep: cancelled");
        assert!(update(&mut state, ctrl_c).is_empty());
    }

    #[test]
    fn confirm_request_round_trip_through_update() {
        let mut state = new_state();
        let req = submit(&mut state, "cp a b");
        for (allow_all, code, expected) in [
            (false, KeyCode::Char('y'), Choice::Yes),
            (false, KeyCode::Char('n'), Choice::No),
            (false, KeyCode::Esc, Choice::No),
            (true, KeyCode::Char('a'), Choice::All),
            (true, KeyCode::Esc, Choice::Cancel),
            (true, KeyCode::Char('c'), Choice::Cancel),
        ] {
            let (tx, rx) = crossbeam_channel::bounded(1);
            let request = PromptRequest {
                prompt: "overwrite b?".to_owned(),
                allow_all,
            };
            let _ = update(
                &mut state,
                AppEvent::ConfirmRequest {
                    req,
                    request,
                    reply: ReplyTx(tx),
                },
            );
            let Overlay::Confirm(confirm) = &state.overlay else {
                panic!("expected confirm overlay");
            };
            assert_eq!(confirm.prompt, "overwrite b?");
            assert!(update(&mut state, key(KeyCode::Char('x'))).is_empty());
            assert!(rx.try_recv().is_err());
            let _ = update(&mut state, key(code));
            assert_eq!(rx.recv_timeout(Duration::from_secs(1)).unwrap(), expected);
            assert_eq!(state.overlay, Overlay::None);
        }
        assert_eq!(state.focus, Focus::Viewport);
    }

    #[test]
    fn stale_or_superseded_confirm_requests_are_cancelled() {
        let mut state = new_state();
        let (tx, rx) = crossbeam_channel::bounded(1);
        let stale = state.commands.req.latest();
        let _ = update(
            &mut state,
            AppEvent::ConfirmRequest {
                req: stale,
                request: PromptRequest::yes_no("x?"),
                reply: ReplyTx(tx),
            },
        );
        assert_eq!(rx.try_recv().unwrap(), Choice::Cancel);
        assert_eq!(state.overlay, Overlay::None);

        let req = submit(&mut state, "rm x");
        let (first_tx, first_rx) = crossbeam_channel::bounded(1);
        let (second_tx, _second_rx) = crossbeam_channel::bounded(1);
        for reply in [ReplyTx(first_tx), ReplyTx(second_tx)] {
            let _ = update(
                &mut state,
                AppEvent::ConfirmRequest {
                    req,
                    request: PromptRequest::yes_no("x?"),
                    reply,
                },
            );
        }
        assert_eq!(first_rx.try_recv().unwrap(), Choice::Cancel);
        let _ = done(&mut state, req, failed("rm x", 130, &["rm: cancelled"]));
        assert_eq!(state.overlay, Overlay::None);
    }

    #[test]
    fn quit_confirm_cancels_running_commands() {
        let mut state = new_state();
        let _ = submit(&mut state, "grep -r x");
        let effects = update(&mut state, AppEvent::Action(crate::state::Action::Quit));
        assert!(effects.is_empty());
        let effects = update(&mut state, key(KeyCode::Char('y')));
        assert_eq!(effects, vec![Effect::CancelCommands, Effect::Quit]);
        assert_eq!(
            Status::Err(130),
            failed("x", 130, &[]).status,
            "outcome helper keeps the code"
        );
    }
}
