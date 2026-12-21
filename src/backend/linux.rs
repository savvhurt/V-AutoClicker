use std::env;
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use evdev::uinput::VirtualDevice;
use evdev::{
    AttributeSet, BusType, EventType, InputEvent, InputId, KeyCode, RelativeAxisCode,
    SynchronizationCode,
};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as XprotoConnectionExt, KeyButMask, MapState, QueryPointerReply,
};
use x11rb::rust_connection::RustConnection;

use crate::state::{Button, KeyCombo, Point};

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

fn spam_key_code(vk: u32) -> Result<KeyCode> {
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
}
