use std::collections::VecDeque;
use std::fmt;
use std::fmt::Write as _;
use std::str::FromStr;
use std::sync::{Condvar, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};

pub const PROTOCOL: u32 = 11;
pub const MAX_LIMIT: u64 = 1_000_000_000;
pub const MAX_DELAY_MS: f64 = 10_000.0;
pub const MAX_DURATION_SECS: u64 = 86_400;
pub const MAX_MULTI_CLICK: u8 = 3;
pub const MAX_SPREAD_PX: u32 = 500;
pub const MAX_POINTS: usize = 16;
pub const MAX_POINT_INTERVAL_MS: u32 = 60_000;
pub const DEFAULT_POINT_INTERVAL_MS: u32 = 100;
pub const MIN_RANDOM_INTERVAL_MS: u32 = 10;
pub const MAX_RANDOM_INTERVAL_MS: u32 = 60_000;
pub const DEFAULT_RANDOM_INTERVAL_MS: u32 = 500;

const CPS_WINDOW: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

impl Button {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
            Self::Middle => "middle",
            Self::Back => "back",
            Self::Forward => "forward",
        }
    }
}

impl fmt::Display for Button {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Button {
    type Err = anyhow::Error;

    fn from_str(value: &str) -> Result<Self> {
        match value.to_ascii_lowercase().as_str() {
            "left" => Ok(Self::Left),
            "right" => Ok(Self::Right),
            "middle" => Ok(Self::Middle),
            "back" => Ok(Self::Back),
            "forward" => Ok(Self::Forward),
            _ => bail!("unknown button `{value}` (expected left, right, middle, back or forward)"),
        }
    }
}

/// A key plus its modifiers, stored as a Windows virtual-key code. The same
/// value is used everywhere: the daemon converts it to an evdev code on Linux
/// and sends it directly on Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyCombo {
    pub vk: u32,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl KeyCombo {
    pub const SPACE: Self = Self {
        vk: 0x20,
        ctrl: false,
        alt: false,
        shift: false,
        win: false,
    };

    pub fn modifiers(&self) -> [bool; 4] {
        [self.ctrl, self.alt, self.shift, self.win]
    }

    /// Human-readable form used by the GUI, e.g. `CTRL + SHIFT + A`.
    pub fn label(&self) -> String {
        let mut out = String::with_capacity(24);
        let mut first = true;
        for (enabled, name) in [
            (self.ctrl, "CTRL"),
            (self.alt, "ALT"),
            (self.shift, "SHIFT"),
            (self.win, "WIN"),
        ] {
            if enabled {
                if !first {
                    out.push_str(" + ");
                }
                out.push_str(name);
                first = false;
            }
        }
        if !first {
            out.push_str(" + ");
        }
        write_pretty_key(&mut out, self.vk);
        out
    }
}

impl Default for KeyCombo {
    fn default() -> Self {
        Self::SPACE
    }
}

impl fmt::Display for KeyCombo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut first = true;
        for (enabled, name) in [
            (self.ctrl, "ctrl"),
            (self.alt, "alt"),
            (self.shift, "shift"),
            (self.win, "win"),
        ] {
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
        if !write_key_token(f, self.vk)? {
            f.write_str("space")?;
        }
        Ok(())
    }
}

// Canonical key token used by the config and the wire protocol. Returns false
// for an unknown virtual-key code so callers can apply their own fallback
// without allocating an intermediate token string.
fn write_key_token(f: &mut impl fmt::Write, vk: u32) -> Result<bool, fmt::Error> {
    if (0x41..=0x5A).contains(&vk) {
        let character = char::from_u32(vk).expect("ASCII virtual key");
        f.write_char(character.to_ascii_lowercase())?;
        return Ok(true);
    }
    if (0x30..=0x39).contains(&vk) {
        let character = char::from_u32(vk).expect("ASCII virtual key");
        f.write_char(character)?;
        return Ok(true);
    }
    if (0x70..=0x87).contains(&vk) {
        write!(f, "f{}", vk - 0x70 + 1)?;
        return Ok(true);
    }
    let token = match vk {
        0x20 => "space",
        0x09 => "tab",
        0x0D => "enter",
        0x1B => "escape",
        0x08 => "backspace",
        0x2E => "delete",
        0x2D => "insert",
        0x24 => "home",
        0x23 => "end",
        0x21 => "pageup",
        0x22 => "pagedown",
        0x25 => "left",
        0x26 => "up",
        0x27 => "right",
        0x28 => "down",
        0xBD => "minus",
        0xBB => "equals",
        0xDB => "openbracket",
        0xDD => "closebracket",
        0xDC => "backslash",
        0xBA => "semicolon",
        0xDE => "quote",
        0xBC => "comma",
        0xBE => "period",
        0xBF => "slash",
        0xC0 => "backtick",
        _ => return Ok(false),
    };
    f.write_str(token)?;
    Ok(true)
}

fn write_pretty_key(out: &mut String, vk: u32) {
    let text = match vk {
        0x20 => "SPACE",
        0x09 => "TAB",
        0x0D => "ENTER",
        0x1B => "ESC",
        0x08 => "BACKSPACE",
        0x2E => "DEL",
        0x2D => "INS",
        0x24 => "HOME",
        0x23 => "END",
        0x21 => "PGUP",
        0x22 => "PGDN",
        0x25 => "LEFT",
        0x26 => "UP",
        0x27 => "RIGHT",
        0x28 => "DOWN",
        0xBD => "-",
        0xBB => "=",
        0xDB => "[",
        0xDD => "]",
        0xDC => "\\",
        0xBA => ";",
        0xDE => "'",
        0xBC => ",",
        0xBE => ".",
        0xBF => "/",
        0xC0 => "`",
        _ => {
            if (0x41..=0x5A).contains(&vk) || (0x30..=0x39).contains(&vk) {
                let character = char::from_u32(vk).expect("ASCII virtual key");
                out.push(character);
            } else if (0x70..=0x87).contains(&vk) {
                out.push('F');
                let _ = write!(out, "{}", vk - 0x70 + 1);
            }
            return;
        }
    };
    out.push_str(text);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClickMode {
    Cursor,
    Point,
    Sequence,
    Random,
    Hold,
    Keys,
}

impl ClickMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cursor => "cursor",
            Self::Point => "point",
            Self::Sequence => "sequence",
            Self::Random => "random",
            Self::Hold => "hold",
            Self::Keys => "keys",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "cursor" => Some(Self::Cursor),
            "point" => Some(Self::Point),
            "sequence" | "points" | "multi-point" => Some(Self::Sequence),
            "random" | "rand" => Some(Self::Random),
            "hold" | "hold-button" | "button-hold" | "зажатие" | "удержание" => {
                Some(Self::Hold)
            }
            "keys" | "key" | "keyboard" | "spam" | "клавиши" => Some(Self::Keys),
            _ => None,
        }
    }
}

impl fmt::Display for ClickMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}

impl Point {
    pub fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    Manual,
    Limit,
    Hold,
    Quit,
    Error,
    Timer,
}

impl StopReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Limit => "limit",
            Self::Hold => "hold",
            Self::Quit => "quit",
            Self::Error => "error",
            Self::Timer => "timer",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "manual" => Some(Self::Manual),
            "limit" => Some(Self::Limit),
            "hold" => Some(Self::Hold),
            "quit" => Some(Self::Quit),
            "error" => Some(Self::Error),
            "timer" => Some(Self::Timer),
            _ => None,
        }
    }

    fn from_wire(value: &str) -> Option<Self> {
        Self::parse(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Settings {
    pub cps: f64,
    pub button: Button,
    pub hold: Duration,
    pub jitter_pct: f64,
    pub limit: u64,
    pub duration: Duration,
    pub delay: Duration,
    pub multi_click: u8,
    pub mode: ClickMode,
    pub target: Option<Point>,
    pub points: [Option<Point>; MAX_POINTS],
    pub point_interval: Duration,
    pub random_interval: Duration,
    pub spread_px: u32,
    pub key: KeyCombo,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cps: 50.0,
            button: Button::Left,
            hold: Duration::from_millis(10),
            jitter_pct: 0.0,
            limit: 0,
            duration: Duration::ZERO,
            delay: Duration::ZERO,
            multi_click: 1,
            mode: ClickMode::Cursor,
            target: None,
            points: [None; MAX_POINTS],
            point_interval: Duration::from_millis(DEFAULT_POINT_INTERVAL_MS as u64),
            random_interval: Duration::from_millis(DEFAULT_RANDOM_INTERVAL_MS as u64),
            spread_px: 0,
            key: KeyCombo::default(),
        }
    }
}

impl Settings {
    pub fn new(cps: f64, button: Button, hold_ms: f64, jitter_pct: f64) -> Result<Self> {
        if !cps.is_finite() || !(0.2..=1000.0).contains(&cps) {
            bail!("cps must be between 0.2 and 1000");
        }
        if !hold_ms.is_finite() || !(0.1..=5000.0).contains(&hold_ms) {
            bail!("hold-ms must be between 0.1 and 5000");
        }
        if !jitter_pct.is_finite() || !(0.0..=100.0).contains(&jitter_pct) {
            bail!("jitter-pct must be between 0 and 100");
        }

        Ok(Self {
            cps,
            button,
            hold: Duration::from_secs_f64(hold_ms / 1000.0),
            jitter_pct,
            limit: 0,
            duration: Duration::ZERO,
            delay: Duration::ZERO,
            multi_click: 1,
            ..Self::default()
        })
    }

    pub fn with_limit(mut self, limit: u64) -> Result<Self> {
        if limit > MAX_LIMIT {
            bail!("limit must be between 0 and {MAX_LIMIT} (0 means unlimited)");
        }
        self.limit = limit;
        Ok(self)
    }

    pub fn with_duration_secs(mut self, seconds: u64) -> Result<Self> {
        if seconds > MAX_DURATION_SECS {
            bail!("time limit must be between 0 and {MAX_DURATION_SECS} seconds (0 disables it)");
        }
        self.duration = Duration::from_secs(seconds);
        Ok(self)
    }

    pub fn duration_secs(&self) -> u64 {
        self.duration.as_secs()
    }

