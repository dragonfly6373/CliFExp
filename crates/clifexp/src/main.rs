mod cli;

use std::io::{self, Write as _};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Parser;
use clifexp::app::CliFExpApp;
use clifexp::{icon, scale};
use clifexp_platform::config;

const MIN_WINDOW: [f32; 2] = [720.0, 480.0];
const DEFAULT_WINDOW: [f32; 2] = [1280.0, 800.0];

#[allow(clippy::cast_precision_loss)]
fn window_side(side: u32) -> f32 {
    side.clamp(1, 16_384) as f32
}

fn main() -> ExitCode {
    let utc_offset = time::UtcOffset::current_local_offset().unwrap_or(time::UtcOffset::UTC);
    apply_system_scale();
    let args = cli::Args::parse();
    if args.print_default_config {
        if let Err(err) = io::stdout().write_all(config::DEFAULT_CONFIG_TOML.as_bytes()) {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    let start_dir = args.start_dir();
    let loaded_config = config::load(args.config.as_deref());
    let ui_config = &loaded_config.config.ui;
    let size = ui_config
        .window_size
        .filter(|_| ui_config.remember_window_size)
        .map_or(DEFAULT_WINDOW, |[w, h]| [window_side(w), window_side(h)]);
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("clifexp")
        .with_app_id("clifexp")
        .with_inner_size(size)
        .with_min_inner_size(MIN_WINDOW)
        .with_decorations(!loaded_config.config.ui.client_decorations);
    if let Some(icon) = icon::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..eframe::NativeOptions::default()
    };
    let result = eframe::run_native(
        "clifexp",
        options,
        Box::new(move |cc| {
            let app = CliFExpApp::new(
                &cc.egui_ctx,
                start_dir,
                loaded_config,
                home_dir_from_env(),
                utc_offset,
            )?;
            Ok(Box::new(app))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

#[allow(unsafe_code)]
fn apply_system_scale() {
    if let Some(factor) = scale::detect_x11_scale() {
        unsafe { std::env::set_var(scale::SCALE_ENV, format!("{factor:.4}")) };
    }
}

fn home_dir_from_env() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}
