// SPDX-License-Identifier: AGPL-3.0-or-later
// Replaces Tinycast `Tinycast/Features/WindowManagement/Service/AXWindowAccess.swift`,
// `AXScreens.swift` and `WindowInventory.swift` (Copyright (C) 2026 Abue Ammar) with Hyprland's
// IPC socket. Modified for BuddyCast, 2026-11-28.

//! Hyprland's request socket: `j/`-prefixed requests answer JSON, `dispatch` requests answer `ok`.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::Duration;

use serde::Deserialize;

use super::compositor::{Compositor, Monitor, Window};
use crate::model::geom::Rect;

#[derive(Debug)]
pub enum Error {
    /// Not running under Hyprland, or its socket is gone.
    Unavailable,
    Io(std::io::Error),
    Json(serde_json::Error),
    /// The dispatcher answered something other than `ok`.
    Refused(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unavailable => write!(f, "Hyprland isn't running"),
            Error::Io(e) => write!(f, "Hyprland socket: {e}"),
            Error::Json(e) => write!(f, "Hyprland reply: {e}"),
            Error::Refused(reply) => write!(f, "Hyprland refused: {reply}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self { Error::Io(e) }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self { Error::Json(e) }
}

/// How the running Hyprland reads `dispatch`: 0.57 evaluates a Lua expression
/// (`hl.dsp.window.move({...})`); earlier releases take `name args`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    Lua,
    Classic,
}

#[derive(Clone, Debug)]
pub struct Hyprland {
    socket: PathBuf,
    dialect: Dialect,
}

/// One compositor action, written in whichever dialect the running Hyprland speaks.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Float { address: String, on: bool },
    Resize { address: String, width: i64, height: i64 },
    Move { address: String, x: i64, y: i64 },
    Focus { address: String },
    FullScreen { address: String, on: bool },
    Close { address: String },
    MoveToWorkspace { address: String, workspace: String },
    Workspace { workspace: String },
}

