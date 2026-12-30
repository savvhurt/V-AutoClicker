use std::env;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use evdev::uinput::VirtualDevice;
use evdev::{
    AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode, RelativeAxisCode,
    SynchronizationCode,
};
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::ErrorKind;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ConnectionExt as XprotoConnectionExt, EventMask, GrabMode,
    KeyButMask, MapState, Mapping, ModMask, QueryPointerReply,
};
use x11rb::rust_connection::RustConnection;

use crate::hotkey::Hotkey;
use crate::state::{Button, KeyCombo, Point, SharedState};

pub struct LinuxBackend {
    device: VirtualDevice,
    keyboard: VirtualDevice,
    x11: Option<X11>,
    x11_attempted: bool,
    target_supported: bool,
}

struct X11 {
    connection: RustConnection,
    root: u32,
}

impl X11 {
    fn connect() -> Result<Self> {
        if is_wayland() {
            bail!("clicking at a fixed point is not available on Wayland");
        }
        if !has_display() {
            bail!("the X11 display is not available");
        }

        let (connection, screen) =
            x11rb::connect(None).context("failed to connect to the X11 display")?;
        let root = connection.setup().roots[screen].root;
        Ok(Self { connection, root })
    }

    fn move_to(&self, point: Point) -> Result<()> {
        let x = point.x.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        let y = point.y.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
        self.connection
            .warp_pointer(x11rb::NONE, self.root, 0, 0, 0, 0, x, y)
            .context("failed to move the X11 cursor")?;
        self.connection
            .flush()
            .context("failed to flush the X11 cursor request")
    }

    fn atom(&self, name: &[u8]) -> Result<u32> {
        Ok(self
            .connection
            .intern_atom(false, name)
            .context("failed to intern an X11 atom")?
            .reply()
            .context("failed to receive an X11 atom")?
            .atom)
    }

    fn property_windows(&self, window: u32, name: &[u8]) -> Result<Vec<u32>> {
        let atom = self.atom(name)?;
        let reply = self
            .connection
            .get_property(false, window, atom, AtomEnum::WINDOW, 0, u32::MAX)
            .context("failed to read an X11 window list")?
            .reply()
            .context("failed to receive an X11 window list")?;
        Ok(reply
            .value32()
            .map(|values| values.collect())
            .unwrap_or_default())
    }

    fn window_pid(&self, window: u32) -> Result<Option<u32>> {
        let atom = self.atom(b"_NET_WM_PID")?;
        let reply = self
            .connection
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1)
            .context("failed to read the X11 window process id")?
            .reply()
            .context("failed to receive the X11 window process id")?;
        Ok(reply.value32().and_then(|mut values| values.next()))
    }

    fn window_types(&self, window: u32) -> Result<Vec<u32>> {
        let atom = self.atom(b"_NET_WM_WINDOW_TYPE")?;
        let reply = self
            .connection
            .get_property(false, window, atom, AtomEnum::ATOM, 0, 32)
            .context("failed to read the X11 window type")?
            .reply()
            .context("failed to receive the X11 window type")?;
        Ok(reply
            .value32()
            .map(|values| values.collect())
            .unwrap_or_default())
    }

    fn center_of(&self, window: u32) -> Result<Option<Point>> {
        let attributes = self
            .connection
            .get_window_attributes(window)
            .context("failed to read the X11 window attributes")?
            .reply()
            .context("failed to receive the X11 window attributes")?;
        if attributes.map_state != MapState::VIEWABLE {
            return Ok(None);
        }

        let geometry = self
            .connection
            .get_geometry(window)
            .context("failed to read the X11 window geometry")?
            .reply()
            .context("failed to receive the X11 window geometry")?;
        if geometry.width == 0 || geometry.height == 0 {
            return Ok(None);
        }

        let translated = self
            .connection
            .translate_coordinates(window, self.root, 0, 0)
            .context("failed to translate the X11 window position")?
            .reply()
            .context("failed to receive the translated X11 window position")?;
        Ok(Some(Point::new(
            i32::from(translated.dst_x) + i32::from(geometry.width) / 2,
            i32::from(translated.dst_y) + i32::from(geometry.height) / 2,
        )))
    }

    fn screen_center(&self) -> Result<Point> {
        let bounds = self.bounds()?;
        Ok(Point::new(
            bounds.x + bounds.width / 2,
            bounds.y + bounds.height / 2,
        ))
    }

    /// Centre of the topmost managed window that does not belong to this
    /// process. The topmost non-self window is a good stand-in for "the window
    /// you were looking at" because clicking the button focuses the GUI itself.
    fn window_center(&self) -> Result<Point> {
        let dock = self.atom(b"_NET_WM_WINDOW_TYPE_DOCK")?;
        let desktop = self.atom(b"_NET_WM_WINDOW_TYPE_DESKTOP")?;
        let toolbar = self.atom(b"_NET_WM_WINDOW_TYPE_TOOLBAR")?;
        let menu = self.atom(b"_NET_WM_WINDOW_TYPE_MENU")?;
        let popup = self.atom(b"_NET_WM_WINDOW_TYPE_POPUP_MENU")?;
        let dropdown = self.atom(b"_NET_WM_WINDOW_TYPE_DROPDOWN_MENU")?;
        let tooltip = self.atom(b"_NET_WM_WINDOW_TYPE_TOOLTIP")?;
        let ignored = [dock, desktop, toolbar, menu, popup, dropdown, tooltip];
        let own_pid = std::process::id();

        let stacking = self.property_windows(self.root, b"_NET_CLIENT_LIST_STACKING")?;
        let candidates: Vec<u32> = if stacking.is_empty() {
            self.property_windows(self.root, b"_NET_ACTIVE_WINDOW")?
        } else {
            stacking.into_iter().rev().collect()
        };

        for window in candidates {
            if window == x11rb::NONE {
                continue;
            }
            if self.window_pid(window).ok().flatten() == Some(own_pid) {
                continue;
            }
            let types = self.window_types(window).unwrap_or_default();
            if types.iter().any(|kind| ignored.contains(kind)) {
                continue;
            }
            if let Ok(Some(center)) = self.center_of(window) {
                return Ok(center);
            }
        }

        // Some window managers keep the stacking list but not the window
        // metadata. Fall back to the active window, then to the screen.
        if let Some(window) = self
            .property_windows(self.root, b"_NET_ACTIVE_WINDOW")?
            .into_iter()
            .next()
        {
            if let Some(center) = self.center_of(window)? {
                return Ok(center);
            }
        }
        self.screen_center()
    }

    fn bounds(&self) -> Result<super::ScreenBounds> {
        let geometry = self
            .connection
            .get_geometry(self.root)
            .context("failed to read the X11 screen geometry")?
            .reply()
            .context("failed to receive the X11 screen geometry")?;
        Ok(super::ScreenBounds {
            x: geometry.x as i32,
            y: geometry.y as i32,
            width: geometry.width as i32,
            height: geometry.height as i32,
        })
    }
}

