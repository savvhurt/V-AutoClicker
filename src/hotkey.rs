use std::fmt;
use std::fmt::Write as _;

use anyhow::{Result, bail};

#[cfg(windows)]
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN,
};

pub(crate) const DEFAULT: &str = "ctrl+alt+c";

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) struct Hotkey {
    ctrl: bool,
    alt: bool,
    shift: bool,
    win: bool,
    vk: u32,
    key: String,
}

impl Hotkey {
    pub(crate) fn parse(value: &str) -> Result<Self> {
        let mut hotkey = Self {
            ctrl: false,
            alt: false,
            shift: false,
            win: false,
            vk: 0,
            key: String::new(),
        };
        let mut key = None;
        for part in value
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            // Every part but the last is a modifier. Keep the newest part
            // pending so the final token becomes the key without collecting a
            // temporary vector on this hot path.
            let Some(modifier) = key.replace(part) else {
                continue;
            };
            if modifier.eq_ignore_ascii_case("ctrl") || modifier.eq_ignore_ascii_case("control") {
                hotkey.ctrl = true;
            } else if modifier.eq_ignore_ascii_case("alt") {
                hotkey.alt = true;
            } else if modifier.eq_ignore_ascii_case("shift") {
                hotkey.shift = true;
            } else if modifier.eq_ignore_ascii_case("win")
                || modifier.eq_ignore_ascii_case("super")
                || modifier.eq_ignore_ascii_case("meta")
                || modifier.eq_ignore_ascii_case("cmd")
            {
                hotkey.win = true;
            } else {
                bail!(
                    "unknown hotkey modifier `{}`",
                    modifier.to_ascii_lowercase()
                );
            }
        }
        let Some(key) = key else {
            bail!("hotkey is empty; use a key such as f8 or ctrl+alt+c");
        };

