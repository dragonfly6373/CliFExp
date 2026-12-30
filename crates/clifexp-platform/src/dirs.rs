use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use directories::BaseDirs;

pub const APP_DIR_NAME: &str = "clifexp";
pub const CONFIG_FILE_NAME: &str = "config.toml";
pub const BOOKMARKS_FILE_NAME: &str = "bookmarks.toml";
pub const CONFIG_ENV_VAR: &str = "CLIFEXP_CONFIG";

#[must_use]
pub fn config_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|b| b.config_dir().join(APP_DIR_NAME))
}

#[must_use]
pub fn data_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|b| b.data_dir().join(APP_DIR_NAME))
}

#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    BaseDirs::new().map(|b| b.cache_dir().join(APP_DIR_NAME))
}

#[must_use]
pub fn default_config_path() -> Option<PathBuf> {
    config_dir().map(|d| d.join(CONFIG_FILE_NAME))
}

#[must_use]
pub fn default_bookmarks_path() -> Option<PathBuf> {
    data_dir().map(|d| d.join(BOOKMARKS_FILE_NAME))
}

#[must_use]
pub fn resolve_config_path(
    cli_override: Option<&Path>,
    env_override: Option<&OsStr>,
    default_path: Option<PathBuf>,
) -> Option<PathBuf> {
    if let Some(path) = cli_override {
        return Some(path.to_path_buf());
    }
    if let Some(env_path) = env_override
        && !env_path.is_empty()
    {
        return Some(PathBuf::from(env_path));
    }
    default_path
}

#[must_use]
pub fn config_path(cli_override: Option<&Path>) -> Option<PathBuf> {
    let env_val = std::env::var_os(CONFIG_ENV_VAR);
    resolve_config_path(cli_override, env_val.as_deref(), default_config_path())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_cli_beats_env_and_default() {
        let cli = Path::new("/cli/config.toml");
        let env = OsStr::new("/env/config.toml");
        let default = Some(PathBuf::from("/default/config.toml"));

        assert_eq!(
            resolve_config_path(Some(cli), Some(env), default),
            Some(PathBuf::from("/cli/config.toml"))
        );
    }

    #[test]
    fn precedence_env_beats_default() {
        let env = OsStr::new("/env/config.toml");
        let default = Some(PathBuf::from("/default/config.toml"));

        assert_eq!(
            resolve_config_path(None, Some(env), default),
            Some(PathBuf::from("/env/config.toml"))
        );
    }

    #[test]
    fn precedence_empty_env_falls_back_to_default() {
        let env = OsStr::new("");
        let default = Some(PathBuf::from("/default/config.toml"));

        assert_eq!(
            resolve_config_path(None, Some(env), default),
            Some(PathBuf::from("/default/config.toml"))
        );
    }

    #[test]
    fn precedence_falls_back_to_default() {
        let default = Some(PathBuf::from("/default/config.toml"));

        assert_eq!(
            resolve_config_path(None, None, default),
            Some(PathBuf::from("/default/config.toml"))
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn default_config_path_linux() {
        let path = default_config_path().expect("linux config path");
        if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            assert_eq!(path, PathBuf::from(xdg).join("clifexp").join("config.toml"));
        } else if let Some(home) = std::env::var_os("HOME") {
            assert_eq!(
                path,
                PathBuf::from(home)
                    .join(".config")
                    .join("clifexp")
                    .join("config.toml")
            );
        } else {
            assert!(path.ends_with(Path::new("clifexp/config.toml")));
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn default_config_path_macos() {
        let path = default_config_path().expect("macos config path");
        assert!(path.ends_with(Path::new("Library/Application Support/clifexp/config.toml")));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn default_config_path_windows() {
        let path = default_config_path().expect("windows config path");
        if let Some(appdata) = std::env::var_os("APPDATA") {
            assert_eq!(path, PathBuf::from(appdata).join("clifexp").join("config.toml"));
        } else {
            assert!(path.ends_with(Path::new(r"clifexp\config.toml")));
            assert_ne!(
                path.parent().and_then(Path::file_name),
                Some(OsStr::new("config"))
            );
        }
    }
}