impl LinuxBackend {
    pub fn new() -> Result<Self> {
        let mut keys = AttributeSet::<KeyCode>::new();
        keys.insert(KeyCode::BTN_LEFT);
        keys.insert(KeyCode::BTN_RIGHT);
        keys.insert(KeyCode::BTN_MIDDLE);

        let mut axes = AttributeSet::<RelativeAxisCode>::new();
        axes.insert(RelativeAxisCode::REL_X);
        axes.insert(RelativeAxisCode::REL_Y);

        let device = VirtualDevice::builder()
            .context(
                "cannot open /dev/uinput; make it writable for your user or install a udev rule",
            )?
            .name("v-autoclicker virtual mouse")
            .input_id(InputId::new(BusType::BUS_VIRTUAL, 0x1, 0x1, 1))
            .with_keys(&keys)?
            .with_relative_axes(&axes)?
            .build()
            .context("failed to create the virtual mouse device")?;

        let mut key_codes = AttributeSet::<KeyCode>::new();
        for code in spam_key_codes() {
            key_codes.insert(code);
        }
        let keyboard = VirtualDevice::builder()
            .context(
                "cannot open /dev/uinput; make it writable for your user or install a udev rule",
            )?
            .name("v-autoclicker virtual keyboard")
            .input_id(InputId::new(BusType::BUS_VIRTUAL, 0x1, 0x2, 1))
            .with_keys(&key_codes)?
            .build()
            .context("failed to create the virtual keyboard device")?;

        Ok(Self {
            device,
            keyboard,
            x11: None,
            x11_attempted: false,
            target_supported: target_supported(),
        })
    }

    fn send_key(&mut self, key: KeyCombo, pressed: bool) -> Result<()> {
        let code = spam_key_code(key.vk)?;
        let modifiers = [
            (key.ctrl, KeyCode::KEY_LEFTCTRL),
            (key.alt, KeyCode::KEY_LEFTALT),
            (key.shift, KeyCode::KEY_LEFTSHIFT),
            (key.win, KeyCode::KEY_LEFTMETA),
        ];

        let mut events = Vec::with_capacity(6);
        if pressed {
            for (enabled, modifier) in modifiers {
                if enabled {
                    events.push(InputEvent::new(EventType::KEY.0, modifier.0, 1));
                }
            }
            events.push(InputEvent::new(EventType::KEY.0, code.0, 1));
        } else {
            events.push(InputEvent::new(EventType::KEY.0, code.0, 0));
            for (enabled, modifier) in modifiers.into_iter().rev() {
                if enabled {
                    events.push(InputEvent::new(EventType::KEY.0, modifier.0, 0));
                }
            }
        }
        events.push(InputEvent::new(
            EventType::SYNCHRONIZATION.0,
            SynchronizationCode::SYN_REPORT.0,
            0,
        ));

        self.keyboard
            .emit(&events)
            .context("failed to emit a keyboard event")
    }

    fn send(&mut self, button: Button, value: i32) -> Result<()> {
        let code = button_code(button);

        self.device
            .emit(&[
                InputEvent::new(EventType::KEY.0, code.0, value),
                InputEvent::new(
                    EventType::SYNCHRONIZATION.0,
                    SynchronizationCode::SYN_REPORT.0,
                    0,
                ),
            ])
            .context("failed to emit a uinput event")
    }

    fn x11(&mut self) -> Result<&X11> {
        if !self.x11_attempted {
            self.x11_attempted = true;
            self.x11 = Some(X11::connect()?);
        }

        self.x11
            .as_ref()
            .context("clicking at a fixed point is not available on this display")
    }
}

fn button_code(button: Button) -> KeyCode {
    match button {
        Button::Left => KeyCode::BTN_LEFT,
        Button::Right => KeyCode::BTN_RIGHT,
        Button::Middle => KeyCode::BTN_MIDDLE,
        Button::Back => KeyCode::BTN_SIDE,
        Button::Forward => KeyCode::BTN_EXTRA,
    }
}

impl super::Backend for LinuxBackend {
    fn press(&mut self, button: Button) -> Result<()> {
        self.send(button, 1)
    }

    fn release(&mut self, button: Button) -> Result<()> {
        self.send(button, 0)
    }

    fn move_to(&mut self, point: Point) -> Result<()> {
        self.x11()?.move_to(point)
    }

    fn supports_target(&self) -> bool {
        self.target_supported
    }

    fn press_key(&mut self, key: KeyCombo) -> Result<()> {
        self.send_key(key, true)
    }

    fn release_key(&mut self, key: KeyCombo) -> Result<()> {
        self.send_key(key, false)
    }

    fn supports_keys(&self) -> bool {
        true
    }

    fn screen_bounds(&mut self) -> Result<super::ScreenBounds> {
        self.x11()?.bounds()
    }
}

/// Key codes the virtual keyboard advertises. Config can change while the
/// daemon runs, so the device covers every key the hotkey parser accepts.
fn spam_key_codes() -> Vec<KeyCode> {
    vec![
        KeyCode::KEY_A,
        KeyCode::KEY_B,
        KeyCode::KEY_C,
        KeyCode::KEY_D,
        KeyCode::KEY_E,
        KeyCode::KEY_F,
        KeyCode::KEY_G,
        KeyCode::KEY_H,
        KeyCode::KEY_I,
        KeyCode::KEY_J,
        KeyCode::KEY_K,
        KeyCode::KEY_L,
        KeyCode::KEY_M,
        KeyCode::KEY_N,
        KeyCode::KEY_O,
        KeyCode::KEY_P,
        KeyCode::KEY_Q,
        KeyCode::KEY_R,
        KeyCode::KEY_S,
        KeyCode::KEY_T,
        KeyCode::KEY_U,
        KeyCode::KEY_V,
        KeyCode::KEY_W,
        KeyCode::KEY_X,
        KeyCode::KEY_Y,
        KeyCode::KEY_Z,
        KeyCode::KEY_0,
        KeyCode::KEY_1,
        KeyCode::KEY_2,
        KeyCode::KEY_3,
        KeyCode::KEY_4,
        KeyCode::KEY_5,
        KeyCode::KEY_6,
        KeyCode::KEY_7,
        KeyCode::KEY_8,
        KeyCode::KEY_9,
        KeyCode::KEY_F1,
        KeyCode::KEY_F2,
        KeyCode::KEY_F3,
        KeyCode::KEY_F4,
        KeyCode::KEY_F5,
        KeyCode::KEY_F6,
        KeyCode::KEY_F7,
        KeyCode::KEY_F8,
        KeyCode::KEY_F9,
        KeyCode::KEY_F10,
        KeyCode::KEY_F11,
        KeyCode::KEY_F12,
        KeyCode::KEY_SPACE,
        KeyCode::KEY_TAB,
        KeyCode::KEY_ENTER,
        KeyCode::KEY_ESC,
        KeyCode::KEY_BACKSPACE,
        KeyCode::KEY_DELETE,
        KeyCode::KEY_INSERT,
        KeyCode::KEY_HOME,
        KeyCode::KEY_END,
        KeyCode::KEY_PAGEUP,
        KeyCode::KEY_PAGEDOWN,
        KeyCode::KEY_LEFT,
        KeyCode::KEY_UP,
        KeyCode::KEY_RIGHT,
        KeyCode::KEY_DOWN,
        KeyCode::KEY_MINUS,
        KeyCode::KEY_EQUAL,
        KeyCode::KEY_LEFTBRACE,
        KeyCode::KEY_RIGHTBRACE,
        KeyCode::KEY_BACKSLASH,
        KeyCode::KEY_SEMICOLON,
        KeyCode::KEY_APOSTROPHE,
        KeyCode::KEY_COMMA,
        KeyCode::KEY_DOT,
        KeyCode::KEY_SLASH,
        KeyCode::KEY_GRAVE,
        KeyCode::KEY_LEFTCTRL,
        KeyCode::KEY_LEFTALT,
        KeyCode::KEY_LEFTSHIFT,
        KeyCode::KEY_LEFTMETA,
    ]
}