fn lua_string(s: &str) -> String { format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")) }

impl Action {
    fn lua(&self) -> String {
        let window = |a: &str| lua_string(&format!("address:{a}"));
        match self {
            Action::Float { address, on } => {
                format!("hl.dsp.window.float({{ action = \"{}\", window = {} }})", if *on { "on" } else { "off" }, window(address))
            }
            Action::Resize { address, width, height } => {
                format!("hl.dsp.window.resize({{ x = {width}, y = {height}, window = {} }})", window(address))
            }
            Action::Move { address, x, y } => format!("hl.dsp.window.move({{ x = {x}, y = {y}, window = {} }})", window(address)),
            Action::Focus { address } => format!("hl.dsp.focus({{ window = {} }})", window(address)),
            Action::FullScreen { address, on } => format!(
                "hl.dsp.window.fullscreen({{ mode = \"fullscreen\", action = \"{}\", window = {} }})",
                if *on { "set" } else { "unset" },
                window(address)
            ),
            Action::Close { address } => format!("hl.dsp.window.close({{ window = {} }})", window(address)),
            Action::MoveToWorkspace { address, workspace } => format!(
                "hl.dsp.window.move({{ workspace = {}, follow = false, window = {} }})",
                lua_string(workspace),
                window(address)
            ),
            Action::Workspace { workspace } => format!("hl.dsp.focus({{ workspace = {} }})", lua_string(workspace)),
        }
    }

    fn classic(&self) -> String {
        match self {
            Action::Float { address, on } => format!("{} address:{address}", if *on { "setfloating" } else { "settiled" }),
            Action::Resize { address, width, height } => format!("resizewindowpixel exact {width} {height},address:{address}"),
            Action::Move { address, x, y } => format!("movewindowpixel exact {x} {y},address:{address}"),
            Action::Focus { address } => format!("focuswindow address:{address}"),
            Action::FullScreen { address, on } => format!("fullscreenstate {} -1,address:{address}", if *on { 2 } else { 0 }),
            Action::Close { address } => format!("closewindow address:{address}"),
            Action::MoveToWorkspace { address, workspace } => format!("movetoworkspacesilent {workspace},address:{address}"),
            Action::Workspace { workspace } => format!("workspace {workspace}"),
        }
    }
}

impl Hyprland {
    /// The running instance, from `HYPRLAND_INSTANCE_SIGNATURE`.
    pub fn connect() -> Result<Self, Error> {
        let signature = std::env::var("HYPRLAND_INSTANCE_SIGNATURE").map_err(|_| Error::Unavailable)?;
        let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).ok_or(Error::Unavailable)?;
        let socket = runtime.join("hypr").join(signature).join(".socket.sock");
        if !socket.exists() {
            return Err(Error::Unavailable);
        }
        let mut hyprland = Self { socket, dialect: Dialect::Lua };
        // A no-op is the cheapest question that tells the two dialects apart.
        let lua = hyprland.request("dispatch hl.dsp.no_op()").map(|r| r.trim() == "ok").unwrap_or(false);
        hyprland.dialect = if lua { Dialect::Lua } else { Dialect::Classic };
        Ok(hyprland)
    }

    pub fn dialect(&self) -> Dialect { self.dialect }

    /// The event socket, for sweeps that follow windows opening and closing.
    pub fn event_socket(&self) -> PathBuf { self.socket.with_file_name(".socket2.sock") }

    fn request(&self, body: &str) -> Result<String, Error> {
        let mut stream = UnixStream::connect(&self.socket)?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        stream.write_all(body.as_bytes())?;
        let mut reply = String::new();
        stream.read_to_string(&mut reply)?;
        Ok(reply)
    }

    fn json<T: for<'de> Deserialize<'de>>(&self, what: &str) -> Result<T, Error> {
        Ok(serde_json::from_str(&self.request(&format!("j/{what}"))?)?)
    }

    /// Runs actions in one batch, so a float, resize and move land as one change.
    pub fn run(&self, actions: &[Action]) -> Result<(), Error> {
        if actions.is_empty() {
            return Ok(());
        }
        let written: Vec<String> = actions
            .iter()
            .map(|a| match self.dialect {
                Dialect::Lua => a.lua(),
                Dialect::Classic => a.classic(),
            })
            .collect();
        let body = if written.len() == 1 {
            format!("dispatch {}", written[0])
        } else {
            let joined: Vec<String> = written.iter().map(|d| format!("dispatch {d}")).collect();
            format!("[[BATCH]]{}", joined.join(";"))
        };
        let reply = self.request(&body)?;
        // A batch answers one `ok` per dispatcher, separated by blank lines.
        if !reply.trim().is_empty() && reply.split_whitespace().all(|word| word == "ok") {
            Ok(())
        } else {
            Err(Error::Refused(reply.trim().to_string()))
        }
    }
}

