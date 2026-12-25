use std::io::Write as _;
use std::sync::Arc;

use clifexp_platform::vfs::{VPath, VfsRegistry, WriteOpts};
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub struct ExportTextHandler {
    vfs: Arc<VfsRegistry>,
}

impl ExportTextHandler {
    #[must_use]
    pub const fn new(vfs: Arc<VfsRegistry>) -> Self {
        Self { vfs }
    }
}

pub enum ExportOutcome {
    Written,
    Exists,
}

pub fn export_text(
    registry: &VfsRegistry,
    path: &VPath,
    text: &str,
    overwrite: bool,
) -> Result<ExportOutcome, String> {
    let fail = |err: std::io::Error| format!("{}: {err}", path.path.display());
    let vfs = registry.resolve(path).map_err(fail)?;
    if !overwrite && vfs.metadata(&path.path).is_ok() {
        return Ok(ExportOutcome::Exists);
    }
    let mut writer = vfs.create_write(&path.path, WriteOpts::default()).map_err(fail)?;
    writer.write_all(text.as_bytes()).map_err(fail)?;
    if !text.is_empty() && !text.ends_with('\n') {
        writer.write_all(b"\n").map_err(fail)?;
    }
    writer.flush().map_err(fail)?;
    Ok(ExportOutcome::Written)
}

impl EffectHandler<Effect, AppEvent> for ExportTextHandler {
    fn handle(&self, effect: &Effect, _cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::ExportText {
            path,
            text,
            overwrite,
        } = effect
        else {
            return false;
        };
        let event = match export_text(&self.vfs, path, text, *overwrite) {
            Ok(ExportOutcome::Written) => AppEvent::Exported {
                path: path.clone(),
                result: Ok(()),
            },
            Ok(ExportOutcome::Exists) => AppEvent::ExportExists {
                path: path.clone(),
                text: Arc::clone(text),
            },
            Err(message) => AppEvent::Exported {
                path: path.clone(),
                result: Err(message),
            },
        };
        let _ = tx.send(event);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_writes_new_files_and_reports_existing_ones_until_overwrite() {
        let dir = tempfile::tempdir().expect("tempdir");
        let registry = VfsRegistry::with_local();
        let file = dir.path().join("out.txt");
        let path = VPath::local(&file);
        assert!(matches!(
            export_text(&registry, &path, "one", false),
            Ok(ExportOutcome::Written)
        ));
        assert!(matches!(
            export_text(&registry, &path, "two", false),
            Ok(ExportOutcome::Exists)
        ));
        assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), Some("one\n"));
        assert!(matches!(
            export_text(&registry, &path, "two", true),
            Ok(ExportOutcome::Written)
        ));
        assert_eq!(std::fs::read_to_string(&file).ok().as_deref(), Some("two\n"));
        let missing = VPath::local(dir.path().join("no/such/out.txt"));
        assert!(export_text(&registry, &missing, "x", false).is_err());
    }
}
