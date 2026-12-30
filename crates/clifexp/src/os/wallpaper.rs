use std::path::Path;
#[cfg(test)]
use std::path::PathBuf;
#[cfg(test)]
use std::sync::Mutex;
#[cfg(all(unix, not(target_os = "macos")))]
use std::sync::atomic::AtomicU8;

#[cfg(any(test, all(unix, not(target_os = "macos"))))]
use super::open_with::PORTAL_MISSING_HINT;

#[must_use]
pub fn is_supported_wallpaper(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    #[cfg(target_os = "windows")]
    {
        matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "bmp")
    }
    #[cfg(not(target_os = "windows"))]
    {
        matches!(lower.as_str(), "png" | "jpg" | "jpeg" | "bmp" | "webp")
    }
}

pub trait WallpaperBackend: Send + Sync + 'static {
    fn availability(&self) -> Result<(), &'static str>;
    fn needs_confirm(&self) -> bool;
    fn set_wallpaper(&self, path: &Path) -> Result<(), String>;
}

#[derive(Debug, Default)]
pub struct SystemWallpaper {
    #[cfg(all(unix, not(target_os = "macos")))]
    backend: AtomicU8,
}

impl SystemWallpaper {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            #[cfg(all(unix, not(target_os = "macos")))]
            backend: AtomicU8::new(0),
        }
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use std::collections::{BTreeSet, HashMap};
    use std::fs::{self, File};
    use std::os::fd::AsFd as _;
    use std::path::Path;
    use std::sync::atomic::{AtomicU8, Ordering};

    use zbus::blocking::Connection;
    use zbus::zvariant::{Fd, OwnedValue, Value};

    use super::PORTAL_MISSING_HINT;

    const PORTAL_DEST: &str = "org.freedesktop.portal.Desktop";
    const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
    const WALLPAPER_IFACE: &str = "org.freedesktop.portal.Wallpaper";
    const PROPERTIES_IFACE: &str = "org.freedesktop.DBus.Properties";

    const XFCONF_DEST: &str = "org.xfce.Xfconf";
    const XFCONF_PATH: &str = "/org/xfce/Xfconf";
    const XFCONF_IFACE: &str = "org.xfce.Xfconf";
    const XFCE_DESKTOP_CHANNEL: &str = "xfce4-desktop";
    const XFCE_BACKDROP_BASE: &str = "/backdrop";
    const XFCE_FALLBACK_IMAGE_KEY: &str = "/backdrop/screen0/monitor0/workspace0/last-image";
    const XFCE_STYLE_ZOOMED: i32 = 5;

    const BACKEND_UNKNOWN: u8 = 0;
    const BACKEND_PORTAL: u8 = 1;
    const BACKEND_XFCE: u8 = 2;

    fn portal_available(conn: &Connection) -> bool {
        conn.call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(PROPERTIES_IFACE),
            "Get",
            &(WALLPAPER_IFACE, "version"),
        )
        .is_ok()
    }

    fn xfce_available(conn: &Connection) -> bool {
        let Ok(reply) = conn.call_method(
            Some(XFCONF_DEST),
            XFCONF_PATH,
            Some(XFCONF_IFACE),
            "ListChannels",
            &(),
        ) else {
            return false;
        };
        reply
            .body()
            .deserialize::<Vec<String>>()
            .is_ok_and(|channels| channels.iter().any(|c| c == XFCE_DESKTOP_CHANNEL))
    }

    pub fn availability(slot: &AtomicU8) -> Result<(), &'static str> {
        let conn = Connection::session().map_err(|_| PORTAL_MISSING_HINT)?;
        if portal_available(&conn) {
            slot.store(BACKEND_PORTAL, Ordering::Relaxed);
            return Ok(());
        }
        if xfce_available(&conn) {
            slot.store(BACKEND_XFCE, Ordering::Relaxed);
            return Ok(());
        }
        slot.store(BACKEND_UNKNOWN, Ordering::Relaxed);
        Err(PORTAL_MISSING_HINT)
    }

    pub fn needs_confirm(slot: &AtomicU8) -> bool {
        slot.load(Ordering::Relaxed) == BACKEND_XFCE
    }

    pub fn set_wallpaper(slot: &AtomicU8, path: &Path) -> Result<(), String> {
        let conn = Connection::session().map_err(|err| format!("set background: {err}"))?;
        let mut backend = slot.load(Ordering::Relaxed);
        if backend == BACKEND_UNKNOWN {
            if portal_available(&conn) {
                backend = BACKEND_PORTAL;
            } else if xfce_available(&conn) {
                backend = BACKEND_XFCE;
            }
            slot.store(backend, Ordering::Relaxed);
        }
        match backend {
            BACKEND_PORTAL => set_via_portal(&conn, path),
            BACKEND_XFCE => set_via_xfce(&conn, path),
            _ => Err(format!("set background: {PORTAL_MISSING_HINT}")),
        }
    }

    fn set_via_portal(conn: &Connection, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|err| format!("set background: {err}"))?;
        let mut options: HashMap<&str, Value<'_>> = HashMap::new();
        options.insert("show-preview", Value::from(true));
        options.insert("set-on", Value::from("background"));
        conn.call_method(
            Some(PORTAL_DEST),
            PORTAL_PATH,
            Some(WALLPAPER_IFACE),
            "SetWallpaperFile",
            &("", Fd::from(file.as_fd()), options),
        )
        .map(|_| ())
        .map_err(|err| format!("set background: {err}"))
    }

    fn set_via_xfce(conn: &Connection, path: &Path) -> Result<(), String> {
        let abs = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        let path_str = abs.to_string_lossy();
        let reply = conn
            .call_method(
                Some(XFCONF_DEST),
                XFCONF_PATH,
                Some(XFCONF_IFACE),
                "GetAllProperties",
                &(XFCE_DESKTOP_CHANNEL, XFCE_BACKDROP_BASE),
            )
            .map_err(|err| format!("set background: {err}"))?;
        let props: HashMap<String, OwnedValue> = reply
            .body()
            .deserialize()
            .map_err(|err| format!("set background: {err}"))?;
        let style_none = |val: &OwnedValue| matches!(&**val, Value::I32(0) | Value::U32(0));
        let (image_keys, style_keys) = xfce_backdrop_targets(&props, style_none);
        for key in image_keys {
            conn.call_method(
                Some(XFCONF_DEST),
                XFCONF_PATH,
                Some(XFCONF_IFACE),
                "SetProperty",
                &(XFCE_DESKTOP_CHANNEL, key.as_str(), Value::from(path_str.as_ref())),
            )
            .map_err(|err| format!("set background: {err}"))?;
        }
        for key in style_keys {
            conn.call_method(
                Some(XFCONF_DEST),
                XFCONF_PATH,
                Some(XFCONF_IFACE),
                "SetProperty",
                &(XFCE_DESKTOP_CHANNEL, key.as_str(), Value::from(XFCE_STYLE_ZOOMED)),
            )
            .map_err(|err| format!("set background: {err}"))?;
        }
        Ok(())
    }

    pub(super) fn xfce_backdrop_targets<V, F>(
        props: &HashMap<String, V>,
        is_style_none: F,
    ) -> (Vec<String>, Vec<String>)
    where
        F: Fn(&V) -> bool,
    {
        let mut image_keys = BTreeSet::new();
        let mut style_keys = BTreeSet::new();
        for (key, value) in props {
            if key.ends_with("/last-image") {
                image_keys.insert(key.clone());
            } else if let Some(prefix) = key.strip_suffix("/image-style") {
                image_keys.insert(format!("{prefix}/last-image"));
                if is_style_none(value) {
                    style_keys.insert(key.clone());
                }
            } else if let Some(prefix) = workspace_prefix(key) {
                image_keys.insert(format!("{prefix}/last-image"));
            }
        }
        if image_keys.is_empty() {
            image_keys.insert(XFCE_FALLBACK_IMAGE_KEY.to_owned());
        }
        (image_keys.into_iter().collect(), style_keys.into_iter().collect())
    }

    fn workspace_prefix(key: &str) -> Option<&str> {
        let rest = key.strip_prefix("/backdrop/")?;
        let mut parts = rest.split('/');
        let screen = parts.next()?;
        let monitor = parts.next()?;
        let workspace = parts.next()?;
        if screen.starts_with("screen")
            && monitor.starts_with("monitor")
            && workspace.starts_with("workspace")
        {
            let prefix_len = "/backdrop/".len() + screen.len() + 1 + monitor.len() + 1 + workspace.len();
            key.get(..prefix_len)
        } else {
            None
        }
    }
}

