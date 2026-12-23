//! End-to-end checks of the `clifexp-tui` binary's command line, with insta snapshots (adr/0013).
//! Review changed snapshots with `cargo insta review`.

use std::process::Command;

fn clifexp(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_clifexp-tui"))
        .args(args)
        .output()
        .expect("run clifexp-tui");
    assert!(
        out.status.success(),
        "clifexp {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).expect("utf-8 stdout")
}

#[test]
fn help_output() {
    insta::assert_snapshot!(clifexp(&["--help"]));
}

#[test]
fn print_default_config_round_trips() {
    let stdout = clifexp(&["--print-default-config"]);
    let (cfg, warnings) = clifexp_platform::config::parse_str(&stdout).expect("valid default config");
    assert_eq!(cfg, clifexp_platform::config::Config::default());
    assert!(warnings.is_empty());
}

/// With stdout captured (not a terminal), the UI must not start. Nothing may be written to stdout, so the
/// guard never touched the terminal, and the error is reported on stderr (T010).
#[test]
fn refuses_to_start_without_a_terminal() {
    let out = Command::new(env!("CARGO_BIN_EXE_clifexp-tui"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run clifexp-tui");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "stdout: {:?}", out.stdout);
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "clifexp-tui: cannot start the UI: stdout is not a terminal"
    );
}
