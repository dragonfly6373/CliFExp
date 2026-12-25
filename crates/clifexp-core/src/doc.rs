use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clifexp_platform::vfs::{VPath, VfsRegistry, VirtualFs};
use clifexp_render::classify::{MAX_TEXT_BYTES, OpenTarget, classify_by_extension};
use clifexp_render::code::{CodeRender, CodeStyle, HighlightPatch};
use clifexp_render::doc::StyledDoc;
use clifexp_render::pdf::{PageText, PdfBackend, PdfExtract};
use clifexp_render::{html, markdown, pdf};
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};
use crate::state::{DocHint, ViewMode};

pub const PDF_TIMEOUT: Duration = Duration::from_secs(15);
pub const PDF_PARTIAL_EVERY: Duration = Duration::from_millis(400);
pub const MAX_PDF_BYTES: u64 = 256 * 1024 * 1024;
pub const PDF_SNAPSHOT: &str = "clifexp-pdf-text\n";
pub const PDF_NO_PAGES: &str = "the PDF has no pages";
pub const FIRST_LINES: usize = 120;
pub const CHUNK_LINES: usize = 500;
pub const WINDOW_LINES: usize = 200;
pub const WINDOW_LEAD: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RenderedDoc {
    pub doc: StyledDoc,
    pub source: Arc<[u8]>,
    pub truncated: bool,
    pub notice: Option<String>,
    pub partial: bool,
}

#[must_use]
pub fn extracting_notice(done: usize, total: usize) -> String {
    format!("Extracting text: page {done} of {total}…")
}

#[must_use]
pub fn timeout_notice(done: usize, total: usize) -> String {
    format!(
        "Text extraction stopped after {} s: showing pages 1–{done} of {total}",
        PDF_TIMEOUT.as_secs()
    )
}

#[must_use]
pub fn is_pdf_snapshot(bytes: &[u8]) -> bool {
    bytes.starts_with(PDF_SNAPSHOT.as_bytes())
}

fn pdf_snapshot(pages: &[PageText]) -> Arc<[u8]> {
    let mut text = PDF_SNAPSHOT.to_owned();
    text.push_str(&PageText::encode(pages));
    Arc::from(text.into_bytes())
}

fn pdf_doc(pages: &[PageText], width: usize, title: Option<&String>) -> StyledDoc {
    let mut doc = pdf::layout(pages, width);
    doc.meta.title = title.cloned();
    doc
}

pub struct PdfRequest<'a> {
    pub width: usize,
    pub title: Option<String>,
    pub timeout: Duration,
    pub backend: &'a dyn PdfBackend,
}

pub fn stream_pdf(
    bytes: &[u8],
    request: &PdfRequest<'_>,
    cancel: &CancelToken,
    mut send: impl FnMut(Result<RenderedDoc, String>) -> bool,
) {
    let started = Instant::now();
    let mut reader = match request.backend.open(bytes) {
        Ok(reader) => reader,
        Err(message) => {
            let _ = send(Err(message));
            return;
        }
    };
    let total = reader.count();
    if total == 0 {
        let _ = send(Err(PDF_NO_PAGES.to_owned()));
        return;
    }
    let mut pages = Vec::with_capacity(total);
    let mut sent = started;
    let mut timed_out = false;
    for index in 0..total {
        if cancel.is_cancelled() {
            return;
        }
        if index > 0 && started.elapsed() >= request.timeout {
            timed_out = true;
            break;
        }
        pages.push(match reader.page_text(index) {
            Ok(text) => PageText::Text(text),
            Err(reason) => PageText::Failed(reason),
        });
        let more = index + 1 < total;
        if more && (index == 0 || sent.elapsed() >= PDF_PARTIAL_EVERY) {
            sent = Instant::now();
            let partial = RenderedDoc {
                doc: pdf_doc(&pages, request.width, request.title.as_ref()),
                notice: Some(extracting_notice(pages.len(), total)),
                partial: true,
                ..RenderedDoc::default()
            };
            if !send(Ok(partial)) {
                return;
            }
        }
    }
    if let Some(PageText::Failed(reason)) = pages.first()
        && pages.iter().all(|page| matches!(page, PageText::Failed(_)))
    {
        let _ = send(Err(format!("text could not be extracted: {reason}")));
        return;
    }
    let _ = send(Ok(RenderedDoc {
        doc: pdf_doc(&pages, request.width, request.title.as_ref()),
        source: pdf_snapshot(&pages),
        notice: timed_out.then(|| timeout_notice(pages.len(), total)),
        ..RenderedDoc::default()
    }));
}

