use std::panic;

use clifexp_render::code::CodeStyle;
use clifexp_render::html::render;

const PAGE: &str = include_str!("fixtures/page.html");
const RUSTDOC: &str = include_str!("fixtures/rustdoc-coderender.html");
const SPEC_EXAMPLES: &str = include_str!("fixtures/commonmark-spec-examples.txt");
const SEPARATOR: &str = "\n\u{241e}\n";
const MALFORMED: &[&str] = &[
    "<p>unclosed <b>bold <i>both",
    "</div></li></ul></table></blockquote></a></pre>",
    "<table><td>cell without row<tr><th>late head</table>after",
    "<ul><li>one<li>two<ol><li>three</ul>tail",
    "<pre>never closed\n  code",
    "<script>never closed",
    "<h1>open heading<h2>another",
    "<table><tr><td><table><tr><td>inner</td></tr></table></td></tr></table>",
    "<a href=x><a href=y>nested</a></a><img><br><hr>",
    "&amp;&lt;&#x41;&bogus; text",
];

fn golden(text: &str, width: usize) -> String {
    let doc = render(text, width, CodeStyle::terminal());
    for line in &doc.lines {
        assert!(
            line.width() <= width,
            "line wider than {width}: {:?}",
            line.text()
        );
    }
    doc.dump()
}

fn monotonic(text: &str, width: usize) -> bool {
    let doc = render(text, width, CodeStyle::terminal());
    let sources: Vec<usize> = doc.lines.iter().map(|line| line.source_line).collect();
    sources.windows(2).all(|pair| pair[0] <= pair[1])
}

#[test]
fn page_at_70_columns() {
    insta::assert_snapshot!(golden(PAGE, 70));
}

#[test]
fn page_at_40_columns() {
    insta::assert_snapshot!(golden(PAGE, 40));
}

#[test]
fn rustdoc_page_at_100_columns() {
    insta::assert_snapshot!(golden(RUSTDOC, 100));
}

#[test]
fn page_outline_lists_every_heading() {
    let doc = render(PAGE, 70, CodeStyle::terminal());
    let titles: Vec<(u8, &str)> = doc
        .outline
        .iter()
        .map(|item| (item.level, item.title.as_str()))
        .collect();
    assert_eq!(
        titles,
        [
            (1, "Sample page"),
            (2, "Lists"),
            (2, "Quote & code"),
            (3, "Table")
        ]
    );
    assert!(
        doc.links
            .iter()
            .any(|link| link.target == "https://example.com/docs")
    );
    let text = doc.plain_text();
    assert!(!text.contains("never shown"));
    assert!(!text.contains("font-family"));
    assert!(!text.contains("Sample page\n\nSample"));
    assert!(text.starts_with("Sample page"));
}

#[test]
fn malformed_and_spec_inputs_render_without_panicking() {
    let examples = SPEC_EXAMPLES.split(SEPARATOR).skip(1);
    for (index, input) in MALFORMED.iter().copied().chain(examples).enumerate() {
        for width in [0, 1, 8, 40, 120] {
            let result = panic::catch_unwind(|| monotonic(input, width));
            assert!(
                matches!(result, Ok(true)),
                "input {index} at width {width} panicked or went backwards:\n{input}"
            );
        }
    }
}
