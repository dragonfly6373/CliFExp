mod common;

use clifexp_engine::syntax::{ParseError, Platform, Span, parse};

const U: Platform = Platform::Unix;

fn words(input: &str) -> Vec<Vec<Vec<String>>> {
    let script = parse(input, U).unwrap_or_else(|e| panic!("{input:?}: {e}"));
    script
        .lists
        .iter()
        .map(|list| {
            list.commands
                .iter()
                .map(|c| c.words.iter().map(common::word).collect())
                .collect()
        })
        .collect()
}

#[test]
fn empty_input_is_an_empty_script() {
    for input in ["", "   ", "\t\n"] {
        let script = parse(input, U).unwrap();
        assert!(script.is_empty());
        assert_eq!(script.single_command(), Ok(None));
    }
}

#[test]
fn single_command() {
    let script = parse("cp -r 'my dir' dest/", U).unwrap();
    let command = script.single_command().unwrap().unwrap();
    assert_eq!(
        command.name().map(clifexp_engine::syntax::Word::text).as_deref(),
        Some("cp")
    );
    assert_eq!(command.args().len(), 3);
    assert_eq!(command.span, Span::new(0, 20));
    assert!(script.separators.is_empty());
    assert!(script.background.is_none());
}

#[test]
fn parses_chaining_structure() {
    let script = parse("a && b x ; c &", U).unwrap();
    assert_eq!(
        words("a && b x ; c &"),
        [vec![vec!["a"], vec!["b", "x"]], vec![vec!["c"]]]
    );
    assert_eq!(script.lists[0].operators, [Span::new(2, 4)]);
    assert_eq!(script.lists[0].span, Span::new(0, 8));
    assert_eq!(script.separators, [Span::new(9, 10)]);
    assert_eq!(script.background, Some(Span::new(13, 14)));
    assert_eq!(script.commands().count(), 3);
}

#[test]
fn trailing_separator_and_background() {
    let script = parse("a ;", U).unwrap();
    assert_eq!(script.lists.len(), 1);
    assert_eq!(script.separators, [Span::new(2, 3)]);
    let script = parse("a ; &", U).unwrap();
    assert_eq!(script.background, Some(Span::new(4, 5)));
    let script = parse("mkdir -p dist&&cp a dist/&&cd dist", U).unwrap();
    assert_eq!(script.lists[0].commands.len(), 3);
}

const ERRORS: &[(&str, &str, (usize, usize))] = &[
    (
        "ls | grep x",
        "unsupported operator `|`: pipes are not supported",
        (3, 4),
    ),
    (
        "ls|grep",
        "unsupported operator `|`: pipes are not supported",
        (2, 3),
    ),
    (
        "| grep",
        "unsupported operator `|`: pipes are not supported",
        (0, 1),
    ),
    (
        "ls > out",
        "unsupported operator `>`: redirections are not supported",
        (3, 4),
    ),
    (
        "ls >> out",
        "unsupported operator `>>`: redirections are not supported",
        (3, 5),
    ),
    (
        "cat < in",
        "unsupported operator `<`: redirections are not supported",
        (4, 5),
    ),
    (
        "cat << EOF",
        "unsupported operator `<<`: redirections are not supported",
        (4, 6),
    ),
    (
        "a || b",
        "unsupported operator `||`: only `&&` and `;` chain commands",
        (2, 4),
    ),
    (
        "a && | b",
        "unsupported operator `|`: pipes are not supported",
        (5, 6),
    ),
    (
        "a ; b > c",
        "unsupported operator `>`: redirections are not supported",
        (6, 7),
    ),
    ("&& ls", "expected a command before `&&`", (0, 2)),
    ("ls &&", "expected a command after `&&`", (3, 5)),
    ("ls && && x", "expected a command before `&&`", (6, 8)),
    ("ls && ;", "expected a command before `;`", (6, 7)),
    ("ls &&&", "expected a command before `&`", (5, 6)),
    ("; ls", "expected a command before `;`", (0, 1)),
    ("ls ;; x", "expected a command before `;`", (4, 5)),
    ("&", "expected a command before `&`", (0, 1)),
    ("ls & x", "expected end of line after `&`", (5, 6)),
    ("ls & &", "expected end of line after `&`", (5, 6)),
    ("ls & ;", "expected end of line after `&`", (5, 6)),
    ("ls | 'x", "unterminated single quote", (5, 7)),
];

#[test]
fn parse_errors_carry_spans() {
    for (input, message, (start, end)) in ERRORS {
        let error = parse(input, U).expect_err(input);
        assert_eq!(error.message, *message, "input {input:?}");
        assert_eq!(error.span, Span::new(*start, *end), "input {input:?}");
        common::assert_error_valid(input, &error);
    }
}

const GATE: &[(&str, &str, (usize, usize))] = &[
    ("a && b", "chaining is available in v1.5", (2, 4)),
    ("a ; b", "chaining is available in v1.5", (2, 3)),
    ("a ;", "chaining is available in v1.5", (2, 3)),
    ("a ; b && c", "chaining is available in v1.5", (2, 3)),
    ("a && b ; c", "chaining is available in v1.5", (2, 4)),
    ("a && b &", "chaining is available in v1.5", (2, 4)),
    ("a &", "background jobs are available in v2.0", (2, 3)),
    (
        "cp big.iso /mnt&",
        "background jobs are available in v2.0",
        (15, 16),
    ),
];

#[test]
fn v1_gate_rejects_chaining_and_background() {
    for (input, message, (start, end)) in GATE {
        let script = parse(input, U).unwrap();
        let error = script.single_command().expect_err(input);
        assert_eq!(error.message, *message, "input {input:?}");
        assert_eq!(error.span, Span::new(*start, *end), "input {input:?}");
    }
}

#[test]
fn windows_paths_parse_unquoted() {
    let script = parse(r"cd C:\Users\me", Platform::Windows).unwrap();
    let command = script.single_command().unwrap().unwrap();
    assert_eq!(command.args()[0].literal().as_deref(), Some(r"C:\Users\me"));
}

#[test]
fn caret_line_underlines_the_span() {
    let input = "ls \"abc";
    let error = parse(input, U).unwrap_err();
    assert_eq!(error.caret_line(input), "   ^^^^");
    assert_eq!(error.to_string(), "parse error: unterminated double quote");
    assert_eq!(
        error.render(input),
        "parse error: unterminated double quote\nls \"abc\n   ^^^^"
    );
}

#[test]
fn caret_line_uses_display_width() {
    assert_eq!(parse("é | x", U).unwrap_err().caret_line("é | x"), "  ^");
    assert_eq!(parse("日本 | x", U).unwrap_err().caret_line("日本 | x"), "     ^");
    assert_eq!(parse("\tls | x", U).unwrap_err().caret_line("\tls | x"), "\t   ^");
    let error = parse("'日本", U).unwrap_err();
    assert_eq!(error.caret_line("'日本"), "^^^^^");
}

#[test]
fn caret_line_handles_empty_and_out_of_range_spans() {
    let error = ParseError::new("x", Span::new(2, 2));
    assert_eq!(error.caret_line("ls"), "  ^");
    let error = ParseError::new("x", Span::new(10, 20));
    assert_eq!(error.caret_line("ls"), "  ^");
    let error = ParseError::new("x", Span::new(1, 2));
    assert_eq!(error.caret_line("é"), "^");
}
