// Modified by itsjkb on 26 December 2026. Changed from jwilkins/booth; see the git history.

//! The program: read any paths named on the command line, then show the window.

#![windows_subsystem = "windows"]

use std::path::PathBuf;

fn main() -> eframe::Result<()> {
    // Before anything else, so that a failure to open a window is itself in the
    // log. `BOOTH_LOG=warn` turns it down; `off` turns it off.
    booth::log::start(Some(&booth::log::default_path()));
    booth::info!(
        "booth {} starting — log at {}",
        env!("CARGO_PKG_VERSION"),
        booth::log::default_path().display()
    );
    // The things a bug report needs and nobody thinks to ask for. Written
    // every run, because the run that goes wrong is never the one somebody
    // turned the logging up for first.
    booth::info!(
        "{} on {}, {} — everything below is UTC",
        std::env::consts::ARCH,
        std::env::consts::OS,
        booth::clock::stamp(booth::clock::now())
    );
    booth::info!("data in {}", booth::library::data_dir().display());
    booth::debug!("logging at {} (BOOTH_LOG to change it)", booth::log::threshold());
    if let Ok(at) = std::env::current_dir() {
        booth::debug!("started in {}", at.display());
    }

    // Anything named on the command line is imported at startup, which makes
    // the window usable from a shell and from a file manager's "open with".
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    if !files.is_empty() {
        booth::info!("{} named on the command line", files.len());
        for file in &files {
            booth::debug!("  {}", file.display());
        }
    }

    // `booth --measure-find`: how good Find missing is on this library, said on
    // the terminal, with no window. A way in for somebody asked to run it, and
    // not a feature: see `booth::measure`.
    if files.first().is_some_and(|first| first.as_os_str() == "--measure-find") {
        let library = booth::library::Library::default_path();
        let rows = booth::library::data_dir().join("find-missing-measured.csv");
        if let Err(e) = booth::measure::run(&library, &rows) {
            eprintln!("could not measure Find missing: {e:#}");
            std::process::exit(1);
        }
        return Ok(());
    }

    let viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(opens_at())
        .with_min_inner_size([900.0, 560.0])
        .with_title("Booth");
    // On a Mac the window is drawn to its very top, behind its three buttons,
    // because that is where the sleeve is. A bar of the system's grey over it
    // would be the first thing anybody saw. Nowhere else: a title bar is the
    // desktop's to draw there, and the buttons would go with it.
    let to_the_top = cfg!(target_os = "macos");
    let viewport = match to_the_top {
        true => viewport
            .with_fullsize_content_view(true)
            .with_titlebar_shown(false)
            .with_title_shown(false),
        false => viewport,
    };
    let options = eframe::NativeOptions { viewport, ..Default::default() };

    eframe::run_native(
        "Booth",
        options,
        Box::new(move |cc| {
            Ok(Box::new(booth::app::App::new(cc, files).with_own_title_bar(to_the_top)))
        }),
    )
}

/// How large the window opens: enough for the deck, a sidebar and thirty rows
/// at the sizes they are meant to be seen at. A smaller screen gives it what it
/// has.
fn opens_at() -> [f32; 2] {
    // The layout check photographs the window at more sizes than this one.
    #[cfg(feature = "screenshot")]
    if let Ok(size) = std::env::var("BOOTH_WINDOW") {
        if let Some((wide, tall)) = size.split_once('x') {
            if let (Ok(wide), Ok(tall)) = (wide.parse(), tall.parse()) {
                return [wide, tall];
            }
        }
    }
    [1440.0, 900.0]
}
