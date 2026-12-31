<p align="center">
  <b>English</b> · <a href="README_RU.md">Русский</a>
</p>

<p align="center">
  <a href="https://github.com/savvhurt/V-AutoClicker/releases">
    <img src="https://img.shields.io/github/downloads/savvhurt/V-AutoClicker/total?style=for-the-badge&color=brightgreen&label=DOWNLOADS" alt="Downloads">
  </a>
  <a href="https://github.com/savvhurt/V-AutoClicker/releases/latest">
    <img src="https://img.shields.io/github/v/release/savvhurt/V-AutoClicker?style=for-the-badge&color=blue&label=VERSION&sort=semver" alt="Version">
  </a>
  <a href="https://github.com/savvhurt/V-AutoClicker/stargazers">
    <img src="https://img.shields.io/github/stars/savvhurt/V-AutoClicker?style=for-the-badge&color=yellow" alt="Stars">
  </a>
  <a href="https://github.com/savvhurt/V-AutoClicker/blob/main/LICENSE">
    <img src="https://img.shields.io/github/license/savvhurt/V-AutoClicker?style=for-the-badge&color=orange&label=LICENSE" alt="License">
  </a>
</p>

<div align="center">

# V-AutoClicker

**Fast, minimal, lightweight autoclicker for Windows and Linux — written in Rust.**<br>
Native input · six click modes · 15 themes · one small binary.

