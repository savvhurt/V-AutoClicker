# Installing V-AutoClicker

V-AutoClicker is a single portable binary. There is no installer service, no
kernel driver and no administrator requirement for normal use. This guide
covers Windows, the major Linux distributions, building from source, updating
and removal.

Usage, hotkeys, themes and the assistant are described in
[README.md](README.md) (English) and [README_RU.md](README_RU.md) (Russian).

## Requirements and compatibility

| Platform | Supported | Notes |
|---|---|---|
| Windows 10/11 | x86_64 | `SendInput`; no drivers or admin rights |
| Linux | x86_64, glibc | `/dev/uinput`; X11 or Wayland |

- The Linux release binary is built on Ubuntu 24.04 and needs **glibc 2.39 or
  newer**. On older systems such as Debian 12 or RHEL 9, build from source.
- The binary links only `libc`, `libgcc_s` and `libm`. X11/Wayland libraries are
  loaded from the desktop session; a minimal system may need its desktop
  libraries installed separately.
- Linux input injection uses `/dev/uinput`, which works on both Wayland and
  X11. Access to it is configured once (see below).
- Global hotkeys work through the app on Windows and Linux/X11. On Wayland the
  app uses the desktop `GlobalShortcuts` portal when available, then readable
  keyboard input devices, and otherwise compositor bindings
  (`v-autoclicker toggle`); see
  [Autostart and hotkey](README.md#autostart-and-hotkey). The portal identifies
  the app by `io.github.savvhurt.VAutoClicker.desktop`; portable builds install
  a user entry automatically if no packaged one is present.
- The Linux tray uses StatusNotifierItem and DBusMenu on the session D-Bus.
  KDE, XFCE, GNOME with an AppIndicator/KStatusNotifierItem extension, Waybar
  and similar hosts provide a watcher; if none is available the app disables
  minimize-to-tray instead of hiding an unreachable window.

## Windows

1. Download `v-autoclicker-windows-x86_64.zip` from the
   [latest release](https://github.com/savvhurt/V-AutoClicker/releases/latest).
2. Extract the archive anywhere, for example `C:\Tools\V-AutoClicker`.
3. Run `v-autoclicker.exe`. The GUI opens without installation.
4. Press the power button or the default hotkey **Ctrl+Alt+C**.

SmartScreen may warn because the binary is not code-signed. Use **More info →
Run anyway** if you trust the release.

### Optional: add it to PATH

To use the CLI from any terminal, add the folder containing
`v-autoclicker.exe` to your user `PATH`:

1. Open **Settings → System → About → Advanced system settings**.
2. Choose **Environment Variables**, select the user `Path`, then **Edit**.
3. Add the folder and reopen the terminal.

Check the result with `v-autoclicker --version`.

### Autostart, tray and updates

- Enable **Start at login** in **Settings > System > Behavior**. It writes
  `V-AutoClicker` under
  `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- **Minimize to tray** hides the window when it is closed while the daemon
  keeps running. The tray menu can start, stop, pause/resume, switch profiles,
  show the window and exit. When it is enabled, **Start at login** launches
  the app hidden in the tray.
- **Settings > System > Updates** checks GitHub, verifies SHA-256 and replaces
  the binary in place. The portable archive can be updated by extracting a newer
  one over the old files instead.

## Linux: generic archive

The archive contains a folder with the binary, both README files,
`INSTALLATION.md` and the font license.

```bash
tar -xzf v-autoclicker-linux-x86_64.tar.gz
mkdir -p ~/.local/bin
install -m 755 v-autoclicker-linux-x86_64/v-autoclicker ~/.local/bin/
```

Make sure `~/.local/bin` is in `PATH`, then run:

```bash
v-autoclicker --version
v-autoclicker
```

For a system-wide install, use `sudo install -m 755 ... /usr/local/bin/`
instead.

### Autostart and tray

Enable **Start at login** in **Settings > System > Behavior** to create
`~/.config/autostart/v-autoclicker.desktop`. When **Minimize to tray** is also
enabled, that entry runs the app with `--hidden` so login starts directly in the
tray. **Minimize to tray** hides the window on close, including with a
compositor `window-close` keybind, while clicking keeps running. The tray menu
offers **Start**/**Stop**, **Profiles**, **Show** and **Exit**. Use **Show** or
click the tray icon to restore a hidden window and **Exit** to stop the daemon
and quit. The tray uses the session StatusNotifierItem/DBusMenu host described
under [Requirements and compatibility](#requirements-and-compatibility). If it
cannot be reached, the option turns itself off and reports the error.

### Allow access to `/dev/uinput`

Check whether the current user already has write access:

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
KERNEL=="event*", SUBSYSTEM=="input", ENV{ID_INPUT_KEYBOARD}=="1", TAG+="uaccess"
```

The first line allows opening `/dev/uinput` in the active local session. The
second grants read access to keyboard event devices for the Wayland
input-device hotkey fallback; it is only used when the desktop portal has no
`GlobalShortcuts` support. The portal path needs no device permissions, and X11
does not use this rule either, so you can omit the second line if you do not
need the fallback.

Reload the rules and log in again:

```bash
sudo udevadm control --reload-rules
sudo udevadm trigger
```

On CachyOS/niri access is usually configured through ACL; after a kernel
update you may need `sudo modprobe uinput` again. The AUR packages install
these rules and a modules-load entry automatically. Alternatively, add your
user to the `input` group for the Wayland fallback and log in again; installing
the packaged rule is preferred because it applies only to the active session.

Verify that clicking works without holding the mouse:

```bash
v-autoclicker on --duration-secs 3
```

The session stops by itself and the button is released.

## Debian, Ubuntu, Mint and Pop!_OS

### Prebuilt archive

Install the generic archive as shown above. On Debian 12 and other releases
with glibc older than 2.39, use the source build below.

On a minimal system without a full desktop, the window may additionally need
the distribution's X11/Wayland client libraries:

```bash
sudo apt install libx11-6 libwayland-client0 libxkbcommon0
```

### Build from source

```bash
sudo apt update
sudo apt install build-essential pkg-config curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

git clone https://github.com/savvhurt/V-AutoClicker.git
cd V-AutoClicker
cargo build --release --features gui
install -m 755 target/release/v-autoclicker ~/.local/bin/
```

Rust 1.92 or newer is recommended for the GUI. The crate declares
`rust-version = "1.85"`, which covers the CLI-only build
(`cargo build --release`).

## Fedora, RHEL, Rocky Linux, AlmaLinux and openSUSE

### Prebuilt archive

Install the generic archive as shown above. RHEL 9, openSUSE Leap 15.x and
other systems with glibc older than 2.39 need a source build. RHEL 10, current
Fedora releases and openSUSE Tumbleweed are new enough.

On a minimal system, install the desktop client libraries if the window does
not start:

```bash
# Fedora / RHEL family
sudo dnf install libX11 wayland libxkbcommon
```

```bash
# openSUSE
sudo zypper install libX11-6 libwayland-client0 libxkbcommon0
```

### Build from source

```bash
# Fedora / RHEL family
sudo dnf install gcc make pkgconf-pkg-config curl
```

```bash
# openSUSE
sudo zypper install -t pattern devel_basis
```

Then install Rust with [rustup](https://rustup.rs) and build:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"

git clone https://github.com/savvhurt/V-AutoClicker.git
cd V-AutoClicker
cargo build --release --features gui
install -m 755 target/release/v-autoclicker ~/.local/bin/
```

Configure `/dev/uinput` and the optional keyboard-input fallback rule from the
generic Linux section.

## Arch Linux, Manjaro and CachyOS

The AUR provides both packages:

```bash
yay -S v-autoclicker-bin   # latest stable prebuilt release
# or
yay -S v-autoclicker-git   # built from the current main branch
```

Use any AUR helper in place of `yay`. Both packages provide
`/usr/bin/v-autoclicker`, a desktop entry, the scalable icon, the udev rules
for `uinput` and keyboard-input access and a modules-load entry. They conflict
with each other. The `-git`
package tracks commits between releases; `-bin` stays on the latest stable
tag.

Keep system installs updated through the AUR helper. Do not replace the
packaged binary with the in-app updater.

To build and install manually instead:

```bash
sudo pacman -S --needed base-devel pkgconf
cargo build --release --features gui
sudo install -m 755 target/release/v-autoclicker /usr/local/bin/
```

## Build from source (all platforms)

Requirements: [Rust](https://rustup.rs) and a C toolchain.

```bash
git clone https://github.com/savvhurt/V-AutoClicker.git
cd V-AutoClicker
cargo build --release --features gui
```

The binary is `target/release/v-autoclicker` (`v-autoclicker.exe` on Windows).

CLI-only build, without the GUI dependencies:

```bash
cargo build --release
```

The CLI-only binary still supports `toggle`, `on`, `off`, `status`, `quit` and
`run`, but not `--profile` or the `profiles` command, which read `gui.toml`.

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

## Updating

| Install method | How to update |
|---|---|
| Windows portable zip | Quit the app, extract a newer archive over the old folder |
| Windows in-app | **Settings > System > Updates > Check**; the binary is replaced in place |
| Linux archive | Quit the app, copy the new binary over `~/.local/bin/v-autoclicker` |
| Debian/Fedora/openSUSE source build | `git pull` and rebuild |
| AUR | Update with your AUR helper (`yay -Syu`) |

Settings in `gui.toml` survive updates.

## Uninstalling

### Windows

1. Quit V-AutoClicker from the tray or with `v-autoclicker quit`.
2. Delete the folder with `v-autoclicker.exe`.
3. Remove the configuration and runtime folders if you do not need them:
   - `%APPDATA%\v-autoclicker`
   - `%LOCALAPPDATA%\V-AutoClicker`
4. Remove the `V-AutoClicker` value under
   `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` if **Start at login**
   was enabled.
5. Remove the folder from your user `PATH` if you added it.

### Linux archive or manual build

```bash
v-autoclicker quit
rm -f ~/.local/bin/v-autoclicker     # or /usr/local/bin/v-autoclicker
rm -rf ~/.config/v-autoclicker
rm -f ~/.config/autostart/v-autoclicker.desktop
```

The runtime socket lives in `$XDG_RUNTIME_DIR/v-autoclicker` and disappears on
logout. The udev rule in `/etc/udev/rules.d/99-uinput.rules` can be removed if
no other uinput tool needs it.

### AUR

```bash
yay -Rns v-autoclicker-bin   # or v-autoclicker-git
```

The package manager removes the binary, desktop entry, icon, udev rules and
modules-load entry. User settings in `~/.config/v-autoclicker` are left in
place unless you delete them manually.

## Gentoo, Void Linux and NixOS

Independent build recipes for Gentoo, Void Linux and Nix are included in this
repository. They build the GUI from source with the distribution's Rust
toolchain and install the binary, desktop entry, icon, udev rules and
modules-load entry. All of them set `V_AUTOCLICKER_DISTRO=1` so the binary
updates through the distribution package manager instead of in place.

### Gentoo

The ebuild is pinned to the `v0.17.0` source release:

```bash
mkdir -p local/app-misc/v-autoclicker
cp packaging/gentoo/app-misc/v-autoclicker/v-autoclicker-0.17.0.ebuild \
  local/app-misc/v-autoclicker/
(cd local/app-misc/v-autoclicker && ebuild v-autoclicker-0.17.0.ebuild manifest)
```

Register `local` as a local overlay in `/etc/portage/repos.conf`, then:

```bash
emerge --sync
emerge app-misc/v-autoclicker
```

The ebuild lists all 328 registry crates from `Cargo.lock` in `CRATES`.

### Void Linux

The Void template is pinned to the `v0.17.0` archive and its SHA-256:

```bash
git clone --depth 1 https://github.com/void-linux/void-packages ~/void-packages
mkdir -p ~/void-packages/srcpkgs/v-autoclicker
cp packaging/void/v-autoclicker/template ~/void-packages/srcpkgs/v-autoclicker/
cd ~/void-packages
./xbps-src pkg v-autoclicker
sudo xbps-install --repository hostdir/binpkgs v-autoclicker
```

### Nix and NixOS

The repository root is a flake that builds the current checkout:

```bash
nix build .#v-autoclicker
./result/bin/v-autoclicker
# or install it for the current user:
nix profile install .#v-autoclicker
```

For a NixOS configuration, add the flake as an input and install the package:

```nix
{
  inputs.v-autoclicker.url = "github:savvhurt/V-AutoClicker";

  # in the system configuration
  environment.systemPackages = [ inputs.v-autoclicker.packages.${pkgs.system}.default ];
  services.udev.packages = [ inputs.v-autoclicker.packages.${pkgs.system}.default ];
}
```

The Nix package builds the `gui` feature, installs the desktop entry, icon,
udev rules and modules-load entry under `$out`, and needs no network at build
time beyond the pinned `Cargo.lock` dependencies. The udev rules cover both
`/dev/uinput` and the Wayland keyboard-input fallback when the portal is
unavailable.

## Troubleshooting

| Symptom | Fix |
|---|---|
| `Permission denied` when starting clicks | Configure `/dev/uinput` and log in again |
| Window does not start on a minimal Linux system | Install the X11/Wayland client libraries listed above |
| `GLIBC_2.39 not found` | The prebuilt binary is too new for the system; build from source |
| SmartScreen blocks the Windows binary | **More info → Run anyway**; the binary is unsigned |
| Global hotkey does nothing on Linux | Check the backend and fallback in **Settings > Hotkeys** or **Diagnostics**; accept the Wayland portal dialog, install the keyboard-input udev rule for the input-device fallback, or bind `v-autoclicker toggle` in the compositor |
| Wayland fallback reports no readable keyboard devices | Install the packaged udev rule (or add your user to the `input` group) and log in again; the desktop portal path needs no device permissions |
| Tray icon or minimize-to-tray is missing on Linux | Install/enable a StatusNotifierItem host (for GNOME, an AppIndicator extension) and check `~/.local/state/v-autoclicker/tray.log` |
| Mouse button stays pressed | Run `v-autoclicker off` or `v-autoclicker quit`; the daemon releases the button |
