use std::time::SystemTime;

use super::context::ExecContext;
use super::error::CmdError;
use super::output::{CommandOutcome, Output};
use crate::builtins::{Invocation, Registry};
use crate::expand::{Arg, ExpandError, Expander, FsGlob};
use crate::syntax::{Command, parse};

const PARSE_ERROR: i32 = 2;
const EXPAND_ERROR: i32 = 1;
const UNKNOWN_COMMAND: i32 = 127;

#[must_use]
pub fn execute(line: &str, ctx: &ExecContext) -> CommandOutcome {
    Registry::standard().execute(line, ctx)
}

impl Registry {
    #[must_use]
    pub fn execute(&self, line: &str, ctx: &ExecContext) -> CommandOutcome {
        let command_line = line.trim();
        let script = match parse(line, ctx.platform) {
            Ok(script) => script,
            Err(error) => {
                return CommandOutcome::error(
                    command_line,
                    PARSE_ERROR,
                    vec![error.to_string()],
                    Some(error.span),
                );
            }
        };
        let command = match script.single_command() {
            Ok(Some(command)) => command,
            Ok(None) => return CommandOutcome::new(command_line),
            Err(error) => {
                return CommandOutcome::error(
                    command_line,
                    PARSE_ERROR,
                    vec![error.to_string()],
                    Some(error.span),
                );
            }
        };
        match self.run_command(command, command_line, ctx) {
            Ok(outcome) => outcome,
            Err(error) => CommandOutcome::error(
                command_line,
                EXPAND_ERROR,
                vec![error.to_string()],
                Some(error.span),
            ),
        }
    }

    fn run_command(
        &self,
        command: &Command,
        command_line: &str,
        ctx: &ExecContext,
    ) -> Result<CommandOutcome, ExpandError> {
        let glob = FsGlob::new(ctx.fs.as_ref());
        let expander = Expander {
            platform: ctx.platform,
            cwd: &ctx.cwd.path,
            home: &ctx.home,
            vars: &ctx.vars,
            glob: &glob,
        };
        let mut words = command.words.iter();
        let mut head = Vec::new();
        for word in words.by_ref() {
            head = expander.word(word)?;
            strip_command_prefix(&mut head);
            if !head.is_empty() {
                break;
            }
        }
        if head.is_empty() {
            return Ok(CommandOutcome::new(command_line));
        }
        let name = head.remove(0);
        let Some(builtin) = self.lookup(&name.text) else {
            return Ok(CommandOutcome::error(
                command_line,
                UNKNOWN_COMMAND,
                vec![format!("unknown command: {} (try :help)", name.text)],
                Some(name.span),
            ));
        };
        let mut args = head;
        for word in words {
            args.extend(expander.word(word)?);
        }
        let mut out = Output::new(name.text.as_str());
        let result = if ctx.is_cancelled() {
            Err(CmdError::Cancelled)
        } else {
            let invocation = Invocation {
                name: &name.text,
                args: &args,
                command_line,
            };
            builtin.run(&invocation, ctx, &mut out)
        };
        Ok(out.finish(command_line, result, SystemTime::now()))
    }
}

fn strip_command_prefix(args: &mut Vec<Arg>) {
    if let Some(first) = args.first_mut()
        && let Some(rest) = first.text.strip_prefix(':')
    {
        first.text = rest.to_owned();
        if first.text.is_empty() {
            args.remove(0);
        }
    }
}