[Download](https://github.com/savvhurt/V-AutoClicker/releases/latest) ·
[Installation](INSTALLATION.md) ·
[CLI](#cli) ·
[Build](INSTALLATION.md#build-from-source-all-platforms)

<img src="docs/gui.png" alt="V-AutoClicker interface" width="460">

</div>

## Why V-AutoClicker

- **Fast and light** — native input, software-rendered GUI, no drivers and no
  admin rights required. The release binary is about 12 MB; the GUI uses about
  23 MB of RAM and the CLI daemon about 7 MB.
- **No GPU required** — the interface renders in software; themes, decoded
  backgrounds and glass geometry are cached, and a hidden window stops rendering.
- **Six languages** — English, Русский, Deutsch, Français, Español and Português,
  with automatic DPI scaling and an interface scale from 75% to 150%.
- **One binary** — no arguments opens the GUI; subcommands drive the same daemon
  from the CLI.

## Highlights

| Area | What you get |
|---|---|
| **Clicking** | `0.2–1000` CPS, hold time, jitter, start delay, click limit and a time limit with live countdown and optional ETA. Pause/resume keeps the session and freezes the timer. |
| **Modes** | Cursor, Point, Sequence (up to 16 points), Random and Keys, plus **Hold mode** that presses the chosen button once and keeps it down until you stop. |
| **Input** | Left, right, middle, back and forward mouse buttons; single, double or triple clicks; keyboard keys with Ctrl/Alt/Shift/Win modifiers. |
| **Targets** | Fixed coordinates, up to 16 sequence points, random points across every monitor, and `0–500` px random spread. Quick target buttons use screen centre, active-window centre or the clipboard. |
| **Settings** | Redesigned modal with sidebar tabs — **Hotkeys, Interface, Behavior, Updates, System** — cross-tab search, live-apply controls and the app version in the lower-left corner. |
| **Sliders** | Every slider — speed (`1–1000` CPS), hold time (`1–5000` ms), random interval, delay, jitter, spread and percentages — uses a linear scale across its range. |
| **Profiles** | Rename, duplicate, export and import portable `.toml` profiles; switch profiles in one click from **Settings → System**. |
| **Themes** | 15 built-in palettes including **Liquid Glass**, light/dark filters, custom themes with accent, glass, transparency and image backgrounds, portable theme import/export and a high-contrast mode. |
| **Desktop** | Global toggle and hold-to-click hotkeys, system tray, autostart, minimize to tray and always-on-top (Windows/X11). |
| **Updates** | In-app GitHub update checks with SHA-256 verification and optional automatic updates. |
| **Assistant** | Experimental local assistant in the Unified layout: change settings by phrase, ask about the active setup, run read-only diagnostics and undo changes. No network or administrator rights. |

Clicks are injected with `SendInput` on Windows and `/dev/uinput` on Linux
(Wayland and X11).

## What's new in 0.17

- **Redesigned Settings** — a wider, fuller modal with a navigable sidebar,
  section descriptions, cross-tab search, full-height cards and the version
  displayed in the lower-left corner.
- **Cleaner panels** — removed the redundant `TARGET & MODE` and
  `CLICK PARAMETERS` headings to give the workbench more room.
- **Time limit** — removed preset buttons; enter any duration directly in
  seconds (stored as `duration_secs`, compatible with existing configs).
- **Linear sliders** — speed, hold time and every other slider map linearly
  across their ranges, so dragging is predictable and values are easy to reach.
- **Refreshed docs** — compact English and Russian READMEs plus updated
  installation and packaging references.

## Download

| Platform | Archive |
|---|---|
| Windows 10/11 x86_64 | `v-autoclicker-windows-x86_64.zip` |
| Linux x86_64 | `v-autoclicker-linux-x86_64.tar.gz` |

Grab the latest archive from
[GitHub Releases](https://github.com/savvhurt/V-AutoClicker/releases/latest).
Both contain the binary, `README.md`, `README_RU.md`, `INSTALLATION.md` and
`FONT-LICENSE.txt`. See [INSTALLATION.md](INSTALLATION.md) for step-by-step
setup, `/dev/uinput`, updates, removal and distribution packages.

## Platforms

### Windows 10/11

- Extract the archive and run `v-autoclicker.exe`; no installer is needed.
- Record the global hotkey and optional hold-to-click hotkey in
  **Settings → Hotkeys**; changes apply live.
- **Minimize to tray**, **Start at login** and **Always on top** live in
  **Settings → Behavior**.
- The tray menu controls Start/Stop, Pause/Resume, profiles, Show and Exit.
- Elevated windows and some anti-cheat systems may ignore synthetic input.

### Linux (X11 and Wayland)

- Install the `udev` rule or add your user to the `input` group for
  `/dev/uinput` and device-based shortcuts; details are in
  [INSTALLATION.md](INSTALLATION.md#linux-generic-archive).
- **Tray and autostart** use StatusNotifierItem/DBusMenu and
  `~/.config/autostart/v-autoclicker.desktop`. With minimize-to-tray enabled,
  autostart launches hidden.
- **Hotkeys** use X11 key grabs on X11 and the desktop `GlobalShortcuts` portal
  on Wayland (KDE Plasma, GNOME 48+, Hyprland and other portal hosts), with a
  non-consuming `/dev/input/event*` fallback and compositor bindings as the last
  resort. Example for niri:

  ```kdl
  binds {
      Mod+Alt+C { spawn "v-autoclicker" "toggle"; }
  }
  ```

  In compositor mode create a custom shortcut running `v-autoclicker toggle`.
- **Point, Sequence and Random** modes move the cursor with `XWarpPointer`;
  they work on X11/XWayland, not native Wayland windows, where **Screen** and
  **Window** quick targets are disabled and a notice is shown.
- **Keys mode** repeats a keyboard key (with optional modifiers) through the
  same virtual input device; **Hold mode** keeps the selected mouse button down
  until stopped or until the time limit expires.

## CLI

```bash
v-autoclicker                 # open the GUI
v-autoclicker toggle          # start the daemon if needed and toggle clicking
v-autoclicker on              # start clicking
v-autoclicker off             # stop clicking
v-autoclicker pause           # suspend the running session
v-autoclicker resume          # continue a paused session
v-autoclicker status          # state, measured CPS and hotkeys
v-autoclicker status --json   # same state as JSON for scripts
v-autoclicker profiles        # presets and custom profiles from gui.toml
v-autoclicker backup DIR      # copy gui.toml and backgrounds/ into DIR
v-autoclicker restore DIR     # restore gui.toml and backgrounds/ from DIR
v-autoclicker quit            # stop the daemon
v-autoclicker daemon --detach # background daemon
```

One-off run (`Ctrl+C` stops):

```bash
v-autoclicker run --cps 50 --button left --hold-ms 10
v-autoclicker on --cps 100 --button right --limit 200 --delay-ms 1500
v-autoclicker on --cps 20 --multi-click 2 --x 640 --y 360
v-autoclicker on --button left --hold-button
v-autoclicker on --duration-secs 30
v-autoclicker on --profile gaming
```

`--profile NAME` loads all click settings from `gui.toml` and conflicts with the
click flags below.

| Option | Default | Description |
|---|---:|---|
| `--profile NAME` | - | Load click settings from `gui.toml` |
| `--cps N` | `50` | Clicks per second, `0.2–1000` |
| `--button left\|right\|middle\|back\|forward` | `left` | Mouse button |
| `--spread-px PX` | `0` | Random offset around Point/Sequence/Random targets, `0–500` |
| `--hold-ms MS` | `10` | Button hold time, `0.1–5000` |
| `--jitter-pct PCT` | `0` | Random interval deviation, `0–100` |
| `--limit N` | `0` | Clicks per session; `0` means unlimited |
| `--delay-ms MS` | `0` | Delay before a new session, `0–10000` |
| `--multi-click N` | `1` | Clicks per pulse: `1`, `2` or `3` |
| `--x X`, `--y Y` | - | Fixed point; both are required together |
| `--hold-button` | - | Hold the selected button down until toggled off |
| `--duration-secs SECS` | - | `on` and `run`: stop after N seconds |
| `--hotkey COMBO` | `ctrl+alt+c` | Global toggle hotkey |
| `--hold-hotkey COMBO` | - | Hold-to-click key |
| `--detach` | - | `daemon` only: continue in the background |
| `--json` | - | `status` and `profiles` only: machine-readable output |

Sequence and random intervals are configured in the GUI. `status --json` prints
`{"running":false}` when the daemon is not running.

## GUI, sessions and profiles

The GUI has two layouts:

- **Simple** — a compact Start/Stop screen with the session state, mouse button
  (or key in Keys mode) and speed slider. In Random mode the slider controls the
  random interval; in Hold mode it is replaced by a short reminder.
- **Unified** (default) — a single-page workbench with click controls in two
  columns, a top session bar, session history, and the redesigned **Settings**
  dialog.

All sliders, including speed (`1–1000` CPS), hold time, random interval, delay,
jitter and spread, map linearly across their ranges so dragging is predictable.
Exact values can also be typed into the adjacent field. The layout switch and
the **Always on top** pin sit in the top-right corner of the session card; the
choice is saved in `gui.toml`.

Settings apply live while clicking. The **Time limit** is entered directly in
seconds (`0` disables it, saved as `duration_secs`); the countdown appears in the
Unified metrics or Simple hero line, and changing it during a session restarts
the countdown. Pausing freezes the countdown, delay and click count and releases
any held button or key; resuming continues the same session. Session history
keeps the last 10 finished sessions with clicks, elapsed time, average CPS and
stop reason.

Profiles store every click parameter (speed, button, hold, jitter, limit, time
limit, delay, multi-click, mode, points and intervals); theme, language, scale
and hotkeys stay global. Use **Save**, **Save as…**, **Rename**, **Duplicate**,
**Export…** and **Import…** in **Settings → System**. Old flat `[[profiles]]`
sections from 0.9.x are migrated automatically.

## Themes and assistant

- **15 built-in themes** — Paper, Sand, Contrast, Rose, Lavender, Glacier, Mint
  and Liquid Glass (light); Graphite, Ocean, Forest, Nord, Ember, Plum and Wine
  (dark).
- **Custom themes** — choose any built-in base, add an accent, glass and
  transparency, and use a solid colour or PNG/JPEG/WebP background with
  cover/contain/centre fit. Export and import portable `.toml` themes with
  optional image sidecars; at most 64 custom themes are kept.
- **High contrast** overlays a solid accessible palette without changing your
  theme selection, and **Random theme on startup** picks a different theme each
  launch.
- **Local assistant** (experimental, Unified layout, **Settings → System**) —
  describe a change such as “speed 12 cps”, “theme ocean” or “time limit 60 s”;
  it works offline in all six languages, handles several changes in one message,
  and asks for confirmation before risky changes such as hotkeys, language,
  layout, profiles or clearing history. Quick actions include **What can you
  do**, **Explain settings**, **Diagnostics**, **Start/Stop** and **Undo**.

```toml
# Example exported custom theme
format = 1
name = "Night"
base = "ocean"
accent = "#3a7bd5"
glass = true
transparency = 15          # 0-50 %, extra glass transparency
background = "image"       # none, color or image
background_image = "Night.png"
fit = "cover"              # cover, contain or center
dim = 20
```

## Config, backups and updates

Settings live in `gui.toml` and save automatically:

- Linux: `~/.config/v-autoclicker/gui.toml`
- Windows: `%APPDATA%\V-AutoClicker\gui.toml`

Set `V_AUTOCLICKER_CONFIG_DIR` to relocate the whole configuration folder.
**Backup** and **Restore** (or `v-autoclicker backup DIR` / `restore DIR`) copy
`gui.toml` and `backgrounds/` atomically to or from any plain folder. Existing
`gui.toml` files, profiles, hotkeys, themes and languages remain compatible.

**Settings → Updates** checks GitHub, verifies `SHA256SUMS` and installs a new
version in place; on Linux the executable's directory must be writable. An
optional startup check can install updates automatically and restart the app.
Development builds can check but not install updates.

## Build from source

See [INSTALLATION.md](INSTALLATION.md#build-from-source-all-platforms) for
requirements, per-distribution dependencies, CLI-only builds and Windows
cross-compiling. Packages are included for Gentoo, Void Linux, NixOS and AUR.

## License

MIT. Fonts are distributed under their own license — see `FONT-LICENSE.txt`.
