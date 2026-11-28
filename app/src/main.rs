// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/App/AppCore.swift` and `Palette/PaletteWindowController.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.

//! BuddyCast, a Linux port of Tinycast.
//!
//! `buddycast` starts the resident process (or summons the palette if it already runs);
//! `buddycast toggle|show|hide|quit` controls it, for a compositor key binding such as
//! Hyprland's `bind = SUPER, SPACE, exec, buddycast toggle`.

mod features;
mod icons;
mod ipc;
mod palette;
mod symbols;
mod theme;

use rune::{Align, App, AppSpec, KeyPolicy, OverlayOptions, OverlaySpec, ScreenEdge, DisplayTarget};

use ipc::Command;
use palette::{Palette, palette_view};
use theme::size;

const TOOLING_FLAGS: &[&str] = &["--snap", "--tree", "--script", "--trace", "--strip", "--video", "--html", "--list-scenes"];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();

    // Headless checks render the palette as a plain window, so `--snap` and `--tree` work.
    if args.iter().any(|a| TOOLING_FLAGS.contains(&a.as_str())) {
        run_headless();
        return;
    }

    if let Some(word) = args.first().filter(|a| !a.starts_with('-')) {
        let Some(command) = Command::parse(word) else {
            eprintln!("usage: buddycast [toggle|show|hide|quit]");
            std::process::exit(2);
        };
        if ipc::send(command).is_err() {
            if command == Command::Quit || command == Command::Hide {
                return;
            }
            // Nothing running: start, and show the palette since that's what was asked.
            run_resident(true);
        }
        return;
    }

    // A second plain launch summons the running instance, as reopening Tinycast does.
    if ipc::send(Command::Show).is_ok() {
        return;
    }
    run_resident(true);
}

fn source() -> Option<Box<dyn palette::Source>> { Some(Box::new(features::launcher::LauncherSource::new())) }

fn run_headless() {
    rune::run(AppSpec::<Palette> {
        setup: Some(|s, w| {
            s.wait_for_icons = true;
            s.setup(w)
        }),
        scenes: &[("sample", palette::sample::fill), ("light", |s| {
            palette::sample::fill(s);
            s.dark = false;
        })],
        ..AppSpec::new("BuddyCast", (size::PANEL_WIDTH, size::PANEL_HEIGHT), || Palette::new(source(), Default::default()), palette_view)
    });
}

fn run_resident(show_now: bool) {
    rune::prewarm_gpu();
    // A windowless host: the palette lives in an overlay, and the process outlives it.
    let mut app = App::new(AppSpec::<()>::new("BuddyCast", (1.0, 1.0), || (), |_, _| rune::el()))
        .windowless()
        .keep_running();

    let visible = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let options = OverlayOptions {
        display: DisplayTarget::UnderPointer,
        keys: KeyPolicy::Exclusive,
        ..OverlayOptions::default()
    };
    let overlay = app.overlay(
        OverlaySpec {
            name: "buddycast",
            size: (size::PANEL_WIDTH, size::PANEL_HEIGHT),
            edge: ScreenEdge::Top,
            margin: top_margin(),
            align: Align::Center,
            inset: 0.0,
            interactive: true,
            view: palette_view,
        }
        .options(options)
        .srgb_blend(true)
        .setup(|s, w| s.setup(w))
        .on_focus(|s, focused, _| {
            // The panel dismisses when it loses the keyboard, as Tinycast's does on resign-key.
            if !focused {
                s.hide();
                s.reset();
            }
        }),
        Palette::new(source(), visible.clone()),
    );
    let me = overlay.clone();
    overlay.update(move |s, _| s.overlay = Some(me));

    let control = overlay.clone();
    let host = app.handle();
    let shown = visible.clone();
    let started = ipc::listen(move |command| match command {
        Command::Show => show(&control, &shown),
        Command::Hide => hide(&control, &shown),
        Command::Toggle => {
            if shown.load(std::sync::atomic::Ordering::Relaxed) { hide(&control, &shown) } else { show(&control, &shown) }
        }
        Command::Quit => host.quit(),
    });
    if let Err(err) = started {
        eprintln!("buddycast: {err}");
        std::process::exit(1);
    }
    if show_now {
        show(&overlay, &visible);
    }
    app.run();
}

/// Tinycast hangs the palette 18% of the visible height below the top, growing downward.
fn top_margin() -> f32 { 1080.0 * size::PALETTE_TOP_MARGIN_FRACTION }

fn show(overlay: &rune::OverlayHandle<Palette>, visible: &std::sync::atomic::AtomicBool) {
    visible.store(true, std::sync::atomic::Ordering::Relaxed);
    overlay.update(|s, _| s.reset());
    overlay.show();
    overlay.request_keys();
}

fn hide(overlay: &rune::OverlayHandle<Palette>, visible: &std::sync::atomic::AtomicBool) {
    visible.store(false, std::sync::atomic::Ordering::Relaxed);
    overlay.release_keys();
    overlay.hide();
}
