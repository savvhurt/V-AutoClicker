//! Evdev fallback for Wayland global hotkeys.
//!
//! Wayland compositors do not let ordinary clients grab keys with X11-style
//! grabs. When the desktop portal has no GlobalShortcuts support, this module
//! reads keyboard events from `/dev/input/event*` without grabbing them, so the
//! configured combination still works across compositors. Reading input
//! devices requires the packaged udev rule (or membership in the `input`
//! group); when no keyboard is readable the caller falls back to manual
//! compositor bindings.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use evdev::{Device, EventSummary, InputEvent, KeyCode};

use super::linux::{
    HotkeyCommand, clear_wake_channel, create_wake_channel, drain_wake, respond, spam_key_code,
    take_hotkey_command, wake_ready,
};
use crate::hotkey::Hotkey;
use crate::state::SharedState;

const READY_TIMEOUT: Duration = Duration::from_secs(2);
const PAUSE_TIMEOUT: Duration = Duration::from_secs(30);
const RESCAN_INTERVAL: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct Binding {
    hotkey: Hotkey,
    key: KeyCode,
}

impl Binding {
    fn new(hotkey: Hotkey) -> Result<Self> {
        let key = key_code_for_vk(hotkey.vk())?;
        Ok(Self { hotkey, key })
    }

    fn modifiers(&self) -> (bool, bool, bool, bool) {
        self.hotkey.x11_modifiers()
    }

    fn matches(&self, modifiers: (bool, bool, bool, bool)) -> bool {
        self.modifiers() == modifiers
    }
}

fn key_code_for_vk(vk: u32) -> Result<KeyCode> {
    if (0x7C..=0x87).contains(&vk) {
        return Ok(KeyCode::new(183 + (vk - 0x7C) as u16));
    }
    spam_key_code(vk)
}

struct InputDevice {
    path: PathBuf,
    device: Device,
    pressed: HashSet<KeyCode>,
}

impl InputDevice {
    fn open(path: &Path) -> Option<Self> {
        let device = Device::open(path).ok()?;
        if !is_keyboard(&device) {
            return None;
        }
        device.set_nonblocking(true).ok()?;
        Some(Self {
            path: path.to_path_buf(),
            device,
            pressed: HashSet::new(),
        })
    }
}

fn is_keyboard(device: &Device) -> bool {
    if device
        .name()
        .is_some_and(|name| name.to_ascii_lowercase().contains("v-autoclicker"))
    {
        return false;
    }
    device.supported_keys().is_some_and(|keys| {
        keys.contains(KeyCode::KEY_A)
            && keys.contains(KeyCode::KEY_SPACE)
            && keys.contains(KeyCode::KEY_ENTER)
    })
}

fn input_device_paths() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut numbered = Vec::new();
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(index) = name
            .strip_prefix("event")
            .and_then(|rest| rest.parse::<u32>().ok())
        else {
            continue;
        };
        numbered.push((index, entry.path()));
    }
    numbered.sort_by_key(|(index, _)| *index);
    numbered.into_iter().map(|(_, path)| path).collect()
}

fn discover_keyboards() -> Result<Vec<InputDevice>> {
    Ok(input_device_paths()
        .into_iter()
        .filter_map(|path| InputDevice::open(&path))
        .collect())
}

fn modifier_flags(pressed: &HashSet<KeyCode>) -> (bool, bool, bool, bool) {
    let ctrl =
        pressed.contains(&KeyCode::KEY_LEFTCTRL) || pressed.contains(&KeyCode::KEY_RIGHTCTRL);
    let alt = pressed.contains(&KeyCode::KEY_LEFTALT) || pressed.contains(&KeyCode::KEY_RIGHTALT);
    let shift =
        pressed.contains(&KeyCode::KEY_LEFTSHIFT) || pressed.contains(&KeyCode::KEY_RIGHTSHIFT);
    let win = pressed.contains(&KeyCode::KEY_LEFTMETA) || pressed.contains(&KeyCode::KEY_RIGHTMETA);
    (ctrl, alt, shift, win)
}

