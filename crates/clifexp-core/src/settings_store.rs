use clifexp_platform::config::write_settings;
use crossbeam_channel::Sender;

use crate::event::{AppEvent, CancelToken, Effect, EffectHandler};

pub struct SaveSettingsHandler;

impl EffectHandler<Effect, AppEvent> for SaveSettingsHandler {
    fn handle(&self, effect: &Effect, _cancel: &CancelToken, tx: &Sender<AppEvent>) -> bool {
        let Effect::SaveSettings { path, edits } = effect else {
            return false;
        };
        let result = write_settings(path, edits).map_err(|err| format!("{}: {err}", path.display()));
        let _ = tx.send(AppEvent::SettingsSaved {
            path: path.clone(),
            result,
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use clifexp_platform::config::{SettingEdit, SettingValue};

    use super::*;

    #[test]
    fn saving_writes_the_file_and_reports_the_path() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let path = dir.path().join("config.toml");
        let (tx, rx) = crossbeam_channel::unbounded();
        let effect = Effect::SaveSettings {
            path: path.clone(),
            edits: vec![SettingEdit::new("ui", "zoom", SettingValue::Int(130))],
        };
        assert!(SaveSettingsHandler.handle(&effect, &CancelToken::new(), &tx));
        let Ok(AppEvent::SettingsSaved { path: saved, result }) = rx.try_recv() else {
            panic!("expected SettingsSaved");
        };
        assert_eq!((saved, result), (path.clone(), Ok(())));
        assert!(
            std::fs::read_to_string(&path)
                .expect("read")
                .contains("zoom = 130")
        );
    }
}
