use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::dirs;

pub const DEFAULT_CONFIG_TOML: &str = r#"[general]
show_hidden = false
sort = "name"                 # name|size|mtime|ext
sort_reverse = false
dirs_first = true
delete_mode = "trash"         # trash|permanent
trash_fallback = "prompt"     # prompt|permanent|error
confirm_quit_with_jobs = true

[preview]
enabled = true
min_width = 100               # hide preview pane below this terminal width
max_text_bytes = 20_971_520

[image]
protocol = "auto"             # auto|kitty|sixel|iterm2|halfblocks|ascii|none
modal_percent = 80

[ui]
icons = false                 # nerd-font icons (off by default)
theme = "terminal"            # terminal (16-color) | truecolor theme name for syntect
date_format = "%Y-%m-%d %H:%M"
tab_bar = "auto"              # desktop: auto (hidden while only the Explorer is open) | always
client_decorations = false    # desktop: draw the window controls in the header bar
density = "comfortable"       # desktop: comfortable (48 px rows) | compact (28 px rows)

[cache]
remote_max_bytes = 1_073_741_824

# Named remotes (v2.5). `:connect <name>` uses them.
# [remotes.r2-assets]
# type = "s3"
# bucket = "my-assets"
# endpoint = "https://<account_id>.r2.cloudflarestorage.com"
# region = "auto"
# credential_profile = "r2"

