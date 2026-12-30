use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use std::sync::Mutex;

pub const PORTAL_MISSING_HINT: &str = "needs xdg-desktop-portal";

pub trait OpenWithBackend: Send + Sync + 'static {
    fn availability(&self) -> Result<(), &'static str>;
    fn open_with(&self, path: &Path) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct SystemOpenWith;

impl SystemOpenWith {
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use std::collections::HashMap;
    use std::fs::File;
    use std::os::fd::AsFd as _;
    use std::path::Path;

    use zbus::blocking::Connection;
    use zbus::zvariant::{Fd, Value};

    use super::PORTAL_MISSING_HINT;

    const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const OPEN_URI_IFACE: &str = "org.freedesktop.portal.OpenURI";
    const PROPERTIES_IFACE: &str = "org.freedesktop.DBus.Properties";

    pub fn availability() -> Result<(), &'static str> {
        let conn = Connection::session().map_err(|_| PORTAL_MISSING_HINT)?;
        conn.call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(PROPERTIES_IFACE),
            "Get",
            &(OPEN_URI_IFACE, "version"),
        )
        .map(|_| ())
        .map_err(|_| PORTAL_MISSING_HINT)
    }

    pub fn open_with(path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|err| format!("open with: {err}"))?;
        let conn = Connection::session().map_err(|err| format!("open with: {err}"))?;
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("ask", Value::from(true));
        conn.call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(OPEN_URI_IFACE),
            "OpenFile",
            &("", Fd::from(file.as_fd()), options),
        )
        .map(|_| ())
        .map_err(|err| format!("open with: {err}"))
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
mod platform {
    use std::path::Path;

    pub fn availability() -> Result<(), &'static str> {
        Err("not yet available on this OS")
    }

    pub fn open_with(_path: &Path) -> Result<(), String> {
        Err("open with: not yet available on this OS".to_owned())
    }
}

impl OpenWithBackend for SystemOpenWith {
    fn availability(&self) -> Result<(), &'static str> {
        platform::availability()
    }

    fn open_with(&self, path: &Path) -> Result<(), String> {
        platform::open_with(path)
    }
}

#[cfg(test)]
pub struct FakeOpenWith {
    available: Result<(), &'static str>,
    fail_with: Option<String>,
    calls: Mutex<Vec<PathBuf>>,
}

#[cfg(test)]
impl FakeOpenWith {
    #[must_use]
    pub fn ok() -> Self {
        Self {
            available: Ok(()),
            fail_with: None,
            calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn unavailable(reason: &'static str) -> Self {
        Self {
            available: Err(reason),
            fail_with: Some(format!("open with: {reason}")),
            calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn calls(&self) -> Vec<PathBuf> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
impl OpenWithBackend for FakeOpenWith {
    fn availability(&self) -> Result<(), &'static str> {
        self.available
    }

    fn open_with(&self, path: &Path) -> Result<(), String> {
        self.calls
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push(path.to_path_buf());
        if let Some(err) = &self.fail_with {
            return Err(err.clone());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fake_open_with_records_calls_and_availability() {
        let fake = FakeOpenWith::ok();
        assert_eq!(fake.availability(), Ok(()));
        fake.open_with(Path::new("/tmp/readme.md")).expect("open");
        assert_eq!(fake.calls(), vec![PathBuf::from("/tmp/readme.md")]);

        let missing = FakeOpenWith::unavailable(PORTAL_MISSING_HINT);
        assert_eq!(missing.availability(), Err(PORTAL_MISSING_HINT));
        assert!(missing.open_with(Path::new("/tmp/readme.md")).is_err());
    }
}
