//! End-to-end checks of the `clifexp` binary's command line, with insta snapshots (adr/0013).
//! Review changed snapshots with `cargo insta review`.

use std::process::Command;

fn clifexp(args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_clifexp"))
        .args(args)
        .output()
        .expect("run clifexp");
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

/// With stdout captured (not a terminal), the UI must not start. Nothing may be written to stdout, so the
/// guard never touched the terminal, and the error is reported on stderr (T010).
#[test]
fn refuses_to_start_without_a_terminal() {
    let out = Command::new(env!("CARGO_BIN_EXE_clifexp"))
        .stdin(std::process::Stdio::null())
        .output()
        .expect("run clifexp");
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "stdout: {:?}", out.stdout);
    assert_eq!(
        String::from_utf8_lossy(&out.stderr).trim(),
        "clifexp: cannot start the UI: stdout is not a terminal"
    );
}