pub struct DocJob {
    pub rendered: RenderedDoc,
    pub code: Option<CodeRender>,
    pub window: Option<usize>,
}

pub struct RenderDocHandler {
    vfs: Arc<VfsRegistry>,
}

impl RenderDocHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

impl EffectHandler<Effect, AppEvent> for RenderDocHandler {
    fn handle(&self, effect: &Effect, cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::RenderDoc {
            host,
            req,
            path,
            width,
            mode,
            snapshot,
            theme,
            hint,
        } = effect
        else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let request = RenderRequest {
            width: *width,
            mode: *mode,
            snapshot: snapshot.as_ref(),
            theme,
            anchor: hint.get(),
        };
        if is_pdf(&path.path) && !snapshot.as_ref().is_some_and(|bytes| is_pdf_snapshot(bytes)) {
            let title = path
                .path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned());
            let bytes = match read_pdf(&self.vfs, path) {
                Ok(bytes) => bytes,
                Err(message) => {
                    let _ = tx.send(AppEvent::DocRendered {
                        host: *host,
                        req: *req,
                        result: Err(message),
                    });
                    return true;
                }
            };
            let pdf_request = PdfRequest {
                width: *width,
                title,
                timeout: PDF_TIMEOUT,
                backend: &PdfExtract,
            };
            let name = path.path.display().to_string();
            stream_pdf(&bytes, &pdf_request, cancel, |result| {
                tx.send(AppEvent::DocRendered {
                    host: *host,
                    req: *req,
                    result: result.map_err(|message| format!("{name}: {message}")),
                })
                .is_ok()
            });
            return true;
        }
        let job = start_render(&self.vfs, path, &request, cancel);
        if cancel.is_cancelled() {
            return true;
        }
        let (result, code, window) = match job {
            Ok(job) => (Ok(job.rendered), job.code, job.window),
            Err(message) => (Err(message), None, None),
        };
        if tx
            .send(AppEvent::DocRendered {
                host: *host,
                req: *req,
                result,
            })
            .is_err()
        {
            return true;
        }
        if let Some(mut code) = code {
            stream_highlights(&mut code, hint, window, cancel, |patch| {
                tx.send(AppEvent::DocHighlighted {
                    host: *host,
                    req: *req,
                    patch,
                })
                .is_ok()
            });
        }
        true
    }
}

pub struct RenderRequest<'a> {
    pub width: usize,
    pub mode: ViewMode,
    pub snapshot: Option<&'a Arc<[u8]>>,
    pub theme: &'a str,
    pub anchor: usize,
}