pub(super) fn spam_key_code(vk: u32) -> Result<KeyCode> {
    let code = match vk {
        0x41 => KeyCode::KEY_A,
        0x42 => KeyCode::KEY_B,
        0x43 => KeyCode::KEY_C,
        0x44 => KeyCode::KEY_D,
        0x45 => KeyCode::KEY_E,
        0x46 => KeyCode::KEY_F,
        0x47 => KeyCode::KEY_G,
        0x48 => KeyCode::KEY_H,
        0x49 => KeyCode::KEY_I,
        0x4A => KeyCode::KEY_J,
        0x4B => KeyCode::KEY_K,
        0x4C => KeyCode::KEY_L,
        0x4D => KeyCode::KEY_M,
        0x4E => KeyCode::KEY_N,
        0x4F => KeyCode::KEY_O,
        0x50 => KeyCode::KEY_P,
        0x51 => KeyCode::KEY_Q,
        0x52 => KeyCode::KEY_R,
        0x53 => KeyCode::KEY_S,
        0x54 => KeyCode::KEY_T,
        0x55 => KeyCode::KEY_U,
        0x56 => KeyCode::KEY_V,
        0x57 => KeyCode::KEY_W,
        0x58 => KeyCode::KEY_X,
        0x59 => KeyCode::KEY_Y,
        0x5A => KeyCode::KEY_Z,
        0x30 => KeyCode::KEY_0,
        0x31 => KeyCode::KEY_1,
        0x32 => KeyCode::KEY_2,
        0x33 => KeyCode::KEY_3,
        0x34 => KeyCode::KEY_4,
        0x35 => KeyCode::KEY_5,
        0x36 => KeyCode::KEY_6,
        0x37 => KeyCode::KEY_7,
        0x38 => KeyCode::KEY_8,
        0x39 => KeyCode::KEY_9,
        0x70 => KeyCode::KEY_F1,
        0x71 => KeyCode::KEY_F2,
        0x72 => KeyCode::KEY_F3,
        0x73 => KeyCode::KEY_F4,
        0x74 => KeyCode::KEY_F5,
        0x75 => KeyCode::KEY_F6,
        0x76 => KeyCode::KEY_F7,
        0x77 => KeyCode::KEY_F8,
        0x78 => KeyCode::KEY_F9,
        0x79 => KeyCode::KEY_F10,
        0x7A => KeyCode::KEY_F11,
        0x7B => KeyCode::KEY_F12,
        0x20 => KeyCode::KEY_SPACE,
        0x09 => KeyCode::KEY_TAB,
        0x0D => KeyCode::KEY_ENTER,
        0x1B => KeyCode::KEY_ESC,
        0x08 => KeyCode::KEY_BACKSPACE,
        0x2E => KeyCode::KEY_DELETE,
        0x2D => KeyCode::KEY_INSERT,
        0x24 => KeyCode::KEY_HOME,
        0x23 => KeyCode::KEY_END,
        0x21 => KeyCode::KEY_PAGEUP,
        0x22 => KeyCode::KEY_PAGEDOWN,
        0x25 => KeyCode::KEY_LEFT,
        0x26 => KeyCode::KEY_UP,
        0x27 => KeyCode::KEY_RIGHT,
        0x28 => KeyCode::KEY_DOWN,
        0xBD => KeyCode::KEY_MINUS,
        0xBB => KeyCode::KEY_EQUAL,
        0xDB => KeyCode::KEY_LEFTBRACE,
        0xDD => KeyCode::KEY_RIGHTBRACE,
        0xDC => KeyCode::KEY_BACKSLASH,
        0xBA => KeyCode::KEY_SEMICOLON,
        0xDE => KeyCode::KEY_APOSTROPHE,
        0xBC => KeyCode::KEY_COMMA,
        0xBE => KeyCode::KEY_DOT,
        0xBF => KeyCode::KEY_SLASH,
        0xC0 => KeyCode::KEY_GRAVE,
        _ => bail!(
            "key `{}` cannot be sent on Linux",
            crate::state::KeyCombo {
                vk,
                ..Default::default()
            }
            .label()
        ),
    };
    Ok(code)
}

const PAUSE_TIMEOUT: Duration = Duration::from_secs(30);
const HOTKEY_RESPONSE_TIMEOUT: Duration = Duration::from_secs(2);
const KEY_REPEAT_PAIR_WAIT: Duration = Duration::from_millis(5);

const XK_SHIFT_L: u32 = 0xffe1;
const XK_SHIFT_R: u32 = 0xffe2;
const XK_CONTROL_L: u32 = 0xffe3;
const XK_CONTROL_R: u32 = 0xffe4;
const XK_META_L: u32 = 0xffe7;
const XK_META_R: u32 = 0xffe8;
const XK_ALT_L: u32 = 0xffe9;
const XK_ALT_R: u32 = 0xffea;
const XK_SUPER_L: u32 = 0xffeb;
const XK_SUPER_R: u32 = 0xffec;
const XK_CAPS_LOCK: u32 = 0xffe5;
const XK_NUM_LOCK: u32 = 0xff7f;
const XK_SCROLL_LOCK: u32 = 0xff14;

static HOTKEY_REQUEST_LOCK: Mutex<()> = Mutex::new(());
static HOTKEY_WAKE: Mutex<Option<UnixStream>> = Mutex::new(None);
static HOTKEY_PENDING: Mutex<Option<HotkeyCommand>> = Mutex::new(None);
static HOTKEY_RESPONSE: Mutex<Option<Sender<std::result::Result<(), String>>>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
pub(super) enum HotkeyCommand {
    ReloadToggle,
    ReloadHold,
    Pause,
    Resume,
}

#[derive(Clone)]
struct Registration {
    hotkey: Hotkey,
    keycode: u8,
    masks: Vec<ModMask>,
}

#[derive(Default)]
struct Registry {
    toggle: Option<Registration>,
    hold: Option<Registration>,
    paused_toggle: Option<Hotkey>,
    paused_hold: Option<Hotkey>,
}

struct PendingRelease {
    keycode: u8,
    time: u32,
    due: Instant,
}

#[derive(Default)]
struct KeyState {
    pending_release: Option<PendingRelease>,
    toggle_key: Option<u8>,
    hold_key: Option<u8>,
}

struct KeyboardLayout {
    min_keycode: u8,
    keysyms_per_keycode: usize,
    keysyms: Vec<u32>,
    modifier_keycodes: Vec<u8>,
    modifier_stride: usize,
}

impl KeyboardLayout {
    fn load(connection: &RustConnection) -> std::result::Result<Self, String> {
        let setup = connection.setup();
        let min_keycode = setup.min_keycode;
        let count = (u16::from(setup.max_keycode) - u16::from(setup.min_keycode) + 1)
            .try_into()
            .unwrap_or(u8::MAX);
        let keyboard = connection
            .get_keyboard_mapping(min_keycode, count)
            .map_err(|error| format!("failed to read the X11 keyboard mapping: {error}"))?
            .reply()
            .map_err(|error| format!("failed to receive the X11 keyboard mapping: {error}"))?;
        let modifiers = connection
            .get_modifier_mapping()
            .map_err(|error| format!("failed to read the X11 modifier mapping: {error}"))?
            .reply()
            .map_err(|error| format!("failed to receive the X11 modifier mapping: {error}"))?;
        let modifier_stride = (modifiers.keycodes.len() / 8).max(1);

        Ok(Self {
            min_keycode,
            keysyms_per_keycode: usize::from(keyboard.keysyms_per_keycode).max(1),
            keysyms: keyboard.keysyms,
            modifier_keycodes: modifiers.keycodes,
            modifier_stride,
        })
    }