fn combined_modifiers(devices: &[InputDevice]) -> (bool, bool, bool, bool) {
    let mut flags = (false, false, false, false);
    for device in devices {
        let current = modifier_flags(&device.pressed);
        flags = (
            flags.0 || current.0,
            flags.1 || current.1,
            flags.2 || current.2,
            flags.3 || current.3,
        );
    }
    flags
}

fn hold_still_held(
    hold: Option<&Binding>,
    key: KeyCode,
    key_down: bool,
    modifiers: (bool, bool, bool, bool),
) -> bool {
    key_down && hold.is_some_and(|hold| hold.key == key && hold.matches(modifiers))
}

#[derive(Default)]
struct InputState {
    toggle_key: Option<KeyCode>,
    hold_key: Option<KeyCode>,
}

struct EvdevRuntime {
    shared: Arc<SharedState>,
    wake_read: UnixStream,
    toggle: Binding,
    hold: Option<Binding>,
    paused: bool,
    resume_deadline: Option<Instant>,
}

impl EvdevRuntime {
    fn stop_hold(&self) {
        if self.shared.hold_active() {
            self.shared.hold_release();
        }
    }

    fn reset_keys(&self, state: &mut InputState) {
        self.stop_hold();
        state.toggle_key = None;
        state.hold_key = None;
    }

    fn release_stale_keys(&self, state: &mut InputState, devices: &[InputDevice]) {
        if state
            .toggle_key
            .is_some_and(|key| !devices.iter().any(|device| device.pressed.contains(&key)))
        {
            state.toggle_key = None;
        }
        let Some(key) = state.hold_key else {
            return;
        };
        let key_down = devices.iter().any(|device| device.pressed.contains(&key));
        if !hold_still_held(
            self.hold.as_ref(),
            key,
            key_down,
            combined_modifiers(devices),
        ) {
            state.hold_key = None;
            if self.shared.hold_active() {
                self.shared.hold_release();
            }
        }
    }

    fn handle_key(
        &self,
        state: &mut InputState,
        devices: &[InputDevice],
        code: KeyCode,
        value: i32,
    ) {
        if self.paused {
            return;
        }
        let modifiers = combined_modifiers(devices);
        if value == 1 {
            if self.toggle.key == code
                && self.toggle.matches(modifiers)
                && state.toggle_key != Some(code)
            {
                state.toggle_key = Some(code);
                self.shared.toggle();
            }
            if let Some(hold) = &self.hold {
                if hold.key == code && hold.matches(modifiers) && state.hold_key != Some(code) {
                    state.hold_key = Some(code);
                    let _ = self.shared.hold_press();
                }
            }
        }
        self.release_stale_keys(state, devices);
    }

    fn handle_reload_toggle(&mut self, state: &mut InputState) {
        let Some(combo) = self.shared.take_hotkey_request() else {
            respond(Ok(()));
            return;
        };
        let hotkey = match Hotkey::parse(&combo) {
            Ok(hotkey) => hotkey,
            Err(error) => {
                let message = format!("invalid hotkey: {error:#}");
                self.shared.set_hotkey_error(message.clone());
                respond(Err(message));
                return;
            }
        };
        let canonical = hotkey.to_string();
        if self
            .hold
            .as_ref()
            .is_some_and(|hold| hold.hotkey.to_string().eq_ignore_ascii_case(&canonical))
        {
            let message = "the toggle and hold hotkeys must differ".to_string();
            self.shared.set_hotkey_error(message.clone());
            respond(Err(message));
            return;
        }
        let binding = match Binding::new(hotkey) {
            Ok(binding) => binding,
            Err(error) => {
                let message = format!("{error:#}");
                self.shared.set_hotkey_error(message.clone());
                respond(Err(message));
                return;
            }
        };
        self.reset_keys(state);
        self.toggle = binding;
        if self.paused {
            self.shared.clear_hotkey_active();
        } else {
            self.shared.set_hotkey_active(canonical);
        }
        respond(Ok(()));
    }