pub fn start_render(
    registry: &VfsRegistry,
    vpath: &VPath,
    request: &RenderRequest<'_>,
    cancel: &CancelToken,
) -> Result<DocJob, String> {
    let (source, truncated) = match request.snapshot {
        Some(bytes) => (Arc::clone(bytes), false),
        None => {
            let vfs = registry
                .resolve(vpath)
                .map_err(|err| format!("{}: {err}", vpath.path.display()))?;
            read_source(vfs.as_ref(), &vpath.path)?
        }
    };
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }
    let path = &vpath.path;
    let title = path.file_name().map(|name| name.to_string_lossy().into_owned());
    if is_pdf(path) && !is_pdf_snapshot(&source) {
        let pdf_request = PdfRequest {
            width: request.width,
            title,
            timeout: PDF_TIMEOUT,
            backend: &PdfExtract,
        };
        let mut last = Err("cancelled".to_owned());
        stream_pdf(&source, &pdf_request, cancel, |result| {
            if !matches!(&result, Ok(rendered) if rendered.partial) {
                last = result;
            }
            true
        });
        return last.map(|rendered| DocJob {
            rendered,
            code: None,
            window: None,
        });
    }
    if is_pdf(path) {
        let text = String::from_utf8_lossy(&source);
        let pages = PageText::decode(text.strip_prefix(PDF_SNAPSHOT).unwrap_or_default());
        let doc = pdf_doc(&pages, request.width, title.as_ref());
        return Ok(DocJob {
            rendered: RenderedDoc {
                doc,
                source,
                truncated,
                ..RenderedDoc::default()
            },
            code: None,
            window: None,
        });
    }
    let text = String::from_utf8_lossy(&source).into_owned();
    let target = classify_by_extension(path);
    let formatted = match (request.mode, &target) {
        (ViewMode::Formatted, Some(OpenTarget::Markdown)) => {
            Some(markdown::render as fn(&str, usize, CodeStyle) -> StyledDoc)
        }
        (ViewMode::Formatted, Some(OpenTarget::Html)) => {
            Some(html::render as fn(&str, usize, CodeStyle) -> StyledDoc)
        }
        _ => None,
    };
    if let Some(render) = formatted {
        let mut doc = render(&text, request.width, CodeStyle::named(request.theme));
        doc.meta.title = title;
        return Ok(DocJob {
            rendered: RenderedDoc {
                doc,
                source,
                truncated,
                ..RenderedDoc::default()
            },
            code: None,
            window: None,
        });
    }
    let outline = match &target {
        Some(OpenTarget::Markdown) => markdown::source_outline(&text),
        Some(OpenTarget::Html) => html::source_outline(&text),
        _ => Vec::new(),
    };
    let mut code = CodeRender::new(path, text, request.width, CodeStyle::named(request.theme));
    let mut doc = code.plain_doc();
    doc.meta.title = title;
    doc.outline = outline
        .into_iter()
        .map(|mut item| {
            item.line = doc.display_line(item.line);
            item
        })
        .collect();
    let (first, window) = first_patch(&mut code, request.anchor);
    if let Some(patch) = first {
        let _ = patch.apply(&mut doc);
    }
    Ok(DocJob {
        rendered: RenderedDoc {
            doc,
            source,
            truncated,
            ..RenderedDoc::default()
        },
        code: (!code.is_done()).then_some(code),
        window,
    })
}

fn first_patch(code: &mut CodeRender, anchor: usize) -> (Option<HighlightPatch>, Option<usize>) {
    if anchor < FIRST_LINES {
        (code.advance(FIRST_LINES), None)
    } else {
        (
            code.window(anchor.saturating_sub(WINDOW_LEAD), WINDOW_LINES),
            Some(anchor),
        )
    }
}

pub fn stream_highlights(
    code: &mut CodeRender,
    hint: &DocHint,
    mut window: Option<usize>,
    cancel: &CancelToken,
    mut send: impl FnMut(HighlightPatch) -> bool,
) {
    while !code.is_done() && !cancel.is_cancelled() {
        let wanted = hint.get();
        let patch = if window != Some(wanted) && wanted >= code.frontier() + CHUNK_LINES {
            window = Some(wanted);
            code.window(wanted.saturating_sub(WINDOW_LEAD), WINDOW_LINES)
        } else {
            code.advance(CHUNK_LINES)
        };
        if let Some(patch) = patch
            && !send(patch)
        {
            return;
        }
    }
}

#[must_use]
pub fn is_pdf(path: &Path) -> bool {
    matches!(classify_by_extension(path), Some(OpenTarget::Pdf))
}

fn read_pdf(registry: &VfsRegistry, vpath: &VPath) -> Result<Vec<u8>, String> {
    let path = &vpath.path;
    let vfs = registry
        .resolve(vpath)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    read_pdf_bytes(vfs.as_ref(), path)
}

