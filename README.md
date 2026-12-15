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

**A fast, minimal, lightweight autoclicker written on Rust for Windows and Linux.**<br>
Native input, six click modes, fifteen themes, one small binary.

[Download](https://github.com/savvhurt/V-AutoClicker/releases/latest) ·
[CLI](#cli) ·
[Build from source](#build-from-source)

<img src="docs/gui.png" alt="V-AutoClicker interface" width="420">

</div>

## Highlights

- **0.2-1000 CPS** with hold duration, jitter, start delay and a per-session limit.
- **Cursor, Point, Sequence, Random and Keys modes** - click where the mouse
  is, at fixed coordinates, through up to 16 points in order, at random points
  across the whole desktop, or repeat a key with optional modifiers.
- **Hold mode** - press down the left, right or middle button and keep it held
  until you press the hotkey or stop, then release it.
- **Quick targets** - fill the point from the screen centre, the centre of the
  previously active window, or coordinates copied to the clipboard; copy the
  current point back with one click.
- **Simple and Advanced layouts** - a compact Start/Stop panel or the full
  tabbed interface, switchable at any time.
- **Local assistant (experimental)** - enable it in **System > Experimental**
  (Advanced mode), then describe a setting such as "speed 12 cps" or
  "theme ocean" in the chat. A tiny sequence network trained locally on this
  device maps the request to the normal controls; it works in all six
  languages, ignores filler words and small typos, accepts several changes in
  one message ("speed 20 and theme ocean") and remembers the previous question
  and setting for short answers ("speed", then "12"). Risky changes such as
  hotkeys, language, layout switches and profiles ask for confirmation first;
  **Why?** shows the intent, confidence and parsed changes, and typing "undo"
  in the chat restores the previous state. It needs no network and keeps its
  weights only in memory.
- **Eyedropper** for capturing coordinates; single, double and triple clicks.
- **Click profiles** with portable `.toml` export and import, and one-click
  switching in the System tab.
- **Global hotkeys** on Windows, compositor bindings on Linux.
- **Hold-to-click** on Windows with a second hotkey.
- **Autostart** on both platforms, plus optional **minimize to tray** on Windows
  with Start/Stop and profile switching from the tray menu.
- **Always on top** on Windows and X11, with a pin next to the layout switch.
- **Built-in updates**: the System tab checks GitHub, verifies the SHA-256 and
  installs a new version in place.
- **15 themes**, including **Liquid Glass**, plus named custom themes with
  their own accent, glass and background image; six interface languages and
  automatic DPI scaling.
- **One binary**: no arguments opens the GUI, subcommands stay on the CLI.
- **Small footprint**: the release binary is about 12 MB, the GUI uses about
  23 MB of RAM, and the CLI daemon about 7 MB. X11 starts in milliseconds and
  idle polling never busy-loops.
- Settings live in `gui.toml` and are saved automatically.

Clicks are injected by the OS: `SendInput` on Windows, `/dev/uinput` on Linux
(Wayland and X11). No drivers and no administrator rights required.

## Download

Grab the latest archive from the
[releases page](https://github.com/savvhurt/V-AutoClicker/releases/latest):

| Platform | Archive |
|---|---|
| Windows 10/11 x86_64 | `v-autoclicker-windows-x86_64.zip` |
| Linux x86_64 | `v-autoclicker-linux-x86_64.tar.gz` |

Both archives contain the binary, this README, `README_RU.md` and
`FONT-LICENSE.txt`.

## Linux

### Quick install

```bash
tar -xzf v-autoclicker-linux-x86_64.tar.gz
mkdir -p ~/.local/bin
install -m 755 v-autoclicker-linux-x86_64/v-autoclicker ~/.local/bin/
```

Make sure `~/.local/bin` is in `PATH`, then run:

```bash
v-autoclicker
```

### AUR

Arch and CachyOS users can install from the AUR:

```bash
yay -S v-autoclicker-bin   # latest stable prebuilt release
# or
yay -S v-autoclicker-git   # built from the current main branch
```

Both packages provide `v-autoclicker`, conflict with each other, and install
the executable as `/usr/bin/v-autoclicker`, a desktop entry, the scalable icon,
the `uinput` udev rule and a modules-load entry. The `-git` package tracks new
commits between releases; `-bin` stays on the latest stable tag. Keep system
installs updated with your AUR helper rather than replacing the packaged binary
through the in-app updater.

### Allow access to `/dev/uinput`

```bash
test -w /dev/uinput && echo "uinput: writable"
```

If the check fails, load the module and add a udev rule:

```bash
sudo modprobe uinput
```

Create `/etc/udev/rules.d/99-uinput.rules`:

```udev
KERNEL=="uinput", SUBSYSTEM=="misc", MODE="0660", GROUP="input", TAG+="uaccess"
```

Then reload the rules and log in again:

```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
```

On CachyOS/niri access is usually configured through ACL; after a kernel update
you may need `sudo modprobe uinput` again.

### Autostart and hotkey

Enable **Start at login** in the **System** tab. The app writes
`~/.config/autostart/v-autoclicker.desktop`, installs a launcher entry and a
256×256 icon.

On Wayland global keys belong to the compositor. **niri** example:

```kdl
binds {
    Mod+Alt+C { spawn "v-autoclicker" "toggle"; }
}
```

For GNOME or KDE create a custom shortcut with the command `v-autoclicker toggle`.
Do not use `Mod+Shift+C` in niri: it is already bound to `center-column`.

### Point, sequence and random modes

Point, sequence and random modes use `XWarpPointer`. They work on X11 and
XWayland but not in native Wayland windows; the GUI shows a notice on Wayland.

Random mode ignores CPS, hold, jitter and multi-click: it simply waits for the
**Random interval** (10-60000 ms) and clicks once at a random point. The button,
session limit and start delay still apply. Points are kept 8 px away from the
edges and cover every monitor, including negative virtual-desktop coordinates.

Under the point coordinates, **Screen** and **Window** fill the point with the
centre of the virtual desktop or of the topmost non-V-AutoClicker window.
**Paste** reads `x, y` from the clipboard and **Copy** writes the current point
back. The quick targets use the same X11 geometry as point mode, so on Wayland
Screen and Window are disabled with the usual notice; Paste and Copy still
work.

### Keys mode

Keys mode repeats a key instead of a mouse button. Click the key field and press
the key you want to repeat, or tick Ctrl, Alt, Shift and Win below it. CPS,
jitter, the session limit and the start delay work as usual; target, hold and
multi-click do not apply. On Linux the key is sent through the same virtual
input device as the mouse; on Windows it uses `SendInput`.

### Hold mode

Hold mode does not repeat clicks. It presses the chosen button once and keeps it
down until you stop: press the power button or the global toggle hotkey again,
and the button is released. CPS, hold time, jitter, multi-click and the session
limit are ignored; the start delay still applies. Choose it in the **Mode**
segment or pass `--hold-button` on the command line.

## Windows

### Quick start

1. Download and extract `v-autoclicker-windows-x86_64.zip`.
2. Run `v-autoclicker.exe`. The GUI opens.
3. Press the power button, or use the default hotkey **Ctrl+Alt+C**.

No installer, drivers or administrator rights are needed. SmartScreen may warn
about an unsigned binary.

### Hotkeys, tray and autostart

- The global hotkey is recorded on the **Hotkeys** tab and applied live.
- A second key can start clicking while held (**hold-to-click**).
- **Minimize to tray** hides the window when it is closed instead of quitting;
  the minimize button still uses the taskbar.
- The tray menu works without opening the window: **Start**/**Stop** controls
  the current session, **Profiles** switches presets and custom profiles, and
  **Show** restores the window. **Exit** always stops the daemon.
- **Start at login** writes the per-user value `V-AutoClicker` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

### Windows limitations

- Elevated windows and games ignore input from a non-elevated process (UIPI).
  The GUI warns at startup and can restart itself as administrator.
- Some anti-cheat systems block synthetic input.
- If the process is force-killed, the mouse button may stay pressed. Stop with
  `off`, `quit` or the hotkey instead.

## CLI

```bash
v-autoclicker                 # open the GUI
v-autoclicker toggle          # start the daemon if needed and toggle clicking
v-autoclicker on              # start clicking
v-autoclicker off             # stop clicking
v-autoclicker status          # state, measured CPS and hotkeys
v-autoclicker quit            # stop the daemon
v-autoclicker daemon --detach # background daemon
```

One-off run (Ctrl+C stops):

```bash
v-autoclicker run --cps 50 --button left --hold-ms 10
v-autoclicker on --cps 100 --button right --limit 200 --delay-ms 1500
v-autoclicker on --cps 20 --multi-click 2 --x 640 --y 360
v-autoclicker on --button left --hold-button
```

| Option | Default | Description |
|---|---:|---|
| `--cps N` | `50` | Clicks per second, `0.2-1000` |
| `--button left\|right\|middle` | `left` | Mouse button |
| `--hold-ms MS` | `10` | Button hold time, `0.1-5000` |
| `--jitter-pct PCT` | `0` | Random interval deviation, `0-100` |
| `--limit N` | `0` | Clicks per session; `0` means unlimited |
| `--delay-ms MS` | `0` | Delay before a new session, `0-10000` |
| `--multi-click N` | `1` | Clicks per pulse: `1`, `2` or `3` |
| `--x X`, `--y Y` | - | Fixed point; both are required together |
| `--hold-button` | - | Hold the selected button down until toggled off |
| `--duration-secs SECS` | - | `run` only: stop after N seconds |
| `--hotkey COMBO` | `ctrl+alt+c` | Windows only, applied live |
| `--hold-hotkey COMBO` | - | Windows hold-to-click key |
| `--detach` | - | `daemon` only: continue in the background |

Sequence and random mode intervals are configured in the GUI.

## GUI and themes

The GUI has two layouts. **Simple** keeps only Start/Stop, the session state,
the mouse button (the configured key in Keys mode) and the speed slider on one
compact screen; in Random mode the speed slider becomes the random interval,
and in Hold mode it is replaced by a short reminder that the button stays down
until you stop. **Advanced** is the full interface with the **Clicks**, **Mode**,
**Hotkeys** and **System** tabs. The
Simple/Advanced button sits in the top-right corner of the session report card,
and the choice is saved in `gui.toml`. The pin beside it toggles **Always on
top**; the same switch is available in the **System** tab.

Always on top is supported on **Windows** and **Linux/X11**. On Wayland the
compositor owns window stacking (and niri has no always-on-top action), so the
control is hidden there instead of silently doing nothing.

<p align="center">
  <img src="docs/gui-simple.png" alt="V-AutoClicker Simple mode" width="380">
</p>

Settings apply live, including while clicking.

The window opens at 400×225 in Simple and 440×520 in Advanced (440×580 on
Linux, where the daemon footer takes the extra row). A tiling compositor may
override this: on **niri** the GUI is tiled by default, so the compact size only
applies when the window floats. To keep it at the designed size, add:

```kdl
window-rule {
    match app-id="v-autoclicker"
    open-floating true
}
```

### Profiles

<p align="center">
  <img src="docs/gui-profiles.png" alt="Click profiles in the System tab" width="420">
</p>

The **System** tab starts with a profile selector. A profile stores every click
parameter: speed, button, hold, jitter, limit, delay, multi-click, mode, points
and intervals. Theme, language and hotkeys stay global, so switching profiles
never changes how the window looks or how the shortcut works.

- One read-only **Default** preset, plus any profiles you create.
- **Save** updates the selected user profile; **Save as…** creates a new one.
- **Export…** writes the current settings to any file path. A `.toml` extension
  is added automatically and an existing file is replaced after a warning.
- **Import…** adds a profile from a file. A duplicate name gets a ` (2)` suffix.
- The line under the selector shows the current summary and a `modified` badge
  when the settings no longer match the selected profile.

The **System** tab also has **Random theme on startup**, which picks a different
theme from the built-in and custom themes each time the app starts. The theme
gallery has **All / Light / Dark** filters to narrow the cards.

<p align="center">
  <img src="docs/gui-themes.png" alt="Theme gallery with All, Light and Dark filters" width="420">
</p>

Profiles are stored inside `gui.toml`. An exported file is portable and looks
like this:

```toml
format = 1
name = "Gaming"

[settings]
cps = 10.0
button = "left"
hold_ms = 40.0
jitter_pct = 0.0
limit = 0
delay_ms = 0.0
multi_click = 1
mode = "cursor"
point_interval_ms = 100
random_interval_ms = 500
key = "space"
```

Old `gui.toml` files that still contain the flat `[[profiles]]` section from
0.9.x are migrated on load instead of being discarded.

Available themes:

| Light | Dark |
|---|---|
| Paper, Sand, Contrast, Rose, Lavender, Glacier, Mint, Liquid Glass | Graphite, Ocean, Forest, Nord, Ember, Plum, Wine |

The **Choose…** button opens a theme gallery with the built-in cards and a
**My themes** section. A custom theme can be based on any built-in palette and
gets its own name, accent colour, optional glass effect and background: a solid
colour or a PNG/JPEG/WebP image with cover/contain fit and dimming. Images are
copied into `backgrounds/` next to `gui.toml`, so moving the original file does
not break the theme. Custom themes are local to the machine and are not included
in profile export/import.

**Liquid Glass** is inspired by macOS and iOS: a bright multi-color backdrop
with translucent cards, thin white specular edges, dark hairlines and rounded
"pill" controls. The glass is simulated inside the app, so it does not depend on
OS blur and looks the same on every compositor.

Hover a control or its row to see its description; warnings, errors and
session status stay visible under the controls instead of hiding in a tooltip.

<p align="center">
  <img src="docs/gui-glass.png" alt="V-AutoClicker Liquid Glass theme" width="420">
</p>

Languages: Auto, English, Русский, Deutsch, Français, Español, Português.
Auto follows the system locale and falls back to English.

Settings are stored in:

- Linux: `~/.config/v-autoclicker/gui.toml`
- Windows: `%APPDATA%\V-AutoClicker\gui.toml`

### Updates

The **System** tab has a compact **Updates** section: the current version, the
check state and a **Check** action on one row, and a
**Check update at startup** switch (enabled by default) on the next. The check
reads the latest GitHub release. A failing startup check stays silent; only a
manual check shows the error.

When a newer version exists, **Release notes** opens the GitHub page and
**Install update** downloads the raw binary and verifies it against the
published `SHA256SUMS` file. Installing asks for confirmation, stops clicking,
shuts the daemon down and restarts the app with the new binary:

- On Linux the running executable is replaced atomically. Its directory must be
  writable; for example, installing to `/usr/local/bin` without permission
  reports an error instead of asking for a password.
- On Windows the running `.exe` is renamed aside, the new one is put in its
  place, and the leftover file is removed on the next launch. SmartScreen may
  warn because the binary is not code-signed.

Development builds (`cargo run`) can check for updates but cannot install them.

## Build from source

Requires Rust 1.92+ for the GUI (the CLI builds on older versions).

```bash
git clone https://github.com/savvhurt/V-AutoClicker.git
cd V-AutoClicker
cargo build --release --features gui
```

CLI only:

```bash
cargo build --release
```

The binary is at `target/release/v-autoclicker` (`v-autoclicker.exe` on Windows).

### Linux build dependencies

| Distribution | Command |
|---|---|
| Arch / CachyOS | `sudo pacman -S --needed base-devel pkgconf` |
| Debian / Ubuntu | `sudo apt install build-essential pkg-config` |
| Fedora | `sudo dnf install gcc make pkgconf-pkg-config` |
| openSUSE | `sudo zypper install -t pattern devel_basis` |

### Windows build dependencies

Install [Rust](https://rustup.rs) with the MSVC toolchain and
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with **Desktop development with C++**.

```powershell
rustup default stable-msvc
cargo build --release --features gui
```

### Cross-compiling for Windows from Linux

```bash
rustup target add x86_64-pc-windows-msvc
cargo install cargo-xwin
cargo xwin build --release --features gui --target x86_64-pc-windows-msvc
```

The result is
`target/x86_64-pc-windows-msvc/release/v-autoclicker.exe`.

## How it works

- Absolute `Instant` deadlines keep the schedule stable; a short spin-loop
  removes the last fraction of a millisecond.
- The mouse button is released on stop, Ctrl+C and daemon shutdown.
- A single daemon instance is controlled through a Unix socket or a Windows
  named pipe.
- Windows uses `SendInput`; Linux creates a virtual mouse through
  `/dev/uinput`, with X11 `XWarpPointer` for fixed-point movement.
- The GUI renders in software: no GPU driver or video memory required.
