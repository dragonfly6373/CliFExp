use std::panic;

use std::path::Path;

use clifexp_render::code::{CodeRender, CodeStyle};
use clifexp_render::doc::StyledDoc;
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

fn assert_views_map_both_ways(text: &str, name: &str, width: usize) {
    let formatted = render(text, width, CodeStyle::terminal());
    let source: StyledDoc =
        CodeRender::new(Path::new(name), text.to_owned(), width, CodeStyle::terminal()).plain_doc();
    for display in 0..formatted.len() {
        let line = formatted.source_line(display);
        assert_eq!(
            source.source_line(source.display_line(line)),
            line,
            "formatted line {display}"
        );
    }
    for line in 0..source.meta.source_lines {
        let display = formatted.display_line(line);
        if display > 0 {
            assert!(formatted.source_line(display - 1) < line, "source line {line}");
        }
        assert!(
            formatted.source_line(display) >= line || display + 1 == formatted.len(),
            "source line {line}"
        );
    }
}

#[test]
fn formatted_and_source_views_map_top_lines_both_ways() {
    assert_views_map_both_ways(README, "README.md", 60);
    assert_views_map_both_ways(README, "README.md", 100);
}