    pub fn with_delay_ms(mut self, delay_ms: f64) -> Result<Self> {
        if !delay_ms.is_finite() || !(0.0..=MAX_DELAY_MS).contains(&delay_ms) {
            bail!("delay-ms must be between 0 and {MAX_DELAY_MS}");
        }
        self.delay = Duration::from_secs_f64(delay_ms / 1000.0);
        Ok(self)
    }

    pub fn with_multi_click(mut self, multi_click: u8) -> Result<Self> {
        if !(1..=MAX_MULTI_CLICK).contains(&multi_click) {
            bail!("multi-click must be between 1 and {MAX_MULTI_CLICK}");
        }
        self.multi_click = multi_click;
        Ok(self)
    }

    pub fn with_mode(mut self, mode: ClickMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn with_key(mut self, key: KeyCombo) -> Self {
        self.key = key;
        self
    }

    pub fn with_target(mut self, target: Option<Point>) -> Result<Self> {
        self.target = target;
        Ok(self)
    }

    pub fn with_points(mut self, points: &[Point]) -> Result<Self> {
        if points.len() > MAX_POINTS {
            bail!("at most {MAX_POINTS} points are supported");
        }

        self.points = [None; MAX_POINTS];
        for (slot, point) in self.points.iter_mut().zip(points.iter().copied()) {
            *slot = Some(point);
        }
        Ok(self)
    }

    pub fn with_point_interval_ms(mut self, interval_ms: u32) -> Result<Self> {
        if !(1..=MAX_POINT_INTERVAL_MS).contains(&interval_ms) {
            bail!("point interval must be between 1 and {MAX_POINT_INTERVAL_MS} ms");
        }
        self.point_interval = Duration::from_millis(interval_ms as u64);
        Ok(self)
    }

    pub fn point_interval_ms(&self) -> f64 {
        self.point_interval.as_secs_f64() * 1000.0
    }

    pub fn with_random_interval_ms(mut self, interval_ms: u32) -> Result<Self> {
        if !(MIN_RANDOM_INTERVAL_MS..=MAX_RANDOM_INTERVAL_MS).contains(&interval_ms) {
            bail!(
                "random interval must be between {MIN_RANDOM_INTERVAL_MS} and {MAX_RANDOM_INTERVAL_MS} ms"
            );
        }
        self.random_interval = Duration::from_millis(interval_ms as u64);
        Ok(self)
    }

    pub fn random_interval_ms(&self) -> f64 {
        self.random_interval.as_secs_f64() * 1000.0
    }

    pub fn with_spread_px(mut self, spread_px: u32) -> Result<Self> {
        if spread_px > MAX_SPREAD_PX {
            bail!("spread must be between 0 and {MAX_SPREAD_PX} px");
        }
        self.spread_px = spread_px;
        Ok(self)
    }

    /// Compare click settings with the tolerance used by the daemon sync.
    /// Stored durations are exact, but the UI works with fractional
    /// milliseconds, so the numeric fields need a small epsilon.
    pub fn equivalent(&self, other: &Self) -> bool {
        self.button == other.button
            && self.limit == other.limit
            && self.duration == other.duration
            && self.multi_click == other.multi_click
            && self.mode == other.mode
            && self.target == other.target
            && self.points == other.points
            && self.point_interval == other.point_interval
            && self.random_interval == other.random_interval
            && self.spread_px == other.spread_px
            && self.key == other.key
            && (self.cps - other.cps).abs() < 0.001
            && (self.hold_ms() - other.hold_ms()).abs() < 0.001
            && (self.jitter_pct - other.jitter_pct).abs() < 0.001
            && (self.delay_ms() - other.delay_ms()).abs() < 0.001
    }

    pub fn point_count(&self) -> usize {
        self.points.iter().flatten().count()
    }

    pub fn point_at(&self, index: usize) -> Option<Point> {
        self.points.iter().flatten().nth(index).copied()
    }

    /// Check the mode-specific requirements that must hold before a session
    /// can start. Stored settings may be incomplete while the user edits them.
    pub fn readiness(&self) -> Result<()> {
        match self.mode {
            ClickMode::Cursor => Ok(()),
            ClickMode::Point => {
                if self.target.is_none() {
                    bail!("point mode requires X and Y coordinates");
                }
                Ok(())
            }
            ClickMode::Sequence => {
                if self.point_count() < 2 {
                    bail!("sequence mode requires at least two points");
                }
                Ok(())
            }
            ClickMode::Random => Ok(()),
            ClickMode::Hold => Ok(()),
            ClickMode::Keys => Ok(()),
        }
    }

    pub fn hold_ms(&self) -> f64 {
        self.hold.as_secs_f64() * 1000.0
    }

    pub fn delay_ms(&self) -> f64 {
        self.delay.as_secs_f64() * 1000.0
    }

    pub fn to_wire_command(&self, command: &str) -> String {
        let mut wire = format!(
            "{command} {} {} {} {} {} {} {} {}",
            format_number(self.cps),
            self.button,
            format_number(self.hold_ms()),
            format_number(self.jitter_pct),
            self.limit,
            format_number(self.delay_ms()),
            self.multi_click,
            self.mode
        );

        match self.mode {
            ClickMode::Cursor => {}
            ClickMode::Point => {
                if let Some(target) = self.target {
                    wire.push_str(&format!(" {} {}", target.x, target.y));
                }
            }
            ClickMode::Sequence => {
                wire.push_str(&format!(
                    " {} {}",
                    format_number(self.point_interval_ms()),
                    self.point_count()
                ));
                for point in self.points.iter().flatten() {
                    wire.push_str(&format!(" {} {}", point.x, point.y));
                }
            }
            ClickMode::Random => {
                wire.push_str(&format!(" {}", format_number(self.random_interval_ms())));
            }
            ClickMode::Hold => {}
            ClickMode::Keys => {
                wire.push_str(&format!(" {}", self.key));
            }
        }

        // Optional trailing fields. Older daemons that predate the time limit
        // never receive it because zero is the default when the token is
        // missing. Spread needs the duration placeholder when no time limit
        // is set so it stays unambiguous.
        if !self.duration.is_zero() || self.spread_px > 0 {
            wire.push_str(&format!(" {}", self.duration.as_secs()));
            if self.spread_px > 0 {
                wire.push_str(&format!(" {}", self.spread_px));
            }
        }

        wire
    }
}

/// Appends a number with up to `decimals` fractional digits, without trailing
/// zeroes. `format_decimal` delegates here so every caller trims identically
/// without allocating a temporary string for each field.
fn write_decimal(out: &mut String, value: f64, decimals: usize) {
    let start = out.len();
    let _ = write!(out, "{value:.decimals$}");
    // Only strip fractional zeroes. With `decimals == 0` the trailing zero is
    // a significant integer digit (`50` must not become `5`).
    if decimals > 0 && out[start..].contains('.') {
        while out.ends_with('0') {
            out.pop();
        }
        if out.ends_with('.') {
            out.pop();
        }
    }
}

/// Format a number with up to `decimals` fractional digits, without trailing
/// zeroes. Shared by the wire protocol and the GUI so both trim identically.
pub fn format_decimal(value: f64, decimals: usize) -> String {
    let mut text = String::new();
    write_decimal(&mut text, value, decimals);
    text
}

fn format_number(value: f64) -> String {
    format_decimal(value, 3)
}

fn push_number_field(out: &mut String, name: &str, value: f64) {
    out.push_str(name);
    out.push_str(": ");
    write_decimal(out, value, 3);
    out.push('\n');
}

/// Replaces line breaks with spaces so a single field can never split the
/// line-oriented status response.
fn push_sanitized(out: &mut String, value: &str) {
    for character in value.chars() {
        out.push(match character {
            '\n' | '\r' => ' ',
            other => other,
        });
    }
}

fn push_sanitized_field(out: &mut String, name: &str, value: &str) {
    out.push_str(name);
    out.push_str(": ");
    push_sanitized(out, value);
    out.push('\n');
}

fn push_sanitized_optional(out: &mut String, value: Option<&str>) {
    match value {
        Some(value) => push_sanitized(out, value),
        None => out.push_str("none"),
    }
}

fn json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            character if character < ' ' => {
                out.push_str(&format!("\\u{:04x}", character as u32));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

fn json_optional(value: &Option<String>) -> String {
    value
        .as_deref()
        .map(json_string)
        .unwrap_or_else(|| "null".to_string())
}

#[derive(Clone, Copy, Debug)]
pub struct Snapshot {
    pub enabled: bool,
    pub quit: bool,
    pub settings: Settings,
    pub version: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub protocol: u32,
    pub enabled: bool,
    pub paused: bool,
    pub settings: Settings,
    pub actual_cps: f64,
    pub clicks: u64,
    pub session_clicks: u64,
    pub session_elapsed_ms: u64,
    pub starting: bool,
    pub delay_left_ms: u64,
    pub deadline_left_ms: u64,
    pub stop_reason: Option<StopReason>,
    pub hotkey: String,
    pub hotkey_active: String,
    pub hold_hotkey: String,
    pub hold_hotkey_active: String,
    pub hold_active: bool,
    pub hotkey_paused: bool,
    pub hotkey_backend: String,
    pub hotkey_fallback: String,
    pub hotkey_error: Option<String>,
    pub last_error: Option<String>,
}

impl Status {
    pub fn to_wire(&self) -> String {
        let mut out = String::with_capacity(384);
        let _ = write!(out, "OK\nprotocol: {}\n", self.protocol);
        let _ = writeln!(out, "enabled: {}", self.enabled);
        let _ = writeln!(out, "paused: {}", self.paused);
        push_number_field(&mut out, "cps", self.settings.cps);
        let _ = writeln!(out, "button: {}", self.settings.button);
        push_number_field(&mut out, "hold_ms", self.settings.hold_ms());
        push_number_field(&mut out, "jitter_pct", self.settings.jitter_pct);
        let _ = writeln!(out, "limit: {}", self.settings.limit);
        let _ = writeln!(out, "duration_secs: {}", self.settings.duration_secs());
        push_number_field(&mut out, "delay_ms", self.settings.delay_ms());
        let _ = writeln!(out, "multi_click: {}", self.settings.multi_click);
        let _ = writeln!(out, "mode: {}", self.settings.mode);
        let _ = writeln!(out, "key: {}", self.settings.key);

        out.push_str("target: ");
        if let Some(point) = self.settings.target {
            let _ = write!(out, "{},{}", point.x, point.y);
        } else {
            out.push_str("none");
        }
        out.push('\n');

        push_number_field(&mut out, "interval_ms", self.settings.point_interval_ms());
        push_number_field(
            &mut out,
            "random_interval_ms",
            self.settings.random_interval_ms(),
        );
        let _ = writeln!(out, "spread_px: {}", self.settings.spread_px);

        out.push_str("points: ");
        if self.settings.point_count() == 0 {
            out.push_str("none");
        } else {
            let mut first = true;
            for point in self.settings.points.iter().flatten() {
                if !first {
                    out.push(';');
                }
                first = false;
                let _ = write!(out, "{},{}", point.x, point.y);
            }
        }
        out.push('\n');

        let _ = writeln!(out, "actual_cps: {:.1}", self.actual_cps);
        let _ = writeln!(out, "clicks: {}", self.clicks);
        let _ = writeln!(out, "session_clicks: {}", self.session_clicks);
        let _ = writeln!(out, "session_elapsed_ms: {}", self.session_elapsed_ms);
        let _ = writeln!(out, "starting: {}", self.starting);
        let _ = writeln!(out, "delay_left_ms: {}", self.delay_left_ms);
        let _ = writeln!(out, "deadline_left_ms: {}", self.deadline_left_ms);
        let _ = writeln!(
            out,
            "stop_reason: {}",
            self.stop_reason.map(StopReason::as_str).unwrap_or("none")
        );

        push_sanitized_field(&mut out, "hotkey", &self.hotkey);
        out.push_str("hotkey_active: ");
        if self.hotkey_active.is_empty() {
            out.push_str("none");
        } else {
            push_sanitized(&mut out, &self.hotkey_active);
        }
        out.push('\n');
        push_sanitized_field(&mut out, "hold_hotkey", &self.hold_hotkey);
        out.push_str("hold_hotkey_active: ");
        if self.hold_hotkey_active.is_empty() {
            out.push_str("none");
        } else {
            push_sanitized(&mut out, &self.hold_hotkey_active);
        }
        out.push('\n');

        let _ = writeln!(out, "hold_active: {}", self.hold_active);
        let _ = writeln!(out, "hotkey_paused: {}", self.hotkey_paused);
        out.push_str("hotkey_backend: ");
        if self.hotkey_backend.is_empty() {
            out.push_str("none");
        } else {
            push_sanitized(&mut out, &self.hotkey_backend);
        }
        out.push('\n');
        out.push_str("hotkey_fallback: ");
        if self.hotkey_fallback.is_empty() {
            out.push_str("none");
        } else {
            push_sanitized(&mut out, &self.hotkey_fallback);
        }
        out.push('\n');
        out.push_str("hotkey_error: ");
        push_sanitized_optional(&mut out, self.hotkey_error.as_deref());
        out.push('\n');
        out.push_str("error: ");
        push_sanitized_optional(&mut out, self.last_error.as_deref());
        out.push('\n');
        out
    }
    /// Machine-readable form used by `v-autoclicker status --json`.
    pub fn to_json(&self) -> String {
        let target = self
            .settings
            .target
            .map(|point| format!("[{},{}]", point.x, point.y))
            .unwrap_or_else(|| "null".to_string());
        let points = self
            .settings
            .points
            .iter()
            .flatten()
            .map(|point| format!("[{},{}]", point.x, point.y))
            .collect::<Vec<_>>()
            .join(",");
        let stop_reason = self
            .stop_reason
            .map(|reason| json_string(reason.as_str()))
            .unwrap_or_else(|| "null".to_string());

        format!(
            concat!(
                "{{\"running\":true,\"protocol\":{},\"enabled\":{},\"paused\":{},\"cps\":{},",
                "\"actual_cps\":{},\"button\":\"{}\",\"hold_ms\":{},\"jitter_pct\":{},",
                "\"limit\":{},\"duration_secs\":{},\"delay_ms\":{},\"multi_click\":{},\"mode\":\"{}\",",
                "\"key\":{},\"target\":{},\"points\":[{}],\"point_interval_ms\":{},",
                "\"random_interval_ms\":{},\"spread_px\":{},\"clicks\":{},\"session_clicks\":{},",
                "\"session_elapsed_ms\":{},\"starting\":{},\"delay_left_ms\":{},",
                "\"deadline_left_ms\":{},",
                "\"stop_reason\":{},\"hotkey\":{},\"hotkey_active\":{},",
                "\"hold_hotkey\":{},\"hold_hotkey_active\":{},\"hold_active\":{},",
                "\"hotkey_paused\":{},\"hotkey_backend\":{},\"hotkey_fallback\":{},\"hotkey_error\":{},\"last_error\":{}}}"
            ),
            self.protocol,
            self.enabled,
            self.paused,
            format_number(self.settings.cps),
            format_number(self.actual_cps),
            self.settings.button,
            format_number(self.settings.hold_ms()),
            format_number(self.settings.jitter_pct),
            self.settings.limit,
            self.settings.duration_secs(),
            format_number(self.settings.delay_ms()),
            self.settings.multi_click,
            self.settings.mode,
            json_string(&self.settings.key.to_string()),
            target,
            points,
            format_number(self.settings.point_interval_ms()),
            format_number(self.settings.random_interval_ms()),
            self.settings.spread_px,
            self.clicks,
            self.session_clicks,
            self.session_elapsed_ms,
            self.starting,
            self.delay_left_ms,
            self.deadline_left_ms,
            stop_reason,
            json_string(&self.hotkey),
            json_string(&self.hotkey_active),
            json_string(&self.hold_hotkey),
            json_string(&self.hold_hotkey_active),
            self.hold_active,
            self.hotkey_paused,
            json_string(&self.hotkey_backend),
            json_string(&self.hotkey_fallback),
            json_optional(&self.hotkey_error),
            json_optional(&self.last_error),
        )
    }

    pub fn from_wire(response: &str) -> Result<Self> {
        let response = response.trim_end_matches(['\n', '\r']);
        let body = if let Some(body) = response.strip_prefix("OK\n") {
            body
        } else if response == "OK" {
            ""
        } else if let Some(error) = response.strip_prefix("ERR ") {
            bail!("{}", error.trim());
        } else {
            bail!("unexpected daemon response: {}", response.trim());
        };

        let mut protocol = None;
        let mut enabled = None;
        let mut paused = None;
        let mut cps = None;
        let mut button = None;
        let mut hold_ms = None;
        let mut jitter_pct = None;
        let mut limit = None;
        let mut duration_secs = None;
        let mut delay_ms = None;
        let mut multi_click = None;
        let mut mode = None;
        let mut key_combo = None;
        let mut target = None;
        let mut interval_ms = None;
        let mut random_interval_ms = None;
        let mut spread_px = None;
        let mut points = Vec::new();
        let mut actual_cps = None;
        let mut clicks = None;
        let mut session_clicks = None;
        let mut session_elapsed_ms = None;
        let mut starting = None;
        let mut delay_left_ms = None;
        let mut deadline_left_ms = None;
        let mut stop_reason = None;
        let mut hotkey = None;
        let mut hotkey_active = None;
        let mut hold_hotkey = None;
        let mut hold_hotkey_active = None;
        let mut hold_active = None;
        let mut hotkey_paused = None;
        let mut hotkey_backend = None;
        let mut hotkey_fallback = None;
        let mut hotkey_error = None;
        let mut last_error = None;

        for line in body.lines() {
            let Some((key, value)) = line.split_once(':') else {
                bail!("malformed status line `{line}`");
            };
            let value = value.trim();

            match key.trim() {
                "protocol" => protocol = Some(value.parse::<u32>()?),
                "enabled" => enabled = Some(value.parse::<bool>()?),
                "paused" => paused = Some(value.parse::<bool>()?),
                "cps" => cps = Some(value.parse::<f64>()?),
                "button" => button = Some(value.parse::<Button>()?),
                "hold_ms" => hold_ms = Some(value.parse::<f64>()?),
                "jitter_pct" => jitter_pct = Some(value.parse::<f64>()?),
                "limit" => limit = Some(value.parse::<u64>()?),
                "duration_secs" => duration_secs = Some(value.parse::<u64>()?),
                "delay_ms" => delay_ms = Some(value.parse::<f64>()?),
                "multi_click" => multi_click = Some(value.parse::<u8>()?),
                "mode" => {
                    mode = Some(
                        ClickMode::parse(value)
                            .ok_or_else(|| anyhow::anyhow!("unknown mode `{value}`"))?,
                    );
                }
                "key" => {
                    key_combo = crate::hotkey::Hotkey::parse(value)
                        .ok()
                        .map(|hotkey| hotkey.combo());
                }
                "target" => {
                    target = if value.is_empty() || value.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        let (x, y) = value
                            .split_once(',')
                            .ok_or_else(|| anyhow::anyhow!("malformed target `{value}`"))?;
                        Some(Point::new(x.trim().parse()?, y.trim().parse()?))
                    };
                }
                "interval_ms" => interval_ms = Some(value.parse::<u32>()?),
                "random_interval_ms" => random_interval_ms = Some(value.parse::<u32>()?),
                "spread_px" => spread_px = Some(value.parse::<u32>()?),
                "points" => {
                    points.clear();
                    if !value.is_empty() && !value.eq_ignore_ascii_case("none") {
                        for pair in value.split(';') {
                            let (x, y) = pair
                                .split_once(',')
                                .ok_or_else(|| anyhow::anyhow!("malformed point `{pair}`"))?;
                            points.push(Point::new(x.trim().parse()?, y.trim().parse()?));
                        }
                    }
                }
                "actual_cps" => actual_cps = Some(value.parse::<f64>()?),
                "clicks" => clicks = Some(value.parse::<u64>()?),
                "session_clicks" => session_clicks = Some(value.parse::<u64>()?),
                "session_elapsed_ms" => session_elapsed_ms = Some(value.parse::<u64>()?),
                "starting" => starting = Some(value.parse::<bool>()?),
                "delay_left_ms" => delay_left_ms = Some(value.parse::<u64>()?),
                "deadline_left_ms" => deadline_left_ms = Some(value.parse::<u64>()?),
                "stop_reason" => {
                    stop_reason = if value.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        StopReason::from_wire(value)
                    };
                }
                "hotkey" => hotkey = Some(value.to_string()),
                "hotkey_active" => {
                    hotkey_active =
                        Some(if value.is_empty() || value.eq_ignore_ascii_case("none") {
                            String::new()
                        } else {
                            value.to_string()
                        });
                }
                "hold_hotkey" => hold_hotkey = Some(value.to_string()),
                "hold_hotkey_active" => {
                    hold_hotkey_active =
                        Some(if value.is_empty() || value.eq_ignore_ascii_case("none") {
                            String::new()
                        } else {
                            value.to_string()
                        });
                }
                "hold_active" => hold_active = Some(value.parse::<bool>()?),
                "hotkey_paused" => hotkey_paused = Some(value.parse::<bool>()?),
                "hotkey_backend" => {
                    hotkey_backend =
                        Some(if value.is_empty() || value.eq_ignore_ascii_case("none") {
                            String::new()
                        } else {
                            value.to_string()
                        });
                }
                "hotkey_fallback" => {
                    hotkey_fallback =
                        Some(if value.is_empty() || value.eq_ignore_ascii_case("none") {
                            String::new()
                        } else {
                            value.to_string()
                        });
                }
                "hotkey_error" => {
                    hotkey_error = if value.is_empty() || value.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(value.to_string())
                    };
                }
                "error" => {
                    last_error = if value.is_empty() || value.eq_ignore_ascii_case("none") {
                        None
                    } else {
                        Some(value.to_string())
                    };
                }
                _ => {}
            }
        }