[selection]
sel_fallback_to_cursor = false
keep_selection_on_cd = false
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SortBy {
    #[default]
    Name,
    Size,
    Mtime,
    Ext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeleteMode {
    #[default]
    Trash,
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrashFallback {
    #[default]
    Prompt,
    Permanent,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ImageProtocol {
    #[default]
    Auto,
    Kitty,
    Sixel,
    Iterm2,
    Halfblocks,
    Ascii,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub show_hidden: bool,
    pub sort: SortBy,
    pub sort_reverse: bool,
    pub dirs_first: bool,
    pub delete_mode: DeleteMode,
    pub trash_fallback: TrashFallback,
    pub confirm_quit_with_jobs: bool,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            show_hidden: false,
            sort: SortBy::Name,
            sort_reverse: false,
            dirs_first: true,
            delete_mode: DeleteMode::Trash,
            trash_fallback: TrashFallback::Prompt,
            confirm_quit_with_jobs: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PreviewConfig {
    pub enabled: bool,
    pub min_width: u16,
    pub max_text_bytes: u64,
    pub doc_view: DocViewMode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DocViewMode {
    #[default]
    Formatted,
    Source,
}

impl Default for PreviewConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            min_width: 100,
            max_text_bytes: 20_971_520,
            doc_view: DocViewMode::Formatted,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ImageConfig {
    pub protocol: ImageProtocol,
    pub modal_percent: u8,
}

impl Default for ImageConfig {
    fn default() -> Self {
        Self {
            protocol: ImageProtocol::Auto,
            modal_percent: 80,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub icons: bool,
    pub theme: String,
    pub date_format: String,
    pub tab_bar: TabBarMode,
    pub client_decorations: bool,
    pub density: Density,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Density {
    #[default]
    Comfortable,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TabBarMode {
    #[default]
    Auto,
    Always,
}

impl Default for UiConfig {
    fn default() -> Self {
        Self {
            icons: false,
            theme: "terminal".to_owned(),
            date_format: "%Y-%m-%d %H:%M".to_owned(),
            tab_bar: TabBarMode::Auto,
            client_decorations: false,
            density: Density::Comfortable,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CacheConfig {
    pub remote_max_bytes: u64,
}

impl Default for CacheConfig {
    fn default() -> Self {
        Self {
            remote_max_bytes: 1_073_741_824,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SelectionConfig {
    pub sel_fallback_to_cursor: bool,
    pub keep_selection_on_cd: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: GeneralConfig,
    pub preview: PreviewConfig,
    pub image: ImageConfig,
    pub ui: UiConfig,
    pub cache: CacheConfig,
    pub selection: SelectionConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LoadOutcome {
    pub config: Config,
    pub path: Option<PathBuf>,
    pub warnings: Vec<String>,
    pub error: Option<String>,
}

pub fn parse_str(input: &str) -> Result<(Config, Vec<String>), toml::de::Error> {
    let mut warnings = Vec::new();
    let deserializer = toml::Deserializer::new(input);
    let config: Config = serde_ignored::deserialize(deserializer, |path| {
        warnings.push(format!("unknown config key: {path}"));
    })?;
    Ok((config, warnings))
}

#[must_use]
pub fn load_from_path(path: Option<PathBuf>) -> LoadOutcome {
    let Some(path) = path else {
        return LoadOutcome::default();
    };

    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return LoadOutcome {
                config: Config::default(),
                path: Some(path),
                warnings: Vec::new(),
                error: None,
            };
        }
        Err(err) => {
            return LoadOutcome {
                config: Config::default(),
                path: Some(path.clone()),
                warnings: Vec::new(),
                error: Some(format!("config {}: {err}", path.display())),
            };
        }
    };

    match parse_str(&contents) {
        Ok((config, warnings)) => LoadOutcome {
            config,
            path: Some(path),
            warnings,
            error: None,
        },
        Err(err) => LoadOutcome {
            config: Config::default(),
            path: Some(path.clone()),
            warnings: Vec::new(),
            error: Some(format!("config {}: {err}", path.display())),
        },
    }
}

#[must_use]
pub fn load_with_overrides(
    cli_override: Option<&Path>,
    env_override: Option<&OsStr>,
    default_path: Option<PathBuf>,
) -> LoadOutcome {
    let path = dirs::resolve_config_path(cli_override, env_override, default_path);
    load_from_path(path)
}

#[must_use]
pub fn load(cli_override: Option<&Path>) -> LoadOutcome {
    load_from_path(dirs::config_path(cli_override))
}

#[cfg(test)]
mod tests {
    use tempfile::TempDir;

    use super::*;

    #[test]
    fn default_toml_round_trips_to_default_config() {
        let (cfg, warnings) = parse_str(DEFAULT_CONFIG_TOML).expect("valid default toml");
        assert_eq!(cfg, Config::default());
        assert!(warnings.is_empty());
    }

    #[test]
    fn missing_file_returns_defaults_without_error() {
        let dir = TempDir::new().expect("tempdir");
        let missing = dir.path().join("does-not-exist.toml");

        let outcome = load_from_path(Some(missing.clone()));
        assert_eq!(outcome.config, Config::default());
        assert_eq!(outcome.path, Some(missing));
        assert!(outcome.warnings.is_empty());
        assert!(outcome.error.is_none());
    }

    #[test]
    fn malformed_file_returns_defaults_with_error() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("config.toml");
        fs::write(&file, "[general\nshow_hidden = nope").expect("write");

        let outcome = load_from_path(Some(file.clone()));
        assert_eq!(outcome.config, Config::default());
        assert_eq!(outcome.path, Some(file));
        assert!(outcome.warnings.is_empty());
        assert!(outcome.error.is_some());
    }

    #[test]
    fn unknown_keys_produce_warnings_and_keep_valid_fields() {
        let dir = TempDir::new().expect("tempdir");
        let file = dir.path().join("config.toml");
        fs::write(
            &file,
            r#"
extra_top = 1

[general]
show_hidden = true
bogus_flag = "yes"
"#,
        )
        .expect("write");

        let outcome = load_from_path(Some(file));
        assert!(outcome.error.is_none());
        assert!(outcome.config.general.show_hidden);
        assert_eq!(outcome.warnings.len(), 2);
        assert!(outcome.warnings.iter().any(|w| w.contains("extra_top")));
        assert!(outcome.warnings.iter().any(|w| w.contains("general.bogus_flag")));
    }

    #[test]
    fn density_parses_both_modes_and_rejects_unknown_values() {
        assert_eq!(Config::default().ui.density, Density::Comfortable);
        for (raw, expected) in [
            ("comfortable", Density::Comfortable),
            ("compact", Density::Compact),
        ] {
            let input = format!("[ui]\ndensity = \"{raw}\"\n");
            let (cfg, warnings) = parse_str(&input).expect("valid density");
            assert_eq!(cfg.ui.density, expected);
            assert!(warnings.is_empty());
        }
        let err = parse_str("[ui]\ndensity = \"cozy\"\n").unwrap_err();
        assert!(err.to_string().contains("unknown variant"));
    }

    #[test]
    fn doc_view_parses_both_modes_and_rejects_unknown_values() {
        assert_eq!(Config::default().preview.doc_view, DocViewMode::Formatted);
        for (raw, expected) in [
            ("formatted", DocViewMode::Formatted),
            ("source", DocViewMode::Source),
        ] {
            let input = format!("[preview]\ndoc_view = \"{raw}\"\n");
            let (cfg, warnings) = parse_str(&input).expect("valid doc_view");
            assert_eq!(cfg.preview.doc_view, expected);
            assert!(warnings.is_empty());
        }
        let err = parse_str("[preview]\ndoc_view = \"rendered\"\n").unwrap_err();
        assert!(err.to_string().contains("unknown variant"));
    }

    #[test]
    fn trash_fallback_parses_all_variants_and_rejects_invalid() {
        for (raw, expected) in [
            ("prompt", TrashFallback::Prompt),
            ("permanent", TrashFallback::Permanent),
            ("error", TrashFallback::Error),
        ] {
            let input = format!("[general]\ntrash_fallback = \"{raw}\"\n");
            let (cfg, warnings) = parse_str(&input).expect("valid trash_fallback");
            assert_eq!(cfg.general.trash_fallback, expected);
            assert!(warnings.is_empty());
        }

        let err = parse_str("[general]\ntrash_fallback = \"ignore\"\n").unwrap_err();
        assert!(err.to_string().contains("unknown variant"));
    }

    #[test]
    fn precedence_loads_from_cli_over_env_over_default() {
        let dir = TempDir::new().expect("tempdir");
        let cli_path = dir.path().join("cli.toml");
        let env_path = dir.path().join("env.toml");
        let default_path = dir.path().join("default.toml");

        fs::write(&cli_path, "[preview]\nmin_width = 120\n").expect("write cli");
        fs::write(&env_path, "[preview]\nmin_width = 110\n").expect("write env");
        fs::write(&default_path, "[preview]\nmin_width = 90\n").expect("write default");

        let from_cli = load_with_overrides(
            Some(&cli_path),
            Some(env_path.as_os_str()),
            Some(default_path.clone()),
        );
        assert_eq!(from_cli.config.preview.min_width, 120);
        assert_eq!(from_cli.path, Some(cli_path));

        let from_env = load_with_overrides(None, Some(env_path.as_os_str()), Some(default_path.clone()));
        assert_eq!(from_env.config.preview.min_width, 110);
        assert_eq!(from_env.path, Some(env_path));

        let from_default = load_with_overrides(None, None, Some(default_path.clone()));
        assert_eq!(from_default.config.preview.min_width, 90);
        assert_eq!(from_default.path, Some(default_path));
    }
}
