use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use clifexp_platform::vfs::{VPath, VfsRegistry, VirtualFs};
use clifexp_render::classify::{MAX_TEXT_BYTES, OpenTarget, classify_by_extension};
use clifexp_render::doc::{DocKind, StyledDoc};
use clifexp_render::text;
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};
use crate::state::ViewMode;

pub const PDF_PENDING_MESSAGE: &str = "PDF documents are not rendered yet.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedDoc {
    pub doc: StyledDoc,
    pub source: Arc<[u8]>,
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
        } = effect
        else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let result = render_doc(&self.vfs, path, *width, *mode, snapshot.as_ref(), cancel);
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::DocRendered {
            host: *host,
            req: *req,
            result,
        });
        true
    }
}

pub fn render_doc(
    registry: &VfsRegistry,
    vpath: &VPath,
    width: usize,
    mode: ViewMode,
    snapshot: Option<&Arc<[u8]>>,
    cancel: &CancelToken,
) -> Result<RenderedDoc, String> {
    let source = match snapshot {
        Some(bytes) => Arc::clone(bytes),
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
    let doc = render_bytes(&vpath.path, &source, width, mode);
    Ok(RenderedDoc { doc, source })
}

pub fn read_source(vfs: &dyn VirtualFs, path: &Path) -> Result<Arc<[u8]>, String> {
    if matches!(classify_by_extension(path), Some(OpenTarget::Pdf)) {
        return Ok(Arc::from(Vec::new()));
    }
    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let mut buf = Vec::new();
    reader
        .take(MAX_TEXT_BYTES)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    Ok(Arc::from(buf))
}

#[must_use]
pub fn render_bytes(path: &Path, bytes: &[u8], width: usize, _mode: ViewMode) -> StyledDoc {
    let mut doc = if matches!(classify_by_extension(path), Some(OpenTarget::Pdf)) {
        let mut doc = StyledDoc::message(PDF_PENDING_MESSAGE);
        doc.meta.kind = DocKind::Pdf;
        doc.meta.wrap_width = width;
        doc
    } else {
        text::render(&String::from_utf8_lossy(bytes), width)
    };
    doc.meta.title = path.file_name().map(|name| name.to_string_lossy().into_owned());
    doc
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use clifexp_platform::vfs::{LocalFs, MemFs, WriteOpts};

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

    fn render(vfs: &dyn VirtualFs, path: &str, width: usize) -> Result<StyledDoc, String> {
        let source = read_source(vfs, Path::new(path))?;
        Ok(render_bytes(Path::new(path), &source, width, ViewMode::Formatted))
    }

    #[test]
    fn text_files_render_wrapped_with_the_file_name_as_title() {
        let mem = mem_with("/notes.md", b"# Title\n\n0123456789");
        let doc = render(&mem, "/notes.md", 5).expect("render");
        assert_eq!(doc.plain_text(), "# Tit\nle\n\n01234\n56789");
        assert_eq!(doc.meta.title.as_deref(), Some("notes.md"));
        assert_eq!(doc.meta.source_lines, 3);
    }

    #[test]
    fn invalid_utf8_is_replaced_instead_of_failing() {
        let mem = mem_with("/data.txt", b"ok \xff end");
        let doc = render(&mem, "/data.txt", 0).expect("render");
        assert_eq!(doc.plain_text(), "ok \u{fffd} end");
    }

    #[test]
    fn pdf_renders_a_pending_message_without_reading_the_file() {
        let doc = render(&LocalFs, "/nonexistent/report.pdf", 40).expect("render");
        assert_eq!(doc.meta.kind, DocKind::Pdf);
        assert_eq!(doc.plain_text(), PDF_PENDING_MESSAGE);
    }

    #[test]
    fn missing_file_is_an_error_naming_the_path() {
        let err = render(&LocalFs, "/nonexistent/a.txt", 40).expect_err("missing");
        assert!(err.starts_with("/nonexistent/a.txt"));
    }

    #[test]
    fn a_snapshot_is_rendered_instead_of_reading_the_file_again() {
        let registry = VfsRegistry::with_local();
        let snapshot: Arc<[u8]> = Arc::from(b"kept".to_vec());
        let rendered = render_doc(
            &registry,
            &VPath::local("/nonexistent/a.txt"),
            40,
            ViewMode::Formatted,
            Some(&snapshot),
            &CancelToken::new(),
        )
        .expect("render");
        assert_eq!(rendered.doc.plain_text(), "kept");
        assert!(Arc::ptr_eq(&rendered.source, &snapshot));
    }

    #[test]
    fn cancelled_render_reports_cancelled() {
        let cancel = CancelToken::new();
        cancel.cancel();
        let snapshot: Arc<[u8]> = Arc::from(b"x".to_vec());
        let result = render_doc(
            &VfsRegistry::with_local(),
            &VPath::local("/a.txt"),
            40,
            ViewMode::Formatted,
            Some(&snapshot),
            &cancel,
        );
        assert_eq!(result, Err("cancelled".to_owned()));
    }
}
