mod common;

use clifexp_engine::syntax::{Platform, TokenKind, lex, parse, quote};
use proptest::prelude::*;

const PLATFORMS: [Platform; 3] = [Platform::Unix, Platform::MacOs, Platform::Windows];

fn check_no_panic(input: &str) {
    for platform in PLATFORMS {
        match lex(input, platform) {
            Ok(tokens) => common::assert_spans_valid(input, &tokens),
            Err(error) => common::assert_error_valid(input, &error),
        }
        match parse(input, platform) {
            Ok(script) => {
                let _ = script.single_command();
            }
            Err(error) => common::assert_error_valid(input, &error),
        }
    }
}

proptest! {
    #[test]
    fn quote_round_trips(word in any::<String>()) {
        for platform in PLATFORMS {
            let tokens = lex(&quote(&word), platform).unwrap();
            prop_assert_eq!(tokens.len(), 1);
            let TokenKind::Word(lexed) = &tokens[0].kind else { panic!("not a word") };
            prop_assert_eq!(lexed.literal(), Some(word.clone()));
        }
    }

    #[test]
    fn quote_round_trips_shell_like(word in "[a-z ~$'\"\\\\*?&;|<>\t]{0,12}") {
        for platform in PLATFORMS {
            let tokens = lex(&quote(&word), platform).unwrap();
            prop_assert_eq!(tokens.len(), 1);
            let TokenKind::Word(lexed) = &tokens[0].kind else { panic!("not a word") };
            prop_assert_eq!(lexed.literal(), Some(word.clone()));
        }
    }

    #[test]
    fn quoted_words_round_trip(words in prop::collection::vec(any::<String>(), 0..5)) {
        let line = words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ");
        for platform in PLATFORMS {
            let lexed: Vec<Option<String>> = lex(&line, platform)
                .unwrap()
                .iter()
                .map(|t| match &t.kind {
                    TokenKind::Word(w) => w.literal(),
                    TokenKind::Op(_) => None,
                })
                .collect();
            let expected: Vec<Option<String>> = words.iter().cloned().map(Some).collect();
            prop_assert_eq!(lexed, expected);
        }
    }

    #[test]
    fn never_panics_on_any_string(input in any::<String>()) {
        check_no_panic(&input);
    }

    #[test]
    fn never_panics_on_shell_like_input(input in "[a-zé日 ~$_'\"\\\\&;|<>\t\n]{0,40}") {
        check_no_panic(&input);
    }
}
