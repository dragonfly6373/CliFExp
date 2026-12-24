use std::path::Path;

use clifexp_render::code::{CodeStyle, render};

const MAIN_RS: &str = r#"use std::env;

/// Prints a greeting.
fn main() {
	let name = env::args().nth(1).unwrap_or_else(|| "world".to_owned());
    let count: u32 = 3;
    for i in 0..count {
        println!("Hello, {name}! #{i}"); // say hi
    }
}
"#;

const SCRIPT_PY: &str = r#"#!/usr/bin/env python3
"""Count words in a file."""
import sys


def count(path: str) -> int:
    with open(path, encoding="utf-8") as handle:
        return sum(len(line.split()) for line in handle)


if __name__ == "__main__":
    print(count(sys.argv[1]))  # total
"#;

const DATA_JSON: &str = r#"{
  "name": "clifexp",
  "version": 1,
  "tags": ["explorer", "tui"],
  "nested": { "enabled": true, "ratio": 0.75, "missing": null }
}
"#;

const NOTES: &str =
    "Plain notes without a known syntax.\nA line long enough to wrap at forty cells of width, with\ttab.\n";

fn golden(name: &str, text: &str) -> String {
    render(Path::new(name), text, 40, CodeStyle::terminal()).dump()
}

#[test]
fn main_rs() {
    insta::assert_snapshot!(golden("main.rs", MAIN_RS));
}

#[test]
fn script_py() {
    insta::assert_snapshot!(golden("script.py", SCRIPT_PY));
}

#[test]
fn data_json() {
    insta::assert_snapshot!(golden("data.json", DATA_JSON));
}

#[test]
fn unknown_text() {
    insta::assert_snapshot!(golden("notes.unknownext", NOTES));
}

#[test]
fn csv_and_tsv_render_as_numbered_text() {
    let doc = render(Path::new("table.csv"), "a,b\n1,2\n", 0, CodeStyle::terminal());
    assert_eq!(doc.plain_text(), "1 a,b\n2 1,2");
    let doc = render(Path::new("table.tsv"), "a\tb\n", 0, CodeStyle::terminal());
    assert_eq!(doc.plain_text(), "1 a   b");
}