    fn handle_reload_hold(&mut self, state: &mut InputState) {
        let Some(combo) = self.shared.take_hold_hotkey_request() else {
            respond(Ok(()));
            return;
        };
        let binding = if combo.trim().is_empty() {
            None
        } else {
            let hotkey = match Hotkey::parse(&combo) {
                Ok(hotkey) => hotkey,
                Err(error) => {
                    let message = format!("invalid hold hotkey: {error:#}");
                    self.shared.set_hotkey_error(message.clone());
                    respond(Err(message));
                    return;
                }
            };
            if self
                .toggle
                .hotkey
                .to_string()
                .eq_ignore_ascii_case(&hotkey.to_string())
            {
                let message = "the toggle and hold hotkeys must differ".to_string();
                self.shared.set_hotkey_error(message.clone());
                respond(Err(message));
                return;
            }
            match Binding::new(hotkey) {
                Ok(binding) => Some(binding),
                Err(error) => {
                    let message = format!("{error:#}");
                    self.shared.set_hotkey_error(message.clone());
                    respond(Err(message));
                    return;
                }
            }
        };
        self.reset_keys(state);
        self.hold = binding;
        if self.paused {
            self.shared.clear_hold_hotkey_active();
        } else if let Some(hold) = &self.hold {
            self.shared.set_hold_hotkey_active(hold.hotkey.to_string());
        } else {
            self.shared.clear_hold_hotkey_active();
        }
        respond(Ok(()));
    }

    fn handle_pause(&mut self, state: &mut InputState) {
        self.reset_keys(state);
        self.paused = true;
        self.shared.clear_hotkey_active();
        self.shared.clear_hold_hotkey_active();
        self.shared.set_hotkey_paused(true);
        self.resume_deadline = Some(Instant::now() + PAUSE_TIMEOUT);
        respond(Ok(()));
    }

    fn resume(&mut self, reply: bool) {
        self.paused = false;
        self.resume_deadline = None;
        self.shared.set_hotkey_paused(false);
        self.shared
            .set_hotkey_active(self.toggle.hotkey.to_string());
        if let Some(hold) = &self.hold {
            self.shared.set_hold_hotkey_active(hold.hotkey.to_string());
        } else {
            self.shared.clear_hold_hotkey_active();
        }
        if reply {
            respond(Ok(()));
        }
    }

    fn handle_command(&mut self, command: HotkeyCommand, state: &mut InputState) {
        match command {
            HotkeyCommand::ReloadToggle => self.handle_reload_toggle(state),
            HotkeyCommand::ReloadHold => self.handle_reload_hold(state),
            HotkeyCommand::Pause => self.handle_pause(state),
            HotkeyCommand::Resume => self.resume(true),
        }
    }

    fn run(mut self, mut devices: Vec<InputDevice>, mut state: InputState) {
        let wake_fd = self.wake_read.as_raw_fd();
        let mut next_rescan = Instant::now() + RESCAN_INTERVAL;

        loop {
            if wake_ready(wake_fd) {
                drain_wake(&self.wake_read);
                if let Some(command) = take_hotkey_command() {
                    self.handle_command(command, &mut state);
                }
            }
            if self
                .resume_deadline
                .is_some_and(|deadline| deadline <= Instant::now())
            {
                self.resume(false);
            }
            if self.shared.is_quit() {
                self.stop_hold();
                return;
            }
            if Instant::now() >= next_rescan {
                let existing: HashSet<PathBuf> =
                    devices.iter().map(|device| device.path.clone()).collect();
                for path in input_device_paths() {
                    if existing.contains(&path) {
                        continue;
                    }
                    if let Some(device) = InputDevice::open(&path) {
                        devices.push(device);
                    }
                }
                next_rescan = Instant::now() + RESCAN_INTERVAL;
            }

            let now = Instant::now();
            let mut timeout_ms = (next_rescan.saturating_duration_since(now).as_millis())
                .try_into()
                .unwrap_or(i32::MAX)
                .max(1);
            if let Some(deadline) = self.resume_deadline {
                let remaining = deadline.saturating_duration_since(now);
                let millis = i32::try_from(remaining.as_millis())
                    .unwrap_or(i32::MAX)
                    .max(1);
                timeout_ms = timeout_ms.min(millis);
            }

            let mut fds = Vec::with_capacity(devices.len() + 1);
            for device in &devices {
                fds.push(libc::pollfd {
                    fd: device.device.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                });
            }
            fds.push(libc::pollfd {
                fd: wake_fd,
                events: libc::POLLIN,
                revents: 0,
            });

            let ready =
                unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
            if ready < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                self.stop_hold();
                self.shared
                    .set_hotkey_error(format!("the input-device hotkey poll failed: {error}"));
                return;
            }
            if ready == 0 {
                continue;
            }

            let mut index = 0;
            while index < devices.len() {
                let revents = fds[index].revents;
                let mut dead = revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL) != 0;
                if revents & libc::POLLIN != 0 && !dead {
                    let events: Vec<InputEvent> = match devices[index].device.fetch_events() {
                        Ok(events) => events.collect(),
                        Err(error) if error.kind() == io::ErrorKind::WouldBlock => Vec::new(),
                        Err(_) => {
                            dead = true;
                            Vec::new()
                        }
                    };
                    for event in events {
                        let EventSummary::Key(_, code, value) = event.destructure() else {
                            continue;
                        };
                        if value == 2 {
                            continue;
                        }
                        if value == 1 {
                            devices[index].pressed.insert(code);
                        } else {
                            devices[index].pressed.remove(&code);
                        }
                        self.handle_key(&mut state, &devices, code, value);
                    }
                }
                if dead {
                    devices.remove(index);
                    fds.remove(index);
                    self.release_stale_keys(&mut state, &devices);
                } else {
                    index += 1;
                }
            }
        }
    }
}