        let inferred_mode = if target.is_some() {
            ClickMode::Point
        } else {
            ClickMode::Cursor
        };
        let mode = mode.unwrap_or(inferred_mode);

        let settings = Settings::new(
            cps.ok_or_else(|| anyhow::anyhow!("status is missing `cps`"))?,
            button.ok_or_else(|| anyhow::anyhow!("status is missing `button`"))?,
            hold_ms.ok_or_else(|| anyhow::anyhow!("status is missing `hold_ms`"))?,
            jitter_pct.ok_or_else(|| anyhow::anyhow!("status is missing `jitter_pct`"))?,
        )?
        .with_limit(limit.unwrap_or(0))?
        .with_duration_secs(duration_secs.unwrap_or(0))?
        .with_delay_ms(delay_ms.unwrap_or(0.0))?
        .with_multi_click(multi_click.unwrap_or(1))?
        .with_mode(mode)
        .with_key(key_combo.unwrap_or_default())
        .with_target(target)?
        .with_points(&points)?
        .with_point_interval_ms(interval_ms.unwrap_or(DEFAULT_POINT_INTERVAL_MS))?
        .with_random_interval_ms(random_interval_ms.unwrap_or(DEFAULT_RANDOM_INTERVAL_MS))?
        .with_spread_px(spread_px.unwrap_or(0))?;