    fn keycode_for_keysym(&self, keysym: u32) -> Option<u8> {
        let per_keycode = self.keysyms_per_keycode;
        for column in 0..per_keycode {
            for (index, keysyms) in self.keysyms.chunks(per_keycode).enumerate() {
                if keysyms.get(column) == Some(&keysym) {
                    let keycode =
                        u16::from(self.min_keycode).checked_add(index.try_into().ok()?)?;
                    return u8::try_from(keycode).ok();
                }
            }
        }
        None
    }

    fn modifier_group(&self, index: usize) -> &[u8] {
        let start = index.saturating_mul(self.modifier_stride);
        let end = (start + self.modifier_stride).min(self.modifier_keycodes.len());
        self.modifier_keycodes.get(start..end).unwrap_or(&[])
    }

    fn modifier_mask_for_keycode(&self, keycode: u8) -> Option<ModMask> {
        for index in 0..8 {
            if self.modifier_group(index).contains(&keycode) {
                return Some(ModMask::from(1u16 << index));
            }
        }
        None
    }

    fn modifier_mask_for_keysyms(&self, keysyms: &[u32]) -> Option<ModMask> {
        for keysym in keysyms {
            let Some(keycode) = self.keycode_for_keysym(*keysym) else {
                continue;
            };
            if let Some(mask) = self.modifier_mask_for_keycode(keycode) {
                return Some(mask);
            }
        }
        None
    }

    fn lock_mask(&self, keysym: u32, fallback: ModMask) -> ModMask {
        self.keycode_for_keysym(keysym)
            .and_then(|keycode| self.modifier_mask_for_keycode(keycode))
            .unwrap_or(fallback)
    }

    fn base_mask(&self, hotkey: &Hotkey) -> ModMask {
        let (ctrl, alt, shift, win) = hotkey.x11_modifiers();
        let mut mask = ModMask::from(0u16);
        if ctrl {
            mask |= self
                .modifier_mask_for_keysyms(&[XK_CONTROL_L, XK_CONTROL_R])
                .unwrap_or(ModMask::CONTROL);
        }
        if alt {
            mask |= self
                .modifier_mask_for_keysyms(&[XK_ALT_L, XK_ALT_R, XK_META_L, XK_META_R])
                .unwrap_or(ModMask::M1);
        }
        if shift {
            mask |= self
                .modifier_mask_for_keysyms(&[XK_SHIFT_L, XK_SHIFT_R])
                .unwrap_or(ModMask::SHIFT);
        }
        if win {
            mask |= self
                .modifier_mask_for_keysyms(&[XK_SUPER_L, XK_SUPER_R])
                .unwrap_or(ModMask::M4);
        }
        mask
    }

    fn mask_variants(&self, base: ModMask) -> Vec<ModMask> {
        let locks = [
            self.lock_mask(XK_CAPS_LOCK, ModMask::LOCK),
            self.lock_mask(XK_NUM_LOCK, ModMask::M2),
            self.lock_mask(XK_SCROLL_LOCK, ModMask::M5),
        ];
        let mut masks = Vec::with_capacity(8);
        for bits in 0..8u8 {
            let mut mask = base;
            for (index, lock) in locks.iter().enumerate() {
                if bits & (1 << index) != 0 {
                    mask |= *lock;
                }
            }
            if !masks.contains(&mask) {
                masks.push(mask);
            }
        }
        masks
    }

    fn keycode_for_hotkey(&self, hotkey: &Hotkey) -> std::result::Result<u8, String> {
        let keysym = hotkey.x11_keysym().ok_or_else(|| {
            format!(
                "key `{}` cannot be registered on X11",
                hotkey.label().to_ascii_lowercase()
            )
        })?;
        self.keycode_for_keysym(keysym).ok_or_else(|| {
            format!(
                "key `{}` is not available in the current keyboard layout",
                hotkey.label().to_ascii_lowercase()
            )
        })
    }
}

pub(crate) fn spawn_hotkey(
    shared: Arc<SharedState>,
    toggle: Hotkey,
    hold: Option<Hotkey>,
) -> Result<()> {
    if is_wayland() {
        use super::linux_portal::StartError;
        match super::linux_portal::spawn_hotkey(shared.clone(), toggle.clone(), hold.clone()) {
            Ok(()) => Ok(()),
            Err(StartError::Unavailable(portal_error)) => {
                match super::linux_evdev::spawn_hotkey(shared.clone(), toggle, hold) {
                    Ok(()) => {
                        shared.set_hotkey_fallback(format!(
                            "desktop portal unavailable: {portal_error}"
                        ));
                        Ok(())
                    }
                    Err(evdev_error) => bail!(
                        "the desktop portal has no global shortcuts ({portal_error}); input-device hotkeys failed: {evdev_error}"
                    ),
                }
            }
            Err(StartError::Failed(error)) => bail!("{error}"),
        }
    } else {
        spawn_x11_hotkey(shared, toggle, hold)
    }
}

pub(super) fn create_wake_channel() -> Result<UnixStream> {
    let (wake_read, wake_write) =
        UnixStream::pair().context("failed to create the hotkey wake channel")?;
    wake_read
        .set_nonblocking(true)
        .context("failed to configure the hotkey wake channel")?;
    *HOTKEY_WAKE.lock().unwrap() = Some(wake_write);
    Ok(wake_read)
}

pub(super) fn clear_wake_channel() {
    *HOTKEY_WAKE.lock().unwrap() = None;
}

pub(super) fn take_hotkey_command() -> Option<HotkeyCommand> {
    HOTKEY_PENDING.lock().unwrap().take()
}

fn spawn_x11_hotkey(shared: Arc<SharedState>, toggle: Hotkey, hold: Option<Hotkey>) -> Result<()> {
    let (ready_tx, ready_rx) = channel::<std::result::Result<(), String>>();
    let wake_read = create_wake_channel()?;
    let thread_shared = shared.clone();

    let spawned = thread::Builder::new().name("hotkey".into()).spawn(move || {
        let ready_ref = ready_tx.clone();
        let setup = initialize_hotkey(&thread_shared, &toggle, hold.as_ref(), &ready_ref);
        match setup {
            Ok((connection, root, layout, registry)) => {
                run_hotkey_loop(thread_shared, connection, root, layout, registry, wake_read);
            }
            Err(error) => {
                thread_shared.set_hotkey_error(error.clone());
                let _ = ready_tx.send(Err(error));
            }
        }
        clear_wake_channel();
    });

    if let Err(error) = spawned {
        clear_wake_channel();
        return Err(error).context("failed to start the global hotkey thread");
    }

    match ready_rx.recv_timeout(HOTKEY_RESPONSE_TIMEOUT) {
        Ok(Ok(())) => {
            shared.set_hotkey_backend("x11");
            shared.set_hotkey_fallback(String::new());
            Ok(())
        }
        Ok(Err(error)) => {
            clear_wake_channel();
            bail!("could not register global hotkey: {error}")
        }
        Err(_) => {
            clear_wake_channel();
            bail!("hotkey thread did not report readiness")
        }
    }
}

