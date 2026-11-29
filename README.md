# dns-switcher

A fast terminal UI to switch DNS providers on Linux, written in Rust.

![demo](demo.gif)

Built on an event-driven loop that only redraws when something changes, so it sits at
roughly 0% CPU while idle.

## Features

- **Multi-profile DNS Support**: Switch between resolver variants (e.g., Cloudflare *Standard*, *Security*, and *Family*; AdGuard *Default* and *Family*) with a single keypress
- **Unified TOML Configuration**: Full control over all presets and custom resolvers via `~/.config/dns-switcher/config.toml`
- **In-App Config Editor**: Press `e` to edit configuration directly in `$EDITOR` with automatic live reloading
- **Latency Testing**: Real-time probe to see which resolver responds fastest before applying
- **Automatic Detection**: Detects the current active system DNS on startup
- **Responsive Terminal UI**: Adapts smoothly to narrow or compact terminal windows; keyboard-driven, vim-friendly navigation

## Requirements

- Linux with `systemd-resolved`
- `iwd` (Wi-Fi handling)
- `polkit` (privilege elevation when applying changes)

## Install

**Arch Linux (AUR):**
```bash
yay -S dns-switcher
```

**Other distributions (install script):**
```bash
curl -sSL https://raw.githubusercontent.com/IovAnto/dns-switcher/main/install.sh | bash
```

**From source (requires Rust):**
```bash
git clone https://github.com/IovAnto/dns-switcher.git
cd dns-switcher
cargo build --release
sudo install -Dm755 target/release/dns-switcher /usr/local/bin/dns-switcher
```

## Usage

```bash
dns-switcher
```

### Keyboard Shortcuts

| Key | Action |
|-----|--------|
| `↑` `↓` / `k` `j` | Move selection |
| `←` `→` / `Tab` | Switch provider profile (e.g., Standard ↔ Security ↔ Family) |
| `Enter` | Apply the selected provider and profile |
| `t` | Run latency test |
| `e` | Open `config.toml` in `$EDITOR` (live reloads on exit) |
| `a` | Add a custom provider |
| `d` / `Delete` | Delete the selected provider |
| `r` | Reset DNS to ISP default |
| `R` | Reset configuration file to default template |
| `h` | Toggle help |
| `q` / `Esc` | Quit |

### CLI Options

```bash
dns-switcher --help           # Show CLI options
dns-switcher --config         # Print path to config.toml
dns-switcher --edit           # Open config.toml in $EDITOR directly
dns-switcher --reset-config   # Reset config.toml to the default template
```

## Built with

Rust · [ratatui](https://github.com/ratatui/ratatui) · [crossterm](https://github.com/crossterm-rs/crossterm) · [tokio](https://tokio.rs)

## License

MIT
