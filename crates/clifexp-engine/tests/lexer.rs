mod common;

use clifexp_engine::syntax::{Platform, Span, lex};

const U: Platform = Platform::Unix;
const W: Platform = Platform::Windows;
const M: Platform = Platform::MacOs;

const CASES: &[(&str, Platform, &[&str])] = &[
    ("", U, &[]),
    ("   ", U, &[]),
    ("\t\n\r ", U, &[]),
    ("ls", U, &["ls"]),
    ("ls -la /tmp", U, &["ls", "-la", "/tmp"]),
    ("  ls\t-l  ", U, &["ls", "-l"]),
    ("a\nb", U, &["a", "b"]),
    ("é 'ü' 日本", U, &["é", "[ü]", "日本"]),
    ("*.txt", U, &["*.txt"]),
    ("x=1", U, &["x=1"]),
    ("'a b'", U, &["[a b]"]),
    ("\"a b\"", U, &["[a b]"]),
    ("''", U, &["[]"]),
    ("\"\"", U, &["[]"]),
    ("'' ''", U, &["[]", "[]"]),
    ("a''b", U, &["a[]b"]),
    ("'it''s'", U, &["[its]"]),
    ("'a'\"b\"", U, &["[ab]"]),
    ("a\"b c\"d", U, &["a[b c]d"]),
    ("x=\"1 2\"", U, &["x=[1 2]"]),
    ("'a\"b'", U, &["[a\"b]"]),
    ("\"a'b\"", U, &["[a'b]"]),
    ("'a\\b'", U, &["[a\\b]"]),
    ("'a\\'", U, &["[a\\]"]),
    ("\"multi\nline\"", U, &["[multi\nline]"]),
    ("\"*.txt\"", U, &["[*.txt]"]),
    ("'a&&b'", U, &["[a&&b]"]),
    ("\"a;b|c>d\"", U, &["[a;b|c>d]"]),
    ("\"a\\\"b\"", U, &["[a\"b]"]),
    ("\"a\\\\b\"", U, &["[a\\b]"]),
    ("\"a\\$b\"", U, &["[a$b]"]),
    ("\"a\\nb\"", U, &["[a\\nb]"]),
    ("\"a\\'b\"", U, &["[a\\'b]"]),
    ("\"a\\\"b\"", W, &["[a\"b]"]),
    ("\"C:\\Users\\me\"", W, &["[C:\\Users\\me]"]),
    ("a\\ b", U, &["a[ ]b"]),
    ("\\*", U, &["[*]"]),
    ("\\'", U, &["[']"]),
    ("\\\\", U, &["[\\]"]),
    ("\\é", U, &["[é]"]),
    ("C:\\Users\\me", U, &["C:[U]sers[m]e"]),
    ("a\\ b", M, &["a[ ]b"]),
    ("C:\\Users\\me", W, &["C:\\Users\\me"]),
    ("C:\\", W, &["C:\\"]),
    ("a\\ b", W, &["a[ ]b"]),
    ("\\\\server", W, &["[\\]server"]),
    ("\\$HOME", W, &["[$]HOME"]),
    ("\\\"x", W, &["[\"]x"]),
    ("\\'x", W, &["[']x"]),
    ("\\*", W, &["\\*"]),
    ("dir\\*.txt", W, &["dir\\*.txt"]),
    ("$HOME", U, &["${HOME}"]),
    ("$HOME/x", U, &["${HOME}/x"]),
    ("$HOME$PWD", U, &["${HOME}${PWD}"]),
    ("$_x9-y", U, &["${_x9}-y"]),
    ("$", U, &["$"]),
    ("a$", U, &["a$"]),
    ("$1", U, &["$1"]),
    ("$-", U, &["$-"]),
    ("'$HOME'", U, &["[$HOME]"]),
    ("\"$HOME\"", U, &["\"${HOME}\""]),
    ("\"$HOME/x\"", U, &["\"${HOME}\"[/x]"]),
    ("\"a $X b\"", U, &["[a ]\"${X}\"[ b]"]),
    ("\"$\"", U, &["[$]"]),
    ("\"a$\"", U, &["[a$]"]),
    ("\\$HOME", U, &["[$]HOME"]),
    ("$HOME", W, &["${HOME}"]),
    ("~", U, &["~"]),
    ("~/docs", U, &["~/docs"]),
    ("~ x", U, &["~", "x"]),
    ("~&&x", U, &["~", "op(&&)", "x"]),
    ("~user", U, &["~user"]),
    ("a~", U, &["a~"]),
    ("~~", U, &["~~"]),
    ("'~'", U, &["[~]"]),
    ("\"~\"/x", U, &["[~]/x"]),
    ("\\~", U, &["[~]"]),
    ("~\\docs", W, &["~\\docs"]),
    ("~\\docs", U, &["~[d]ocs"]),
    ("a&&b", U, &["a", "op(&&)", "b"]),
    ("a && b", U, &["a", "op(&&)", "b"]),
    ("a;b", U, &["a", "op(;)", "b"]),
    ("a ; b", U, &["a", "op(;)", "b"]),
    ("a &", U, &["a", "op(&)"]),
    ("a&", U, &["a", "op(&)"]),
    ("a&&&", U, &["a", "op(&&)", "op(&)"]),
    ("a|b", U, &["a", "op(|)", "b"]),
    ("a||b", U, &["a", "op(||)", "b"]),
    ("a<b", U, &["a", "op(<)", "b"]),
    ("a<<b", U, &["a", "op(<<)", "b"]),
    ("a>b", U, &["a", "op(>)", "b"]),
    ("a>>b", U, &["a", "op(>>)", "b"]),
    ("a >> b", W, &["a", "op(>>)", "b"]),
    ("a\\&&b", U, &["a[&]", "op(&)", "b"]),
    ("a\\&&b", W, &["a\\", "op(&&)", "b"]),
    ("a\\;b", U, &["a[;]b"]),
    ("'a'&&\"b\"", U, &["[a]", "op(&&)", "[b]"]),
];