fn initialize_hotkey(
    shared: &SharedState,
    toggle: &Hotkey,
    hold: Option<&Hotkey>,
    ready_tx: &Sender<std::result::Result<(), String>>,
) -> std::result::Result<(RustConnection, u32, KeyboardLayout, Registry), String> {
    let (connection, screen) = x11rb::connect(None)
        .map_err(|error| format!("failed to connect to the X11 display: {error}"))?;
    let root = connection.setup().roots[screen].root;
    let attributes = ChangeWindowAttributesAux {
        event_mask: Some(EventMask::KEY_PRESS | EventMask::KEY_RELEASE),
        ..Default::default()
    };
    connection
        .change_window_attributes(root, &attributes)
        .map_err(|error| format!("failed to select X11 key events: {error}"))?
        .check()
        .map_err(|error| format!("failed to select X11 key events: {error}"))?;
    connection
        .flush()
        .map_err(|error| format!("failed to flush the X11 hotkey connection: {error}"))?;

    let layout = KeyboardLayout::load(&connection)?;
    let mut registry = Registry::default();

    let toggle_result = start_toggle(shared, &mut registry, &connection, root, &layout, toggle);
    let hold_result = match hold {
        Some(hold) if hold.to_string() == toggle.to_string() => {
            Err("the hold hotkey must differ from the toggle hotkey".to_string())
        }
        Some(hold) => start_hold(shared, &mut registry, &connection, root, &layout, hold),
        None => Ok(()),
    };

    if let Err(error) = &hold_result {
        shared.clear_hold_hotkey_active();
        shared.set_hotkey_error(error.clone());
    }

    let ready = match toggle_result {
        Ok(()) => Ok(()),
        Err(error) => {
            shared.clear_hotkey_active();
            shared.set_hotkey_error(error.clone());
            Err(error)
        }
    };
    let _ = ready_tx.send(ready);

    Ok((connection, root, layout, registry))
}

fn start_toggle(
    shared: &SharedState,
    registry: &mut Registry,
    connection: &RustConnection,
    root: u32,
    layout: &KeyboardLayout,
    hotkey: &Hotkey,
) -> std::result::Result<(), String> {
    match grab_registration(connection, root, layout, hotkey) {
        Ok(registration) => {
            registry.toggle = Some(registration);
            shared.set_hotkey_active(hotkey.to_string());
            Ok(())
        }
        Err(error) => Err(format!(
            "could not register global hotkey {}: {error}",
            hotkey.label()
        )),
    }
}

fn start_hold(
    shared: &SharedState,
    registry: &mut Registry,
    connection: &RustConnection,
    root: u32,
    layout: &KeyboardLayout,
    hotkey: &Hotkey,
) -> std::result::Result<(), String> {
    match grab_registration(connection, root, layout, hotkey) {
        Ok(registration) => {
            registry.hold = Some(registration);
            shared.set_hold_hotkey_active(hotkey.to_string());
            Ok(())
        }
        Err(error) => Err(format!(
            "could not register hold hotkey {}: {error}",
            hotkey.label()
        )),
    }
}

fn grab_registration(
    connection: &RustConnection,
    root: u32,
    layout: &KeyboardLayout,
    hotkey: &Hotkey,
) -> std::result::Result<Registration, String> {
    let keycode = layout.keycode_for_hotkey(hotkey)?;
    let masks = layout.mask_variants(layout.base_mask(hotkey));
    let mut grabbed = Vec::with_capacity(masks.len());

    for mask in &masks {
        let result = connection.grab_key(
            false,
            root,
            *mask,
            keycode,
            GrabMode::ASYNC,
            GrabMode::ASYNC,
        );
        let checked = match result {
            Ok(cookie) => cookie.check().map_err(format_grab_error),
            Err(error) => Err(format!("could not grab the key: {error}")),
        };
        if let Err(error) = checked {
            for already in &grabbed {
                if let Ok(cookie) = connection.ungrab_key(keycode, root, *already) {
                    cookie.ignore_error();
                }
            }
            let _ = connection.flush();
            return Err(error);
        }
        grabbed.push(*mask);
    }

    connection
        .flush()
        .map_err(|error| format!("failed to activate the key grab: {error}"))?;
    Ok(Registration {
        hotkey: hotkey.clone(),
        keycode,
        masks: grabbed,
    })
}

fn format_grab_error(error: ReplyError) -> String {
    match error {
        ReplyError::X11Error(error) if error.error_kind == ErrorKind::Access => {
            "the combination is already in use by another application".to_string()
        }
        other => other.to_string(),
    }
}

fn ungrab_registration(connection: &RustConnection, root: u32, registration: &Registration) {
    for mask in &registration.masks {
        if let Ok(cookie) = connection.ungrab_key(registration.keycode, root, *mask) {
            cookie.ignore_error();
        }
    }
    let _ = connection.flush();
}

fn run_hotkey_loop(
    shared: Arc<SharedState>,
    connection: RustConnection,
    root: u32,
    mut layout: KeyboardLayout,
    mut registry: Registry,
    wake_read: UnixStream,
) {
    let x11_fd = connection.stream().as_raw_fd();
    let wake_fd = wake_read.as_raw_fd();
    let mut resume_deadline: Option<Instant> = None;
    let mut keys = KeyState::default();

    loop {
        loop {
            match connection.poll_for_event() {
                Ok(Some(event)) => handle_x11_event(
                    &shared,
                    &connection,
                    root,
                    &mut layout,
                    &mut registry,
                    event,
                    &mut keys,
                ),
                Ok(None) => break,
                Err(error) => {
                    shared.set_hotkey_error(format!("the X11 hotkey connection failed: {error}"));
                    return;
                }
            }
        }

        if wake_ready(wake_fd) {
            drain_wake(&wake_read);
            let command = take_hotkey_command();
            if let Some(command) = command {
                match command {
                    HotkeyCommand::ReloadToggle => {
                        keys = KeyState::default();
                        handle_reload_toggle(&shared, &connection, root, &mut registry, &layout);
                    }
                    HotkeyCommand::ReloadHold => {
                        keys = KeyState::default();
                        handle_reload_hold(&shared, &connection, root, &mut registry, &layout);
                    }
                    HotkeyCommand::Pause => {
                        keys = KeyState::default();
                        handle_pause(
                            &shared,
                            &connection,
                            root,
                            &mut registry,
                            &mut resume_deadline,
                        );
                    }
                    HotkeyCommand::Resume => {
                        resume_deadline = None;
                        keys = KeyState::default();
                        handle_resume(&shared, &connection, root, &mut layout, &mut registry, true);
                    }
                }
            }
        }

        let now = Instant::now();
        if keys
            .pending_release
            .as_ref()
            .is_some_and(|pending| pending.due <= now)
        {
            if let Some(pending) = keys.pending_release.take() {
                process_release(&shared, pending, &mut keys);
            }
        }
        if resume_deadline.is_some_and(|deadline| deadline <= now) {
            resume_deadline = None;
            handle_resume(
                &shared,
                &connection,
                root,
                &mut layout,
                &mut registry,
                false,
            );
        }

        if shared.is_quit() {
            return;
        }

        let now = Instant::now();
        let mut timeout_ms: i32 = -1;
        if let Some(pending) = &keys.pending_release {
            let remaining = pending.due.saturating_duration_since(now);
            let millis = i32::try_from(remaining.as_millis())
                .unwrap_or(i32::MAX)
                .max(1);
            timeout_ms = if timeout_ms < 0 {
                millis
            } else {
                timeout_ms.min(millis)
            };
        }
        if let Some(deadline) = resume_deadline {
            let remaining = deadline.saturating_duration_since(now);
            let millis = i32::try_from(remaining.as_millis())
                .unwrap_or(i32::MAX)
                .max(1);
            timeout_ms = if timeout_ms < 0 {
                millis
            } else {
                timeout_ms.min(millis)
            };
        }

        let mut fds = [
            libc::pollfd {
                fd: x11_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_fd,
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout_ms) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            shared.set_hotkey_error(format!("the global hotkey poll failed: {error}"));
            return;
        }
        let x11_error = fds[0].revents & (libc::POLLERR | libc::POLLHUP | libc::POLLNVAL);
        if x11_error != 0 {
            shared.set_hotkey_error("the X11 hotkey connection closed".to_string());
            return;
        }
    }
}

