# monatra

Terminal UI multi-monitor manager in Rust for Niri and Lniri.

## Features

- Proportional 2D layout canvas for 2 or more screens
- Snap positioning (left-of, right-of, above, below) and free x/y pixel nudging
- Mode (resolution and refresh rate), scale, rotation/transform, and enable/disable controls
- 12-second auto-revert confirmation when applying changes
- Named layout profiles stored in `~/.config/monatra/profiles.json`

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
monatra --dry-run        # Preview commands without applying
```

## TUI Keybindings

- `Tab` / `n` / `p`: select next or previous monitor
- `Arrows` or `h/j/k/l`: move position by 10px (`H/J/K/L` for 50px)
- `s` then `Left/Right/Up/Down`: snap selected monitor relative to anchor
- `0`: normalize origin to `0, 0`
- `m` / `M` or `[` / `]`: cycle resolution and refresh rate
- `+` / `-`: adjust scale
- `t`: cycle transform/rotation
- `e`: enable or disable output
- `a`: apply layout (12s countdown; `y`/`Enter` to confirm, `n`/`Esc` to revert)
- `w` / `o`: save or load profile in `~/.config/monatra/profiles.json`
- `r`: refresh outputs
- `q`: quit