        let (vk, canonical, needs_shift) = parse_key(key)?;
        hotkey.vk = vk;
        hotkey.key = canonical;
        // Symbols such as `!` or `{` live on a shifted key. Registering them
        // without MOD_SHIFT would never match (and `!` would collide with `1`).
        hotkey.shift |= needs_shift;
        Ok(hotkey)
    }

    /// Modifier order shared by the label, the config format and the release
    /// watcher. Each entry carries both physical virtual-key codes: `RegisterHotKey`
    /// accepts either side, so the watcher must too.
    fn parts(&self) -> [(bool, &'static str, [u32; 2]); 4] {
        [
            (self.ctrl, "ctrl", [0xA2, 0xA3]),
            (self.alt, "alt", [0xA4, 0xA5]),
            (self.shift, "shift", [0xA0, 0xA1]),
            (self.win, "win", [0x5B, 0x5C]),
        ]
    }

    /// Copy the key and modifiers into the compact form used by key-spam mode.
    pub(crate) fn combo(&self) -> crate::state::KeyCombo {
        crate::state::KeyCombo {
            vk: self.vk,
            ctrl: self.ctrl,
            alt: self.alt,
            shift: self.shift,
            win: self.win,
        }
    }

    #[cfg(windows)]
    pub(crate) fn vk(&self) -> u32 {
        self.vk
    }

    #[cfg(windows)]
    pub(crate) fn modifiers(&self) -> HOT_KEY_MODIFIERS {
        let mut modifiers = HOT_KEY_MODIFIERS(0);
        if self.ctrl {
            modifiers |= MOD_CONTROL;
        }
        if self.alt {
            modifiers |= MOD_ALT;
        }
        if self.shift {
            modifiers |= MOD_SHIFT;
        }
        if self.win {
            modifiers |= MOD_WIN;
        }
        modifiers
    }

    /// Whether the key and every modifier are currently held down. Used to
    /// detect the release of a hold-to-click hotkey, because `RegisterHotKey`
    /// only reports the initial press.
    #[cfg(windows)]
    pub(crate) fn is_down(&self) -> bool {
        fn down(vk: u32) -> bool {
            (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
        }

        down(self.vk)
            && self
                .parts()
                .into_iter()
                .all(|(enabled, _, vks)| !enabled || vks.into_iter().any(down))
    }

    /// XDG shortcuts-spec trigger such as `CTRL+ALT+c`.
    #[cfg(target_os = "linux")]
    pub(crate) fn portal_trigger(&self) -> Option<String> {
        let key = match self.key.as_str() {
            "Space" => "space",
            "Tab" => "Tab",
            "Enter" => "Return",
            "Escape" => "Escape",
            "Backspace" => "BackSpace",
            "Delete" => "Delete",
            "Insert" => "Insert",
            "Home" => "Home",
            "End" => "End",
            "PageUp" => "Prior",
            "PageDown" => "Next",
            "Left" => "Left",
            "Up" => "Up",
            "Right" => "Right",
            "Down" => "Down",
            "Minus" => "minus",
            "Equals" => "equal",
            "OpenBracket" => "bracketleft",
            "CloseBracket" => "bracketright",
            "Backslash" => "backslash",
            "Semicolon" => "semicolon",
            "Quote" => "apostrophe",
            "Comma" => "comma",
            "Period" => "period",
            "Slash" => "slash",
            "Backtick" => "grave",
            name if name.len() == 1 && name.as_bytes()[0].is_ascii_alphabetic() => {
                return {
                    let mut trigger = self.portal_modifiers();
                    trigger.push_str(&name.to_ascii_lowercase());
                    Some(trigger)
                };
            }
            name if name.len() == 1 && name.as_bytes()[0].is_ascii_digit() => {
                return {
                    let mut trigger = self.portal_modifiers();
                    trigger.push_str(name);
                    Some(trigger)
                };
            }
            name if name.starts_with('F') => name,
            _ => return None,
        };
        let mut trigger = self.portal_modifiers();
        trigger.push_str(key);
        Some(trigger)
    }

    #[cfg(target_os = "linux")]
    fn portal_modifiers(&self) -> String {
        let mut trigger = String::new();
        if self.ctrl {
            trigger.push_str("CTRL+");
        }
        if self.alt {
            trigger.push_str("ALT+");
        }
        if self.shift {
            trigger.push_str("SHIFT+");
        }
        if self.win {
            trigger.push_str("LOGO+");
        }
        trigger
    }

    /// Modifier flags in the order `(ctrl, alt, shift, win)`.
    #[cfg(target_os = "linux")]
    pub(crate) fn x11_modifiers(&self) -> (bool, bool, bool, bool) {
        (self.ctrl, self.alt, self.shift, self.win)
    }

    /// X11 keysym for the canonical key. Key symbols follow the US layout
    /// values so the keycode is resolved from the active keyboard mapping
    /// instead of assuming a fixed numeric keycode.
    #[cfg(target_os = "linux")]
    pub(crate) fn x11_keysym(&self) -> Option<u32> {
        let keysym = match self.vk {
            0x41..=0x5A => self.vk + 0x20,
            0x30..=0x39 => self.vk,
            0x70..=0x87 => 0xFFBE + (self.vk - 0x70),
            0x20 => 0x0020, // space
            0x09 => 0xFF09, // tab
            0x0D => 0xFF0D, // return
            0x1B => 0xFF1B, // escape
            0x08 => 0xFF08, // backspace
            0x2E => 0xFFFF, // delete
            0x2D => 0xFF63, // insert
            0x24 => 0xFF50, // home
            0x23 => 0xFF57, // end
            0x21 => 0xFF55, // page up
            0x22 => 0xFF56, // page down
            0x25 => 0xFF51, // left
            0x26 => 0xFF52, // up
            0x27 => 0xFF53, // right
            0x28 => 0xFF54, // down
            0xBD => 0x002D, // minus
            0xBB => 0x003D, // equals
            0xDB => 0x005B, // bracketleft
            0xDD => 0x005D, // bracketright
            0xDC => 0x005C, // backslash
            0xBA => 0x003B, // semicolon
            0xDE => 0x0027, // apostrophe
            0xBC => 0x002C, // comma
            0xBE => 0x002E, // period
            0xBF => 0x002F, // slash
            0xC0 => 0x0060, // grave
            _ => return None,
        };
        Some(keysym)
    }

    /// Human-readable form used by the GUI, e.g. `CTRL + ALT + C`.
    #[cfg_attr(not(feature = "gui"), allow(dead_code))]
    pub(crate) fn label(&self) -> String {
        let mut out = String::with_capacity(24);
        let mut first = true;
        for (enabled, name, _) in self.parts() {
            if enabled {
                if !first {
                    out.push_str(" + ");
                }
                for byte in name.bytes() {
                    out.push(byte.to_ascii_uppercase() as char);
                }
                first = false;
            }
        }
        if !first {
            out.push_str(" + ");
        }
        for character in key_label(&self.key).chars() {
            out.push(character.to_ascii_uppercase());
        }
        out
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (enabled, name, _) in self.parts() {
            if enabled {
                if !first {
                    f.write_str("+")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }

        if !first {
            f.write_str("+")?;
        }
        for character in self.key.chars() {
            f.write_char(character.to_ascii_lowercase())?;
        }
        Ok(())
    }
}

#[cfg_attr(not(feature = "gui"), allow(dead_code))]
fn key_label(key: &str) -> &str {
    match key {
        "Space" => "Space",
        "Escape" => "Esc",
        "Minus" => "-",
        "Equals" => "=",
        "OpenBracket" => "[",
        "CloseBracket" => "]",
        "Backslash" => "\\",
        "Semicolon" => ";",
        "Quote" => "'",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backtick" => "`",
        other => other,
    }
}

fn parse_key(key: &str) -> Result<(u32, String, bool)> {
    let upper = key.trim().to_ascii_uppercase();

    if upper.is_empty() {
        bail!("hotkey is empty; use a key such as f8 or ctrl+alt+c");
    }

    if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        if byte.is_ascii_alphanumeric() {
            return Ok((byte as u32, upper, false));
        }
    }

    if let Some(number) = upper.strip_prefix('F') {
        if let Ok(number) = number.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Ok((0x70 + number - 1, upper, false));
            }
        }
    }

    let (vk, canonical, needs_shift) = match upper.as_str() {
        "SPACE" => (0x20, "Space", false),
        "TAB" => (0x09, "Tab", false),
        "ENTER" | "RETURN" => (0x0D, "Enter", false),
        "ESC" | "ESCAPE" => (0x1B, "Escape", false),
        "BACKSPACE" | "BKSP" => (0x08, "Backspace", false),
        "DELETE" | "DEL" => (0x2E, "Delete", false),
        "INSERT" | "INS" => (0x2D, "Insert", false),
        "HOME" => (0x24, "Home", false),
        "END" => (0x23, "End", false),
        "PAGEUP" | "PGUP" | "PRIOR" => (0x21, "PageUp", false),
        "PAGEDOWN" | "PGDN" | "NEXT" => (0x22, "PageDown", false),
        "LEFT" | "ARROWLEFT" => (0x25, "Left", false),
        "UP" | "ARROWUP" => (0x26, "Up", false),
        "RIGHT" | "ARROWRIGHT" => (0x27, "Right", false),
        "DOWN" | "ARROWDOWN" => (0x28, "Down", false),
        "MINUS" | "-" => (0xBD, "Minus", false),
        "EQUALS" | "EQUAL" | "=" => (0xBB, "Equals", false),
        "PLUS" => (0xBB, "Equals", true),
        "OPENBRACKET" | "LBRACKET" | "LEFTBRACKET" | "[" => (0xDB, "OpenBracket", false),
        "OPENCURLYBRACKET" | "{" => (0xDB, "OpenBracket", true),
        "CLOSEBRACKET" | "RBRACKET" | "RIGHTBRACKET" | "]" => (0xDD, "CloseBracket", false),
        "CLOSECURLYBRACKET" | "}" => (0xDD, "CloseBracket", true),
        "BACKSLASH" | "\\" => (0xDC, "Backslash", false),
        "PIPE" | "|" => (0xDC, "Backslash", true),
        "SEMICOLON" | ";" => (0xBA, "Semicolon", false),
        "COLON" | ":" => (0xBA, "Semicolon", true),
        "QUOTE" | "APOSTROPHE" | "'" => (0xDE, "Quote", false),
        "COMMA" | "," => (0xBC, "Comma", false),
        "PERIOD" | "DOT" | "." => (0xBE, "Period", false),
        "SLASH" | "/" => (0xBF, "Slash", false),
        "QUESTIONMARK" | "?" => (0xBF, "Slash", true),
        "BACKTICK" | "BACKQUOTE" | "GRAVE" | "`" => (0xC0, "Backtick", false),
        "EXCLAMATIONMARK" | "!" => (0x31, "1", true),
        other => bail!("unsupported hotkey key `{other}`"),
    };

    Ok((vk, canonical.to_string(), needs_shift))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_default_hotkey() {
        let hotkey = Hotkey::parse("ctrl+alt+c").unwrap();
        assert!(hotkey.ctrl);
        assert!(hotkey.alt);
        assert!(!hotkey.shift);
        assert!(!hotkey.win);
        assert_eq!(hotkey.vk, 'C' as u32);
        assert_eq!(hotkey.to_string(), "ctrl+alt+c");
        assert_eq!(hotkey.label(), "CTRL + ALT + C");
    }

    #[test]
    fn parses_single_keys_without_modifiers() {
        for (combo, vk) in [
            ("f8", 0x77),
            ("F24", 0x87),
            ("a", 'A' as u32),
            ("7", '7' as u32),
            ("space", 0x20),
            ("esc", 0x1B),
            ("left", 0x25),
            ("pagedown", 0x22),
            ("minus", 0xBD),
            ("[", 0xDB),
            ("'", 0xDE),
            ("`", 0xC0),
        ] {
            let hotkey = Hotkey::parse(combo).unwrap();
            assert_eq!(hotkey.vk, vk, "wrong virtual key for {combo}");
        }

        assert_eq!(Hotkey::parse("F8").unwrap().to_string(), "f8");
        assert_eq!(Hotkey::parse("Esc").unwrap().label(), "ESC");
        assert_eq!(Hotkey::parse("[").unwrap().label(), "[");
    }

    #[test]
    fn parses_function_keys_and_modifiers() {
        let hotkey = Hotkey::parse("ctrl+shift+f8").unwrap();
        assert!(hotkey.ctrl);
        assert!(hotkey.shift);
        assert_eq!(hotkey.vk, 0x70 + 7);
        assert_eq!(hotkey.to_string(), "ctrl+shift+f8");
    }

    #[test]
    fn canonicalizes_order_and_aliases() {
        let hotkey = Hotkey::parse("alt+control+space").unwrap();
        assert_eq!(hotkey.to_string(), "ctrl+alt+space");
        assert_eq!(hotkey.label(), "CTRL + ALT + SPACE");
    }

    #[test]
    fn shifted_symbols_set_the_shift_modifier() {
        for (combo, canonical) in [
            ("!", "shift+1"),
            ("{", "shift+openbracket"),
            ("}", "shift+closebracket"),
            (":", "shift+semicolon"),
            ("?", "shift+slash"),
            ("plus", "shift+equals"),
            ("|", "shift+backslash"),
        ] {
            let hotkey = Hotkey::parse(combo).unwrap();
            assert!(hotkey.shift, "`{combo}` must require Shift");
            assert_eq!(hotkey.to_string(), canonical, "wrong form for `{combo}`");
        }

        assert_eq!(Hotkey::parse("shift+!").unwrap().to_string(), "shift+1");
        assert_eq!(Hotkey::parse("!").unwrap().label(), "SHIFT + 1");

        let minus = Hotkey::parse("-").unwrap();
        assert!(!minus.shift);
        assert_eq!(minus.to_string(), "minus");
    }

    #[test]
    fn modifiers_cover_both_physical_keys() {
        let hotkey = Hotkey::parse("ctrl+alt+shift+win+f8").unwrap();
        assert_eq!(
            hotkey.parts(),
            [
                (true, "ctrl", [0xA2, 0xA3]),
                (true, "alt", [0xA4, 0xA5]),
                (true, "shift", [0xA0, 0xA1]),
                (true, "win", [0x5B, 0x5C]),
            ]
        );
    }

    #[test]
    fn rejects_empty_and_modifier_only_hotkeys() {
        assert!(Hotkey::parse("").is_err());
        assert!(Hotkey::parse("   ").is_err());
        assert!(Hotkey::parse("ctrl").is_err());
        assert!(Hotkey::parse("ctrl+alt+shift").is_err());
        assert!(Hotkey::parse("ctrl+alt+unknown").is_err());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn maps_hotkeys_to_x11_keysyms() {
        for (combo, keysym) in [
            ("ctrl+alt+c", 0x0063),
            ("f8", 0xFFC5),
            ("f24", 0xFFD5),
            ("7", 0x0037),
            ("space", 0x0020),
            ("escape", 0xFF1B),
            ("delete", 0xFFFF),
            ("left", 0xFF51),
            ("minus", 0x002D),
            ("[", 0x005B),
            ("'", 0x0027),
            ("`", 0x0060),
        ] {
            let hotkey = Hotkey::parse(combo).unwrap();
            assert_eq!(
                hotkey.x11_keysym(),
                Some(keysym),
                "wrong keysym for {combo}"
            );
        }

        let hotkey = Hotkey::parse("ctrl+alt+shift+win+f8").unwrap();
        assert_eq!(hotkey.x11_modifiers(), (true, true, true, true));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn maps_hotkeys_to_portal_trigger_names() {
        for (combo, trigger) in [
            ("ctrl+alt+c", "CTRL+ALT+c"),
            ("ctrl+shift+f8", "CTRL+SHIFT+F8"),
            ("win+space", "LOGO+space"),
            ("7", "7"),
            ("escape", "Escape"),
            ("pagedown", "Next"),
            ("[", "bracketleft"),
            ("!", "SHIFT+1"),
        ] {
            let hotkey = Hotkey::parse(combo).unwrap();
            assert_eq!(hotkey.portal_trigger().as_deref(), Some(trigger));
        }
    }
}
