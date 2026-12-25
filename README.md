# monatra

Terminal UI multi-monitor manager in Rust for Niri and Lniri.

<div align=center>
<img width="1342" alt="monatra" src="https://github.com/user-attachments/assets/7b88c794-6ba8-4fec-b789-37227c3c0256" />
</div>

## Features

- Proportional 2D layout canvas for 2 or more screens
- Snap positioning (left-of, right-of, above, below) and free x/y pixel nudging
- Mode (resolution and refresh rate), scale, rotation/transform, and enable/disable controls
- 12-second auto-revert confirmation when applying changes
- Named layout profiles stored in `~/.config/monatra/profiles.json`
- Apps/Windows view to move, focus, fullscreen, or close apps across screens
- Audio output switcher (laptop speakers, headphone jack, TV HDMI, Bluetooth) via `pactl`, moving active streams automatically
- Hotplug watcher (`--watch`) to auto-apply matching saved profiles on connect/disconnect

## Install

Using the installer script (supports `rolling` from `main` or `latest` stable release):

```sh
curl -fsSL https://raw.githubusercontent.com/TattvaOrg/monatra/main/install.sh | sh
```

Or build from source:

```sh
cargo build --release
install -Dm755 target/release/monatra ~/.local/bin/monatra
```

## CLI Usage

```sh
monatra                  # Launch interactive TUI
monatra --list           # List connected outputs
monatra --profile tv     # Apply saved profile
monatra --watch          # Auto-apply matching profile on hotplug
monatra --dry-run        # Preview commands without applying
```

## TUI Keybindings

Layout view:
- `Tab` / `n` / `p`: select next or previous monitor
- `Arrows` or `h/j/k/l`: move position by 10px (`H/J/K/L` for 50px)
- `s` then `Left/Right/Up/Down`: snap selected monitor relative to anchor
- `0`: normalize origin to `0, 0`
- `m` / `M` or `[` / `]`: cycle resolution and refresh rate
- `+` / `-`: adjust scale
- `t`: cycle transform/rotation
- `e`: enable or disable output
- `a`: apply layout (12s countdown; `y`/`Enter` to confirm, `n`/`Esc` to revert)
- `v`: open Apps/Windows view
- `r`: switch audio output (speakers, headphones, HDMI TV, Bluetooth)
- `w` / `o`: save or load profile in `~/.config/monatra/profiles.json`
- `R`: refresh outputs
- `q`: quit

Apps/Windows view (`v`):
- `Up` / `Down` or `j` / `k`: select open app window
- `Left` / `Right` or `Tab`: select target screen
- `Enter` / `Space`: move app to target screen
- `f`: focus app
- `F`: toggle fullscreen
- `x`: close app
- `r`: switch audio output
- `R`: refresh apps and screens
- `v` / `Esc`: return to Layout view

Audio view (`r`):
- `Up` / `Down` or `j` / `k`: select System Default or an individual playing audio stream
- `Left` / `Right` or `Tab`: select output device (Speakers, Headphones, HDMI TV, Bluetooth)
- `Enter` / `Space`: route selected stream (or set System Default)
- `a`: move all streams to selected device
- `R`: refresh streams and devices
- `r` / `Esc`: return to Layout view