fn handle_x11_event(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    layout: &mut KeyboardLayout,
    registry: &mut Registry,
    event: Event,
    keys: &mut KeyState,
) {
    match event {
        Event::KeyPress(event) => {
            let keycode = event.detail;
            let time = event.time;
            if let Some(pending) = keys.pending_release.as_ref() {
                if pending.keycode == keycode && pending.time == time {
                    keys.pending_release = None;
                    return;
                }
                if let Some(pending) = keys.pending_release.take() {
                    process_release(shared, pending, keys);
                }
            }
            if let Some(toggle) = &registry.toggle {
                if registration_matches(toggle, keycode, event.state) {
                    // X11 auto-repeat can deliver repeated presses without a
                    // release only when detectable auto-repeat is enabled.
                    // Ignore them until the pending release is processed.
                    if keys.toggle_key != Some(keycode) {
                        keys.toggle_key = Some(keycode);
                        shared.toggle();
                    }
                    return;
                }
            }
            if let Some(hold) = &registry.hold {
                if registration_matches(hold, keycode, event.state)
                    && (shared.hold_press() || shared.hold_active())
                {
                    keys.hold_key = Some(keycode);
                }
            }
        }
        Event::KeyRelease(event) => {
            if let Some(pending) = keys.pending_release.take() {
                process_release(shared, pending, keys);
            }
            let keycode = event.detail;
            if is_registered_keycode(registry, keycode) {
                keys.pending_release = Some(PendingRelease {
                    keycode,
                    time: event.time,
                    due: Instant::now() + KEY_REPEAT_PAIR_WAIT,
                });
            }
        }
        Event::MappingNotify(event)
            if event.request == Mapping::KEYBOARD || event.request == Mapping::MODIFIER =>
        {
            stop_hold_session(shared);
            *keys = KeyState::default();
            refresh_layout(shared, connection, root, layout, registry);
        }
        Event::Error(_) => {}
        _ => {}
    }
}

fn is_registered_keycode(registry: &Registry, keycode: u8) -> bool {
    registry
        .toggle
        .as_ref()
        .is_some_and(|registration| registration.keycode == keycode)
        || registry
            .hold
            .as_ref()
            .is_some_and(|registration| registration.keycode == keycode)
}

fn registration_matches(registration: &Registration, keycode: u8, state: KeyButMask) -> bool {
    if registration.keycode != keycode {
        return false;
    }
    let active_modifiers = u16::from(state) & 0x00ff;
    registration
        .masks
        .iter()
        .any(|mask| u16::from(*mask) == active_modifiers)
}

fn process_release(shared: &SharedState, pending: PendingRelease, keys: &mut KeyState) {
    if keys.toggle_key == Some(pending.keycode) {
        keys.toggle_key = None;
    }
    if keys.hold_key.take() == Some(pending.keycode) {
        shared.hold_release();
    }
}

fn refresh_layout(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    layout: &mut KeyboardLayout,
    registry: &mut Registry,
) {
    let new_layout = match KeyboardLayout::load(connection) {
        Ok(layout) => layout,
        Err(error) => {
            shared.set_hotkey_error(error);
            return;
        }
    };
    *layout = new_layout;
    let mut first_error = None;

    if let Some(current) = registry.toggle.take() {
        ungrab_registration(connection, root, &current);
        match grab_registration(connection, root, layout, &current.hotkey) {
            Ok(registration) => {
                shared.set_hotkey_active(registration.hotkey.to_string());
                registry.toggle = Some(registration);
            }
            Err(error) => {
                let message = format!(
                    "could not restore global hotkey {}: {error}",
                    current.hotkey.label()
                );
                shared.clear_hotkey_active();
                registry.paused_toggle = Some(current.hotkey);
                first_error.get_or_insert(message);
            }
        }
    }

    if let Some(current) = registry.hold.take() {
        ungrab_registration(connection, root, &current);
        match grab_registration(connection, root, layout, &current.hotkey) {
            Ok(registration) => {
                shared.set_hold_hotkey_active(registration.hotkey.to_string());
                registry.hold = Some(registration);
            }
            Err(error) => {
                let message = format!(
                    "could not restore hold hotkey {}: {error}",
                    current.hotkey.label()
                );
                shared.clear_hold_hotkey_active();
                registry.paused_hold = Some(current.hotkey);
                first_error.get_or_insert(message);
            }
        }
    }

    if let Some(error) = first_error {
        shared.set_hotkey_error(error);
    }
}

fn handle_reload_toggle(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    registry: &mut Registry,
    layout: &KeyboardLayout,
) {
    let Some(combo) = shared.take_hotkey_request() else {
        respond(Ok(()));
        return;
    };

    let hotkey = match Hotkey::parse(&combo) {
        Ok(hotkey) => hotkey,
        Err(error) => {
            let message = format!("invalid hotkey: {error:#}");
            shared.set_hotkey_error(message.clone());
            respond(Err(message));
            return;
        }
    };
    let canonical = hotkey.to_string();

    if shared.status().hold_hotkey.eq_ignore_ascii_case(&canonical) {
        let message = "the toggle and hold hotkeys must differ".to_string();
        shared.set_hotkey_error(message.clone());
        respond(Err(message));
        return;
    }

    if let Some(current) = &registry.toggle {
        if current.hotkey == hotkey {
            shared.set_hotkey_active(canonical);
            respond(Ok(()));
            return;
        }
    }

    stop_hold_session(shared);

    if let Some(paused) = &mut registry.paused_toggle {
        *paused = hotkey;
        shared.clear_hotkey_active();
        respond(Ok(()));
        return;
    }

    match grab_registration(connection, root, layout, &hotkey) {
        Ok(registration) => {
            if let Some(old) = registry.toggle.replace(registration) {
                ungrab_registration(connection, root, &old);
            }
            shared.set_hotkey_active(canonical);
            respond(Ok(()));
        }
        Err(error) => {
            let message = match &registry.toggle {
                Some(current) => format!(
                    "could not register global hotkey {}: {error}; {} is still active",
                    hotkey.label(),
                    current.hotkey.label()
                ),
                None => format!(
                    "could not register global hotkey {}: {error}",
                    hotkey.label()
                ),
            };
            shared.set_hotkey_error(message.clone());
            respond(Err(message));
        }
    }
}