#[cfg(not(all(unix, not(target_os = "macos"))))]
mod platform {
    use std::path::Path;

    pub const NEEDS_CONFIRM: bool = true;

    pub fn availability() -> Result<(), &'static str> {
        Err("not yet available on this OS")
    }

    pub fn set_wallpaper(_path: &Path) -> Result<(), String> {
        Err("set background: not yet available on this OS".to_owned())
    }
}

impl WallpaperBackend for SystemWallpaper {
    fn availability(&self) -> Result<(), &'static str> {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            platform::availability(&self.backend)
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        {
            platform::availability()
        }
    }

    fn needs_confirm(&self) -> bool {
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            platform::needs_confirm(&self.backend)
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        {
            platform::NEEDS_CONFIRM
        }
    }

    fn set_wallpaper(&self, path: &Path) -> Result<(), String> {
        if !is_supported_wallpaper(path) {
            return Err("set background: unsupported image format".to_owned());
        }
        #[cfg(all(unix, not(target_os = "macos")))]
        {
            platform::set_wallpaper(&self.backend, path)
        }
        #[cfg(not(all(unix, not(target_os = "macos"))))]
        {
            platform::set_wallpaper(path)
        }
    }
}

#[cfg(test)]
pub struct FakeWallpaper {
    available: Result<(), &'static str>,
    confirm: bool,
    fail_with: Option<String>,
    calls: Mutex<Vec<PathBuf>>,
}

