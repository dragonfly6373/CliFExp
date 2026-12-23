#![no_main]

use clifexp_engine::syntax::{Platform, lex, parse};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|input: &str| {
    for platform in [Platform::Unix, Platform::MacOs, Platform::Windows] {
        if let Ok(tokens) = lex(input, platform) {
            for token in &tokens {
                assert!(input.get(token.span.start..token.span.end).is_some());
            }
        }
        match parse(input, platform) {
            Ok(script) => {
                let _ = script.single_command();
            }
            Err(error) => {
                assert!(error.span.start <= error.span.end && error.span.end <= input.len());
                assert!(input.is_char_boundary(error.span.start) && input.is_char_boundary(error.span.end));
                let _ = error.render(input);
            }
        }
    }
});