pub fn read_pdf_bytes(vfs: &dyn VirtualFs, path: &Path) -> Result<Vec<u8>, String> {
    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let mut buf = Vec::new();
    reader
        .take(MAX_PDF_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    if buf.len() as u64 > MAX_PDF_BYTES {
        return Err(format!(
            "{}: PDF is larger than {} MB",
            path.display(),
            MAX_PDF_BYTES / 1024 / 1024
        ));
    }
    Ok(buf)
}

pub fn read_source(vfs: &dyn VirtualFs, path: &Path) -> Result<(Arc<[u8]>, bool), String> {
    if is_pdf(path) {
        return read_pdf_bytes(vfs, path).map(|bytes| (Arc::from(bytes), false));
    }
    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let mut buf = Vec::new();
    reader
        .take(MAX_TEXT_BYTES + 1)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let truncated = buf.len() as u64 > MAX_TEXT_BYTES;
    if truncated {
        buf.truncate(usize::try_from(MAX_TEXT_BYTES).unwrap_or(usize::MAX));
    }
    Ok((Arc::from(buf), truncated))
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use clifexp_platform::vfs::{LocalFs, MemFs, WriteOpts};
    use clifexp_render::code::TERMINAL_THEME;

    use clifexp_render::doc::DocKind;

    use super::*;

    fn mem_with(path: &str, body: &[u8]) -> MemFs {
        let mem = MemFs::new();
        let mut writer = mem
            .create_write(Path::new(path), WriteOpts::default())
            .expect("create");
        writer.write_all(body).expect("write");
        drop(writer);
        mem
    }

    fn request(snapshot: Option<&Arc<[u8]>>, width: usize, anchor: usize) -> RenderRequest<'_> {
        RenderRequest {
            width,
            mode: ViewMode::Formatted,
            snapshot,
            theme: TERMINAL_THEME,
            anchor,
        }
    }

    fn render_all(path: &str, bytes: &[u8], width: usize) -> StyledDoc {
        let snapshot: Arc<[u8]> = Arc::from(bytes.to_vec());
        let mut job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local(path),
            &request(Some(&snapshot), width, 0),
            &CancelToken::new(),
        )
        .expect("render");
        if let Some(mut code) = job.code.take() {
            while let Some(patch) = code.advance(usize::MAX) {
                assert!(patch.apply(&mut job.rendered.doc));
            }
        }
        job.rendered.doc
    }

    fn render(vfs: &dyn VirtualFs, path: &str, width: usize) -> Result<StyledDoc, String> {
        let (source, _) = read_source(vfs, Path::new(path))?;
        Ok(render_all(path, &source, width))
    }

    fn rust_lines(count: usize) -> String {
        (0..count).map(|n| format!("let v{n} = {n};\n")).collect()
    }

    fn colored(doc: &StyledDoc, source: usize) -> bool {
        let line = &doc.lines[doc.display_line(source)];
        line.spans.iter().any(|span| span.style.fg.is_some())
    }

    #[test]
    fn text_files_render_with_line_numbers_wrapped_and_the_file_name_as_title() {
        let mem = mem_with("/notes.txt", b"alpha\n\n0123456789");
        let doc = render(&mem, "/notes.txt", 6).expect("render");
        assert_eq!(
            doc.plain_text(),
            "1 alph\n\u{21aa} a\n2 \n3 0123\n\u{21aa} 4567\n\u{21aa} 89"
        );
        assert_eq!(doc.meta.title.as_deref(), Some("notes.txt"));
        assert_eq!(doc.meta.source_lines, 3);
        assert_eq!(doc.meta.gutter, 2);
    }

    #[test]
    fn markdown_renders_formatted_with_an_outline_and_as_numbered_source_in_source_mode() {
        let snapshot: Arc<[u8]> = Arc::from(b"# Title\n\nSome *text*.\n".to_vec());
        let path = VPath::local("/notes.md");
        let formatted = start_render(
            &VfsRegistry::with_local(),
            &path,
            &request(Some(&snapshot), 40, 0),
            &CancelToken::new(),
        )
        .expect("render");
        assert!(formatted.code.is_none());
        let doc = formatted.rendered.doc;
        assert_eq!(doc.meta.kind, DocKind::Markdown);
        assert_eq!(doc.meta.title.as_deref(), Some("notes.md"));
        assert_eq!(doc.plain_text(), "Title\n\nSome text.");
        assert_eq!(doc.outline.len(), 1);
        let source = start_render(
            &VfsRegistry::with_local(),
            &path,
            &RenderRequest {
                mode: ViewMode::Source,
                ..request(Some(&snapshot), 40, 0)
            },
            &CancelToken::new(),
        )
        .expect("render");
        assert!(source.rendered.doc.plain_text().starts_with("1 # Title"));
        assert_eq!(source.rendered.doc.outline.len(), 1);
        assert_eq!(source.rendered.doc.outline[0].line, 0);
    }

    #[test]
    fn html_renders_formatted_with_an_outline() {
        let doc = render_all(
            "/page.html",
            b"<h1>Top</h1><p>Body <b>text</b></p><script>x()</script>",
            40,
        );
        assert_eq!(doc.meta.kind, DocKind::Html);
        assert_eq!(doc.plain_text(), "Top\n\nBody text");
        assert_eq!(doc.outline.len(), 1);
        assert_eq!(doc.meta.title.as_deref(), Some("page.html"));
    }

    #[test]
    fn invalid_utf8_is_replaced_instead_of_failing() {
        let mem = mem_with("/data.txt", b"ok \xff end");
        let doc = render(&mem, "/data.txt", 0).expect("render");
        assert_eq!(doc.plain_text(), "1 ok \u{fffd} end");
    }

    struct SlowPages {
        texts: Vec<Result<String, String>>,
        delay: Duration,
    }

    impl pdf::PdfPages for SlowPages {
        fn count(&self) -> usize {
            self.texts.len()
        }

        fn page_text(&mut self, index: usize) -> Result<String, String> {
            std::thread::sleep(self.delay);
            self.texts[index].clone()
        }
    }

    struct FakePdf {
        texts: Vec<Result<String, String>>,
        delay: Duration,
    }

    impl PdfBackend for FakePdf {
        fn open(&self, bytes: &[u8]) -> Result<Box<dyn pdf::PdfPages>, String> {
            if bytes == b"locked" {
                return Err(pdf::ENCRYPTED.to_owned());
            }
            Ok(Box::new(SlowPages {
                texts: self.texts.clone(),
                delay: self.delay,
            }))
        }
    }

    fn stream_fake(fake: &FakePdf, bytes: &[u8], timeout: Duration) -> Vec<Result<RenderedDoc, String>> {
        let request = PdfRequest {
            width: 40,
            title: Some("fake.pdf".to_owned()),
            timeout,
            backend: fake,
        };
        let mut sent = Vec::new();
        stream_pdf(bytes, &request, &CancelToken::new(), |result| {
            sent.push(result);
            true
        });
        sent
    }

    fn pages(count: usize) -> Vec<Result<String, String>> {
        (1..=count).map(|n| Ok(format!("Text of page {n}."))).collect()
    }

    #[test]
    fn pdf_pages_stream_as_partial_results_then_a_final_one() {
        let fake = FakePdf {
            texts: pages(3),
            delay: Duration::ZERO,
        };
        let sent = stream_fake(&fake, b"pdf", PDF_TIMEOUT);
        assert_eq!(sent.len(), 2);
        let first = sent[0].as_ref().expect("partial");
        assert!(first.partial);
        assert_eq!(first.doc.pages.len(), 1);
        assert_eq!(first.notice.as_deref(), Some("Extracting text: page 1 of 3…"));
        let last = sent[1].as_ref().expect("final");
        assert!(!last.partial);
        assert_eq!(last.notice, None);
        assert_eq!(last.doc.pages.len(), 3);
        assert_eq!(last.doc.meta.title.as_deref(), Some("fake.pdf"));
        assert!(is_pdf_snapshot(&last.source));
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/x/fake.pdf"),
            &request(Some(&last.source), 20, 0),
            &CancelToken::new(),
        )
        .expect("re-layout");
        assert_eq!(job.rendered.doc.pages.len(), 3);
        assert_eq!(job.rendered.doc.meta.wrap_width, 20);
    }

    #[test]
    fn pdf_extraction_stops_at_the_timeout_with_the_pages_so_far() {
        let fake = FakePdf {
            texts: pages(50),
            delay: Duration::from_millis(5),
        };
        let sent = stream_fake(&fake, b"pdf", Duration::from_millis(30));
        let last = sent.last().and_then(|r| r.as_ref().ok()).expect("final");
        assert!(!last.partial);
        let done = last.doc.pages.len();
        assert!((1..50).contains(&done), "{done} pages");
        assert_eq!(last.notice, Some(timeout_notice(done, 50)));
    }

    #[test]
    fn pdf_open_errors_and_all_failed_pages_are_errors_and_one_failed_page_is_not() {
        let fake = FakePdf {
            texts: vec![Err("bad font".to_owned()), Err("bad font".to_owned())],
            delay: Duration::ZERO,
        };
        let sent = stream_fake(&fake, b"locked", PDF_TIMEOUT);
        assert_eq!(sent, vec![Err(pdf::ENCRYPTED.to_owned())]);
        let sent = stream_fake(&fake, b"pdf", PDF_TIMEOUT);
        assert_eq!(
            sent.last(),
            Some(&Err("text could not be extracted: bad font".to_owned()))
        );
        let fake = FakePdf {
            texts: vec![Ok("Fine.".to_owned()), Err("bad font".to_owned())],
            delay: Duration::ZERO,
        };
        let sent = stream_fake(&fake, b"pdf", PDF_TIMEOUT);
        let last = sent.last().and_then(|r| r.as_ref().ok()).expect("final");
        assert!(
            last.doc
                .plain_text()
                .contains("(text could not be extracted: bad font)")
        );
        let fake = FakePdf {
            texts: Vec::new(),
            delay: Duration::ZERO,
        };
        assert_eq!(
            stream_fake(&fake, b"pdf", PDF_TIMEOUT),
            vec![Err(PDF_NO_PAGES.to_owned())]
        );
    }

    #[test]
    fn cancelling_stops_pdf_extraction_without_a_final_result() {
        let fake = FakePdf {
            texts: pages(5),
            delay: Duration::ZERO,
        };
        let cancel = CancelToken::new();
        let request = PdfRequest {
            width: 40,
            title: None,
            timeout: PDF_TIMEOUT,
            backend: &fake,
        };
        let mut sent = 0;
        stream_pdf(b"pdf", &request, &cancel, |_| {
            sent += 1;
            cancel.cancel();
            true
        });
        assert_eq!(sent, 1);
    }

    #[test]
    fn a_real_pdf_renders_through_start_render_and_a_broken_one_is_an_error() {
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../clifexp-render/tests/fixtures/pdf");
        let path = fixtures.join("text-heavy.pdf");
        let doc = render(&LocalFs, &path.to_string_lossy(), 80).expect("render");
        assert_eq!(doc.meta.kind, DocKind::Pdf);
        assert_eq!(doc.pages.len(), 2);
        assert!(doc.plain_text().contains("Field Notes on File Explorers"));
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local(fixtures.join("encrypted.pdf")),
            &request(None, 80, 0),
            &CancelToken::new(),
        );
        assert_eq!(job.err(), Some(pdf::ENCRYPTED.to_owned()));
    }

    #[test]
    fn a_missing_pdf_is_an_error_naming_the_path() {
        let err = render(&LocalFs, "/nonexistent/report.pdf", 40).expect_err("missing");
        assert!(err.starts_with("/nonexistent/report.pdf"));
    }

    #[test]
    fn missing_file_is_an_error_naming_the_path() {
        let err = render(&LocalFs, "/nonexistent/a.txt", 40).expect_err("missing");
        assert!(err.starts_with("/nonexistent/a.txt"));
    }

    #[test]
    fn a_snapshot_is_rendered_instead_of_reading_the_file_again() {
        let snapshot: Arc<[u8]> = Arc::from(b"kept".to_vec());
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/nonexistent/a.txt"),
            &request(Some(&snapshot), 40, 0),
            &CancelToken::new(),
        )
        .expect("render");
        assert_eq!(job.rendered.doc.plain_text(), "1 kept");
        assert!(Arc::ptr_eq(&job.rendered.source, &snapshot));
        assert!(!job.rendered.truncated);
    }

    #[test]
    fn cancelled_render_reports_cancelled() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let snapshot: Arc<[u8]> = Arc::from(b"x".to_vec());
        let result = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/a.txt"),
            &request(Some(&snapshot), 40, 0),
            &cancel,
        );
        assert_eq!(result.err(), Some("cancelled".to_owned()));
    }

    #[test]
    fn files_over_twenty_megabytes_are_cut_and_flagged() {
        let dir = tempfile::tempdir().expect("tempdir");
        let big = dir.path().join("huge.log");
        let exact = dir.path().join("exact.log");
        std::fs::File::create(&big)
            .and_then(|file| file.set_len(MAX_TEXT_BYTES + 10))
            .expect("sparse file");
        std::fs::File::create(&exact)
            .and_then(|file| file.set_len(MAX_TEXT_BYTES))
            .expect("sparse file");
        let (bytes, truncated) = read_source(&LocalFs, &big).expect("read");
        assert!(truncated);
        assert_eq!(bytes.len() as u64, MAX_TEXT_BYTES);
        let (_, truncated) = read_source(&LocalFs, &exact).expect("read");
        assert!(!truncated);
    }

    #[test]
    fn code_streams_patches_after_the_first_lines_and_ends_fully_highlighted() {
        let text = rust_lines(2000);
        let snapshot: Arc<[u8]> = Arc::from(text.clone().into_bytes());
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/big.rs"),
            &request(Some(&snapshot), 0, 0),
            &CancelToken::new(),
        )
        .expect("render");
        let mut doc = job.rendered.doc;
        assert!(colored(&doc, 0));
        assert!(colored(&doc, FIRST_LINES - 1));
        assert!(!colored(&doc, FIRST_LINES));
        assert_eq!(job.window, None);
        let mut code = job.code.expect("more to highlight");
        let mut patches = Vec::new();
        stream_highlights(
            &mut code,
            &DocHint::default(),
            None,
            &CancelToken::new(),
            |patch| {
                patches.push((patch.start, patch.end));
                patch.apply(&mut doc)
            },
        );
        assert_eq!(patches.first(), Some(&(FIRST_LINES, FIRST_LINES + CHUNK_LINES)));
        assert_eq!(patches.last().map(|range| range.1), Some(2000));
        assert_eq!(doc, render_all("/big.rs", text.as_bytes(), 0));
    }

    #[test]
    fn a_far_anchor_is_highlighted_first_and_a_jump_gets_a_window_before_the_pass_reaches_it() {
        let snapshot: Arc<[u8]> = Arc::from(rust_lines(5000).into_bytes());
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/big.rs"),
            &request(Some(&snapshot), 0, 3000),
            &CancelToken::new(),
        )
        .expect("render");
        assert_eq!(job.window, Some(3000));
        assert!(colored(&job.rendered.doc, 3000));
        assert!(!colored(&job.rendered.doc, 0));
        let hint = DocHint::default();
        let mut code = job.code.expect("more to highlight");
        let mut starts = Vec::new();
        stream_highlights(&mut code, &hint, job.window, &CancelToken::new(), |patch| {
            starts.push((patch.start, patch.exact));
            if starts.len() == 1 {
                hint.set(4500);
            }
            starts.len() < 3
        });
        assert_eq!(
            starts,
            [(0, true), (4500 - WINDOW_LEAD, false), (CHUNK_LINES, true)]
        );
    }

    #[test]
    fn cancelling_stops_the_stream() {
        let snapshot: Arc<[u8]> = Arc::from(rust_lines(3000).into_bytes());
        let cancel = CancelToken::new();
        let job = start_render(
            &VfsRegistry::with_local(),
            &VPath::local("/big.rs"),
            &request(Some(&snapshot), 0, 0),
            &cancel,
        )
        .expect("render");
        let mut code = job.code.expect("more to highlight");
        let mut sent = 0;
        stream_highlights(&mut code, &DocHint::default(), None, &cancel, |_| {
            sent += 1;
            cancel.cancel();
            true
        });
        assert_eq!(sent, 1);
    }
}
