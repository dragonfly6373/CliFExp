use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use clap::{Parser, ValueHint};
use clifexp_engine::builtins::{Builtin, BuiltinArgs, Invocation, OperandKind, Registry};
use clifexp_engine::exec::{CmdError, CommandOutcome, ExecContext, Output, Status, UiEffect, execute};
use clifexp_engine::expand::Vars;
use clifexp_engine::journal::{FsOp, NodeKind};
use clifexp_engine::syntax::{Platform, Span};
use clifexp_platform::vfs::{MemFs, VPath, VirtualFs, WriteOpts};

fn memfs() -> Arc<MemFs> {
    let fs = MemFs::new();
    for dir in ["/w", "/w/sub", "/home", "/home/me"] {
        fs.create_dir(Path::new(dir)).unwrap();
    }
    for file in ["/w/a.txt", "/w/b.txt", "/w/c.md", "/w/sub/d.txt"] {
        drop(fs.create_write(Path::new(file), WriteOpts::default()).unwrap());
    }
    Arc::new(fs)
}

fn ctx() -> ExecContext {
    let fs = memfs();
    let cwd = VPath {
        backend: fs.id(),
        path: PathBuf::from("/w"),
    };
    let mut ctx = ExecContext::new(fs, cwd, "/home/me");
    ctx.platform = Platform::Unix;
    ctx.vars = Vars::default().with("GREETING", "hello world");
    ctx
}

fn run(line: &str) -> CommandOutcome {
    execute(line, &ctx())
}

#[test]
fn echo_runs_through_the_whole_pipeline() {
    let outcome = run("echo a 'b c'");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(outcome.stdout, vec!["a b c"]);
    assert!(outcome.stderr.is_empty());
    assert!(!outcome.help);
    assert_eq!(outcome.journal, None);
    assert_eq!(outcome.command_line, "echo a 'b c'");
}

#[test]
fn echo_expands_variables_tilde_and_globs_against_the_vfs() {
    assert_eq!(
        run("echo $GREETING \"$GREETING\"").stdout,
        vec!["hello world hello world"]
    );
    assert_eq!(run("echo ~ $HOME $PWD").stdout, vec!["/home/me /home/me /w"]);
    assert_eq!(run("echo *.txt").stdout, vec!["a.txt b.txt"]);
    assert_eq!(run("echo **/*.txt").stdout, vec!["a.txt b.txt sub/d.txt"]);
    assert_eq!(run("echo '*.txt'").stdout, vec!["*.txt"]);
    assert_eq!(run("echo").stdout, vec![""]);
}

#[test]
fn leading_colon_is_optional() {
    for line in [":echo hi", "  :echo hi  ", ": echo hi"] {
        let outcome = run(line);
        assert_eq!(outcome.status, Status::Ok, "{line}");
        assert_eq!(outcome.stdout, vec!["hi"], "{line}");
    }
    assert_eq!(run("echo :hi").stdout, vec![":hi"]);
}

#[test]
fn empty_lines_are_no_ops() {
    for line in ["", "   ", ":", " : "] {
        let outcome = run(line);
        assert_eq!(outcome.status, Status::Ok, "{line:?}");
        assert!(outcome.stdout.is_empty() && outcome.stderr.is_empty(), "{line:?}");
    }
}

#[test]
fn help_returns_clap_usage_as_stdout() {
    let outcome = run("echo --help");
    assert_eq!(outcome.status, Status::Ok);
    assert!(outcome.help);
    assert!(outcome.stderr.is_empty());
    assert_eq!(outcome.stdout[0], "Print the arguments separated by spaces");
    assert!(
        outcome.stdout.contains(&"Usage: echo [STRING]...".to_owned()),
        "{:?}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .iter()
            .any(|line| line.contains("--help") && line.contains("Print help"))
    );
    assert!(outcome.stdout.iter().all(|line| !line.contains('\x1b')));
    assert_eq!(run(":echo a --help").stdout, outcome.stdout);
}

#[test]
fn unknown_flags_give_coreutils_style_errors() {
    let cases = [
        ("echo --bogus", "echo: unrecognized option '--bogus'"),
        ("echo --bogus=1", "echo: unrecognized option '--bogus'"),
        ("echo -x", "echo: invalid option -- 'x'"),
        ("echo -h", "echo: invalid option -- 'h'"),
        ("echo --version", "echo: unrecognized option '--version'"),
    ];
    for (line, message) in cases {
        let outcome = run(line);
        assert_eq!(outcome.status, Status::Err(2), "{line}");
        assert_eq!(
            outcome.stderr,
            vec![
                message.to_owned(),
                "Try 'echo --help' for more information.".to_owned()
            ],
            "{line}"
        );
        assert!(outcome.stdout.is_empty(), "{line}");
    }
    assert_eq!(run("echo -- -x --y").stdout, vec!["-x --y"]);
}