fn handle_reload_hold(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    registry: &mut Registry,
    layout: &KeyboardLayout,
) {
    let Some(combo) = shared.take_hold_hotkey_request() else {
        respond(Ok(()));
        return;
    };

    if combo.trim().is_empty() {
        stop_hold_session(shared);
        if let Some(current) = registry.hold.take() {
            ungrab_registration(connection, root, &current);
        }
        registry.paused_hold = None;
        shared.clear_hold_hotkey_active();
        respond(Ok(()));
        return;
    }

    let hotkey = match Hotkey::parse(&combo) {
        Ok(hotkey) => hotkey,
        Err(error) => {
            let message = format!("invalid hold hotkey: {error:#}");
            shared.set_hotkey_error(message.clone());
            respond(Err(message));
            return;
        }
    };
    let canonical = hotkey.to_string();

    if shared.hotkey_requested().eq_ignore_ascii_case(&canonical) {
        let message = "the toggle and hold hotkeys must differ".to_string();
        shared.set_hotkey_error(message.clone());
        respond(Err(message));
        return;
    }

    if let Some(current) = &registry.hold {
        if current.hotkey == hotkey {
            shared.set_hold_hotkey_active(canonical);
            respond(Ok(()));
            return;
        }
    }

    stop_hold_session(shared);

    if let Some(paused) = &mut registry.paused_hold {
        *paused = hotkey;
        shared.clear_hold_hotkey_active();
        respond(Ok(()));
        return;
    }

    match grab_registration(connection, root, layout, &hotkey) {
        Ok(registration) => {
            if let Some(old) = registry.hold.replace(registration) {
                ungrab_registration(connection, root, &old);
            }
            shared.set_hold_hotkey_active(canonical);
            respond(Ok(()));
        }
        Err(error) => {
            let message = match &registry.hold {
                Some(current) => format!(
                    "could not register hold hotkey {}: {error}; {} is still active",
                    hotkey.label(),
                    current.hotkey.label()
                ),
                None => format!("could not register hold hotkey {}: {error}", hotkey.label()),
            };
            shared.set_hotkey_error(message.clone());
            respond(Err(message));
        }
    }
}

fn handle_pause(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    registry: &mut Registry,
    resume_deadline: &mut Option<Instant>,
) {
    stop_hold_session(shared);

    if let Some(current) = registry.toggle.take() {
        ungrab_registration(connection, root, &current);
        registry.paused_toggle = Some(current.hotkey);
    } else if registry.paused_toggle.is_none() {
        if let Ok(hotkey) = Hotkey::parse(&shared.hotkey_requested()) {
            registry.paused_toggle = Some(hotkey);
        }
    }

    if let Some(current) = registry.hold.take() {
        ungrab_registration(connection, root, &current);
        registry.paused_hold = Some(current.hotkey);
    } else if registry.paused_hold.is_none() {
        let requested = shared.hold_hotkey_requested();
        if !requested.is_empty() {
            if let Ok(hotkey) = Hotkey::parse(&requested) {
                registry.paused_hold = Some(hotkey);
            }
        }
    }

    shared.clear_hotkey_active();
    shared.clear_hold_hotkey_active();
    shared.set_hotkey_paused(true);
    *resume_deadline = Some(Instant::now() + PAUSE_TIMEOUT);
    respond(Ok(()));
}

fn handle_resume(
    shared: &SharedState,
    connection: &RustConnection,
    root: u32,
    layout: &mut KeyboardLayout,
    registry: &mut Registry,
    reply: bool,
) {
    shared.set_hotkey_paused(false);
    let mut first_error = None;

    if registry.toggle.is_none() {
        if let Some(paused) = registry.paused_toggle.take() {
            match grab_registration(connection, root, layout, &paused) {
                Ok(registration) => {
                    shared.set_hotkey_active(paused.to_string());
                    registry.toggle = Some(registration);
                }
                Err(error) => {
                    let message = format!(
                        "could not restore global hotkey {}: {error}",
                        paused.label()
                    );
                    registry.paused_toggle = Some(paused);
                    shared.clear_hotkey_active();
                    shared.set_hotkey_error(message.clone());
                    first_error.get_or_insert(message);
                }
            }
        }
    }

    if registry.hold.is_none() {
        if let Some(paused) = registry.paused_hold.take() {
            match grab_registration(connection, root, layout, &paused) {
                Ok(registration) => {
                    shared.set_hold_hotkey_active(paused.to_string());
                    registry.hold = Some(registration);
                }
                Err(error) => {
                    let message =
                        format!("could not restore hold hotkey {}: {error}", paused.label());
                    registry.paused_hold = Some(paused);
                    shared.clear_hold_hotkey_active();
                    first_error.get_or_insert(message);
                }
            }
        }
    }

    if let Some(error) = &first_error {
        shared.set_hotkey_error(error.clone());
    }

    if reply {
        match first_error {
            Some(error) => respond(Err(error)),
            None => respond(Ok(())),
        }
    }
}

fn stop_hold_session(shared: &SharedState) {
    if shared.hold_active() {
        shared.hold_release();
    }
}

pub(crate) fn request_hotkey(shared: &SharedState, combo: &str) -> Result<()> {
    let hotkey = Hotkey::parse(combo)?;
    shared.request_hotkey(hotkey.to_string());
    send_hotkey_message(HotkeyCommand::ReloadToggle)
}

pub(crate) fn request_hold_hotkey(shared: &SharedState, combo: Option<&str>) -> Result<()> {
    let canonical = match combo {
        Some(combo) => Hotkey::parse(combo)?.to_string(),
        None => String::new(),
    };
    shared.request_hold_hotkey(canonical);
    send_hotkey_message(HotkeyCommand::ReloadHold)
}

pub(crate) fn pause_registration(_shared: &SharedState) -> Result<()> {
    send_hotkey_message(HotkeyCommand::Pause)
}

pub(crate) fn resume_registration(_shared: &SharedState) -> Result<()> {
    send_hotkey_message(HotkeyCommand::Resume)
}

pub(crate) fn hotkey_thread_running() -> bool {
    HOTKEY_WAKE.lock().unwrap().is_some()
}

fn send_hotkey_message(command: HotkeyCommand) -> Result<()> {
    let _serial = HOTKEY_REQUEST_LOCK.lock().unwrap();

    let (response_tx, response_rx) = channel();
    *HOTKEY_RESPONSE.lock().unwrap() = Some(response_tx);
    *HOTKEY_PENDING.lock().unwrap() = Some(command);

    let wake_result = {
        let mut wake = HOTKEY_WAKE.lock().unwrap();
        match wake.as_mut() {
            Some(stream) => stream
                .write_all(&[1])
                .context("failed to wake the global hotkey thread"),
            None => bail!("the global hotkey thread is not running"),
        }
    };
    if let Err(error) = wake_result {
        let _ = HOTKEY_RESPONSE.lock().unwrap().take();
        let _ = HOTKEY_PENDING.lock().unwrap().take();
        return Err(error);
    }

    match response_rx.recv_timeout(HOTKEY_RESPONSE_TIMEOUT) {
        Ok(Ok(())) => Ok(()),
        Ok(Err(error)) => bail!("{error}"),
        Err(_) => {
            let _ = HOTKEY_RESPONSE.lock().unwrap().take();
            let _ = HOTKEY_PENDING.lock().unwrap().take();
            bail!("the global hotkey thread did not respond")
        }
    }
}

pub(super) fn respond(result: std::result::Result<(), String>) {
    if let Some(sender) = HOTKEY_RESPONSE.lock().unwrap().take() {
        let _ = sender.send(result);
    }
}

pub(super) fn wake_ready(fd: RawFd) -> bool {
    let mut fds = [libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    }];
    let ready = unsafe { libc::poll(fds.as_mut_ptr(), 1, 0) };
    ready > 0 && fds[0].revents & libc::POLLIN != 0
}

pub(super) fn drain_wake(mut wake: &UnixStream) {
    let mut buffer = [0u8; 64];
    loop {
        match wake.read(&mut buffer) {
            Ok(0) => break,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => break,
            Err(_) => break,
        }
    }
}

pub fn hotkey_supported() -> bool {
    if is_wayland() {
        super::linux_portal::availability().is_ok() || super::linux_evdev::availability().is_ok()
    } else {
        has_display()
    }
}

