// SPDX-License-Identifier: AGPL-3.0-or-later
//! Live check against a running Hyprland. `list` only reads. `place <address> x y w h` moves one
//! window, for checking coordinates against a throwaway window.
use bc_windows::model::geom::Rect;
use bc_windows::service::{Compositor, Hyprland};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let hypr = Hyprland::connect()?;
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("place") => {
            let window = hypr.windows()?.into_iter().find(|w| w.address == args[1]).ok_or("no such window")?;
            let n: Vec<f64> = args[2..6].iter().map(|s| s.parse().unwrap()).collect();
            hypr.place(&window, Rect::new(n[0], n[1], n[2], n[3]))?;
            let after = hypr.windows()?.into_iter().find(|w| w.address == args[1]).unwrap();
            println!("asked {:?}\nlanded {:?} floating {}", Rect::new(n[0], n[1], n[2], n[3]), after.frame, after.floating);
        }
        _ => {
            for m in hypr.monitors()? {
                println!("monitor {} {} frame {:?} visible {:?}", m.id, m.name, m.frame, m.visible_frame);
            }
            for w in hypr.windows()? {
                println!("{} ws={} {:?} app={} floating={} history={}", w.address, w.workspace_name, w.frame, w.app_id, w.floating, w.focus_history);
            }
        }
    }
    Ok(())
}
