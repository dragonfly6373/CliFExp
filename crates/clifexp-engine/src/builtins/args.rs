use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{ArgAction, ColorChoice, CommandFactory, FromArgMatches};

use super::Invocation;
use crate::exec::{CmdError, ExecContext, Output};

pub trait BuiltinArgs: CommandFactory + FromArgMatches + Sized {
    const NAME: &'static str;
    const ALIASES: &'static [&'static str] = &[];
    const SUMMARY: &'static str;
    const MUTATES: bool = false;
    const SINGLE_DASH_LONGS: &'static [&'static str] = &[];

    fn run(self, invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError>;
}

pub fn command<A: BuiltinArgs>() -> clap::Command {
    A::command()
        .name(A::NAME)
        .bin_name(A::NAME)
        .about(A::SUMMARY)
        .color(ColorChoice::Never)
        .disable_colored_help(true)
        .disable_version_flag(true)
        .disable_help_flag(true)
        .arg(
            clap::Arg::new("help")
                .long("help")
                .action(ArgAction::Help)
                .help("Print help"),
        )
}

pub fn run<A: BuiltinArgs>(
    invocation: &Invocation<'_>,
    ctx: &ExecContext,
    out: &mut Output,
) -> Result<(), CmdError> {
    let argv = std::iter::once(A::NAME.to_owned()).chain(
        invocation
            .args
            .iter()
            .map(|arg| single_dash_long(&arg.text, A::SINGLE_DASH_LONGS)),
    );
    let parsed = command::<A>()
        .try_get_matches_from(argv)
        .and_then(|mut matches| A::from_arg_matches_mut(&mut matches));
    match parsed {
        Ok(args) => {
            ctx.check_cancel()?;
            args.run(invocation, ctx, out)
        }
        Err(error) if matches!(error.kind(), ErrorKind::DisplayHelp) => {
            out.mark_help();
            out.text(&error.to_string());
            Ok(())
        }
        Err(error) => Err(CmdError::Usage(usage_message(&error))),
    }
}

fn single_dash_long(text: &str, longs: &[&str]) -> String {
    match text.strip_prefix('-') {
        Some(name) if !name.starts_with('-') && longs.contains(&name) => format!("-{text}"),
        _ => text.to_owned(),
    }
}

fn usage_message(error: &clap::Error) -> String {
    let invalid = match error.get(ContextKind::InvalidArg) {
        Some(ContextValue::String(value)) => Some(value.as_str()),
        Some(ContextValue::Strings(values)) => values.first().map(String::as_str),
        _ => None,
    };
    match (error.kind(), invalid) {
        (ErrorKind::UnknownArgument, Some(arg)) if arg.starts_with("--") => {
            format!("unrecognized option '{arg}'")
        }
        (ErrorKind::UnknownArgument, Some(arg)) if arg.len() > 1 && arg.starts_with('-') => {
            format!("invalid option -- '{}'", &arg[1..])
        }
        (ErrorKind::UnknownArgument, Some(arg)) => format!("extra operand '{arg}'"),
        (ErrorKind::MissingRequiredArgument, _) => "missing operand".to_owned(),
        _ => {
            let rendered = error.to_string();
            let first = rendered.lines().next().unwrap_or_default();
            first.strip_prefix("error: ").unwrap_or(first).to_owned()
        }
    }
}