#[test]
fn unknown_command_points_at_the_name() {
    let outcome = run("  foo bar");
    assert_eq!(outcome.status, Status::Err(127));
    assert_eq!(outcome.stderr, vec!["unknown command: foo (try :help)"]);
    assert_eq!(outcome.error_span, Some(Span::new(2, 5)));
    assert_eq!(run(":nope").stderr, vec!["unknown command: nope (try :help)"]);
    assert_eq!(run("foo *.zzz").stderr, vec!["unknown command: foo (try :help)"]);
}

#[test]
fn parse_and_gate_errors_keep_their_span() {
    let cases = [
        (
            "echo a && echo b",
            "parse error: chaining is available in v1.5",
            Span::new(7, 9),
        ),
        (
            "echo a ; echo b",
            "parse error: chaining is available in v1.5",
            Span::new(7, 8),
        ),
        (
            "echo a &",
            "parse error: background jobs are available in v2.0",
            Span::new(7, 8),
        ),
        (
            "echo a | wc",
            "parse error: unsupported operator `|`: pipes are not supported",
            Span::new(7, 8),
        ),
        (
            "echo 'a",
            "parse error: unterminated single quote",
            Span::new(5, 7),
        ),
    ];
    for (line, message, span) in cases {
        let outcome = run(line);
        assert_eq!(outcome.status, Status::Err(2), "{line}");
        assert_eq!(outcome.stderr, vec![message], "{line}");
        assert_eq!(outcome.error_span, Some(span), "{line}");
    }
}

#[test]
fn expansion_errors_are_reported_with_the_word_span() {
    let outcome = run("echo x $NOPE");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["unbound variable: $NOPE"]);
    assert_eq!(outcome.error_span, Some(Span::new(7, 12)));
    let outcome = run("echo *.zzz");
    assert_eq!(outcome.stderr, vec!["no match: *.zzz"]);
    assert_eq!(outcome.error_span, Some(Span::new(5, 10)));
}

#[test]
fn a_cancelled_context_does_not_run_the_builtin() {
    let ctx = ctx();
    ctx.cancel.store(true, Ordering::Relaxed);
    let outcome = execute("echo hi", &ctx);
    assert_eq!(outcome.status, Status::Err(130));
    assert!(outcome.stdout.is_empty());
    assert_eq!(outcome.stderr, vec!["echo: cancelled"]);
}

#[test]
fn standard_registry_exposes_metadata() {
    let registry = Registry::standard();
    let echo = registry.lookup("echo").unwrap();
    assert_eq!(echo.name, "echo");
    assert_eq!(echo.summary, "Print the arguments separated by spaces");
    assert!(!echo.mutates);
    assert!(registry.names().any(|name| name == "echo"));
    assert!(registry.lookup("ech").is_none());
    assert_eq!(echo.usage(), "Usage: echo [STRING]...");
    assert!(echo.help().contains("Print the arguments separated by spaces"));
    let spec = echo.arg_spec();
    assert_eq!(spec.operands.len(), 1);
    assert_eq!(spec.operands[0].name, "STRING");
    assert_eq!(spec.operands[0].kind, OperandKind::Text);
    assert!(spec.operands[0].multiple);
    assert!(!spec.operands[0].required);
    assert_eq!(spec.flags.len(), 1);
    assert_eq!(spec.flags[0].long.as_deref(), Some("help"));
    assert_eq!(spec.flags[0].short, None);
    assert_eq!(spec.flags[0].value_name, None);
    for builtin in registry.builtins() {
        builtin.command().debug_assert();
    }
}

#[derive(Debug, Parser)]
struct Touchy {
    #[arg(short = 'p', long = "parents", help = "Make parents")]
    parents: bool,
    #[arg(short = 'm', long = "mode", value_name = "MODE")]
    mode: Option<String>,
    #[arg(required = true, value_name = "FILE", value_hint = ValueHint::AnyPath)]
    paths: Vec<String>,
}

impl BuiltinArgs for Touchy {
    const NAME: &'static str = "touchy";
    const ALIASES: &'static [&'static str] = &["tc"];
    const SUMMARY: &'static str = "Test builtin that records Create ops";
    const MUTATES: bool = true;

    fn run(self, invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        assert_eq!(invocation.name, out.name());
        for operand in &self.paths {
            let path = ctx.path(operand);
            if operand.starts_with("deny") {
                out.fail(&CmdError::io(
                    operand,
                    &io::Error::from(io::ErrorKind::PermissionDenied),
                ));
                continue;
            }
            if operand == "boom" {
                return Err(CmdError::failed("boom: exploded"));
            }
            out.line(path.display().to_string());
            out.op(FsOp::Create {
                path,
                kind: NodeKind::File,
            });
        }
        out.effect(UiEffect::Reload);
        Ok(())
    }
}

