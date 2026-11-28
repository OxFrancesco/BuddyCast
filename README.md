# BuddyCast

A command palette launcher for Linux on Wayland. BuddyCast is a port of
[Tinycast](https://github.com/abue-ammar/tinycast) by Abue Ammar, rewritten from Swift for macOS to
Rust with the [Rune](https://github.com/anomalyco/rune) UI framework.

The port is in progress. `docs/PORTING.md` lists every Tinycast feature, its Linux replacement and
the phase it lands in.

## Requirements

- A Wayland compositor with `wlr-layer-shell`. Blur needs `ext-background-effect-v1` (Hyprland 0.56
  or later, KWin 6.7 or later, niri 26.04 or later).
- Rust 1.99.1 (pinned in `rust-toolchain.toml`).

## Build and run

```sh
cargo build --release
./target/release/buddycast
```

The first launch starts BuddyCast and shows the palette. To summon it from a key, bind the toggle
command in your compositor. On Hyprland:

```
bind = SUPER, SPACE, exec, buddycast toggle
```

`buddycast show`, `buddycast hide` and `buddycast quit` work the same way.

## License

BuddyCast is free software under the GNU Affero General Public License v3 or later, the same terms
as Tinycast. See [LICENSE](LICENSE). [NOTICE.md](NOTICE.md) records what changed from Tinycast and
the third-party material BuddyCast includes. "Tinycast" and its icon belong to their owner and are
not used by this project.