        Ok(Self {
            protocol: protocol.unwrap_or(0),
            enabled: enabled.ok_or_else(|| anyhow::anyhow!("status is missing `enabled`"))?,
            paused: paused.unwrap_or(false),
            settings,
            actual_cps: actual_cps
                .ok_or_else(|| anyhow::anyhow!("status is missing `actual_cps`"))?,
            clicks: clicks.ok_or_else(|| anyhow::anyhow!("status is missing `clicks`"))?,
            session_clicks: session_clicks.unwrap_or(0),
            session_elapsed_ms: session_elapsed_ms.unwrap_or(0),
            starting: starting.unwrap_or(false),
            delay_left_ms: delay_left_ms.unwrap_or(0),
            deadline_left_ms: deadline_left_ms.unwrap_or(0),
            stop_reason,
            hotkey: hotkey.unwrap_or_default(),
            hotkey_active: hotkey_active.unwrap_or_default(),
            hold_hotkey: hold_hotkey.unwrap_or_default(),
            hold_hotkey_active: hold_hotkey_active.unwrap_or_default(),
            hold_active: hold_active.unwrap_or(false),
            hotkey_paused: hotkey_paused.unwrap_or(false),
            hotkey_backend: hotkey_backend.unwrap_or_default(),
            hotkey_fallback: hotkey_fallback.unwrap_or_default(),
            hotkey_error,
            last_error,
        })
    }
}

struct Inner {
    enabled: bool,
    paused: bool,
    quit: bool,
    settings: Settings,
    version: u64,
    clicks: u64,
    session_clicks: u64,
    session_active: Duration,
    active_since: Option<Instant>,
    click_times: VecDeque<Instant>,
    delay_until: Option<Instant>,
    deadline: Option<Instant>,
    paused_delay: Option<Duration>,
    paused_deadline: Option<Duration>,
    pending_duration: Option<Duration>,
    stop_reason: Option<StopReason>,
    hold_active: bool,
    hotkey: String,
    hotkey_active: String,
    hold_hotkey: String,
    hold_hotkey_active: String,
    hotkey_paused: bool,
    hotkey_backend: String,
    hotkey_fallback: String,
    hotkey_error: Option<String>,
    hotkey_reload: bool,
    hold_hotkey_reload: bool,
    last_error: Option<String>,
}

pub struct SharedState {
    inner: Mutex<Inner>,
    changed: Condvar,
}

