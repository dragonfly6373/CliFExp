use std::io::Read;
use std::path::Path;
use std::sync::Arc;

use clifexp_platform::vfs::{VPath, VfsRegistry, VirtualFs};
use clifexp_render::classify::{MAX_TEXT_BYTES, OpenTarget, classify_by_extension};
use clifexp_render::doc::{DocKind, StyledDoc};
use clifexp_render::text;
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub const PDF_PENDING_MESSAGE: &str = "PDF documents are not rendered yet.";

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
            tab_id,
            req,
            path,
            width,
            ..
        } = effect
        else {
            return false;
        };
        if cancel.is_cancelled() {
            return true;
        }
        let result = render_doc(&self.vfs, path, *width, cancel);
        if cancel.is_cancelled() {
            return true;
        }
        let _ = tx.send(AppEvent::DocRendered {
            tab_id: *tab_id,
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
    cancel: &CancelToken,
) -> Result<StyledDoc, String> {
    let vfs = registry
        .resolve(vpath)
        .map_err(|err| format!("{}: {err}", vpath.path.display()))?;
    render_doc_with_vfs(vfs.as_ref(), &vpath.path, width, cancel)
}

pub fn render_doc_with_vfs(
    vfs: &dyn VirtualFs,
    path: &Path,
    width: usize,
    cancel: &CancelToken,
) -> Result<StyledDoc, String> {
    if matches!(classify_by_extension(path), Some(OpenTarget::Pdf)) {
        let mut doc = StyledDoc::message(PDF_PENDING_MESSAGE);
        doc.meta.kind = DocKind::Pdf;
        doc.meta.wrap_width = width;
        return Ok(doc);
    }
    let reader = vfs
        .open_read(path)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    let mut buf = Vec::new();
    reader
        .take(MAX_TEXT_BYTES)
        .read_to_end(&mut buf)
        .map_err(|err| format!("{}: {err}", path.display()))?;
    if cancel.is_cancelled() {
        return Err("cancelled".to_owned());
    }
    let body = String::from_utf8_lossy(&buf);
    let mut doc = text::render(&body, width);
    doc.meta.title = path.file_name().map(|name| name.to_string_lossy().into_owned());
    Ok(doc)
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

    #[test]
    fn text_files_render_wrapped_with_the_file_name_as_title() {
        let mem = mem_with("/notes.md", b"# Title\n\n0123456789");
        let doc = render_doc_with_vfs(&mem, Path::new("/notes.md"), 5, &CancelToken::new()).expect("render");
        assert_eq!(doc.plain_text(), "# Tit\nle\n\n01234\n56789");
        assert_eq!(doc.meta.title.as_deref(), Some("notes.md"));
        assert_eq!(doc.meta.source_lines, 3);
    }

    #[test]
    fn invalid_utf8_is_replaced_instead_of_failing() {
        let mem = mem_with("/data.txt", b"ok \xff end");
        let doc = render_doc_with_vfs(&mem, Path::new("/data.txt"), 0, &CancelToken::new()).expect("render");
        assert_eq!(doc.plain_text(), "ok \u{fffd} end");
    }

    #[test]
    fn pdf_renders_a_pending_message_without_reading_the_file() {
        let doc = render_doc_with_vfs(
            &LocalFs,
            Path::new("/nonexistent/report.pdf"),
            40,
            &CancelToken::new(),
        )
        .expect("render");
        assert_eq!(doc.meta.kind, DocKind::Pdf);
        assert_eq!(doc.plain_text(), PDF_PENDING_MESSAGE);
    }

    #[test]
    fn missing_file_is_an_error_naming_the_path() {
        let err = render_doc_with_vfs(&LocalFs, Path::new("/nonexistent/a.txt"), 40, &CancelToken::new())
            .expect_err("missing");
        assert!(err.starts_with("/nonexistent/a.txt"));
    }

    #[test]
    fn cancelled_render_reports_cancelled() {
        let mem = mem_with("/a.txt", b"x");
        let cancel = CancelToken::new();
        cancel.cancel();
        assert_eq!(
            render_doc_with_vfs(&mem, Path::new("/a.txt"), 40, &cancel),
            Err("cancelled".to_owned())
        );
    }
}