/// Why Wayland fell back to a manual compositor binding, for status and diagnostics.
pub fn manual_hotkey_reason() -> String {
    let portal = super::linux_portal::availability()
        .err()
        .unwrap_or_else(|| "available".to_string());
    let evdev = super::linux_evdev::availability()
        .err()
        .unwrap_or_else(|| "available".to_string());
    format!("desktop portal: {portal}; input devices: {evdev}")
}

pub fn target_supported() -> bool {
    !is_wayland() && has_display()
}

/// Centre of the whole virtual desktop in physical pixels.
pub fn screen_center() -> Result<Point> {
    X11::connect()?.screen_center()
}

/// Centre of the topmost window that does not belong to this process.
pub fn active_window_center() -> Result<Point> {
    X11::connect()?.window_center()
}

pub fn cursor_position() -> Result<Point> {
    let x11 = X11::connect()?;
    let reply = x11
        .connection
        .query_pointer(x11.root)
        .context("failed to query the X11 cursor")?
        .reply()
        .context("failed to read the X11 cursor position")?;
    Ok(Point::new(reply.root_x as i32, reply.root_y as i32))
}

/// Wait for the next mouse click and return the pointer position. Escape
/// cancels the capture. Only X11 is supported: Wayland does not let a normal
/// client read the global pointer position.
pub fn capture_point() -> Result<Option<Point>> {
    const POLL: Duration = Duration::from_millis(8);
    const RELEASE_WAIT: Duration = Duration::from_secs(3);

    let x11 = X11::connect()?;
    let escape = escape_keycode(&x11);

    let query = || -> Result<QueryPointerReply> {
        x11.connection
            .query_pointer(x11.root)
            .context("failed to query the X11 cursor")?
            .reply()
            .context("failed to read the X11 cursor position")
    };
    let any_button = |reply: &QueryPointerReply| {
        reply
            .mask
            .intersects(KeyButMask::BUTTON1 | KeyButMask::BUTTON2 | KeyButMask::BUTTON3)
    };

    // The eyedropper button was clicked with the mouse; wait for the release
    // before looking for the target click.
    let deadline = Instant::now() + RELEASE_WAIT;
    while any_button(&query()?) && Instant::now() < deadline {
        thread::sleep(POLL);
    }

    loop {
        thread::sleep(POLL);

        if let Some(code) = escape {
            let keys = x11
                .connection
                .query_keymap()
                .context("failed to query the X11 keyboard")?
                .reply()
                .context("failed to read the X11 keyboard state")?
                .keys;
            let index = usize::from(code / 8);
            if keys
                .get(index)
                .is_some_and(|byte| byte & (1 << (code % 8)) != 0)
            {
                return Ok(None);
            }
        }

        let reply = query()?;
        if any_button(&reply) {
            return Ok(Some(Point::new(reply.root_x as i32, reply.root_y as i32)));
        }
    }
}

fn escape_keycode(x11: &X11) -> Option<u8> {
    const XK_ESCAPE: u32 = 0xff1b;

    let setup = x11.connection.setup();
    let count = (u16::from(setup.max_keycode) - u16::from(setup.min_keycode) + 1)
        .try_into()
        .unwrap_or(u8::MAX);
    let reply = x11
        .connection
        .get_keyboard_mapping(setup.min_keycode, count)
        .ok()?
        .reply()
        .ok()?;
    let per_keycode = usize::from(reply.keysyms_per_keycode).max(1);

    for (index, keysyms) in reply.keysyms.chunks(per_keycode).enumerate() {
        if keysyms.contains(&XK_ESCAPE) {
            return u8::try_from(u16::from(setup.min_keycode) + index as u16).ok();
        }
    }

    None
}

pub fn is_wayland() -> bool {
    if env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty()) {
        return true;
    }

    env::var("XDG_SESSION_TYPE").is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
}

fn has_display() -> bool {
    env::var_os("DISPLAY").is_some_and(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_buttons_map_to_back_and_forward_evdev_codes() {
        assert_eq!(button_code(Button::Back), KeyCode::BTN_SIDE);
        assert_eq!(button_code(Button::Forward), KeyCode::BTN_EXTRA);
        assert_eq!(button_code(Button::Middle), KeyCode::BTN_MIDDLE);
    }

    fn mapped_layout() -> KeyboardLayout {
        let rows = [
            [0x0061, 0x0041], // a / A
            [0x0063, 0x0043], // c / C
            [XK_SHIFT_L, XK_SHIFT_R],
            [XK_CONTROL_L, XK_CONTROL_R],
            [XK_ALT_L, XK_ALT_R],
            [XK_SUPER_L, XK_SUPER_R],
            [XK_CAPS_LOCK, 0],
            [XK_NUM_LOCK, 0],
            [XK_SCROLL_LOCK, 0],
        ];
        let keysyms = rows.into_iter().flatten().collect();
        let stride = 3;
        let mut modifier_keycodes = vec![0u8; stride * 8];
        // keycodes 10..=18 map to groups Shift, Lock, Control, Mod1,
        // Mod2, Mod3, Mod4 and Mod5 respectively.
        for (group, keycode) in [
            (0, 12),
            (1, 16),
            (2, 13),
            (3, 14),
            (4, 17),
            (5, 0),
            (6, 15),
            (7, 18),
        ] {
            modifier_keycodes[group * stride] = keycode;
        }
        KeyboardLayout {
            min_keycode: 10,
            keysyms_per_keycode: 2,
            keysyms,
            modifier_keycodes,
            modifier_stride: stride,
        }
    }

    #[test]
    fn keyboard_layout_resolves_keysyms_and_modifier_masks() {
        let layout = mapped_layout();
        assert_eq!(layout.keycode_for_keysym(0x0061), Some(10));
        assert_eq!(layout.keycode_for_keysym(0x0063), Some(11));
        assert_eq!(layout.keycode_for_keysym(0x0043), Some(11));
        assert_eq!(layout.keycode_for_keysym(0x007a), None);

        let hotkey = Hotkey::parse("ctrl+alt+shift+win+c").unwrap();
        let base = layout.base_mask(&hotkey);
        assert_eq!(
            base,
            ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT | ModMask::M4
        );
        let variants = layout.mask_variants(base);
        assert_eq!(variants.len(), 8);
        assert!(variants.contains(&base));
        assert!(variants.contains(&(base | ModMask::LOCK)));
        assert!(variants.contains(&(base | ModMask::M2)));
        assert!(variants.contains(&(base | ModMask::M5)));
        assert!(variants.contains(&(base | ModMask::LOCK | ModMask::M2 | ModMask::M5)));
    }

    #[test]
    fn keyboard_layout_falls_back_to_standard_modifier_masks() {
        let layout = KeyboardLayout {
            min_keycode: 8,
            keysyms_per_keycode: 1,
            keysyms: vec![0x0063],
            modifier_keycodes: vec![0; 8],
            modifier_stride: 1,
        };
        assert_eq!(layout.keycode_for_keysym(0x0063), Some(8));
        let hotkey = Hotkey::parse("ctrl+alt+shift+win+c").unwrap();
        let base = layout.base_mask(&hotkey);
        assert_eq!(
            base,
            ModMask::CONTROL | ModMask::M1 | ModMask::SHIFT | ModMask::M4
        );
        assert_eq!(layout.lock_mask(XK_CAPS_LOCK, ModMask::LOCK), ModMask::LOCK);
        assert_eq!(layout.mask_variants(base).len(), 8);
    }
}