impl SharedState {
    pub fn new(settings: Settings, enabled: bool) -> Self {
        let now = Instant::now();
        let delay_until = if enabled && !settings.delay.is_zero() {
            Some(now + settings.delay)
        } else {
            None
        };

        Self {
            inner: Mutex::new(Inner {
                enabled,
                paused: false,
                quit: false,
                settings,
                version: 0,
                clicks: 0,
                session_clicks: 0,
                session_active: Duration::ZERO,
                active_since: enabled.then_some(now),
                click_times: VecDeque::new(),
                delay_until,
                deadline: None,
                paused_delay: None,
                paused_deadline: None,
                pending_duration: None,
                stop_reason: None,
                hold_active: false,
                hotkey: crate::hotkey::DEFAULT.to_string(),
                hotkey_active: String::new(),
                hold_hotkey: String::new(),
                hold_hotkey_active: String::new(),
                hotkey_paused: false,
                hotkey_backend: String::new(),
                hotkey_fallback: String::new(),
                hotkey_error: None,
                hotkey_reload: false,
                hold_hotkey_reload: false,
                last_error: None,
            }),
            changed: Condvar::new(),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        let inner = self.inner.lock().unwrap();
        Snapshot {
            enabled: inner.enabled,
            quit: inner.quit,
            settings: inner.settings,
            version: inner.version,
        }
    }

    pub fn toggle(&self) -> bool {
        let enabled = {
            let mut inner = self.inner.lock().unwrap();
            if inner.paused {
                Self::resume_locked(&mut inner)
            } else if inner.enabled {
                Self::stop_locked(&mut inner, StopReason::Manual);
                false
            } else {
                Self::begin_session_locked(&mut inner);
                true
            }
        };
        self.changed.notify_all();
        enabled
    }

    /// Suspend a running session without losing its click count or timer.
    /// The scheduler releases a held button while paused.
    pub fn pause(&self) -> bool {
        let paused = {
            let mut inner = self.inner.lock().unwrap();
            if !inner.enabled || inner.paused || inner.quit {
                false
            } else if inner
                .deadline
                .is_some_and(|deadline| deadline <= Instant::now())
            {
                Self::stop_locked(&mut inner, StopReason::Timer);
                false
            } else {
                let now = Instant::now();
                Self::accumulate_active_locked(&mut inner, now);
                inner.paused_delay = inner
                    .delay_until
                    .take()
                    .map(|until| until.saturating_duration_since(now))
                    .filter(|left| !left.is_zero());
                inner.paused_deadline = inner
                    .deadline
                    .take()
                    .map(|deadline| deadline.saturating_duration_since(now))
                    .filter(|left| !left.is_zero());
                inner.enabled = false;
                inner.paused = true;
                inner.stop_reason = None;
                inner.hold_active = false;
                inner.version = inner.version.wrapping_add(1);
                inner.click_times.clear();
                true
            }
        };
        self.changed.notify_all();
        paused
    }

    /// Continue a paused session from the point where it stopped.
    pub fn resume(&self) -> bool {
        let resumed = {
            let mut inner = self.inner.lock().unwrap();
            Self::resume_locked(&mut inner)
        };
        self.changed.notify_all();
        resumed
    }

    fn resume_locked(inner: &mut Inner) -> bool {
        let now = Instant::now();
        if !inner.paused || inner.quit {
            return false;
        }
        if inner.settings.limit > 0 && inner.session_clicks >= inner.settings.limit {
            Self::stop_locked(inner, StopReason::Limit);
            return false;
        }
        inner.enabled = true;
        inner.paused = false;
        inner.version = inner.version.wrapping_add(1);
        inner.active_since = Some(now);
        inner.delay_until = inner.paused_delay.take().map(|left| now + left);
        inner.deadline = inner.paused_deadline.take().map(|left| now + left);
        inner.stop_reason = None;
        inner.hold_active = false;
        inner.click_times.clear();
        true
    }

    pub fn on(&self, settings: Settings) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.settings = settings;
            Self::begin_session_locked(&mut inner);
        }
        self.changed.notify_all();
    }

    pub fn set_settings(&self, settings: Settings) {
        {
            let mut inner = self.inner.lock().unwrap();
            let duration_changed = inner.settings.duration != settings.duration;
            inner.settings = settings;
            inner.version = inner.version.wrapping_add(1);
            inner.click_times.clear();

            if duration_changed {
                // A new time limit replaces a one-shot STOP_AFTER override and
                // restarts the countdown for a running session.
                inner.pending_duration = None;
                if inner.paused {
                    inner.paused_deadline =
                        (!inner.settings.duration.is_zero()).then_some(inner.settings.duration);
                } else if inner.enabled {
                    inner.deadline = (!inner.settings.duration.is_zero())
                        .then(|| Instant::now() + inner.settings.duration);
                }
            }

            if inner.enabled
                && inner.settings.limit > 0
                && inner.session_clicks >= inner.settings.limit
            {
                Self::stop_locked(&mut inner, StopReason::Limit);
            }
        }
        self.changed.notify_all();
    }

    pub fn off(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            Self::stop_locked(&mut inner, StopReason::Manual);
        }
        self.changed.notify_all();
    }

    pub fn stop(&self, reason: StopReason) {
        {
            let mut inner = self.inner.lock().unwrap();
            Self::stop_locked(&mut inner, reason);
        }
        self.changed.notify_all();
    }

    /// Arm a one-shot session timer. The duration applies to the current
    /// session when one is running and is remembered for the next session
    /// otherwise. `None` cancels it.
    pub fn stop_after(&self, duration: Option<Duration>) {
        {
            let mut inner = self.inner.lock().unwrap();
            match duration.filter(|duration| !duration.is_zero()) {
                Some(duration) => {
                    if inner.paused {
                        inner.pending_duration = None;
                        inner.paused_deadline = Some(duration);
                    } else {
                        inner.pending_duration = Some(duration);
                        if inner.enabled {
                            inner.deadline = Some(Instant::now() + duration);
                        }
                    }
                }
                None => {
                    inner.pending_duration = None;
                    inner.deadline = None;
                    inner.paused_deadline = None;
                }
            }
        }
        self.changed.notify_all();
    }

    fn accumulate_active_locked(inner: &mut Inner, now: Instant) {
        if let Some(since) = inner.active_since.take() {
            inner.session_active += now.saturating_duration_since(since);
        }
    }

    fn session_elapsed_locked(inner: &Inner, now: Instant) -> Duration {
        inner.session_active
            + inner
                .active_since
                .map(|since| now.saturating_duration_since(since))
                .unwrap_or_default()
    }

    fn stop_locked(inner: &mut Inner, reason: StopReason) {
        Self::accumulate_active_locked(inner, Instant::now());
        inner.enabled = false;
        inner.paused = false;
        inner.delay_until = None;
        inner.deadline = None;
        inner.paused_delay = None;
        inner.paused_deadline = None;
        inner.pending_duration = None;
        inner.stop_reason = Some(reason);
        inner.hold_active = false;
        inner.version = inner.version.wrapping_add(1);
        inner.click_times.clear();
    }

    /// Stops an expired session and reports whether the deadline was reached.
    fn deadline_reached_locked(inner: &mut Inner) -> bool {
        let Some(deadline) = inner.deadline else {
            return false;
        };
        if Instant::now() < deadline {
            return false;
        }
        Self::stop_locked(inner, StopReason::Timer);
        true
    }

    fn begin_session_locked(inner: &mut Inner) {
        let now = Instant::now();
        inner.enabled = true;
        inner.paused = false;
        inner.version = inner.version.wrapping_add(1);
        inner.session_clicks = 0;
        inner.session_active = Duration::ZERO;
        inner.active_since = Some(now);
        inner.click_times.clear();
        inner.delay_until = if inner.settings.delay.is_zero() {
            None
        } else {
            Some(now + inner.settings.delay)
        };
        inner.paused_delay = None;
        inner.paused_deadline = None;
        inner.deadline = inner
            .pending_duration
            .take()
            .or_else(|| (!inner.settings.duration.is_zero()).then_some(inner.settings.duration))
            .map(|duration| now + duration);
        inner.stop_reason = None;
        inner.hold_active = false;
        inner.last_error = None;
    }

    pub fn quit(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            inner.quit = true;
            Self::stop_locked(&mut inner, StopReason::Quit);
        }
        self.changed.notify_all();
    }

    pub fn hold_press(&self) -> bool {
        let started = {
            let mut inner = self.inner.lock().unwrap();
            if inner.quit || inner.paused {
                false
            } else if inner.enabled {
                // A repeated key-down (or a hotkey repeat) must not detach the
                // running hold session, otherwise the following key-up would
                // no longer stop the clicks.
                false
            } else {
                Self::begin_session_locked(&mut inner);
                inner.hold_active = true;
                true
            }
        };
        self.changed.notify_all();
        started
    }

    pub fn hold_release(&self) {
        {
            let mut inner = self.inner.lock().unwrap();
            if !inner.hold_active {
                return;
            }
            Self::stop_locked(&mut inner, StopReason::Hold);
        }
        self.changed.notify_all();
    }

    pub fn is_quit(&self) -> bool {
        self.inner.lock().unwrap().quit
    }

    pub fn hold_active(&self) -> bool {
        self.inner.lock().unwrap().hold_active
    }

    pub fn wait_for_quit(&self) {
        let mut inner = self.inner.lock().unwrap();
        while !inner.quit {
            inner = self.changed.wait(inner).unwrap();
        }
    }

    pub fn wait_for_change(&self, observed_version: u64) {
        let mut inner = self.inner.lock().unwrap();
        while !inner.quit && inner.version == observed_version {
            inner = self.changed.wait(inner).unwrap();
        }
    }

    pub fn should_stop(&self, version: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if Self::deadline_reached_locked(&mut inner) {
            return true;
        }
        Self::stopped_locked(&inner, version)
    }

    /// Block until the session stops or `timeout` elapses. Returns `true` when
    /// the session is no longer the one identified by `version`.
    pub fn wait_for_stop(&self, version: u64, timeout: Duration) -> bool {
        let mut inner = self.inner.lock().unwrap();
        if Self::deadline_reached_locked(&mut inner) {
            return true;
        }
        if Self::stopped_locked(&inner, version) {
            return true;
        }
        let timeout = inner
            .deadline
            .map(|deadline| {
                deadline
                    .saturating_duration_since(Instant::now())
                    .min(timeout)
            })
            .unwrap_or(timeout);
        let (mut inner, _) = self.changed.wait_timeout(inner, timeout).unwrap();
        Self::deadline_reached_locked(&mut inner);
        Self::stopped_locked(&inner, version)
    }

    fn stopped_locked(inner: &Inner, version: u64) -> bool {
        !inner.enabled || inner.quit || inner.version != version
    }

    /// Wait until the start delay for the current session has elapsed. The
    /// delay survives settings changes, so moving a slider does not restart it.
    pub fn wait_for_start(&self, version: u64) -> bool {
        let mut inner = self.inner.lock().unwrap();
        loop {
            if Self::deadline_reached_locked(&mut inner) {
                return false;
            }
            if !inner.enabled || inner.quit || inner.version != version {
                return false;
            }

            let Some(until) = inner.delay_until else {
                return true;
            };

            let now = Instant::now();
            if now >= until {
                inner.delay_until = None;
                return true;
            }

            let mut wait = (until - now).min(Duration::from_millis(50));
            if let Some(deadline) = inner.deadline {
                wait = wait.min(deadline.saturating_duration_since(now));
            }
            let (guard, _) = self.changed.wait_timeout(inner, wait).unwrap();
            inner = guard;
        }
    }

    pub fn record_click(&self) -> bool {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap();
        inner.clicks = inner.clicks.saturating_add(1);
        inner.session_clicks = inner.session_clicks.saturating_add(1);
        inner.click_times.push_back(now);

        while let Some(front) = inner.click_times.front() {
            if now.saturating_duration_since(*front) > CPS_WINDOW {
                inner.click_times.pop_front();
            } else {
                break;
            }
        }

        inner.settings.limit > 0 && inner.session_clicks >= inner.settings.limit
    }

    pub fn set_error(&self, message: impl Into<String>) {
        self.inner.lock().unwrap().last_error = Some(message.into());
    }

    pub fn set_hotkey_requested(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hotkey = value.into();
        inner.hotkey_error = None;
        inner.hotkey_reload = false;
    }

    pub fn hotkey_requested(&self) -> String {
        self.inner.lock().unwrap().hotkey.clone()
    }

    pub fn set_hotkey_active(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hotkey_active = value.into();
        inner.hotkey_paused = false;
        inner.hotkey_error = None;
    }

    pub fn clear_hotkey_active(&self) {
        self.inner.lock().unwrap().hotkey_active.clear();
    }

    pub fn set_hold_hotkey_requested(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hold_hotkey = value.into();
        inner.hotkey_error = None;
        inner.hold_hotkey_reload = false;
    }

    pub fn hold_hotkey_requested(&self) -> String {
        self.inner.lock().unwrap().hold_hotkey.clone()
    }

    pub fn set_hold_hotkey_active(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hold_hotkey_active = value.into();
        inner.hotkey_paused = false;
        inner.hotkey_error = None;
    }

    pub fn clear_hold_hotkey_active(&self) {
        self.inner.lock().unwrap().hold_hotkey_active.clear();
    }

    pub fn set_hotkey_paused(&self, paused: bool) {
        self.inner.lock().unwrap().hotkey_paused = paused;
    }

    pub fn set_hotkey_backend(&self, backend: impl Into<String>) {
        self.inner.lock().unwrap().hotkey_backend = backend.into();
    }

    pub fn set_hotkey_fallback(&self, reason: impl Into<String>) {
        self.inner.lock().unwrap().hotkey_fallback = reason.into();
    }

    pub fn request_hotkey(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hotkey = value.into();
        inner.hotkey_error = None;
        inner.hotkey_reload = true;
    }

    pub fn request_hold_hotkey(&self, value: impl Into<String>) {
        let mut inner = self.inner.lock().unwrap();
        inner.hold_hotkey = value.into();
        inner.hotkey_error = None;
        inner.hold_hotkey_reload = true;
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn take_hotkey_request(&self) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.hotkey_reload {
            inner.hotkey_reload = false;
            Some(inner.hotkey.clone())
        } else {
            None
        }
    }

    #[cfg(any(windows, target_os = "linux"))]
    pub(crate) fn take_hold_hotkey_request(&self) -> Option<String> {
        let mut inner = self.inner.lock().unwrap();
        if inner.hold_hotkey_reload {
            inner.hold_hotkey_reload = false;
            Some(inner.hold_hotkey.clone())
        } else {
            None
        }
    }

    pub fn set_hotkey_error(&self, message: impl Into<String>) {
        self.inner.lock().unwrap().hotkey_error = Some(message.into());
    }

    pub fn total_clicks(&self) -> u64 {
        self.inner.lock().unwrap().clicks
    }

    pub fn status(&self) -> Status {
        let now = Instant::now();
        let mut inner = self.inner.lock().unwrap();

        while let Some(front) = inner.click_times.front() {
            if now.saturating_duration_since(*front) > CPS_WINDOW {
                inner.click_times.pop_front();
            } else {
                break;
            }
        }

        let starting = inner.enabled && inner.delay_until.is_some();
        let delay_left_ms = if inner.paused {
            inner
                .paused_delay
                .map(|left| left.as_millis() as u64)
                .unwrap_or(0)
        } else {
            inner
                .delay_until
                .map(|until| until.saturating_duration_since(now).as_millis() as u64)
                .unwrap_or(0)
        };
        let deadline_left_ms = if inner.paused {
            inner
                .paused_deadline
                .map(|left| left.as_millis() as u64)
                .unwrap_or(0)
        } else {
            inner
                .deadline
                .map(|deadline| deadline.saturating_duration_since(now).as_millis() as u64)
                .unwrap_or(0)
        };
        let session_elapsed_ms =
            u64::try_from(Self::session_elapsed_locked(&inner, now).as_millis())
                .unwrap_or(u64::MAX);

        Status {
            protocol: PROTOCOL,
            enabled: inner.enabled,
            paused: inner.paused,
            settings: inner.settings,
            actual_cps: if inner.enabled && !starting {
                inner.click_times.len() as f64
            } else {
                0.0
            },
            clicks: inner.clicks,
            session_clicks: inner.session_clicks,
            session_elapsed_ms,
            starting,
            delay_left_ms,
            deadline_left_ms,
            stop_reason: inner.stop_reason,
            hotkey: inner.hotkey.clone(),
            hotkey_active: inner.hotkey_active.clone(),
            hold_hotkey: inner.hold_hotkey.clone(),
            hold_hotkey_active: inner.hold_hotkey_active.clone(),
            hold_active: inner.hold_active,
            hotkey_paused: inner.hotkey_paused,
            hotkey_backend: inner.hotkey_backend.clone(),
            hotkey_fallback: inner.hotkey_fallback.clone(),
            hotkey_error: inner.hotkey_error.clone(),
            last_error: inner.last_error.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_equivalence_uses_a_small_tolerance() {
        let base = Settings::new(50.0, Button::Left, 10.0, 1.5).unwrap();
        let same = Settings::new(50.0004, Button::Left, 10.0004, 1.5004).unwrap();
        let different = Settings::new(50.1, Button::Left, 10.0, 1.5).unwrap();

        assert!(base.equivalent(&same));
        assert!(!base.equivalent(&different));
        assert!(!base.equivalent(&base.with_multi_click(2).unwrap()));
        assert!(!base.equivalent(&base.with_duration_secs(10).unwrap()));
    }

    #[test]
    fn decimal_formatting_trims_only_trailing_zeroes() {
        assert_eq!(format_decimal(10.0, 3), "10");
        assert_eq!(format_decimal(10.5, 3), "10.5");
        assert_eq!(format_decimal(10.125, 3), "10.125");
        assert_eq!(format_decimal(10.1256, 2), "10.13");
        assert_eq!(format_decimal(0.0, 2), "0");
        assert_eq!(format_decimal(50.0, 0), "50");
        assert_eq!(format_decimal(0.0, 0), "0");
        assert_eq!(format_decimal(100.0, 0), "100");
    }

    #[test]
    fn settings_reject_out_of_range_values() {
        assert!(Settings::new(0.0, Button::Left, 10.0, 0.0).is_err());
        assert!(Settings::new(1001.0, Button::Left, 10.0, 0.0).is_err());
        assert!(Settings::new(50.0, Button::Left, 0.0, 0.0).is_err());
        assert!(Settings::new(50.0, Button::Left, 10.0, 101.0).is_err());
        assert!(Settings::new(f64::NAN, Button::Left, 10.0, 0.0).is_err());
        assert!(Settings::default().with_limit(MAX_LIMIT + 1).is_err());
        assert!(
            Settings::default()
                .with_delay_ms(MAX_DELAY_MS + 1.0)
                .is_err()
        );
        assert!(Settings::default().with_delay_ms(f64::NAN).is_err());
        assert!(Settings::default().with_duration_secs(0).is_ok());
        assert!(
            Settings::default()
                .with_duration_secs(MAX_DURATION_SECS + 1)
                .is_err()
        );
    }

    #[test]
    fn wire_command_carries_the_click_mode() {
        let base = Settings::new(125.0, Button::Left, 10.0, 0.0).unwrap();
        assert_eq!(base.to_wire_command("ON"), "ON 125 left 10 0 0 0 1 cursor");

        let extended = base.with_limit(500).unwrap().with_delay_ms(250.0).unwrap();
        assert_eq!(
            extended.to_wire_command("ON"),
            "ON 125 left 10 0 500 250 1 cursor"
        );

        let multi = base.with_multi_click(3).unwrap();
        assert_eq!(multi.to_wire_command("ON"), "ON 125 left 10 0 0 0 3 cursor");

        let timed = base.with_duration_secs(45).unwrap();
        assert_eq!(
            timed.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 cursor 45"
        );
        let target = base
            .with_mode(ClickMode::Point)
            .with_target(Some(Point::new(-10, 20)))
            .unwrap();
        assert_eq!(
            target.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 point -10 20"
        );

        let sequence = base
            .with_mode(ClickMode::Sequence)
            .with_points(&[Point::new(1, 2), Point::new(-3, 4)])
            .unwrap()
            .with_point_interval_ms(250)
            .unwrap();
        assert_eq!(
            sequence.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 sequence 250 2 1 2 -3 4"
        );

        let timed_sequence = sequence.with_duration_secs(45).unwrap();
        assert_eq!(
            timed_sequence.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 sequence 250 2 1 2 -3 4 45"
        );

        let random = base
            .with_mode(ClickMode::Random)
            .with_random_interval_ms(750)
            .unwrap();
        assert_eq!(
            random.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 random 750"
        );

        let hold = base.with_mode(ClickMode::Hold);
        assert_eq!(hold.to_wire_command("ON"), "ON 125 left 10 0 0 0 1 hold");

        let key = crate::hotkey::Hotkey::parse("ctrl+shift+a")
            .unwrap()
            .combo();
        let keys = base.with_mode(ClickMode::Keys).with_key(key);
        assert_eq!(
            keys.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 keys ctrl+shift+a"
        );

        let spread = target.with_spread_px(25).unwrap();
        assert_eq!(
            spread.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 point -10 20 0 25"
        );
        let timed_spread = spread.with_duration_secs(12).unwrap();
        assert_eq!(
            timed_spread.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 point -10 20 12 25"
        );
        let spread_sequence = sequence.with_spread_px(8).unwrap();
        assert_eq!(
            spread_sequence.to_wire_command("ON"),
            "ON 125 left 10 0 0 0 1 sequence 250 2 1 2 -3 4 0 8"
        );
    }

    #[test]
    fn side_buttons_and_spread_are_parsed_and_validated() {
        assert_eq!("back".parse::<Button>().unwrap(), Button::Back);
        assert_eq!("forward".parse::<Button>().unwrap(), Button::Forward);
        assert_eq!(Button::Back.to_string(), "back");
        assert_eq!(Button::Forward.to_string(), "forward");
        assert!("side".parse::<Button>().is_err());

        let settings = Settings::default();
        assert!(settings.with_spread_px(0).is_ok());
        assert!(settings.with_spread_px(MAX_SPREAD_PX).is_ok());
        assert!(settings.with_spread_px(MAX_SPREAD_PX + 1).is_err());
    }

    #[test]
    fn key_combo_round_trips_through_hotkey_parsing() {
        let combo = crate::hotkey::Hotkey::parse("alt+shift+space")
            .unwrap()
            .combo();
        assert_eq!(combo.to_string(), "alt+shift+space");
        assert_eq!(combo.label(), "ALT + SHIFT + SPACE");
        assert_eq!(KeyCombo::default().to_string(), "space");

        let symbol = crate::hotkey::Hotkey::parse("!").unwrap().combo();
        assert_eq!(symbol.to_string(), "shift+1");
        assert!(symbol.shift);
    }

    #[test]
    fn random_interval_is_validated_and_stored() {
        let base = Settings::default();
        assert_eq!(
            base.random_interval,
            Duration::from_millis(DEFAULT_RANDOM_INTERVAL_MS as u64)
        );
        assert!(
            base.with_random_interval_ms(MIN_RANDOM_INTERVAL_MS - 1)
                .is_err()
        );
        assert!(
            base.with_random_interval_ms(MAX_RANDOM_INTERVAL_MS + 1)
                .is_err()
        );

        let settings = base.with_random_interval_ms(1234).unwrap();
        assert!((settings.random_interval_ms() - 1234.0).abs() < 1e-9);
        assert!(settings.with_mode(ClickMode::Random).readiness().is_ok());
    }

    #[test]
    fn settings_validate_multi_click() {
        let base = Settings::default();
        assert!(base.with_multi_click(1).is_ok());
        assert!(base.with_multi_click(3).is_ok());
        assert!(base.with_multi_click(0).is_err());
        assert!(base.with_multi_click(4).is_err());
    }

    #[test]
    fn sequence_points_are_bounded_and_indexed_in_order() {
        let base = Settings::default();
        assert!(
            base.with_points(&[Point::new(0, 0); MAX_POINTS + 1])
                .is_err()
        );
        assert!(base.with_point_interval_ms(0).is_err());
        assert!(
            base.with_point_interval_ms(MAX_POINT_INTERVAL_MS + 1)
                .is_err()
        );

        let points: Vec<Point> = (0..MAX_POINTS as i32).map(|i| Point::new(i, -i)).collect();
        let settings = base.with_points(&points).unwrap();
        assert_eq!(settings.point_count(), MAX_POINTS);
        assert_eq!(settings.point_at(0), Some(Point::new(0, 0)));
        assert_eq!(settings.point_at(15), Some(Point::new(15, -15)));
        assert_eq!(settings.point_at(16), None);
    }

    #[test]
    fn readiness_checks_the_active_mode() {
        assert!(Settings::default().readiness().is_ok());

        let point = Settings::default().with_mode(ClickMode::Point);
        assert!(point.readiness().is_err());
        assert!(
            point
                .with_target(Some(Point::new(1, 2)))
                .unwrap()
                .readiness()
                .is_ok()
        );

        let sequence = Settings::default().with_mode(ClickMode::Sequence);
        assert!(sequence.readiness().is_err());
        assert!(
            sequence
                .with_points(&[Point::new(1, 2)])
                .unwrap()
                .readiness()
                .is_err()
        );
        assert!(
            sequence
                .with_points(&[Point::new(1, 2), Point::new(3, 4)])
                .unwrap()
                .readiness()
                .is_ok()
        );
    }

    #[test]
    fn toggle_and_status_are_consistent() {
        let shared = SharedState::new(Settings::default(), false);
        assert!(!shared.status().enabled);
        assert!(shared.toggle());
        assert!(shared.status().enabled);
        shared.off();
        assert!(!shared.status().enabled);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Manual));
    }

    #[test]
    fn set_settings_does_not_toggle_clicking() {
        let shared = SharedState::new(Settings::default(), false);
        let settings = Settings::new(125.5, Button::Right, 5.25, 12.5).unwrap();

        shared.set_settings(settings);

        let status = shared.status();
        assert!(!status.enabled);
        assert_eq!(status.settings, settings);
    }

    #[test]
    fn status_wire_round_trips() {
        let settings = Settings::new(123.456, Button::Middle, 7.25, 33.5)
            .unwrap()
            .with_limit(500)
            .unwrap()
            .with_duration_secs(90)
            .unwrap()
            .with_delay_ms(250.0)
            .unwrap()
            .with_multi_click(3)
            .unwrap()
            .with_mode(ClickMode::Point)
            .with_target(Some(Point::new(-1920, 1080)))
            .unwrap();
        let status = Status {
            protocol: PROTOCOL,
            enabled: true,
            paused: false,
            settings,
            actual_cps: 99.9,
            clicks: 42,
            session_clicks: 17,
            session_elapsed_ms: 1234,
            starting: true,
            delay_left_ms: 123,
            deadline_left_ms: 456,
            stop_reason: Some(StopReason::Limit),
            hotkey: "ctrl+alt+c".to_string(),
            hotkey_active: "ctrl+shift+f8".to_string(),
            hold_hotkey: "f9".to_string(),
            hold_hotkey_active: "f9".to_string(),
            hold_active: true,
            hotkey_paused: false,
            hotkey_backend: "evdev".to_string(),
            hotkey_fallback: "desktop portal unavailable: no session bus".to_string(),
            hotkey_error: Some("hotkey is already in use".to_string()),
            last_error: Some("press failed: permission denied".to_string()),
        };

        let parsed = Status::from_wire(&status.to_wire()).unwrap();

        assert_eq!(parsed, status);
        assert!(
            status
                .to_wire()
                .contains("hotkey_fallback: desktop portal unavailable: no session bus\n")
        );
    }

    #[test]
    fn status_wire_round_trips_sequence_mode() {
        let settings = Settings::new(123.456, Button::Middle, 7.25, 33.5)
            .unwrap()
            .with_limit(500)
            .unwrap()
            .with_delay_ms(250.0)
            .unwrap()
            .with_multi_click(3)
            .unwrap()
            .with_mode(ClickMode::Sequence)
            .with_points(&[Point::new(10, 20), Point::new(-30, 40), Point::new(50, -60)])
            .unwrap()
            .with_point_interval_ms(275)
            .unwrap();
        let status = Status {
            protocol: PROTOCOL,
            enabled: true,
            paused: false,
            settings,
            actual_cps: 99.9,
            clicks: 42,
            session_clicks: 17,
            session_elapsed_ms: 1234,
            starting: true,
            delay_left_ms: 123,
            deadline_left_ms: 456,
            stop_reason: Some(StopReason::Limit),
            hotkey: "ctrl+alt+c".to_string(),
            hotkey_active: "ctrl+shift+f8".to_string(),
            hold_hotkey: "f9".to_string(),
            hold_hotkey_active: "f9".to_string(),
            hold_active: true,
            hotkey_paused: false,
            hotkey_backend: String::new(),
            hotkey_fallback: String::new(),
            hotkey_error: Some("hotkey is already in use".to_string()),
            last_error: Some("press failed: permission denied".to_string()),
        };

        let parsed = Status::from_wire(&status.to_wire()).unwrap();

        assert_eq!(parsed, status);
        assert_eq!(parsed.settings.point_count(), 3);
        assert_eq!(parsed.settings.point_at(1), Some(Point::new(-30, 40)));
    }

    #[test]
    fn status_wire_round_trips_random_mode() {
        let settings = Settings::new(123.456, Button::Middle, 7.25, 33.5)
            .unwrap()
            .with_limit(500)
            .unwrap()
            .with_delay_ms(250.0)
            .unwrap()
            .with_multi_click(3)
            .unwrap()
            .with_mode(ClickMode::Random)
            .with_random_interval_ms(875)
            .unwrap();
        let status = Status {
            protocol: PROTOCOL,
            enabled: true,
            paused: false,
            settings,
            actual_cps: 99.9,
            clicks: 42,
            session_clicks: 17,
            session_elapsed_ms: 1234,
            starting: false,
            delay_left_ms: 0,
            deadline_left_ms: 0,
            stop_reason: None,
            hotkey: "ctrl+alt+c".to_string(),
            hotkey_active: "ctrl+shift+f8".to_string(),
            hold_hotkey: "f9".to_string(),
            hold_hotkey_active: "f9".to_string(),
            hold_active: false,
            hotkey_paused: false,
            hotkey_backend: String::new(),
            hotkey_fallback: String::new(),
            hotkey_error: None,
            last_error: None,
        };

        let parsed = Status::from_wire(&status.to_wire()).unwrap();

        assert_eq!(parsed, status);
        assert_eq!(parsed.settings.mode, ClickMode::Random);
        assert!((parsed.settings.random_interval_ms() - 875.0).abs() < 1e-9);
    }

    #[test]
    fn status_wire_round_trips_hold_mode() {
        let settings = Settings::new(50.0, Button::Right, 10.0, 0.0)
            .unwrap()
            .with_mode(ClickMode::Hold);
        let status = Status {
            protocol: PROTOCOL,
            enabled: true,
            paused: false,
            settings,
            actual_cps: 0.0,
            clicks: 0,
            session_clicks: 0,
            session_elapsed_ms: 0,
            starting: false,
            delay_left_ms: 0,
            deadline_left_ms: 0,
            stop_reason: None,
            hotkey: "ctrl+alt+c".to_string(),
            hotkey_active: String::new(),
            hold_hotkey: String::new(),
            hold_hotkey_active: String::new(),
            hold_active: false,
            hotkey_paused: false,
            hotkey_backend: String::new(),
            hotkey_fallback: String::new(),
            hotkey_error: None,
            last_error: None,
        };

        let parsed = Status::from_wire(&status.to_wire()).unwrap();

        assert_eq!(parsed, status);
        assert_eq!(parsed.settings.mode, ClickMode::Hold);
        assert_eq!(ClickMode::parse("hold"), Some(ClickMode::Hold));
        assert_eq!(ClickMode::parse("hold-button"), Some(ClickMode::Hold));
    }

    #[test]
    fn status_wire_reports_errors() {
        let error = Status::from_wire("ERR invalid cps\n").unwrap_err();
        assert!(error.to_string().contains("invalid cps"));
    }

    #[test]
    fn status_wire_requires_fields() {
        assert!(Status::from_wire("OK\nenabled: true\n").is_err());
    }

    #[test]
    fn status_wire_accepts_legacy_daemon_without_new_fields() {
        let parsed = Status::from_wire(
            "OK\nenabled: false\ncps: 50\nbutton: left\nhold_ms: 10\njitter_pct: 0\nactual_cps: 0.0\nclicks: 0\nerror: none\n",
        )
        .unwrap();

        assert_eq!(parsed.protocol, 0);
        assert_eq!(parsed.hotkey, "");
        assert_eq!(parsed.hotkey_active, "");
        assert_eq!(parsed.settings.limit, 0);
        assert_eq!(parsed.settings.duration_secs(), 0);
        assert_eq!(parsed.settings.delay, Duration::ZERO);
        assert_eq!(parsed.settings.multi_click, 1);
        assert_eq!(parsed.settings.mode, ClickMode::Cursor);
        assert_eq!(parsed.settings.target, None);
        assert_eq!(parsed.settings.point_count(), 0);
        assert_eq!(
            parsed.settings.point_interval,
            Duration::from_millis(DEFAULT_POINT_INTERVAL_MS as u64)
        );
        assert_eq!(parsed.session_clicks, 0);
        assert!(!parsed.starting);
        assert!(!parsed.hotkey_paused);
        assert!(!parsed.hold_active);
    }

    #[test]
    fn status_wire_rejects_an_unknown_mode() {
        let error = Status::from_wire(
            "OK\nprotocol: 4\nenabled: false\ncps: 50\nbutton: left\nhold_ms: 10\njitter_pct: 0\nmode: warp\nactual_cps: 0.0\nclicks: 0\n",
        )
        .unwrap_err();
        assert!(error.to_string().contains("unknown mode"));
    }

    #[test]
    fn requested_and_active_hotkeys_are_separate() {
        let shared = SharedState::new(Settings::default(), false);
        shared.set_hotkey_requested("ctrl+alt+c");
        shared.set_hotkey_active("ctrl+alt+c");

        shared.request_hotkey("ctrl+shift+f8");

        let status = shared.status();
        assert_eq!(status.hotkey, "ctrl+shift+f8");
        assert_eq!(status.hotkey_active, "ctrl+alt+c");
        assert!(status.hotkey_error.is_none());

        shared.set_hotkey_active("ctrl+shift+f8");
        assert_eq!(shared.status().hotkey_active, "ctrl+shift+f8");
    }

    #[test]
    fn hold_only_stops_clicks_it_started() {
        let shared = SharedState::new(Settings::default(), false);

        shared.hold_press();
        assert!(shared.status().enabled);
        assert!(shared.status().hold_active);

        shared.hold_release();
        assert!(!shared.status().enabled);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Hold));

        assert!(shared.toggle());
        shared.hold_press();
        assert!(shared.status().enabled);
        assert!(!shared.status().hold_active);

        shared.hold_release();
        assert!(shared.status().enabled);
    }

    #[test]
    fn repeated_hold_press_still_stops_on_release() {
        let shared = SharedState::new(Settings::default(), false);

        assert!(shared.hold_press());
        assert!(!shared.hold_press());
        assert!(shared.status().hold_active);
        assert!(shared.status().enabled);

        shared.hold_release();
        assert!(!shared.status().enabled);
        assert_eq!(shared.status().stop_reason, Some(StopReason::Hold));
    }

    #[test]
    fn delay_and_limit_are_exposed_in_status() {
        let settings = Settings::default()
            .with_limit(10)
            .unwrap()
            .with_delay_ms(300.0)
            .unwrap();
        let shared = SharedState::new(settings, true);

        let status = shared.status();
        assert!(status.starting);
        assert!(status.delay_left_ms > 0);
        assert_eq!(status.session_clicks, 0);

        assert!(shared.wait_for_start(shared.snapshot().version));
        let status = shared.status();
        assert!(!status.starting);
        assert_eq!(status.delay_left_ms, 0);
    }

    #[test]
    fn stop_after_ends_the_session_with_a_timer_reason() {
        let shared = SharedState::new(Settings::default(), false);
        shared.stop_after(Some(Duration::from_millis(20)));
        shared.toggle();

        let version = shared.snapshot().version;
        assert!(shared.status().deadline_left_ms > 0);
        assert!(shared.wait_for_stop(version, Duration::from_secs(2)));

        let status = shared.status();
        assert!(!status.enabled);
        assert_eq!(status.stop_reason, Some(StopReason::Timer));
        assert_eq!(status.deadline_left_ms, 0);
    }

    #[test]
    fn stop_after_is_one_shot_and_can_be_cancelled() {
        let shared = SharedState::new(Settings::default(), false);
        shared.stop_after(Some(Duration::from_secs(5)));
        shared.stop_after(None);
        shared.toggle();

        let status = shared.status();
        assert!(status.enabled);
        assert_eq!(status.deadline_left_ms, 0);

        // An expired timer does not arm itself again for the next session.
        shared.stop_after(Some(Duration::from_millis(10)));
        let version = shared.snapshot().version;
        assert!(shared.wait_for_stop(version, Duration::from_secs(2)));
        shared.toggle();
        assert_eq!(shared.status().deadline_left_ms, 0);
        assert!(shared.status().enabled);
    }

    #[test]
    fn settings_duration_applies_to_every_session_and_set_rearms_it() {
        let settings = Settings::default().with_duration_secs(30).unwrap();
        let shared = SharedState::new(settings, false);

        shared.toggle();
        assert!(shared.status().deadline_left_ms > 29_000);
        shared.off();
        shared.toggle();
        assert!(shared.status().deadline_left_ms > 29_000);

        // Changing the duration re-arms the countdown from this moment.
        let extended = shared.status().settings.with_duration_secs(60).unwrap();
        shared.set_settings(extended);
        assert!(shared.status().deadline_left_ms > 59_000);

        // Clearing the duration removes the deadline without stopping clicks.
        let unlimited = shared.status().settings.with_duration_secs(0).unwrap();
        shared.set_settings(unlimited);
        assert!(shared.status().enabled);
        assert_eq!(shared.status().deadline_left_ms, 0);
    }

    #[test]
    fn stop_after_overrides_the_settings_duration_for_one_session() {
        let settings = Settings::default().with_duration_secs(30).unwrap();
        let shared = SharedState::new(settings, false);
        shared.stop_after(Some(Duration::from_millis(20)));
        shared.toggle();

        let version = shared.snapshot().version;
        assert!(shared.wait_for_stop(version, Duration::from_secs(2)));
        assert_eq!(shared.status().stop_reason, Some(StopReason::Timer));

        shared.toggle();
        assert!(shared.status().deadline_left_ms > 29_000);
        assert_eq!(shared.status().stop_reason, None);
    }

    #[test]
    fn changing_the_setting_cancels_an_armed_stop_after_override() {
        let shared = SharedState::new(Settings::default(), false);
        shared.stop_after(Some(Duration::from_millis(20)));
        let updated = shared.status().settings.with_duration_secs(30).unwrap();
        shared.set_settings(updated);
        shared.toggle();
        assert!(shared.status().deadline_left_ms > 29_000);
        shared.off();
    }

    #[test]
    fn status_json_is_valid_and_machine_readable() {
        let status = Status {
            protocol: PROTOCOL,
            enabled: true,
            paused: false,
            settings: Settings::new(12.5, Button::Right, 7.0, 3.0)
                .unwrap()
                .with_duration_secs(30)
                .unwrap(),
            actual_cps: 12.0,
            clicks: 42,
            session_clicks: 17,
            session_elapsed_ms: 1234,
            starting: false,
            delay_left_ms: 0,
            deadline_left_ms: 456,
            stop_reason: Some(StopReason::Timer),
            hotkey: "f8".to_string(),
            hotkey_active: "f8".to_string(),
            hold_hotkey: String::new(),
            hold_hotkey_active: String::new(),
            hold_active: false,
            hotkey_paused: false,
            hotkey_backend: "portal".to_string(),
            hotkey_fallback: "portal cancelled".to_string(),
            hotkey_error: None,
            last_error: Some("quote \" and backslash \\".to_string()),
        };

        let json = status.to_json();
        assert!(json.starts_with("{\"running\":true,"), "{json}");
        assert!(json.contains("\"cps\":12.5"), "{json}");
        assert!(json.contains("\"paused\":false"), "{json}");
        assert!(json.contains("\"session_elapsed_ms\":1234"), "{json}");
        assert!(json.contains("\"duration_secs\":30"), "{json}");
        assert!(json.contains("\"deadline_left_ms\":456"), "{json}");
        assert!(json.contains("\"stop_reason\":\"timer\""), "{json}");
        assert!(json.contains("\"hotkey_backend\":\"portal\""), "{json}");
        assert!(
            json.contains("\"hotkey_fallback\":\"portal cancelled\""),
            "{json}"
        );
        assert!(
            json.contains("\"last_error\":\"quote \\\" and backslash \\\\\""),
            "{json}"
        );
        assert!(json.ends_with('}'), "{json}");
    }

    #[test]
    fn timer_stop_reason_round_trips_on_the_wire() {
        assert_eq!(StopReason::from_wire("timer"), Some(StopReason::Timer));
        assert_eq!(StopReason::Timer.as_str(), "timer");
        assert_eq!(StopReason::parse("limit"), Some(StopReason::Limit));
        assert_eq!(StopReason::parse("warp"), None);
    }

    #[test]
    fn pause_freezes_delay_deadline_and_elapsed_time() {
        let settings = Settings::default()
            .with_limit(5)
            .unwrap()
            .with_duration_secs(30)
            .unwrap()
            .with_delay_ms(500.0)
            .unwrap();
        let shared = SharedState::new(settings, false);
        assert!(!shared.pause());
        assert!(!shared.resume());

        shared.toggle();
        let running = shared.status();
        assert!(running.enabled);
        assert!(running.starting);
        assert!(running.delay_left_ms > 0);
        assert!(running.deadline_left_ms > 0);

        assert!(shared.pause());
        let paused = shared.status();
        assert!(!paused.enabled);
        assert!(paused.paused);
        assert!(!paused.starting);
        assert_eq!(paused.stop_reason, None);
        let frozen_elapsed = paused.session_elapsed_ms;
        let frozen_delay = paused.delay_left_ms;
        let frozen_deadline = paused.deadline_left_ms;
        assert!(frozen_delay > 0);
        assert!(frozen_deadline > 0);

        std::thread::sleep(Duration::from_millis(30));
        let still = shared.status();
        assert_eq!(still.session_elapsed_ms, frozen_elapsed);
        assert_eq!(still.delay_left_ms, frozen_delay);
        assert_eq!(still.deadline_left_ms, frozen_deadline);

        // Pausing twice is a no-op and toggle resumes instead of stopping.
        assert!(!shared.pause());
        assert!(shared.toggle());
        let resumed = shared.status();
        assert!(resumed.enabled);
        assert!(!resumed.paused);
        assert!(resumed.delay_left_ms <= frozen_delay);
        assert!(resumed.deadline_left_ms <= frozen_deadline);
        assert!(!shared.resume());

        std::thread::sleep(Duration::from_millis(25));
        assert!(shared.status().session_elapsed_ms > frozen_elapsed);

        shared.off();
        let stopped = shared.status();
        assert!(!stopped.enabled);
        assert!(!stopped.paused);
        assert_eq!(stopped.stop_reason, Some(StopReason::Manual));
        assert!(stopped.session_elapsed_ms > frozen_elapsed);
    }

    #[test]
    fn changing_the_duration_while_paused_updates_the_frozen_deadline() {
        let settings = Settings::default().with_duration_secs(30).unwrap();
        let shared = SharedState::new(settings, false);
        shared.toggle();
        assert!(shared.pause());

        let updated = shared.status().settings.with_duration_secs(60).unwrap();
        shared.set_settings(updated);
        let paused = shared.status();
        assert!(paused.paused);
        assert!(paused.deadline_left_ms > 59_000);

        shared.stop_after(Some(Duration::from_millis(500)));
        let overridden = shared.status();
        assert!(overridden.paused);
        assert!(overridden.deadline_left_ms <= 500);

        shared.stop_after(None);
        assert_eq!(shared.status().deadline_left_ms, 0);

        assert!(shared.resume());
        assert!(shared.status().enabled);
        assert_eq!(shared.status().deadline_left_ms, 0);
        shared.off();
    }

    #[test]
    fn resume_checks_the_limit_after_it_was_lowered_while_paused() {
        let settings = Settings::default().with_limit(5).unwrap();
        let shared = SharedState::new(settings, false);
        shared.toggle();
        assert!(!shared.record_click());
        assert!(shared.pause());

        let updated = shared.status().settings.with_limit(1).unwrap();
        shared.set_settings(updated);
        assert!(shared.status().paused);

        assert!(!shared.resume());
        let status = shared.status();
        assert!(!status.enabled);
        assert!(!status.paused);
        assert_eq!(status.stop_reason, Some(StopReason::Limit));
        assert_eq!(status.session_clicks, 1);
    }

    #[test]
    fn hold_press_does_not_start_while_paused() {
        let settings = Settings::default();
        let shared = SharedState::new(settings, false);
        shared.toggle();
        shared.pause();
        assert!(!shared.hold_press());
        assert!(shared.status().paused);
    }
}
