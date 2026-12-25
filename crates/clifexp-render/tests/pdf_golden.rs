use clifexp_render::pdf::{PageText, PdfBackend, PdfExtract, layout};

fn pages(name: &str) -> Vec<PageText> {
    let bytes = std::fs::read(format!(
        "{}/tests/fixtures/pdf/{name}.pdf",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap_or_else(|err| panic!("{name}: {err}"));
    let mut pdf = PdfExtract
        .open(&bytes)
        .unwrap_or_else(|err| panic!("{name}: {err}"));
    (0..pdf.count())
        .map(|index| pdf.page_text(index).map_or_else(PageText::Failed, PageText::Text))
        .collect()
}

#[test]
fn text_heavy_at_60_columns() {
    insta::assert_snapshot!(layout(&pages("text-heavy"), 60).dump());
}

#[test]
fn multi_column_at_80_columns() {
    insta::assert_snapshot!(layout(&pages("multi-column"), 80).dump());
}

#[test]
fn scanned_and_failed_pages_at_40_columns() {
    let mut scanned = pages("scanned");
    scanned.push(PageText::Failed("damaged content stream".to_owned()));
    insta::assert_snapshot!(layout(&scanned, 40).dump());
}
