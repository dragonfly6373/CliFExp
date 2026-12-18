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