#[derive(Debug, Parser)]
struct One {
    #[arg(value_name = "DIR", value_hint = ValueHint::DirPath)]
    dir: String,
}

impl BuiltinArgs for One {
    const NAME: &'static str = "one";
    const SUMMARY: &'static str = "Test builtin with one operand";

    fn run(self, _invocation: &Invocation<'_>, ctx: &ExecContext, out: &mut Output) -> Result<(), CmdError> {
        out.effect(UiEffect::ChangeDir(ctx.path(&self.dir)));
        Ok(())
    }
}

static TEST_BUILTINS: [Builtin; 3] = [
    Builtin::of::<clifexp_engine::builtins::Echo>(),
    Builtin::of::<Touchy>(),
    Builtin::of::<One>(),
];

fn run_test(line: &str) -> CommandOutcome {
    Registry::new(&TEST_BUILTINS).execute(line, &ctx())
}

#[test]
fn mutating_builtins_produce_a_transaction_with_normalized_paths() {
    let outcome = run_test("tc x ./sub/../y sub/./z");
    assert_eq!(outcome.status, Status::Ok);
    assert_eq!(outcome.stdout, vec!["/w/x", "/w/y", "/w/sub/z"]);
    assert_eq!(outcome.effects, vec![UiEffect::Reload]);
    let tx = outcome.journal.unwrap();
    assert_eq!(tx.id, 0);
    assert_eq!(tx.command_line, "tc x ./sub/../y sub/./z");
    assert_eq!(
        tx.ops,
        ["/w/x", "/w/y", "/w/sub/z"]
            .map(|path| FsOp::Create {
                path: PathBuf::from(path),
                kind: NodeKind::File,
            })
            .to_vec()
    );
}

#[test]
fn partial_failure_still_journals_the_successful_ops() {
    let outcome = run_test("touchy a deny1 b deny2");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(
        outcome.stderr,
        vec![
            "touchy: deny1: permission denied",
            "touchy: deny2: permission denied"
        ]
    );
    assert_eq!(outcome.journal.unwrap().ops.len(), 2);

    let outcome = run_test("touchy a boom b");
    assert_eq!(outcome.status, Status::Err(1));
    assert_eq!(outcome.stderr, vec!["touchy: boom: exploded"]);
    assert_eq!(outcome.journal.unwrap().ops.len(), 1);
}

#[test]
fn usage_errors_for_operands() {
    let outcome = run_test("touchy -p");
    assert_eq!(outcome.status, Status::Err(2));
    assert_eq!(
        outcome.stderr,
        vec![
            "touchy: missing operand",
            "Try 'touchy --help' for more information."
        ]
    );
    assert_eq!(run_test("one a b").stderr[0], "one: extra operand 'b'");
    assert_eq!(run_test("tc -pz a").stderr[0], "tc: invalid option -- 'z'");
    assert_eq!(
        run_test("tc --mode").stderr[0],
        "tc: a value is required for '--mode <MODE>' but none was supplied"
    );
    assert_eq!(run_test("tc -pm 755 a").status, Status::Ok);
    assert_eq!(
        run_test("one ../w/sub").effects,
        vec![UiEffect::ChangeDir(PathBuf::from("/w/sub"))]
    );
}

#[test]
fn arg_spec_reports_flags_and_path_operands() {
    let registry = Registry::new(&TEST_BUILTINS);
    let touchy = registry.lookup("tc").unwrap();
    assert_eq!(touchy.name, "touchy");
    assert!(touchy.mutates);
    assert_eq!(
        registry.names().collect::<Vec<_>>(),
        vec!["echo", "touchy", "tc", "one"]
    );
    let spec = touchy.arg_spec();
    let flags: Vec<_> = spec
        .flags
        .iter()
        .map(|flag| (flag.short, flag.long.as_deref(), flag.value_name.as_deref()))
        .collect();
    assert_eq!(
        flags,
        vec![
            (Some('p'), Some("parents"), None),
            (Some('m'), Some("mode"), Some("MODE")),
            (None, Some("help"), None),
        ]
    );
    assert_eq!(spec.flags[0].help, "Make parents");
    assert_eq!(spec.operands[0].kind, OperandKind::Path);
    assert!(spec.operands[0].required && spec.operands[0].multiple);
    let one = registry.lookup("one").unwrap().arg_spec();
    assert_eq!(one.operands[0].kind, OperandKind::Dir);
    assert!(!one.operands[0].multiple);
}
