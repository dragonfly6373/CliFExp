use std::path::PathBuf;

use clap::Parser;

/// A fast desktop file explorer with an integrated command bar.
#[derive(Debug, Parser)]
#[command(name = "clifexp", bin_name = "clifexp", version, about)]
pub struct Args {
    /// Directory to open at startup. Defaults to the current directory.
    pub path: Option<PathBuf>,

    /// Path to the configuration file.
    #[arg(long, value_name = "PATH")]
    pub config: Option<PathBuf>,

    /// Print the default configuration as TOML and exit.
    #[arg(long)]
    pub print_default_config: bool,
}

impl Args {
    pub fn start_dir(&self) -> PathBuf {
        let raw = self.path.clone().unwrap_or_else(|| PathBuf::from("."));
        std::path::absolute(&raw).unwrap_or(raw)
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
    fn start_dir_is_absolute() {
        let args = Args::parse_from(["clifexp"]);
        assert!(args.start_dir().is_absolute());
        let args = Args::parse_from(["clifexp", "some/dir"]);
        assert!(args.start_dir().ends_with("some/dir"));
        assert!(args.start_dir().is_absolute());
    }
}
