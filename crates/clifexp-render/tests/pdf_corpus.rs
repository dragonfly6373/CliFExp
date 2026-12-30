use clifexp_render::pdf::{ENCRYPTED, PageText, PdfBackend, PdfExtract, layout};

fn extract(name: &str) -> Result<Vec<String>, String> {
    let bytes = std::fs::read(format!(
        "{}/tests/fixtures/pdf/{name}.pdf",
        env!("CARGO_MANIFEST_DIR")
    ))
    .map_err(|err| err.to_string())?;
    let mut pages = PdfExtract.open(&bytes)?;
    (0..pages.count()).map(|index| pages.page_text(index)).collect()
}

fn text(name: &str) -> String {
    extract(name)
        .unwrap_or_else(|err| panic!("{name}: {err}"))
        .join("\u{c}")
}

#[test]
fn text_heavy_keeps_paragraphs_and_both_pages() {
    let pages = extract("text-heavy").expect("text-heavy");
    assert_eq!(pages.len(), 2);
    assert!(pages[0].contains("Field Notes on File Explorers"));
    assert!(pages[1].contains("The second page continues the notes."));
    let doc = layout(&pages.into_iter().map(PageText::Text).collect::<Vec<_>>(), 80);
    assert_eq!(doc.pages.len(), 2);
    assert!(
        doc.plain_text()
            .contains("file explorer is a program that shows the folders")
    );
}

#[test]
fn multi_column_reads_left_column_before_right() {
    let text = text("multi-column");
    let left = text.find("Left column second paragraph").expect("left");
    let right = text.find("Right column first paragraph").expect("right");
    assert!(left < right);
}

#[test]
fn cjk_text_is_normalized_to_unified_ideographs() {
    let text = text("cjk");
    assert!(text.contains("日本語のテスト"));
    assert!(text.contains("中文测试"));
    assert!(text.contains("파일 탐색기"));
}

#[test]
fn scanned_pages_have_no_text_layer() {
    assert_eq!(extract("scanned").expect("scanned"), vec![String::new()]);
}

#[test]
fn encrypted_and_broken_files_are_errors() {
    assert_eq!(extract("encrypted"), Err(ENCRYPTED.to_owned()));
    let recovered = extract("broken-xref").expect("broken xref recovered via hayro fallback");
    assert_eq!(recovered.len(), 2);
    assert!(recovered[0].contains("Field Notes on File Explorers"));
    let Err(invalid) = PdfExtract.open(b"not a pdf") else {
        panic!("expected invalid PDF bytes to fail");
    };
    assert!(invalid.starts_with("cannot read the PDF"), "{invalid}");
}

#[test]
fn large_file_has_every_page_in_order() {
    let pages = extract("large").expect("large");
    assert_eq!(pages.len(), 320);
    assert!(pages[0].contains("Page 1."));
    assert!(pages[319].contains("Page 320."));
}

#[test]
fn ligatures_come_out_as_letters() {
    let text = text("ligatures");
    assert!(text.contains("office staff were efficient"));
    assert!(text.contains("fluffy waffles were finished"));
}

#[test]
fn form_and_rotated_pages_extract_with_known_limits() {
    assert!(text("form").contains("Membership Form"));
    let rotated = text("rotated");
    assert!(rotated.contains("Rotated Page"));
    assert!(rotated.contains("Rotate entry of 90 degrees"));
}
