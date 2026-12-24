use std::panic;

use clifexp_render::code::CodeStyle;
use clifexp_render::markdown::render;

const README: &str = include_str!("fixtures/readme.md");
const SPEC_EXAMPLES: &str = include_str!("fixtures/commonmark-spec-examples.txt");
const SEPARATOR: &str = "\n\u{241e}\n";

fn golden(width: usize) -> String {
    let doc = render(README, width, CodeStyle::terminal());
    for line in &doc.lines {
        assert!(
            line.width() <= width,
            "line wider than {width}: {:?}",
            line.text()
        );
    }
    doc.dump()
}

#[test]
fn readme_at_60_columns() {
    insta::assert_snapshot!(golden(60));
}

#[test]
fn readme_at_100_columns() {
    insta::assert_snapshot!(golden(100));
}

#[test]
fn readme_at_160_columns() {
    insta::assert_snapshot!(golden(160));
}

#[test]
fn every_commonmark_spec_example_renders_without_panicking() {
    let examples: Vec<&str> = SPEC_EXAMPLES.split(SEPARATOR).skip(1).collect();
    assert_eq!(examples.len(), 652);
    for (index, example) in examples.iter().enumerate() {
        for width in [0, 1, 8, 40, 120] {
            let result = panic::catch_unwind(|| render(example, width, CodeStyle::terminal()));
            assert!(
                result.is_ok(),
                "example {} at width {width} panicked:\n{example}",
                index + 1
            );
            if let Ok(doc) = result {
                let sources: Vec<usize> = doc.lines.iter().map(|line| line.source_line).collect();
                assert!(
                    sources.windows(2).all(|pair| pair[0] <= pair[1]),
                    "example {} at width {width}: source lines go backwards",
                    index + 1
                );
            }
        }
    }
}