pub(super) fn availability() -> std::result::Result<(), String> {
    let paths = input_device_paths();
    if paths.is_empty() {
        return Err("no /dev/input/event* devices were found".to_string());
    }
    if paths.iter().any(|path| InputDevice::open(path).is_some()) {
        Ok(())
    } else {
        Err("no readable keyboard input devices (install the udev rule or grant read access to /dev/input/event*)".to_string())
    }
}

pub(super) fn spawn_hotkey(
    shared: Arc<SharedState>,
    toggle: Hotkey,
    hold: Option<Hotkey>,
) -> Result<()> {
    let toggle = Binding::new(toggle).map_err(|error| anyhow!("{error:#}"))?;
    let hold = hold
        .map(Binding::new)
        .transpose()
        .map_err(|error| anyhow!("{error:#}"))?;
    if let Some(hold) = &hold {
        if hold.hotkey.to_string() == toggle.hotkey.to_string() {
            bail!("the hold hotkey must differ from the toggle hotkey");
        }
    }

    let wake_read = create_wake_channel()?;
    let (ready_tx, ready_rx) = channel::<std::result::Result<(), String>>();
    let thread_shared = shared.clone();
    let spawned = thread::Builder::new()
        .name("evdev-hotkeys".into())
        .spawn(move || {
            let setup = discover_keyboards();
            match setup {
                Ok(devices) if devices.is_empty() => {
                    let message = "no readable keyboard input devices were found; install the udev rule or give the user read access to /dev/input/event*".to_string();
                    let _ = ready_tx.send(Err(message));
                }
                Ok(devices) => {
                    thread_shared.set_hotkey_active(toggle.hotkey.to_string());
                    if let Some(hold) = &hold {
                        thread_shared.set_hold_hotkey_active(hold.hotkey.to_string());
                    } else {
                        thread_shared.clear_hold_hotkey_active();
                    }
                    let _ = ready_tx.send(Ok(()));
                    let runtime = EvdevRuntime {
                        shared: thread_shared,
                        wake_read,
                        toggle,
                        hold,
                        paused: false,
                        resume_deadline: None,
                    };
                    runtime.run(devices, InputState::default());
                    clear_wake_channel();
                }
                Err(error) => {
                    let _ = ready_tx.send(Err(format!("{error:#}")));
                }
            }
        });

    if let Err(error) = spawned {
        clear_wake_channel();
        return Err(error).context("failed to start the input-device hotkey thread");
    }

    match ready_rx.recv_timeout(READY_TIMEOUT) {
        Ok(Ok(())) => {
            shared.set_hotkey_backend("evdev");
            Ok(())
        }
        Ok(Err(error)) => {
            clear_wake_channel();
            Err(anyhow!(error))
        }
        Err(_) => {
            clear_wake_channel();
            Err(anyhow!(
                "the input-device hotkey thread did not report readiness"
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pressed(codes: &[KeyCode]) -> HashSet<KeyCode> {
        codes.iter().copied().collect()
    }

    #[test]
    fn modifier_flags_accept_both_sides() {
        assert_eq!(
            modifier_flags(&pressed(&[
                KeyCode::KEY_LEFTCTRL,
                KeyCode::KEY_RIGHTALT,
                KeyCode::KEY_RIGHTSHIFT,
                KeyCode::KEY_RIGHTMETA,
            ])),
            (true, true, true, true)
        );
        assert_eq!(
            modifier_flags(&pressed(&[KeyCode::KEY_RIGHTCTRL, KeyCode::KEY_CAPSLOCK])),
            (true, false, false, false)
        );
    }

    #[test]
    fn bindings_map_function_keys_and_require_exact_modifiers() {
        let binding = Binding::new(Hotkey::parse("ctrl+alt+c").unwrap()).unwrap();
        assert_eq!(binding.key, KeyCode::KEY_C);
        assert!(binding.matches((true, true, false, false)));
        assert!(!binding.matches((true, true, true, false)));
        assert_eq!(
            key_code_for_vk(Hotkey::parse("f13").unwrap().vk()).unwrap(),
            KeyCode::KEY_F13
        );
        assert_eq!(
            key_code_for_vk(Hotkey::parse("f24").unwrap().vk()).unwrap(),
            KeyCode::KEY_F24
        );
    }

    #[test]
    fn hold_releases_when_the_key_or_a_modifier_changes() {
        let hold = Binding::new(Hotkey::parse("ctrl+alt+c").unwrap()).unwrap();
        let key = hold.key;
        assert!(hold_still_held(
            Some(&hold),
            key,
            true,
            (true, true, false, false)
        ));
        assert!(!hold_still_held(
            Some(&hold),
            key,
            false,
            (true, true, false, false)
        ));
        assert!(!hold_still_held(
            Some(&hold),
            key,
            true,
            (true, true, true, false)
        ));
        assert!(!hold_still_held(
            Some(&hold),
            key,
            true,
            (true, false, false, false)
        ));
        assert!(!hold_still_held(
            None,
            key,
            true,
            (true, true, false, false)
        ));
    }

    #[test]
    fn paused_reload_and_resume_update_bindings_and_status() {
        let shared = Arc::new(SharedState::new(crate::state::Settings::default(), false));
        let (wake_read, _wake_write) = UnixStream::pair().unwrap();
        let mut runtime = EvdevRuntime {
            shared: shared.clone(),
            wake_read,
            toggle: Binding::new(Hotkey::parse("ctrl+alt+c").unwrap()).unwrap(),
            hold: Some(Binding::new(Hotkey::parse("ctrl+alt+h").unwrap()).unwrap()),
            paused: false,
            resume_deadline: None,
        };
        let mut state = InputState::default();

        runtime.handle_pause(&mut state);
        assert!(runtime.paused);
        assert!(shared.status().hotkey_paused);
        assert!(shared.status().hotkey_active.is_empty());
        assert!(shared.status().hold_hotkey_active.is_empty());

        shared.request_hotkey("f8");
        runtime.handle_reload_toggle(&mut state);
        assert_eq!(runtime.toggle.hotkey.to_string(), "f8");
        assert!(shared.status().hotkey_active.is_empty());

        shared.request_hold_hotkey("f9");
        runtime.handle_reload_hold(&mut state);
        assert_eq!(
            runtime.hold.as_ref().map(|hold| hold.hotkey.to_string()),
            Some("f9".to_string())
        );
        assert!(shared.status().hold_hotkey_active.is_empty());

        runtime.resume(false);
        assert!(!runtime.paused);
        assert!(!shared.status().hotkey_paused);
        assert_eq!(shared.status().hotkey_active, "f8");
        assert_eq!(shared.status().hold_hotkey_active, "f9");
    }
}