#[test]
fn lexes_table() {
    for (input, platform, expected) in CASES {
        let tokens = lex(input, *platform).unwrap_or_else(|e| panic!("{input:?} {platform:?}: {e}"));
        common::assert_spans_valid(input, &tokens);
        assert_eq!(
            common::tokens(&tokens),
            *expected,
            "input {input:?} on {platform:?}"
        );
    }
}

#[test]
fn table_is_large_enough() {
    assert!(CASES.len() >= 60);
}

const ERRORS: &[(&str, Platform, &str, (usize, usize))] = &[
    ("'abc", U, "unterminated single quote", (0, 4)),
    ("ls 'a\"", U, "unterminated single quote", (3, 6)),
    ("ls \"abc", U, "unterminated double quote", (3, 7)),
    ("\"a\\\"", U, "unterminated double quote", (0, 4)),
    ("ls \"ok\" 'bad", U, "unterminated single quote", (8, 12)),
    ("ls \"$HOME", W, "unterminated double quote", (3, 9)),
    ("'", W, "unterminated single quote", (0, 1)),
    ("ls \\", U, "unterminated escape", (3, 4)),
    ("ls \\", M, "unterminated escape", (3, 4)),
    ("é 'ü", U, "unterminated single quote", (3, 6)),
];

#[test]
fn lex_errors_carry_spans() {
    for (input, platform, message, (start, end)) in ERRORS {
        let error = lex(input, *platform).expect_err(input);
        assert_eq!(error.message, *message, "input {input:?}");
        assert_eq!(error.span, Span::new(*start, *end), "input {input:?}");
        common::assert_error_valid(input, &error);
    }
}

#[test]
fn trailing_backslash_is_literal_on_windows() {
    let tokens = lex("ls \\", W).unwrap();
    assert_eq!(common::tokens(&tokens), ["ls", "\\"]);
}

#[test]
fn spans_point_into_the_input() {
    let input = "cp 'a b' \"$HOME\"/x && ls";
    let tokens = lex(input, U).unwrap();
    let slices: Vec<&str> = tokens.iter().map(|t| t.span.slice(input)).collect();
    assert_eq!(slices, ["cp", "'a b'", "\"$HOME\"/x", "&&", "ls"]);
}

#[test]
fn word_parts_have_spans() {
    let input = "~/a\"$X\"";
    let tokens = lex(input, U).unwrap();
    let clifexp_engine::syntax::TokenKind::Word(word) = &tokens[0].kind else {
        panic!()
    };
    let parts: Vec<&str> = word.parts.iter().map(|p| p.span().slice(input)).collect();
    assert_eq!(parts, ["~", "/a", "$X"]);
    assert_eq!(word.text(), "~/a$X");
    assert_eq!(word.literal(), None);
}
