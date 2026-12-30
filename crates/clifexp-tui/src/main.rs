mod cli;

use std::io::{self, Write as _};
use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use clifexp_core::event::{self, AppEvent, TickThread};
use clifexp_core::image::DecodeImageHandler;
use clifexp_core::pdf_raster::TUI_PDF_CACHE_BYTES;
use clifexp_core::runtime::EffectRuntime;
use clifexp_core::state::{self, AppState, MessageLevel, TabKind};
use clifexp_engine as _;
use clifexp_platform::config::{self, LoadOutcome};
use clifexp_platform::vfs::VfsRegistry;
use clifexp_render as _;
#[cfg(feature = "perf-hud")]
use clifexp_tui::perf;
use clifexp_tui::{image, input, osc52, term_caps, terminal, ui};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::Rect;

fn main() -> ExitCode {
    let args = cli::Args::parse();
    if args.print_default_config {
        if let Err(err) = io::stdout().write_all(config::DEFAULT_CONFIG_TOML.as_bytes()) {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }

    let setup = match PerfSetup::from_args(&args) {
        Ok(setup) => setup,
        Err(err) => {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            return ExitCode::FAILURE;
        }
    };
    let loaded_config = config::load(args.config.as_deref());
    match run(&args.start_dir(), loaded_config, setup) {
        Ok(notes) => {
            for note in notes {
                let _ = writeln!(io::stderr(), "{note}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            let _ = writeln!(io::stderr(), "{}: {err}", env!("CARGO_PKG_NAME"));
            ExitCode::FAILURE
        }
    }
}

#[derive(Default)]
#[cfg_attr(not(feature = "perf-hud"), derive(Clone, Copy))]
struct PerfSetup {
    #[cfg(feature = "perf-hud")]
    replay: Option<(Vec<clifexp_core::input::KeyInput>, std::time::Duration)>,
}

impl PerfSetup {
    #[cfg(feature = "perf-hud")]
    fn from_args(args: &cli::Args) -> io::Result<Self> {
        let replay = match &args.replay {
            Some(path) => Some((
                perf::load_replay(path)?,
                std::time::Duration::from_millis(args.replay_interval_ms),
            )),
            None => None,
        };
        Ok(Self { replay })
    }

    #[cfg(not(feature = "perf-hud"))]
    #[allow(clippy::unnecessary_wraps)]
    fn from_args(_args: &cli::Args) -> io::Result<Self> {
        Ok(Self::default())
    }
}

fn run(start_dir: &Path, loaded_config: LoadOutcome, setup: PerfSetup) -> io::Result<Vec<String>> {
    terminal::install_panic_hook();

    let (event_tx, event_rx) = crossbeam_channel::unbounded::<AppEvent>();
    terminal::spawn_quit_listener({
        let tx = event_tx.clone();
        move || {
            let _ = tx.send(AppEvent::QuitSignal);
        }
    })?;

    let guard = terminal::TerminalGuard::enter()
        .map_err(|err| io::Error::new(err.kind(), format!("cannot start the UI: {err}")))?;

    let result = run_ui(start_dir, loaded_config, setup, &event_tx, &event_rx);
    drop(guard);
    result
}

fn run_ui(
    start_dir: &Path,
    loaded_config: LoadOutcome,
    setup: PerfSetup,
    event_tx: &crossbeam_channel::Sender<AppEvent>,
    event_rx: &crossbeam_channel::Receiver<AppEvent>,
) -> io::Result<Vec<String>> {
    let mut app = AppState::new(start_dir.to_path_buf());
    app.apply_loaded_config(loaded_config);
    app.config.no_color = ui::no_color_from_env();
    app.config.home_dir = home_dir_from_env();
    let term_env = term_caps::TermEnv::from_env(app.config.no_color);
    app.config.ascii = term_env.ascii_rule();
    let color = term_env.color_depth();
    ui::doc::set_color_depth(color);
    let (overrides, env_warning) =
        image::Overrides::from_env(app.config.file.image.protocol, app.config.ascii);

    let mut term = ManuallyDrop::new(Terminal::new(CrosstermBackend::new(io::stdout()))?);
    if let Ok(size) = term.size() {
        app.viewport_size = (size.width, size.height);
    }
    let mut startup_view = image::ImageView::new(image::ImageSupport::default());
    term.draw(|frame| ui::draw(&app, frame, &mut startup_view))?;

    let support = image::detect(&overrides);
    if let Some(warning) = env_warning {
        app.messages.push((MessageLevel::Warn, warning));
    }
    app.messages.extend(support.messages());
    app.messages.push((
        MessageLevel::Info,
        format!(
            "terminal: {} glyphs, {}",
            if app.config.ascii { "ascii" } else { "unicode" },
            color.name()
        ),
    ));
    let mut images = image::ImageView::new(support);
    images.color = color;
    images.spawn_worker({
        let tx = event_tx.clone();
        move || {
            let _ = tx.send(AppEvent::Redraw);
        }
    })?;
    panic_if_requested();

    #[cfg(feature = "perf-hud")]
    let recorder = perf::Recorder::new();
    #[cfg(feature = "perf-hud")]
    let on_key = {
        let recorder = Arc::clone(&recorder);
        move |key: &clifexp_core::input::KeyInput| recorder.key_read(std::time::Instant::now(), key)
    };
    #[cfg(not(feature = "perf-hud"))]
    let on_key = |_: &clifexp_core::input::KeyInput| {};
    #[cfg(not(feature = "perf-hud"))]
    let _ = setup;
    input::spawn_input_thread(event_tx.clone(), on_key)?;
    #[cfg(feature = "perf-hud")]
    if let Some((keys, interval)) = setup.replay {
        perf::spawn_replay(keys, interval, event_tx.clone(), Arc::clone(&recorder))?;
    }
    let tick = TickThread::spawn(event_tx.clone(), event::TICK_INTERVAL)?;
    let mut runtime = EffectRuntime::with_handlers(
        &Arc::new(VfsRegistry::with_local()),
        event_tx,
        DecodeImageHandler::new(),
        TUI_PDF_CACHE_BYTES,
    )?;

    let initial_cwd = app.explorer.cwd.clone();
    app.explorer.pending_git_refresh = true;
    runtime.dispatch(app.explorer.request_load(initial_cwd, None));

    let loop_result = event::run_event_loop(
        &mut app,
        event_rx,
        |s, ev| {
            #[cfg(feature = "perf-hud")]
            let is_key = matches!(ev, AppEvent::Key(_));
            let effects = state::update(s, ev);
            #[cfg(feature = "perf-hud")]
            if is_key {
                recorder.key_handled(std::time::Instant::now(), s.dirty);
            }
            tick.set_fast(s.needs_short_tick());
            effects
        },
        |effect| runtime.dispatch(effect),
        |s| s.dirty,
        |s| {
            let _ = images.poll();
            if let Ok(size) = term.size() {
                let frame_rect = Rect::new(0, 0, size.width, size.height);
                if let Some(view_box) = ui::image_view_box(s, frame_rect, &images)
                    && view_box != s.image_target
                {
                    let _ = event_tx.send(AppEvent::ImageViewport {
                        width: view_box.0,
                        height: view_box.1,
                    });
                }
                if let Some((id, width_centipt, height_centipt, pixels_per_point_milli)) =
                    ui::pdf_tab_viewport(s, frame_rect, &images)
                    && let TabKind::Document(tab) = &s.tabs.active_tab().kind
                    && tab.view.pdf.as_ref().is_some_and(|pdf| {
                        pdf.viewport_centipt != (width_centipt, height_centipt)
                            || pdf.pixels_per_point_milli != pixels_per_point_milli
                    })
                {
                    let _ = event_tx.send(AppEvent::DocTabPdfViewport {
                        id,
                        width_centipt,
                        height_centipt,
                        pixels_per_point_milli,
                    });
                }
            }
            #[cfg(feature = "perf-hud")]
            let hud = recorder.summary();
            images.begin_frame();
            term.draw(|frame| {
                ui::draw(s, frame, &mut images);
                #[cfg(feature = "perf-hud")]
                perf::render_hud(frame, hud);
            })?;
            #[cfg(feature = "perf-hud")]
            recorder.frame_flushed(std::time::Instant::now());
            if images.end_frame() {
                if images.support.protocol == image::Protocol::Kitty {
                    term.backend_mut().write_all(image::KITTY_DELETE_ALL.as_bytes())?;
                    term.backend_mut().flush()?;
                }
                term.clear()?;
                images.begin_frame();
                term.draw(|frame| ui::draw(s, frame, &mut images))?;
                let _ = images.end_frame();
            }
            if let Some(text) = s.clipboard.take() {
                term.backend_mut()
                    .write_all(osc52::copy_sequence(&text).as_bytes())?;
                term.backend_mut().flush()?;
            }
            s.dirty = false;
            Ok(())
        },
        |s| s.should_quit,
    );

    tick.stop();
    runtime.shutdown();

    loop_result?;
    if let Some(msg) = app.fatal_error {
        return Err(io::Error::other(msg));
    }
    #[cfg(feature = "perf-hud")]
    return Ok(vec![recorder.finish()?]);
    #[cfg(not(feature = "perf-hud"))]
    Ok(Vec::new())
}

fn home_dir_from_env() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn panic_if_requested() {
    if cfg!(debug_assertions) && std::env::var_os("CLIFEXP_TEST_PANIC").is_some_and(|v| v == "1") {
        panic!("CLIFEXP_TEST_PANIC=1: forced panic after the first frame");
    }
}
