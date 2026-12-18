//! T005 static-linking spike (adr/0011). It calls one real API from each C-risky dependency, so the linker
//! keeps their native code and the built binary shows every dynamic link the product would have.
//!
//! Usage: `linkcheck [--trash <file>]`. `--trash` moves `<file>` to the OS trash, so the trash backend is
//! exercised only on purpose. Without it the call stays linked but is not run.

use std::io::Cursor;

use ratatui::buffer::Buffer;
use ratatui::layout::{Rect, Size};
use ratatui::widgets::Widget;
use ratatui_image::picker::{Picker, ProtocolType};
use ratatui_image::{Image, Resize};

const PNG: &[u8] = include_bytes!("../../../tests/fixtures/images/sample.png");
const JPG: &[u8] = include_bytes!("../../../tests/fixtures/images/sample.jpg");
const GIF: &[u8] = include_bytes!("../../../tests/fixtures/images/sample.gif");
const WEBP: &[u8] = include_bytes!("../../../tests/fixtures/images/sample.webp");
const BMP: &[u8] = include_bytes!("../../../tests/fixtures/images/sample.bmp");
const PDF: &[u8] = include_bytes!("../../../tests/fixtures/docs/sample.pdf");
const CODE: &str = include_str!("../../../tests/fixtures/docs/main.rs");

fn main() {
    let mut failures = 0_u32;
    let mut check = |name: &str, result: Result<String, String>| match result {
        Ok(detail) => println!("ok    {name:<14} {detail}"),
        Err(err) => {
            failures += 1;
            println!("FAIL  {name:<14} {err}");
        }
    };

    check("git2", git());
    check("syntect", highlight());
    check("image", decode_all());
    check("ratatui-image", render_image());
    check("pdf-extract", pdf());
    // No display (CI, SSH) is an expected runtime error, not a link failure.
    check("arboard", Ok(clipboard()));
    check("crossterm", Ok(format!("{:?}", crossterm::terminal::size().ok())));

    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, path] = args.as_slice()
        && flag == "--trash"
    {
        check(
            "trash",
            trash::delete(path)
                .map(|()| format!("trashed {path}"))
                .map_err(|e| e.to_string()),
        );
    } else {
        println!("skip  trash          (pass --trash <file> to run it)");
    }

    if failures > 0 {
        std::process::exit(1);
    }
}

fn git() -> Result<String, String> {
    let version = git2::Version::get();
    let (major, minor, patch) = version.libgit2_version();
    let features = format!(
        "threads={} https={} ssh={}",
        version.threads(),
        version.https(),
        version.ssh()
    );
    let repo = match git2::Repository::discover(".") {
        Ok(repo) => repo,
        Err(e) => {
            return Ok(format!(
                "libgit2 {major}.{minor}.{patch} {features}, no repo here ({})",
                e.message()
            ));
        }
    };
    let head = repo
        .head()
        .ok()
        .and_then(|h| h.shorthand().ok().map(str::to_owned))
        .unwrap_or_default();
    let statuses = repo.statuses(None).map_err(|e| e.to_string())?.len();
    Ok(format!(
        "libgit2 {major}.{minor}.{patch} {features}, head={head}, {statuses} status entries"
    ))
}

fn highlight() -> Result<String, String> {
    use syntect::easy::HighlightLines;
    use syntect::highlighting::ThemeSet;
    use syntect::parsing::SyntaxSet;

    let syntaxes = SyntaxSet::load_defaults_newlines();
    let themes = ThemeSet::load_defaults();
    let syntax = syntaxes.find_syntax_by_extension("rs").ok_or("no Rust syntax")?;
    let theme = themes.themes.get("base16-ocean.dark").ok_or("no theme")?;
    let mut highlighter = HighlightLines::new(syntax, theme);
    let mut spans = 0;
    for line in CODE.lines() {
        spans += highlighter
            .highlight_line(line, &syntaxes)
            .map_err(|e| e.to_string())?
            .len();
    }
    Ok(format!("{} syntaxes, {spans} spans", syntaxes.syntaxes().len()))
}

fn decode_all() -> Result<String, String> {
    let mut sizes = Vec::new();
    for (name, bytes) in [
        ("png", PNG),
        ("jpg", JPG),
        ("gif", GIF),
        ("webp", WEBP),
        ("bmp", BMP),
    ] {
        let img = image::ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .map_err(|e| e.to_string())?
            .decode()
            .map_err(|e| format!("{name}: {e}"))?;
        sizes.push(format!("{name} {}x{}", img.width(), img.height()));
    }
    Ok(sizes.join(", "))
}

fn render_image() -> Result<String, String> {
    let img = image::load_from_memory(PNG).map_err(|e| e.to_string())?;
    let mut picker = Picker::halfblocks();
    let mut out = Vec::new();
    // Halfblocks, sixel (icy_sixel), kitty and iTerm2 encoders are all linked in.
    for protocol in [
        ProtocolType::Halfblocks,
        ProtocolType::Sixel,
        ProtocolType::Kitty,
        ProtocolType::Iterm2,
    ] {
        picker.set_protocol_type(protocol);
        let proto = picker
            .new_protocol(img.clone(), Size::new(40, 12), Resize::Fit(None))
            .map_err(|e| format!("{protocol:?}: {e}"))?;
        let area = Rect::new(0, 0, 40, 12);
        let mut buf = Buffer::empty(area);
        Image::new(&proto).render(area, &mut buf);
        out.push(format!("{protocol:?}"));
    }
    Ok(out.join("/"))
}

fn pdf() -> Result<String, String> {
    let pages = pdf_extract::extract_text_from_mem_by_pages(PDF).map_err(|e| e.to_string())?;
    let chars: usize = pages.iter().map(String::len).sum();
    Ok(format!("{} pages, {chars} bytes of text", pages.len()))
}

fn clipboard() -> String {
    match arboard::Clipboard::new() {
        // Read (never write) the clipboard, so the OS clipboard calls are linked. Only sizes are printed, never the content.
        Ok(mut clipboard) => {
            let text = clipboard.get_text().map_or_else(
                |e| format!("no text ({e})"),
                |t| format!("{} chars", t.chars().count()),
            );
            let image = clipboard.get_image().map_or_else(
                |e| format!("no image ({e})"),
                |i| format!("image {}x{}", i.width, i.height),
            );
            format!("clipboard read: {text}, {image}")
        }
        Err(e) => format!("no clipboard (expected without a display): {e}"),
    }
}
