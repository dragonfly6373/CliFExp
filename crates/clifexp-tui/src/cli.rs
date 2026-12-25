//! Command-line arguments of the `clifexp-tui` binary.

use std::path::PathBuf;

use clap::Parser;

/// A fast, keyboard-only terminal file explorer.
#[derive(Debug, Parser)]
// `bin_name` keeps usage/help text identical on every OS (otherwise clap shows `clifexp.exe` on Windows).
#[command(name = "clifexp-tui", bin_name = "clifexp-tui", version, about)]
pub struct Args {
    /// Directory to open at startup. Defaults to the current directory.
    pub path: Option<PathBuf>,

    /// Path to the configuration file.
    #[arg(long, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Print the default configuration as TOML and exit.
    #[arg(long)]
    pub print_default_config: bool,

    /// Replay the keys of a script file, one every `--replay-interval-ms` (perf-hud builds only).
    #[cfg(feature = "perf-hud")]
    #[arg(long, value_name = "FILE", hide = true)]
    pub replay: Option<PathBuf>,

    /// Milliseconds between replayed keys.
    #[cfg(feature = "perf-hud")]
    #[arg(long, value_name = "MS", default_value_t = 20, hide = true)]
    pub replay_interval_ms: u64,
}

impl Args {
    /// The directory to open at startup: `PATH` if given, otherwise `.`.
    pub fn start_dir(&self) -> PathBuf {
        self.path.clone().unwrap_or_else(|| PathBuf::from("."))
    }
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn clap_definition_is_valid() {
        Args::command().debug_assert();
    }

    #[test]
    fn start_dir_defaults_to_current_dir() {
        let args = Args::try_parse_from(["clifexp-tui"]).unwrap();
        assert_eq!(args.start_dir(), PathBuf::from("."));
    }

    #[test]
    fn start_dir_uses_positional_path() {
        let args = Args::try_parse_from(["clifexp-tui", "/tmp/some dir"]).unwrap();
        assert_eq!(args.start_dir(), PathBuf::from("/tmp/some dir"));
    }

    #[test]
    fn version_flag_reports_name_and_version() {
        let err = Args::try_parse_from(["clifexp-tui", "--version"]).unwrap_err();
        assert_eq!(err.kind(), clap::error::ErrorKind::DisplayVersion);
        assert_eq!(
            err.to_string().trim(),
            format!("clifexp-tui {}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn config_flag_parses_path() {
        let args = Args::try_parse_from(["clifexp-tui", "--config", "/tmp/custom.toml"]).unwrap();
        assert_eq!(args.config, Some(PathBuf::from("/tmp/custom.toml")));
        assert!(!args.print_default_config);
    }

    #[test]
    fn print_default_config_flag_parses() {
        let args = Args::try_parse_from(["clifexp-tui", "--print-default-config"]).unwrap();
        assert!(args.print_default_config);
        assert_eq!(args.config, None);
    }
}
