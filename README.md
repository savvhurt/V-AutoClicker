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
[Installation](INSTALLATION.md) ·
[CLI](#cli)

<img src="docs/gui.png" alt="V-AutoClicker interface" width="420">

</div>

## Highlights

- **0.2-1000 CPS** with hold duration, jitter, start delay, a per-session click
  limit and a time limit with a live countdown.
- **Pause and resume** keeps the current session, click count and frozen
  countdown, releasing a held button while paused. Quick time presets
  (30 s, 1 min, 5 min, 15 min), an optional ETA for click limits and a compact
  summary of the last 10 finished sessions round out session control.
- **Cursor, Point, Sequence, Random and Keys modes** - click where the mouse
  is, at fixed coordinates, through up to 16 points in order, at random points
  across the whole desktop, or repeat a key with optional modifiers.
- **Hold mode** - press down the left, right, middle, back or forward button
  and keep it held until you press the hotkey or stop, then release it.
- **Side buttons and position spread** - click with the mouse Back/Forward
  buttons (`BTN_SIDE`/`BTN_EXTRA` on Linux, `XBUTTON1`/`XBUTTON2` on Windows),
  and add a random pixel offset around each target in Point, Sequence and
  Random modes (`--spread-px`, `0-500`).
- **Quick targets** - fill the point from the screen centre, the centre of the
  previously active window, or coordinates copied to the clipboard; copy the
  current point back with one click.
- **Simple and Unified layouts** - a compact Start/Stop panel or a wide
  single-page workbench with a centered **Settings** dialog, switchable at any
  time. Controls fit the minimum window in all six languages, and long values
  are elided instead of stretching their rows.
- **Local assistant (experimental)** - in the Unified layout, enable it in
  **Settings > System > Experimental**, then describe a setting such as
  "speed 12 cps" or "theme ocean" in the chat. A tiny sequence network trained
  locally on this device maps the request to the normal controls; it works in all six
  languages, ignores filler words and small typos, accepts several changes in
  one message ("speed 20 and theme ocean") and remembers the previous question
  and setting for short answers ("speed", then "12"). It also understands
  "time limit 60 s", "interface scale 125%", "clear history" and pause/resume
  commands while
  keeping stop and hold separate. Risky changes such as
  hotkeys, language, layout switches, profiles and clearing session history ask
  for confirmation first;
  click **Apply** or answer "yes"/"no" in the chat. It can also answer
  read-only questions about the current speed, status, profile, settings and
  click count, explain the active setup field by field, and run a local
  read-only diagnostics check. The button row below the chat offers one-click
  **What can you do**, **Explain settings**, **Diagnostics**, **Start/Stop**
  and **Undo** actions. **Why?** shows the intent, confidence and parsed
  changes, typing "undo" restores the previous state, and **Copy diagnostics**
  copies the report. It needs no network, no administrator rights and keeps
  its weights only in memory.
- **Eyedropper** for capturing coordinates; single, double and triple clicks.
- **Click profiles** with rename and duplicate, portable `.toml` export and
  import, and one-click switching in **Settings > System**. Configuration
  backup and restore copy `gui.toml` and `backgrounds/` to a plain folder, and
  `V_AUTOCLICKER_CONFIG_DIR` relocates the configuration folder.
- **Global hotkeys** on Windows and Linux. X11 uses key grabs, Wayland prefers
  the desktop `GlobalShortcuts` portal, falls back to reading input devices,
  and finally to compositor bindings.
- **Hold-to-click** with a second hotkey on Windows, X11, portal and
  input-device backends.
- **Autostart and system tray** on Windows and Linux. Optional **minimize to
  tray** hides the window on close while the daemon keeps running. The tray
  menu offers Start/Stop, profile switching, Show and Exit; on Windows it also
  offers Pause/Resume. On Linux the tray uses StatusNotifierItem and DBusMenu
  (KDE, XFCE, GNOME AppIndicator, Waybar and similar hosts).
- **Always on top** on Windows and X11, with a pin next to the layout switch.
- **Built-in updates**: **Settings > Updates** checks GitHub, verifies
  the SHA-256 and installs a new version in place, with an optional automatic
  update after the startup check.
- **15 themes**, including **Liquid Glass**, plus named custom themes with
  their own accent, glass and background image; portable `.toml` theme
  import/export with an optional background sidecar, per-field reset to the
  base value and a saved **High contrast** mode; six interface languages and
  automatic DPI scaling.
- **One binary**: no arguments opens the GUI, subcommands stay on the CLI.
- **Small footprint**: the release binary is about 12 MB, the GUI uses about
  23 MB of RAM, and the CLI daemon about 7 MB. X11 starts in milliseconds and
  idle polling never busy-loops. Theme colours, decoded backgrounds and glass
  backdrop geometry are cached, and hiding the window stops rendering and
  slows background polling so hidden idle use stays light.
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

Both archives contain the binary, this README, `README_RU.md`,
`INSTALLATION.md` and `FONT-LICENSE.txt`. See
[INSTALLATION.md](INSTALLATION.md) for step-by-step setup.

## Linux

See [INSTALLATION.md](INSTALLATION.md#linux-generic-archive) for the archive,
`/dev/uinput` setup, updates and removal, plus distribution-specific notes for
Debian/Ubuntu, Fedora/RHEL/openSUSE and Arch/CachyOS.

### Autostart and hotkey

Enable **Minimize to tray** in **Settings > Behavior** to show the tray
icon, hide the window on close while clicking keeps running, and allow hidden
login startup. The Linux tray menu offers **Start**/**Stop**, **Profiles**,
**Show** and **Exit**. Closing the window (including a compositor `window-close`
keybind) hides it in the tray instead of quitting. The tray icon and menu use
the session StatusNotifierItem watcher and DBusMenu (KDE, XFCE, GNOME with
AppIndicator, Waybar and similar hosts). Left-click the icon or choose **Show**
to restore the window, and **Exit** to stop the daemon and quit. If no tray host
is available the option turns itself off and the app shows the reason instead of
leaving an unreachable tray icon.

Enable **Start at login** in **Settings > Behavior**. The app writes
`~/.config/autostart/v-autoclicker.desktop`, installs a launcher entry and a
256×256 icon. When minimize to tray is enabled, the autostart entry adds
`--hidden` so login starts the app directly in the tray.

On X11 the global toggle and hold-to-click hotkeys are recorded in
**Settings > Hotkeys** and applied live. Keys are resolved against the current
keyboard layout, and a combination already claimed by another application is
reported there.

On Wayland the same settings first ask the desktop `GlobalShortcuts` portal
(KDE Plasma, GNOME 48+, Hyprland and other portal hosts). The portal shows a
standard permission dialog; accept it to register the requested keys without
extra permissions. **Settings > Hotkeys** then shows the backend and the actual
keys bound by the desktop. If you cancel the dialog the app reports the error
and does not switch backends; record the hotkey again to retry. The portal
identifies the app by `io.github.savvhurt.VAutoClicker.desktop`; packaged builds
install it system-wide, while portable builds add a user entry in
`~/.local/share/applications` when the portal is first used.

If the portal has no `GlobalShortcuts` support, V-AutoClicker falls back to
reading `/dev/input/event*` without consuming key presses. That path needs the
packaged udev rule (or membership in the `input` group, see
[INSTALLATION.md](INSTALLATION.md#linux-generic-archive)). When neither portal
nor readable input devices are available, the app shows the fallback reason and
global keys belong to the compositor. **niri** example:

```kdl
binds {
    Mod+Alt+C { spawn "v-autoclicker" "toggle"; }
}
```

For GNOME or KDE create a custom shortcut with the command `v-autoclicker toggle`.
Do not use `Mod+Shift+C` in niri: it is already bound to `center-column`.
`--hotkey` and `--hold-hotkey` apply to X11 and the Wayland portal/input-device
backends; in compositor mode use the command above.

### Point, sequence and random modes

Point, sequence and random modes use `XWarpPointer`. They work on X11 and
XWayland but not in native Wayland windows; the GUI shows a notice on Wayland.
Their **Spread** slider (0-500 px, `spread_px` in `gui.toml` and profiles)
adds an independent random offset on each axis around every target before
clicking. In random mode the offset is clamped so points still stay away from
screen edges.

Random mode ignores CPS, hold, jitter and multi-click: it simply waits for the
**Random interval** (10-60000 ms) and clicks once at a random point. The button,
session limit, time limit and start delay still apply. Points are kept 8 px
away from the edges and cover every monitor, including negative virtual-desktop
coordinates.

The mouse **Back** and **Forward** buttons are available everywhere a button is
chosen (including Hold mode and profiles). On Linux they emit `BTN_SIDE` and
`BTN_EXTRA`; on Windows they use `XBUTTON1` and `XBUTTON2` through `SendInput`.

Under the point coordinates, **Screen** and **Window** fill the point with the
centre of the virtual desktop or of the topmost non-V-AutoClicker window.
**Paste** reads `x, y` from the clipboard and **Copy** writes the current point
back. The quick targets use the same X11 geometry as point mode, so on Wayland
Screen and Window are disabled with the usual notice; Paste and Copy still
work.

### Keys mode

Keys mode repeats a key instead of a mouse button. Click the key field and press
the key you want to repeat, or tick Ctrl, Alt, Shift and Win below it. CPS,
jitter, the session limit, time limit and start delay work as usual; target,
hold and multi-click do not apply. On Linux the key is sent through the same
virtual input device as the mouse; on Windows it uses `SendInput`.

### Hold mode

Hold mode does not repeat clicks. It presses the chosen button once and keeps it
down until you stop: press the power button or the global toggle hotkey again,
and the button is released. CPS, hold time, jitter, multi-click and the session
limit are ignored; the start delay and time limit still apply, and the button
is released when the time limit expires. Choose it in the **Mode**
segment or pass `--hold-button` on the command line.

## Windows

### Install

Download and extract `v-autoclicker-windows-x86_64.zip`, then run
`v-autoclicker.exe`. No installer, drivers or administrator rights are needed.
See [INSTALLATION.md](INSTALLATION.md#windows) for SmartScreen, the optional
`PATH` entry, updates and removal.

### Hotkeys, tray and autostart

- The global hotkey is recorded in **Settings > Hotkeys** and applied live.
- A second key can start clicking while held (**hold-to-click**).
- **Minimize to tray** hides the window when it is closed instead of quitting;
  the minimize button still uses the taskbar.
- The tray menu works without opening the window: **Start**/**Stop** controls
  the current session, **Pause**/**Resume** pauses or continues it, **Profiles**
  switches presets and custom profiles, and **Show** restores the window.
  **Exit** always stops the daemon. The tray tooltip shows whether clicking is
  running, paused or stopped.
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
v-autoclicker pause           # suspend the running session
v-autoclicker resume          # continue a paused session
v-autoclicker status --json   # same state as JSON for scripts
v-autoclicker profiles        # presets and custom profiles from gui.toml
v-autoclicker backup DIR      # copy gui.toml and backgrounds/ into DIR
v-autoclicker restore DIR     # restore gui.toml and backgrounds/ from DIR
v-autoclicker quit            # stop the daemon
v-autoclicker daemon --detach # background daemon
```

One-off run (Ctrl+C stops):

```bash
v-autoclicker run --cps 50 --button left --hold-ms 10
v-autoclicker on --cps 100 --button right --limit 200 --delay-ms 1500
v-autoclicker on --cps 20 --multi-click 2 --x 640 --y 360
v-autoclicker on --button left --hold-button
v-autoclicker on --duration-secs 30
```

Profiles stored by the GUI can be used directly. `--profile` replaces every
click flag for that command, and the daemon stops the session on its own after
the requested duration, even if the terminal is closed:

```bash
v-autoclicker profiles
v-autoclicker profiles --json
v-autoclicker on --profile gaming
v-autoclicker run --profile default --duration-secs 10
```

| Option | Default | Description |
|---|---:|---|
| `--profile NAME` | - | Load all click settings from `gui.toml`; conflicts with the click flags below |
| `--cps N` | `50` | Clicks per second, `0.2-1000` |
| `--button left\|right\|middle\|back\|forward` | `left` | Mouse button |
| `--spread-px PX` | `0` | Random offset around Point/Sequence/Random targets, `0-500` |
| `--hold-ms MS` | `10` | Button hold time, `0.1-5000` |
| `--jitter-pct PCT` | `0` | Random interval deviation, `0-100` |
| `--limit N` | `0` | Clicks per session; `0` means unlimited |
| `--delay-ms MS` | `0` | Delay before a new session, `0-10000` |
| `--multi-click N` | `1` | Clicks per pulse: `1`, `2` or `3` |
| `--x X`, `--y Y` | - | Fixed point; both are required together |
| `--hold-button` | - | Hold the selected button down until toggled off |
| `--duration-secs SECS` | - | `on` and `run`: stop after N seconds |
| `--hotkey COMBO` | `ctrl+alt+c` | Global toggle hotkey on Windows, X11 and Wayland portal/input-device backends, applied live |
| `--hold-hotkey COMBO` | - | Hold-to-click key on Windows, X11 and Wayland portal/input-device backends |
| `--detach` | - | `daemon` only: continue in the background |
| `--json` | - | `status` and `profiles` only: machine-readable output |

Sequence and random mode intervals are configured in the GUI. `status --json`
prints `{"running":false}` and exits successfully when the daemon is not
running, so scripts can probe it safely.

## GUI and themes

The GUI has two layouts. **Simple** keeps only Start/Stop, the session state,
the mouse button (the configured key in Keys mode) and the speed slider on one
compact screen; in Random mode the speed slider becomes the random interval,
and in Hold mode it is replaced by a short reminder that the button stays down
until you stop. The speed slider maps 1–1000 CPS linearly, so 50 CPS sits near
the left end rather than halfway across the track. **Unified** is the default:
a compact single-page workbench with the merged Clicks and Mode controls in two
columns, a top session-data bar, a history popover and a tabbed **Settings**
dialog with a sidebar for hotkeys, interface, behavior, updates and system
options, plus a search field that finds settings across tabs. The layout button sits
in the top-right corner of the session report card, and the choice is saved in
`gui.toml`; switch between **Simple** and **Unified** at any time. The pin
beside the layout button toggles **Always on top**; the same switch is
available in **Settings > Behavior**.

Always on top is supported on **Windows** and **Linux/X11**. On Wayland the
compositor owns window stacking (and niri has no always-on-top action), so the
control is hidden there instead of silently doing nothing.

<p align="center">
  <img src="docs/gui-simple.png" alt="V-AutoClicker Simple mode" width="380">
</p>

Settings apply live, including while clicking.

The **Time limit** row in the Unified click parameters stops the session after
the chosen number of seconds (`0` disables it). Four quick presets (**30 s**,
**1 min**, **5 min**, **15 min**) fill it in one click. It is saved as
`duration_secs` in `gui.toml` and applies to every mode, including Hold, where
the button or key is released on time. The countdown starts with the session,
including the start delay, and is shown with a progress bar in the Unified
metrics or compactly in the Simple hero line. Changing it while a session runs
restarts the countdown from that moment; setting it to `0` removes the deadline.
`--duration-secs` on `on`/`run` overrides the saved limit for that one session.
When no time limit is set but a click limit is, the Unified metrics and the
Simple line show an optional **ETA** estimated from the current or configured
CPS.

The header pause button (or `v-autoclicker pause`) suspends a running session
without ending it: the countdown, remaining start delay and click count are
frozen, and a held button or key is released until you resume. Resuming
continues the same session from the frozen point; changing the time limit while
paused applies the new duration to the remaining time, and the click limit is
checked again on resume. The pause button becomes a play button while paused;
**Stop** or `off` still ends the session completely. Session history (the clock
button in the Unified top bar) lists the last 10 finished sessions with clicks,
elapsed time, average CPS and the stop reason, plus **Copy** and **Clear**
actions for the summary and history. Session history is stored as
`[[sessions]]` in `gui.toml`.

**Interface scale** in **Settings > Interface** offers Auto and presets
from 75% to 150%. Auto fits the window to small screens while keeping the usual DPI
range; a manual scale is saved as `interface_scale` in `gui.toml` and still
shrinks to stay inside the monitor. On backends that do not report the monitor
size, a manual scale is used as chosen.

The window always uses the app's own title bar and window controls instead of
native decorations. The content area opens at 400×225 in Simple and 900×580 in
Unified (minimum 800×500), with the title bar added above it.
A tiling compositor may override this: on **niri** the GUI is tiled
by default, so the designed size only applies when the window floats. To keep
it at the designed size, add:

```kdl
window-rule {
    match app-id="io.github.savvhurt.VAutoClicker"
    open-floating true
}
```

### Profiles

<p align="center">
  <img src="docs/gui-profiles.png" alt="Click profiles in Settings" width="420">
</p>

**Settings > System** starts with a profile selector. A profile stores every
click parameter: speed, button, hold, jitter, limit, time limit, delay, multi-click,
mode, points and intervals. Theme, language, interface scale and hotkeys stay
global, so switching profiles never changes how the window looks or how the
shortcut works.

- One read-only **Default** preset, plus any profiles you create.
- **Save** updates the selected user profile; **Save as…** creates a new one.
- **Rename** changes only the saved profile name. Its stored click settings and
  any unsaved draft edits stay untouched. The name must be non-empty, at most
  40 characters, unique and not a built-in preset name.
- **Duplicate** saves a copy of the current valid settings as a new profile
  under a generated unique name and selects it.
- **Export…** writes the current settings to any file path. A `.toml` extension
  is added automatically and an existing file is replaced after a warning.
- **Import…** adds a profile from a file. A duplicate name gets a ` (2)` suffix.
- The line under the selector shows the current summary and a `modified` badge
  when the settings no longer match the selected profile.

**Settings > Interface** also has **Random theme on startup**, which
picks a different theme from the built-in and custom themes each time the app
starts. The theme gallery has **All / Light / Dark** filters to narrow the
cards.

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
duration_secs = 0
delay_ms = 0.0
multi_click = 1
mode = "cursor"
point_interval_ms = 100
random_interval_ms = 500
key = "space"
```

Old `gui.toml` files that still contain the flat `[[profiles]]` section from
0.9.x are migrated on load instead of being discarded.

### Configuration folder and backups

By default `gui.toml` and the imported `backgrounds/` folder live inside the
platform configuration folder (`~/.config/v-autoclicker` on Linux,
`%APPDATA%\v-autoclicker` on Windows). Set `V_AUTOCLICKER_CONFIG_DIR` to a
folder to use it directly instead, for example to keep settings next to the
binary or on a removable drive. An empty value is ignored.

**Back up config…** and **Restore config…** in **Settings > System**, or
`v-autoclicker backup DIR` and `v-autoclicker restore DIR`, copy `gui.toml`
and all files in `backgrounds/` to or from a plain folder. A restore validates
the backed-up `gui.toml` before replacing anything and writes the configuration
atomically; using the active configuration folder itself is rejected. Because a
backup is an ordinary folder, it can also be used directly as a
`V_AUTOCLICKER_CONFIG_DIR`.

### Local assistant

In the Unified layout, enable **Local assistant** in
**Settings > System > Experimental** to open the chat panel. Besides changing
settings and answering basic questions, it supports:

- **What can you do** - lists the available commands and examples in the
  current interface language.
- **Explain settings** - explains the active setup in plain language: mode and
  target, speed, hold, jitter, delay, limit, time limit, multi-click, hotkeys,
  profile, theme, language, high contrast and the current session click count.
- **Diagnostics** - runs a read-only local check and lists each item as OK,
  WARN or FAIL. It reports the version, platform and GUI state, display
  session, daemon connection and protocol, hotkey backend/fallback and
  registration, session state and config path/writability. On Linux it also
  checks `/dev/uinput` access, whether the `uinput` module is loaded and whether
  the udev rules for `uinput` and keyboard input devices are present; on Windows
  it reports elevation. **Copy diagnostics** copies the report for a
  bug report. The check never changes settings, uses no network and needs no
  separate CLI command.
- **Clear history** - "clear history" removes the recent session summary after
  confirmation; **Undo** restores the session history as well.
- **Start/Stop** and **Undo** - common runtime actions in one click; **Undo**
  restores the state before the previous assistant change, including session
  history. Pause and resume can also be requested in the chat.

### Themes

Available themes:

| Light | Dark |
|---|---|
| Paper, Sand, Contrast, Rose, Lavender, Glacier, Mint, Liquid Glass | Graphite, Ocean, Forest, Nord, Ember, Plum, Wine |

The **Choose…** button opens a theme gallery with the built-in cards and a
**My themes** section. A custom theme can be based on any built-in palette and
gets its own name, accent colour, optional glass effect with adjustable
transparency, and background: a solid colour or a PNG/JPEG/WebP image with
cover/contain/centre fit and dimming.
Images are copied into `backgrounds/` next to `gui.toml`, so moving the
original file does not break the theme. Custom themes are local to the machine
and are not included in profile export/import. **Duplicate** creates a copy
that shares the same background file; the file is deleted only when no theme
references it any more.

The theme editor has reset buttons next to the accent, glass, transparency,
background, colour, fit and dim fields. **Reset** restores just that field to
the base palette's value or the editor default (accent from the selected base,
glass off, transparency from the base, plain background, default colour, fill
fit, no dimming) without touching the other fields. The **Transparency** slider
(0–50%) makes that theme's glass panes and controls more see-through; 0 keeps
the global **Glass opacity** from **Settings > Interface**, which still
sets the base density for all glass themes. New themes based on Liquid Glass
start at 15%.

**Export…** in the theme editor writes a portable TOML file and, for an image
background, copies the image next to it with the same file stem. **Import…** in
the gallery reads such a `.toml` file (up to 1 MiB) and copies its relative
sidecar image (PNG, JPEG or WebP, up to 64 MiB) into `backgrounds/`, so the
original folder is no longer needed. Base palette, accent colour, transparency,
background type, fit and dim are validated; an imported theme with a duplicate
name gets a ` (2)` suffix, and at most 64 custom themes can exist. An exported
file is replaced only after a warning.

```toml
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

**High contrast** in **Settings > Interface** is saved in `gui.toml` and
applies a solid high-contrast palette over the selected theme. It keeps the theme
choice and custom theme settings intact while disabling glass, transparency,
the glass backdrop/pattern, custom tint and background images/colours. Light
themes use a light high-contrast palette, dark themes a dark one; turn it off
to return to the original look. The built-in **Contrast** theme remains a separate entry in
the 15-theme list.

**Liquid Glass** is inspired by macOS and iOS: a bright multi-color backdrop
with slightly more transparent translucent cards, thin white specular edges,
dark hairlines and rounded "pill" controls. The glass is simulated inside the
app, so it does not depend on OS blur and looks the same on every compositor.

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

**Settings > Updates** has a compact section: the current version, the
check state and a **Check** action on one row, followed by
**Check update at startup** (enabled by default) and **Auto-update** (off by
default, available only while startup checks are enabled). The check reads the
latest GitHub release. A failing startup check stays silent; only a manual
check shows the error.

With **Auto-update** enabled, a newer release found by the startup check is
downloaded, verified and installed without the confirmation prompt, then the
app restarts. Without it, an available update still waits for **Install
update**.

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

Development builds (`cargo run`) can check for updates but cannot install them,
including automatic updates.

## Build from source

See [INSTALLATION.md](INSTALLATION.md#build-from-source-all-platforms) for
requirements, per-distribution build dependencies, the CLI-only build and
cross-compiling for Windows.

## How it works

- Absolute `Instant` deadlines keep the schedule stable; a short spin-loop
  removes the last fraction of a millisecond.
- The mouse button is released on stop, Ctrl+C and daemon shutdown.
- A single daemon instance is controlled through a Unix socket or a Windows
  named pipe.
- Windows uses `SendInput`; Linux creates a virtual mouse through
  `/dev/uinput`, with X11 `XWarpPointer` for fixed-point movement.
- The GUI renders in software: no GPU driver or video memory required.
