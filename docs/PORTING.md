# Porting Tinycast to Linux

BuddyCast is Tinycast rewritten in Rust with Rune, for Linux on Wayland. The port follows
Tinycast commit `ea30b309809b1337a7716c4239a28a119d831fc5`, cloned read-only in
`resources/tinycast` (`codeview setup tinycast`).

The rule is behavior parity. A feature does what Tinycast's does, with the same ranking, the same
keys and the same look, unless this file names the difference and the reason.

## How the code maps

Tinycast splits each feature into `Model/` (pure), `Service/` (platform effects), and `UI/` plus
`Settings/` (views). BuddyCast keeps that split:

| Tinycast | BuddyCast |
|---|---|
| `Features/<X>/Model/` | `crates/bc-<x>/src/model/`, plain Rust with no I/O, unit-tested against Tinycast's `Tests/` harness cases |
| `Features/<X>/Service/` | `crates/bc-<x>/src/service/`, the Linux implementation |
| `Features/<X>/UI/`, `Settings/` | `app/src/features/<x>/`, Rune views |
| `DesignSystem/Theme.swift` | `crates/bc-core/src/theme.rs`, the same tokens and values |
| `Platform/AppPaths.swift` | `crates/bc-core/src/paths.rs`, XDG directories |
| `App/AppCore.swift` | `app/src/core.rs` |
| `Palette/` | `app/src/palette/` |

Feature crates never depend on Rune, so they build and test in seconds. Only `app/` links Rune.

Every file that ports a Tinycast file starts with:

```rust
// SPDX-License-Identifier: AGPL-3.0-or-later
// Ported from Tinycast `Tinycast/Features/Calculator/Model/CalcEngine.swift`
// (Copyright (C) 2026 Abue Ammar). Modified for BuddyCast, 2026-11-28.
```

That header is how the AGPL's section 5(a) notice of modification is met, so keep it on every
ported file.

## Platform replacements

| Feature | Tinycast on macOS | BuddyCast on Linux |
|---|---|---|
| Palette window | borderless `NSPanel` | `zwlr_layer_shell_v1` overlay with exclusive keyboard (Rune `App::overlay`) |
| Blur | Liquid Glass, `NSVisualEffectView` | `ext_background_effect_v1` (Hyprland 0.56+), KWin blur as fallback |
| Global hotkeys | Carbon `RegisterEventHotKey` | `buddycast toggle` over a Unix socket, bound by Hyprland `bind`; XDG GlobalShortcuts portal elsewhere |
| App index | LaunchServices, `/Applications` | freedesktop `.desktop` entries under `XDG_DATA_DIRS`, watched with inotify |
| Icons | `NSWorkspace` icons | freedesktop icon theme lookup (Rune `ImageCache::themed_icon`) |
| Launching apps | `NSWorkspace.open` | `gio launch`-style exec of the entry, with `XDG_ACTIVATION_TOKEN` |
| Window management | Accessibility (`AXUIElement`) | Hyprland IPC socket (`clients`, `dispatch movewindowpixel`, `resizewindowpixel`, `focuswindow`) |
| Window switcher | AX window list and z-order | Hyprland `clients` with `focusHistoryID` |
| Clipboard history | `NSPasteboard` polling | `zwlr_data_control_v1` / `ext_data_control_v1` watch |
| Paste into the previous app | `CGEvent` ⌘V | refocus the window by address, then a virtual-keyboard Ctrl+V (`zwp_virtual_keyboard_v1`) |
| Text injection | `CGEvent` key events | `zwp_virtual_keyboard_v1` |
| Snippet keyword expansion | `CGEventTap` keyboard monitor | evdev reader on `/dev/input`, opt-in, needs the `input` group |
| File search | Spotlight and own crawl | own index crawl (Tinycast's design), `plocate` for the first pass when present |
| System actions | AppleScript, IOKit | `systemctl`, `loginctl`, `hyprctl dispatch`, `wpctl`, `brightnessctl`, `bluetoothctl` |
| Volume HUD | CoreAudio | PipeWire via `wpctl` |
| Calendar | EventKit | Google Calendar API over OAuth (CalDAV as a second provider) |
| Camera | AVFoundation | PipeWire camera portal, V4L2 fallback |
| Dictation | Core ML Parakeet and Qwen3-ASR in a helper | the same models through ONNX Runtime in a helper process, PipeWire capture |
| Clipboard OCR | Vision in a helper | Tesseract in a helper process |
| AI | Apple Foundation Models plus providers | OpenRouter and the other HTTP providers; Ollama for local models |
| Cloud sync | CloudKit | a sync folder (Syncthing, Nextcloud or any synced directory), same encrypted record format |
| Settings storage | `UserDefaults` plus `~/.config/tinycast/settings.json` | `$XDG_CONFIG_HOME/buddycast/settings.json`, same JSON format, plus internal state under `$XDG_STATE_HOME/buddycast` |
| Secrets | Keychain | Secret Service (`org.freedesktop.secrets`) |
| Deep links | `tinycast://` URL scheme | `buddycast://`, registered as an `x-scheme-handler` |
| Launch at login | `SMAppService` | systemd user unit |
| Updates | Sparkle-style signed feed | GitHub Releases, signature checked the same way |
| Uninstall | app bundle plus leftovers | pacman, Flatpak and AppImage, with leftover scan of XDG paths |
| Menu search | AX menu bar | `com.canonical.dbusmenu` for apps that export a menu |
| Raycast extensions | JavaScriptCore with `RaycastRuntime.generated.js` | the same runtime file on an embedded JS engine, Node APIs supplied by a Bun sidecar |
| Tray items | `NSStatusItem` | StatusNotifierItem (Rune `Tray`) |

## Features with no Linux counterpart

- **Apple Shortcuts.** The Shortcuts app does not exist on Linux. Custom Commands covers the same
  need, so the Apple Shortcuts category is dropped.
- **Menu search** works only for apps that export a D-Bus menu (Qt and KDE apps, GTK apps with
  `appmenu-gtk-module`). Others show no menu items.
- **Input source switching per palette session.** Wayland gives clients no way to set the layout.
  BuddyCast switches through `hyprctl switchxkblayout` on Hyprland only.

## Phases

Each phase ends with BuddyCast running on Hyprland, checked by screenshots and an e2e recording.

1. **Foundation.** Workspace, licensing, theme tokens, XDG paths, settings file, the palette overlay
   with blur, toggle over the socket, the search field and the row list.
2. **Launcher.** App index, ranking and learned ranking, favorites, aliases, hiding, system
   actions, quicklinks, custom commands, calculator, emoji, dictionary, deep links.
3. **Desktop.** Clipboard history, paste, snippets, text injection, file search, window management,
   layouts, rooms, window switcher, hotkeys.
4. **Windows.** Settings window, Notes, AI chat and Quick AI, quick actions, MCP, backup,
   onboarding, About with the AGPL notices, updates.
5. **Services.** Calendar and meetings, camera, dictation, cloud sync, uninstall, menu search.
6. **Extensions.** The Raycast extension runtime, store and import.