#[cfg(test)]
impl FakeWallpaper {
    #[must_use]
    pub fn ok(confirm: bool) -> Self {
        Self {
            available: Ok(()),
            confirm,
            fail_with: None,
            calls: Mutex::new(Vec::new()),
        }
    }

    #[must_use]
    pub fn unavailable(reason: &'static str) -> Self {
        Self {
            available: Err(reason),
            confirm: false,
            fail_with: Some(format!("set background: {reason}")),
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
impl WallpaperBackend for FakeWallpaper {
    fn availability(&self) -> Result<(), &'static str> {
        self.available
    }

    fn needs_confirm(&self) -> bool {
        self.confirm
    }

    fn set_wallpaper(&self, path: &Path) -> Result<(), String> {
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
    fn supported_wallpaper_formats_filter_by_extension() {
        assert!(is_supported_wallpaper(Path::new("photo.png")));
        assert!(is_supported_wallpaper(Path::new("photo.JPG")));
        assert!(is_supported_wallpaper(Path::new("photo.jpeg")));
        assert!(is_supported_wallpaper(Path::new("photo.bmp")));
        assert!(!is_supported_wallpaper(Path::new("anim.gif")));
        assert!(!is_supported_wallpaper(Path::new("notes.md")));
        assert!(!is_supported_wallpaper(Path::new("noext")));
    }

    #[test]
    fn fake_wallpaper_records_calls_and_confirm_flag() {
        let fake = FakeWallpaper::ok(true);
        assert!(fake.needs_confirm());
        assert_eq!(fake.availability(), Ok(()));
        fake.set_wallpaper(Path::new("/tmp/bg.png")).expect("set");
        assert_eq!(fake.calls(), vec![PathBuf::from("/tmp/bg.png")]);

        let missing = FakeWallpaper::unavailable(PORTAL_MISSING_HINT);
        assert_eq!(missing.availability(), Err(PORTAL_MISSING_HINT));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn xfce_backdrop_targets_updates_monitors_enables_hidden_style_and_has_fallback() {
        use std::collections::HashMap;

        let empty: HashMap<String, i32> = HashMap::new();
        let (images, styles) = platform::xfce_backdrop_targets(&empty, |v| *v == 0);
        assert_eq!(images, vec!["/backdrop/screen0/monitor0/workspace0/last-image"]);
        assert!(styles.is_empty());

        let mut props = HashMap::new();
        props.insert(
            "/backdrop/screen0/monitorHDMI-0/workspace0/last-image".to_owned(),
            1,
        );
        props.insert(
            "/backdrop/screen0/monitorHDMI-0/workspace0/image-style".to_owned(),
            0,
        );
        props.insert(
            "/backdrop/screen0/monitorDP-1/workspace0/color-style".to_owned(),
            1,
        );
        let (images, styles) = platform::xfce_backdrop_targets(&props, |v| *v == 0);
        assert_eq!(
            images,
            vec![
                "/backdrop/screen0/monitorDP-1/workspace0/last-image",
                "/backdrop/screen0/monitorHDMI-0/workspace0/last-image",
            ]
        );
        assert_eq!(
            styles,
            vec!["/backdrop/screen0/monitorHDMI-0/workspace0/image-style"]
        );
    }
}
