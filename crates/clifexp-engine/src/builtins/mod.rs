mod archive;
mod args;
mod copy;
mod dd;
mod du;
mod echo;
mod fileops;
mod find;
mod fsutil;
mod grep;
mod nav;
mod rm;
mod tar_cmd;
mod zip_cmd;

use std::fmt;

use clap::ValueHint;

pub use args::BuiltinArgs;
pub use dd::Dd;
pub use du::Du;
pub use echo::Echo;
pub use fileops::{Cp, Mkdir, Mv, Touch};
pub use find::Find;
pub use grep::Grep;
pub use nav::{Cd, Ls, Pwd};
pub use rm::{Protected, Rm, protection};
pub use tar_cmd::Tar;
pub use zip_cmd::{Unzip, Zip};

use crate::exec::{CmdError, ExecContext, Output};
use crate::expand::Arg;

#[derive(Debug, Clone, Copy)]
pub struct Invocation<'a> {
    pub name: &'a str,
    pub args: &'a [Arg],
    pub command_line: &'a str,
}

pub type RunFn = fn(&Invocation<'_>, &ExecContext, &mut Output) -> Result<(), CmdError>;

#[derive(Clone, Copy)]
pub struct Builtin {
    pub name: &'static str,
    pub aliases: &'static [&'static str],
    pub summary: &'static str,
    pub mutates: bool,
    pub single_dash_longs: &'static [&'static str],
    command: fn() -> clap::Command,
    run: RunFn,
}

impl Builtin {
    #[must_use]
    pub const fn of<A: BuiltinArgs>() -> Self {
        Self {
            name: A::NAME,
            aliases: A::ALIASES,
            summary: A::SUMMARY,
            mutates: A::MUTATES,
            single_dash_longs: A::SINGLE_DASH_LONGS,
            command: args::command::<A>,
            run: args::run::<A>,
        }
    }

    #[must_use]
    pub fn matches(&self, name: &str) -> bool {
        self.name == name || self.aliases.contains(&name)
    }

    #[must_use]
    pub fn command(&self) -> clap::Command {
        (self.command)()
    }

    #[must_use]
    pub fn usage(&self) -> String {
        self.command().render_usage().to_string()
    }

    #[must_use]
    pub fn help(&self) -> String {
        self.command().render_long_help().to_string()
    }

    #[must_use]
    pub fn arg_spec(&self) -> ArgSpec {
        ArgSpec::from_command(self.command())
    }

    pub fn run(
        &self,
        invocation: &Invocation<'_>,
        ctx: &ExecContext,
        out: &mut Output,
    ) -> Result<(), CmdError> {
        (self.run)(invocation, ctx, out)
    }
}

impl fmt::Debug for Builtin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Builtin")
            .field("name", &self.name)
            .field("aliases", &self.aliases)
            .field("summary", &self.summary)
            .field("mutates", &self.mutates)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OperandKind {
    Path,
    Dir,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlagSpec {
    pub short: Option<char>,
    pub long: Option<String>,
    pub value_name: Option<String>,
    pub help: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperandSpec {
    pub name: String,
    pub kind: OperandKind,
    pub required: bool,
    pub multiple: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ArgSpec {
    pub flags: Vec<FlagSpec>,
    pub operands: Vec<OperandSpec>,
}

impl ArgSpec {
    fn from_command(mut command: clap::Command) -> Self {
        command.build();
        let mut spec = Self::default();
        for arg in command.get_arguments() {
            let value_name = arg
                .get_value_names()
                .and_then(|names| names.first())
                .map_or_else(|| arg.get_id().to_string().to_uppercase(), ToString::to_string);
            let multiple = arg.get_num_args().is_some_and(|range| range.max_values() > 1);
            if arg.is_positional() {
                spec.operands.push(OperandSpec {
                    name: value_name,
                    kind: operand_kind(arg.get_value_hint()),
                    required: arg.is_required_set(),
                    multiple,
                });
            } else {
                spec.flags.push(FlagSpec {
                    short: arg.get_short(),
                    long: arg.get_long().map(ToOwned::to_owned),
                    value_name: arg.get_action().takes_values().then_some(value_name),
                    help: arg.get_help().map_or_default(ToString::to_string),
                });
            }
        }
        spec
    }
}

const fn operand_kind(hint: ValueHint) -> OperandKind {
    match hint {
        ValueHint::AnyPath | ValueHint::FilePath | ValueHint::ExecutablePath => OperandKind::Path,
        ValueHint::DirPath => OperandKind::Dir,
        _ => OperandKind::Text,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Registry {
    builtins: &'static [Builtin],
}

static STANDARD: [Builtin; 16] = [
    Builtin::of::<Cd>(),
    Builtin::of::<Cp>(),
    Builtin::of::<Dd>(),
    Builtin::of::<Du>(),
    Builtin::of::<Echo>(),
    Builtin::of::<Find>(),
    Builtin::of::<Grep>(),
    Builtin::of::<Ls>(),
    Builtin::of::<Mkdir>(),
    Builtin::of::<Mv>(),
    Builtin::of::<Pwd>(),
    Builtin::of::<Rm>(),
    Builtin::of::<Tar>(),
    Builtin::of::<Touch>(),
    Builtin::of::<Unzip>(),
    Builtin::of::<Zip>(),
];

impl Registry {
    #[must_use]
    pub const fn new(builtins: &'static [Builtin]) -> Self {
        Self { builtins }
    }

    #[must_use]
    pub const fn standard() -> Self {
        Self::new(&STANDARD)
    }

    #[must_use]
    pub const fn builtins(&self) -> &'static [Builtin] {
        self.builtins
    }

    #[must_use]
    pub fn lookup(&self, name: &str) -> Option<&'static Builtin> {
        self.builtins.iter().find(|builtin| builtin.matches(name))
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.builtins
            .iter()
            .flat_map(|builtin| std::iter::once(builtin.name).chain(builtin.aliases.iter().copied()))
    }
}

impl Default for Registry {
    fn default() -> Self {
        Self::standard()
    }
}
