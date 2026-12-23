use clap::Parser;

use super::{BuiltinArgs, Invocation};
use crate::exec::{CmdError, ExecContext, Output};

#[derive(Debug, Parser)]
pub struct Echo {
    #[arg(value_name = "STRING")]
    words: Vec<String>,
}

impl BuiltinArgs for Echo {
    const NAME: &'static str = "echo";
    const SUMMARY: &'static str = "Print the arguments separated by spaces";

    fn run(self, _invocation: &Invocation<'_>, _ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        out.line(self.words.join(" "));
        Ok(())
    }
}