#[derive(Deserialize)]
struct RawWorkspace {
    /// Absent for special workspaces, which are named rather than numbered.
    #[serde(default)]
    id: i64,
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawClient {
    address: String,
    mapped: bool,
    hidden: bool,
    at: [f64; 2],
    size: [f64; 2],
    workspace: RawWorkspace,
    floating: bool,
    monitor: i64,
    class: String,
    title: String,
    #[serde(default)]
    initial_class: String,
    pid: i64,
    #[serde(default)]
    fullscreen: i64,
    #[serde(default)]
    focus_history_id: i64,
    #[serde(default)]
    pinned: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawMonitor {
    id: i64,
    name: String,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    scale: f64,
    #[serde(default)]
    transform: i64,
    /// Left, top, right, bottom: space bars and other layer surfaces keep for themselves.
    #[serde(default)]
    reserved: [f64; 4],
    focused: bool,
    active_workspace: RawWorkspace,
    #[serde(default)]
    disabled: bool,
}

impl From<RawClient> for Window {
    fn from(c: RawClient) -> Self {
        Window {
            address: c.address,
            frame: Rect::new(c.at[0], c.at[1], c.size[0], c.size[1]),
            workspace_id: c.workspace.id,
            workspace_name: c.workspace.name,
            monitor_id: c.monitor,
            floating: c.floating,
            full_screen: c.fullscreen != 0,
            app_id: if c.class.is_empty() { c.initial_class } else { c.class },
            title: c.title,
            pid: c.pid,
            focus_history: c.focus_history_id,
            visible: c.mapped && !c.hidden,
            pinned: c.pinned,
        }
    }
}

impl From<RawMonitor> for Monitor {
    fn from(m: RawMonitor) -> Self {
        // Monitor size is in device pixels; layout space is logical, and a quarter turn swaps axes.
        let (mut w, mut h) = (m.width / m.scale, m.height / m.scale);
        if m.transform % 2 == 1 {
            std::mem::swap(&mut w, &mut h);
        }
        let frame = Rect::new(m.x, m.y, w, h);
        let [left, top, right, bottom] = m.reserved;
        let visible = Rect::new(m.x + left, m.y + top, (w - left - right).max(0.0), (h - top - bottom).max(0.0));
        Monitor {
            id: m.id,
            name: m.name,
            frame,
            visible_frame: visible,
            focused: m.focused,
            active_workspace_id: m.active_workspace.id,
        }
    }
}

impl Compositor for Hyprland {
    type Error = Error;

    fn windows(&self) -> Result<Vec<Window>, Error> {
        let clients: Vec<RawClient> = self.json("clients")?;
        Ok(clients.into_iter().map(Window::from).collect())
    }

    fn monitors(&self) -> Result<Vec<Monitor>, Error> {
        let monitors: Vec<RawMonitor> = self.json("monitors")?;
        Ok(monitors.into_iter().filter(|m| !m.disabled).map(Monitor::from).collect())
    }

    fn focused_window(&self) -> Result<Option<Window>, Error> {
        let reply = self.request("j/activewindow")?;
        // No focused window answers `{}`.
        if serde_json::from_str::<serde_json::Value>(&reply)?.get("address").is_none() {
            return Ok(None);
        }
        Ok(Some(serde_json::from_str::<RawClient>(&reply)?.into()))
    }

    fn place(&self, window: &Window, frame: Rect) -> Result<(), Error> {
        let address = window.address.clone();
        let mut batch = Vec::new();
        // A tiled window ignores exact geometry, so it floats first, as a placed window does.
        if !window.floating {
            batch.push(Action::Float { address: address.clone(), on: true });
        }
        batch.push(Action::Resize {
            address: address.clone(),
            width: frame.width.round() as i64,
            height: frame.height.round() as i64,
        });
        batch.push(Action::Move { address, x: frame.x.round() as i64, y: frame.y.round() as i64 });
        self.run(&batch)
    }

    fn set_full_screen(&self, window: &Window, full_screen: bool) -> Result<(), Error> {
        if window.full_screen == full_screen {
            return Ok(());
        }
        self.run(&[Action::FullScreen { address: window.address.clone(), on: full_screen }])
    }

    fn focus(&self, window: &Window) -> Result<(), Error> { self.run(&[Action::Focus { address: window.address.clone() }]) }

    fn close(&self, window: &Window) -> Result<(), Error> { self.run(&[Action::Close { address: window.address.clone() }]) }

    fn move_to_workspace(&self, window: &Window, workspace: &str) -> Result<(), Error> {
        self.run(&[Action::MoveToWorkspace { address: window.address.clone(), workspace: workspace.to_string() }])
    }

    fn switch_workspace(&self, workspace: &str) -> Result<(), Error> {
        self.run(&[Action::Workspace { workspace: workspace.to_string() }])
    }
}
