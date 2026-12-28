use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::hotkey::{DEFAULT as DEFAULT_HOTKEY, Hotkey};
use crate::i18n::{Key, Language};
use crate::state::{
    Button, ClickMode, DEFAULT_POINT_INTERVAL_MS, DEFAULT_RANDOM_INTERVAL_MS,
    MAX_RANDOM_INTERVAL_MS, MAX_SPREAD_PX, MIN_RANDOM_INTERVAL_MS, Point, Settings, StopReason,
};

use super::profiles::{ActiveProfile, Preset, Profile};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Paper,
    Graphite,
    Sand,
    Ocean,
    Forest,
    Contrast,
    Rose,
    Lavender,
    Nord,
    Glacier,
    Mint,
    Ember,
    Plum,
    Wine,
    LiquidGlass,
}

impl Theme {
    pub const ALL: [Self; 15] = [
        Self::Paper,
        Self::Graphite,
        Self::Sand,
        Self::Ocean,
        Self::Forest,
        Self::Contrast,
        Self::Rose,
        Self::Lavender,
        Self::Nord,
        Self::Glacier,
        Self::Mint,
        Self::Ember,
        Self::Plum,
        Self::Wine,
        Self::LiquidGlass,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Paper => "paper",
            Self::Graphite => "graphite",
            Self::Sand => "sand",
            Self::Ocean => "ocean",
            Self::Forest => "forest",
            Self::Contrast => "contrast",
            Self::Rose => "rose",
            Self::Lavender => "lavender",
            Self::Nord => "nord",
            Self::Glacier => "glacier",
            Self::Mint => "mint",
            Self::Ember => "ember",
            Self::Plum => "plum",
            Self::Wine => "wine",
            Self::LiquidGlass => "liquidglass",
        }
    }

    /// Parses a theme name. Names of themes that were removed are kept as
    /// aliases for their closest surviving replacement so an old `gui.toml`
    /// keeps its look instead of silently falling back to Paper.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "paper" | "light" | "светлая" | "бумага" => Some(Self::Paper),
            "graphite" | "dark" | "тёмная" | "темная" | "графит" => {
                Some(Self::Graphite)
            }
            "sand" | "песок" | "coffee" | "кофе" | "apricot" | "абрикос" | "autumn" | "fall"
            | "leaves" | "осень" | "листья" => Some(Self::Sand),
            "ocean"
            | "океан"
            | "midnight"
            | "полночь"
            | "neon"
            | "неон"
            | "aurora"
            | "northern lights"
            | "aurora borealis"
            | "аврора"
            | "северное сияние"
            | "сияние" => Some(Self::Ocean),
            "forest"
            | "лес"
            | "matcha"
            | "матча"
            | "terminal"
            | "terminalgreen"
            | "terminal-green"
            | "terminal_green"
            | "terminal green"
            | "терминал"
            | "зелёный терминал"
            | "зеленый терминал" => Some(Self::Forest),
            "contrast" | "контраст" => Some(Self::Contrast),
            "rose"
            | "роза"
            | "spring"
            | "sakura"
            | "blossom"
            | "весна"
            | "сакура"
            | "цветение"
            | "valentine"
            | "valentines"
            | "valentine's day"
            | "valentines day"
            | "love"
            | "валентин"
            | "день святого валентина"
            | "любовь" => Some(Self::Rose),
            "lavender" | "лаванда" => Some(Self::Lavender),
            "nord" | "норд" => Some(Self::Nord),
            "glacier"
            | "ледник"
            | "winter"
            | "newyear"
            | "new-year"
            | "new_year"
            | "new year"
            | "зима"
            | "новый год"
            | "новогодняя"
            | "summer"
            | "beach"
            | "лето"
            | "пляж"
            | "море" => Some(Self::Glacier),
            "mint" | "мята" => Some(Self::Mint),
            "ember" | "угли" | "halloween" | "хэллоуин" | "хеллоуин" => {
                Some(Self::Ember)
            }
            "plum" | "слива" | "galaxy" | "space" | "cosmos" | "галактика" | "космос" => {
                Some(Self::Plum)
            }
            "wine" | "вино" => Some(Self::Wine),
            "liquidglass"
            | "liquid-glass"
            | "liquid_glass"
            | "liquid"
            | "glass"
            | "стекло"
            | "жидкое стекло" => Some(Self::LiquidGlass),
            _ => None,
        }
    }

    pub fn index(self) -> usize {
        // The enum is fieldless and in the same order as `ALL`, so the
        // discriminant is already the index.
        self as usize
    }

    pub fn from_index(index: usize) -> Self {
        Self::ALL.get(index).copied().unwrap_or(Self::Paper)
    }

    pub fn label_key(self) -> Key {
        match self {
            Self::Paper => Key::ThemePaper,
            Self::Graphite => Key::ThemeGraphite,
            Self::Sand => Key::ThemeSand,
            Self::Ocean => Key::ThemeOcean,
            Self::Forest => Key::ThemeForest,
            Self::Contrast => Key::ThemeContrast,
            Self::Rose => Key::ThemeRose,
            Self::Lavender => Key::ThemeLavender,
            Self::Nord => Key::ThemeNord,
            Self::Glacier => Key::ThemeGlacier,
            Self::Mint => Key::ThemeMint,
            Self::Ember => Key::ThemeEmber,
            Self::Plum => Key::ThemePlum,
            Self::Wine => Key::ThemeWine,
            Self::LiquidGlass => Key::ThemeLiquidGlass,
        }
    }
}

/// The decorative background a theme draws. Keeping this mapping in one place
/// means a new theme cannot silently end up with the wrong backdrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wallpaper {
    None,
    Glass,
}

impl Theme {
    pub fn wallpaper(self) -> Wallpaper {
        match self {
            Self::LiquidGlass => Wallpaper::Glass,
            Self::Paper
            | Self::Graphite
            | Self::Sand
            | Self::Ocean
            | Self::Forest
            | Self::Contrast
            | Self::Rose
            | Self::Lavender
            | Self::Nord
            | Self::Glacier
            | Self::Mint
            | Self::Ember
            | Self::Plum
            | Self::Wine => Wallpaper::None,
        }
    }
}

/// Which theme the user selected. Custom themes are addressed by a stable id
/// so renaming one never invalidates the saved selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeChoice {
    Builtin(Theme),
    Custom(u32),
}

impl ThemeChoice {
    pub fn encode(self) -> String {
        match self {
            Self::Builtin(theme) => theme.as_str().to_string(),
            Self::Custom(id) => format!("custom:{id}"),
        }
    }
}

/// Which main window layout to render. `Classic` keeps the original tabbed
/// interface, while `Unified` is the wide single-page workbench with the
/// settings drawer. Both share the same persisted settings and worker.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UiLayout {
    Classic,
    #[default]
    Unified,
}

impl UiLayout {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Unified => "unified",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "classic" | "old" | "legacy" | "tabs" => Some(Self::Classic),
            "unified" | "new" | "test" | "single" => Some(Self::Unified),
            _ => None,
        }
    }
}

/// Picks a theme for the optional startup shuffle. The current choice is
/// excluded when possible so the change is visible, and the built-in themes
/// are always part of the pool. The seed is passed in so tests can be
/// deterministic.
pub fn random_theme_choice(current: ThemeChoice, custom: &[CustomTheme], seed: u64) -> ThemeChoice {
    let pool: Vec<ThemeChoice> = Theme::ALL
        .iter()
        .copied()
        .map(ThemeChoice::Builtin)
        .chain(custom.iter().map(|theme| ThemeChoice::Custom(theme.id)))
        .collect();
    pick_random_theme(current, pool, seed).unwrap_or(current)
}

/// Picks an entry from `pool`, avoiding `current` when the pool has an
/// alternative. Shared by the startup shuffle and the Random button in the
/// theme gallery, which passes a filtered pool. Returns `None` for an empty
/// pool so the gallery can leave the theme untouched.
pub fn pick_random_theme(
    current: ThemeChoice,
    pool: impl IntoIterator<Item = ThemeChoice>,
    seed: u64,
) -> Option<ThemeChoice> {
    let pool: Vec<ThemeChoice> = pool.into_iter().collect();
    if pool.is_empty() {
        return None;
    }

    let alternatives: Vec<ThemeChoice> = pool
        .iter()
        .copied()
        .filter(|choice| *choice != current)
        .collect();
    let choices = if alternatives.is_empty() {
        &pool
    } else {
        &alternatives
    };

    let mut state = seed ^ 0x9e37_79b9_7f4a_7c15;
    state ^= state << 13;
    state ^= state >> 7;
    state ^= state << 17;
    Some(choices[(state % choices.len() as u64) as usize])
}

/// Where a custom theme paints its backdrop.
#[derive(Clone, Debug, PartialEq)]
pub enum ThemeBackground {
    None,
    Color([u8; 3]),
    Image(PathBuf),
}

/// How a background image is placed inside the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackgroundFit {
    Cover,
    Contain,
    Center,
}

pub const MAX_CUSTOM_THEMES: usize = 64;
pub const MAX_THEME_NAME_CHARS: usize = 40;
pub const MAX_THEME_TRANSPARENCY: u8 = 50;
pub const DEFAULT_THEME_BACKGROUND_COLOR: [u8; 3] = [32, 32, 32];

impl BackgroundFit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Cover => "cover",
            Self::Contain => "contain",
            Self::Center => "center",
        }
    }

    pub fn parse(value: &str) -> Self {
        match value.trim().to_ascii_lowercase().as_str() {
            "contain" => Self::Contain,
            "center" | "centre" => Self::Center,
            _ => Self::Cover,
        }
    }
}

/// A user-created theme. It borrows the surfaces and text colours from one of
/// the built-in palettes, then optionally overrides the accent, switches to a
/// glass surface and paints a background colour or image.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomTheme {
    pub id: u32,
    pub name: String,
    pub base: Theme,
    pub accent: [u8; 3],
    pub glass: bool,
    /// Extra transparency for glass panes, in percent.
    pub transparency: u8,
    pub background: ThemeBackground,
    pub fit: BackgroundFit,
    pub dim: u8,
}

/// Parses `#rrggbb`, `rrggbb`, `#rgb` and `rgb` into an RGB triple.
pub fn parse_hex_color(value: &str) -> Option<[u8; 3]> {
    let value = value.trim().trim_start_matches('#');
    let expand = |c: char| -> Option<u8> {
        let digit = c.to_digit(16)? as u8;
        Some(digit * 17)
    };
    match value.len() {
        3 => {
            let mut chars = value.chars();
            Some([
                expand(chars.next()?)?,
                expand(chars.next()?)?,
                expand(chars.next()?)?,
            ])
        }
        6 => {
            let r = u8::from_str_radix(&value[0..2], 16).ok()?;
            let g = u8::from_str_radix(&value[2..4], 16).ok()?;
            let b = u8::from_str_radix(&value[4..6], 16).ok()?;
            Some([r, g, b])
        }
        _ => None,
    }
}

pub fn format_hex_color(rgb: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", rgb[0], rgb[1], rgb[2])
}

/// How many finished sessions are kept for the recent-session summary.
pub const MAX_SESSION_HISTORY: usize = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SessionRecord {
    #[serde(default)]
    pub clicks: u64,
    #[serde(default)]
    pub elapsed_ms: u64,
    #[serde(default = "default_session_reason")]
    pub reason: String,
}

fn default_session_reason() -> String {
    StopReason::Manual.as_str().to_string()
}

impl SessionRecord {
    pub fn new(clicks: u64, elapsed_ms: u64, reason: StopReason) -> Self {
        Self {
            clicks,
            elapsed_ms,
            reason: reason.as_str().to_string(),
        }
    }

    pub fn reason(&self) -> StopReason {
        StopReason::parse(&self.reason).unwrap_or(StopReason::Manual)
    }

    pub fn average_cps(&self) -> f64 {
        if self.elapsed_ms == 0 {
            0.0
        } else {
            self.clicks as f64 / (self.elapsed_ms as f64 / 1000.0)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub settings: Settings,
    pub hotkey: String,
    pub hold_hotkey: String,
    pub theme: ThemeChoice,
    pub custom_themes: Vec<CustomTheme>,
    pub random_theme_on_start: bool,
    pub reduce_motion: bool,
    pub high_contrast: bool,
    pub glass_opacity: u8,
    pub interface_scale: f32,
    pub language: Language,
    pub simple_mode: bool,
    pub ui_layout: UiLayout,
    pub always_on_top: bool,
    pub minimize_to_tray: bool,
    pub check_updates: bool,
    pub chat_experimental: bool,
    pub profiles: Vec<Profile>,
    pub active_profile: ActiveProfile,
    pub sessions: Vec<SessionRecord>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            hotkey: default_hotkey(),
            hold_hotkey: String::new(),
            theme: ThemeChoice::Builtin(Theme::Paper),
            custom_themes: Vec::new(),
            random_theme_on_start: false,
            reduce_motion: false,
            high_contrast: false,
            glass_opacity: DEFAULT_GLASS_OPACITY,
            interface_scale: 0.0,
            language: Language::Auto,
            simple_mode: false,
            ui_layout: UiLayout::default(),
            always_on_top: false,
            minimize_to_tray: false,
            check_updates: true,
            chat_experimental: false,
            profiles: Vec::new(),
            active_profile: ActiveProfile::Preset(Preset::Default),
            sessions: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Loaded {
    pub config: Config,
    pub warning: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
struct PersistedPoint {
    x: i32,
    y: i32,
}

impl From<Point> for PersistedPoint {
    fn from(point: Point) -> Self {
        Self {
            x: point.x,
            y: point.y,
        }
    }
}

impl From<PersistedPoint> for Point {
    fn from(point: PersistedPoint) -> Self {
        Self::new(point.x, point.y)
    }
}

/// The click-related part of `gui.toml`. Profiles reuse the same fields, so a
/// profile can be copied between the config and an exported file without a
/// second hand-written schema.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PersistedClickSettings {
    cps: f64,
    button: String,
    hold_ms: f64,
    jitter_pct: f64,
    #[serde(default)]
    limit: u64,
    #[serde(default)]
    duration_secs: u64,
    #[serde(default)]
    delay_ms: f64,
    #[serde(default = "default_multi_click")]
    multi_click: u8,
    #[serde(default)]
    mode: String,
    #[serde(default)]
    target: Option<PersistedPoint>,
    #[serde(default)]
    points: Vec<PersistedPoint>,
    #[serde(default = "default_point_interval")]
    point_interval_ms: u32,
    #[serde(default = "default_random_interval")]
    random_interval_ms: u32,
    #[serde(default)]
    spread_px: u32,
    #[serde(default = "default_key")]
    key: String,
}

impl PersistedClickSettings {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            cps: settings.cps,
            button: settings.button.to_string(),
            hold_ms: settings.hold_ms(),
            jitter_pct: settings.jitter_pct,
            limit: settings.limit,
            duration_secs: settings.duration_secs(),
            delay_ms: settings.delay_ms(),
            multi_click: settings.multi_click,
            mode: settings.mode.as_str().to_string(),
            target: settings.target.map(PersistedPoint::from),
            points: settings
                .points
                .iter()
                .flatten()
                .map(|point| PersistedPoint::from(*point))
                .collect(),
            point_interval_ms: settings.point_interval_ms().round() as u32,
            random_interval_ms: settings.random_interval_ms().round() as u32,
            spread_px: settings.spread_px,
            key: settings.key.to_string(),
        }
    }

    pub(super) fn to_settings(&self) -> Result<Settings> {
        parse_settings(self)
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedSettings {
    #[serde(flatten)]
    click: PersistedClickSettings,
    #[serde(default = "default_hotkey")]
    hotkey: String,
    #[serde(default)]
    hold_hotkey: String,
    #[serde(default = "default_theme")]
    theme: String,
    #[serde(default)]
    random_theme_on_start: bool,
    #[serde(default)]
    reduce_motion: bool,
    #[serde(default)]
    high_contrast: bool,
    #[serde(default = "default_glass_opacity")]
    glass_opacity: u8,
    #[serde(default)]
    interface_scale: f32,
    #[serde(default = "default_language")]
    language: String,
    #[serde(default)]
    simple_mode: bool,
    #[serde(default = "default_ui_layout")]
    ui_layout: String,
    #[serde(default)]
    always_on_top: bool,
    #[serde(default)]
    minimize_to_tray: bool,
    #[serde(default = "default_check_updates")]
    check_updates: bool,
    #[serde(default)]
    chat_experimental: bool,
    #[serde(default)]
    active_profile: String,
    #[serde(default)]
    profiles: Vec<PersistedProfile>,
    #[serde(default)]
    sessions: Vec<SessionRecord>,
    #[serde(default)]
    themes: Vec<PersistedCustomTheme>,
}

impl PersistedSettings {
    fn new(config: &Config) -> Self {
        Self {
            click: PersistedClickSettings::new(&config.settings),
            hotkey: config.hotkey.clone(),
            hold_hotkey: config.hold_hotkey.clone(),
            theme: config.theme.encode(),
            random_theme_on_start: config.random_theme_on_start,
            reduce_motion: config.reduce_motion,
            high_contrast: config.high_contrast,
            glass_opacity: config.glass_opacity,
            interface_scale: config.interface_scale,
            language: config.language.as_str().to_string(),
            simple_mode: config.simple_mode,
            ui_layout: config.ui_layout.as_str().to_string(),
            always_on_top: config.always_on_top,
            minimize_to_tray: config.minimize_to_tray,
            check_updates: config.check_updates,
            chat_experimental: config.chat_experimental,
            active_profile: config.active_profile.encode(),
            profiles: config.profiles.iter().map(PersistedProfile::new).collect(),
            sessions: config.sessions.clone(),
            themes: config
                .custom_themes
                .iter()
                .map(PersistedCustomTheme::new)
                .collect(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedProfile {
    name: String,
    #[serde(flatten)]
    click: PersistedClickSettings,
}

impl PersistedProfile {
    fn new(profile: &Profile) -> Self {
        Self {
            name: profile.name.clone(),
            click: PersistedClickSettings::new(&profile.settings),
        }
    }

    fn to_profile(&self) -> Result<Profile> {
        let name = self.name.trim();
        if name.is_empty() {
            anyhow::bail!("profile name cannot be empty");
        }
        if name.chars().count() > 40 {
            anyhow::bail!("profile name is longer than 40 characters");
        }
        Ok(Profile::new(name, self.click.to_settings()?))
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct PersistedCustomTheme {
    id: u32,
    name: String,
    base: String,
    #[serde(default)]
    accent: Option<String>,
    #[serde(default)]
    glass: bool,
    #[serde(default)]
    transparency: u8,
    #[serde(default)]
    background: String,
    #[serde(default)]
    background_color: Option<String>,
    #[serde(default)]
    background_image: Option<String>,
    #[serde(default)]
    fit: String,
    #[serde(default)]
    dim: u8,
}

impl PersistedCustomTheme {
    fn new(theme: &CustomTheme) -> Self {
        let (background, background_color, background_image) = match &theme.background {
            ThemeBackground::None => ("none".to_string(), None, None),
            ThemeBackground::Color(rgb) => {
                ("color".to_string(), Some(format_hex_color(*rgb)), None)
            }
            ThemeBackground::Image(path) => (
                "image".to_string(),
                None,
                Some(path.to_string_lossy().into_owned()),
            ),
        };
        Self {
            id: theme.id,
            name: theme.name.clone(),
            base: theme.base.as_str().to_string(),
            accent: Some(format_hex_color(theme.accent)),
            glass: theme.glass,
            transparency: theme.transparency,
            background,
            background_color,
            background_image,
            fit: theme.fit.as_str().to_string(),
            dim: theme.dim,
        }
    }

    fn to_theme(&self) -> Result<CustomTheme> {
        let name = self.name.trim();
        if name.is_empty() {
            anyhow::bail!("theme name cannot be empty");
        }
        if name.chars().count() > MAX_THEME_NAME_CHARS {
            anyhow::bail!("theme name is longer than {MAX_THEME_NAME_CHARS} characters");
        }
        let base = Theme::parse(&self.base).unwrap_or(Theme::Paper);
        let accent = self
            .accent
            .as_deref()
            .and_then(parse_hex_color)
            .unwrap_or_else(|| {
                let accent = super::theme::preview(base).accent;
                [accent.r(), accent.g(), accent.b()]
            });
        let background = match self.background.trim().to_ascii_lowercase().as_str() {
            "color" => ThemeBackground::Color(
                self.background_color
                    .as_deref()
                    .and_then(parse_hex_color)
                    .unwrap_or(DEFAULT_THEME_BACKGROUND_COLOR),
            ),
            "image" => match self.background_image.as_deref().map(str::trim) {
                Some(path) if !path.is_empty() => ThemeBackground::Image(PathBuf::from(path)),
                _ => ThemeBackground::None,
            },
            _ => ThemeBackground::None,
        };
        Ok(CustomTheme {
            id: self.id,
            name: name.to_string(),
            base,
            accent,
            glass: self.glass,
            transparency: self.transparency.min(MAX_THEME_TRANSPARENCY),
            background,
            fit: BackgroundFit::parse(&self.fit),
            dim: self.dim.clamp(0, 80),
        })
    }
}

fn default_hotkey() -> String {
    DEFAULT_HOTKEY.to_string()
}

const DEFAULT_GLASS_OPACITY: u8 = 55;
const MIN_GLASS_OPACITY: u8 = 10;
const MAX_GLASS_OPACITY: u8 = 100;
pub(crate) const MIN_INTERFACE_SCALE: f32 = 0.75;
pub(crate) const MAX_INTERFACE_SCALE: f32 = 1.5;

fn default_theme() -> String {
    Theme::Paper.as_str().to_string()
}

fn default_glass_opacity() -> u8 {
    DEFAULT_GLASS_OPACITY
}

fn default_multi_click() -> u8 {
    1
}

fn default_point_interval() -> u32 {
    DEFAULT_POINT_INTERVAL_MS
}

fn default_key() -> String {
    "space".to_string()
}

fn default_random_interval() -> u32 {
    DEFAULT_RANDOM_INTERVAL_MS
}

fn default_language() -> String {
    Language::Auto.as_str().to_string()
}

fn default_ui_layout() -> String {
    UiLayout::Unified.as_str().to_string()
}

fn default_check_updates() -> bool {
    true
}

pub fn load() -> Loaded {
    let fallback = Config::default;

    let path = match config_path() {
        Ok(path) => path,
        Err(error) => {
            return Loaded {
                config: fallback(),
                warning: Some(format!("Could not determine the config path: {error:#}")),
            };
        }
    };

    let text = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Loaded {
                config: fallback(),
                warning: None,
            };
        }
        Err(error) => {
            return Loaded {
                config: fallback(),
                warning: Some(format!(
                    "Could not read {}: {error}. Using defaults.",
                    path.display()
                )),
            };
        }
    };

    match parse_config(&text) {
        Ok(loaded) => loaded,
        Err(error) => Loaded {
            config: fallback(),
            warning: Some(format!(
                "Could not parse {}: {error:#}. Using defaults.",
                path.display()
            )),
        },
    }
}

fn parse_theme_choice(
    value: &str,
    custom_themes: &[CustomTheme],
    warnings: &mut Vec<String>,
    fallback: Theme,
) -> ThemeChoice {
    let value = value.trim();
    if value.to_ascii_lowercase().starts_with("custom:") {
        let id = value["custom:".len()..].trim().parse::<u32>().ok();
        return match id.filter(|id| custom_themes.iter().any(|theme| theme.id == *id)) {
            Some(id) => ThemeChoice::Custom(id),
            None => {
                warnings.push(format!(
                    "Unknown theme `{}`. Using {}.",
                    value,
                    fallback.as_str()
                ));
                ThemeChoice::Builtin(fallback)
            }
        };
    }
    match Theme::parse(value) {
        Some(theme) => ThemeChoice::Builtin(theme),
        None => {
            warnings.push(format!(
                "Unknown theme `{}`. Using {}.",
                value,
                fallback.as_str()
            ));
            ThemeChoice::Builtin(fallback)
        }
    }
}

fn parse_config(text: &str) -> Result<Loaded> {
    let persisted: PersistedSettings =
        toml::from_str(text).context("invalid TOML configuration")?;

    let mut warnings = Vec::new();

    if legacy_parallel_mode(&persisted.click.mode) {
        warnings.push("Parallel mode was removed. Using Sequence instead.".to_string());
    }

    let settings = match parse_settings(&persisted.click) {
        Ok(settings) => settings,
        Err(error) => {
            warnings.push(format!("Invalid click settings: {error:#}"));
            Settings::default()
        }
    };

    let mut profiles = Vec::new();
    for persisted_profile in &persisted.profiles {
        match persisted_profile.to_profile() {
            Ok(profile) => {
                if profiles
                    .iter()
                    .any(|existing: &Profile| existing.name.eq_ignore_ascii_case(&profile.name))
                {
                    warnings.push(format!(
                        "Profile `{}` skipped: the name is already used.",
                        profile.name
                    ));
                } else {
                    profiles.push(profile);
                }
            }
            Err(error) => warnings.push(format!(
                "Profile `{}` skipped: {error:#}.",
                persisted_profile.name
            )),
        }
    }
    let active_profile = ActiveProfile::decode(&persisted.active_profile, &profiles);

    let mut custom_themes: Vec<CustomTheme> = Vec::new();
    for persisted_theme in &persisted.themes {
        match persisted_theme.to_theme() {
            Ok(theme) => {
                if custom_themes.iter().any(|existing| existing.id == theme.id) {
                    warnings.push(format!(
                        "Theme `{}` skipped: the id is already used.",
                        theme.name
                    ));
                } else if custom_themes.len() >= MAX_CUSTOM_THEMES {
                    warnings.push(format!(
                        "Only the first {MAX_CUSTOM_THEMES} custom themes are loaded."
                    ));
                } else if custom_themes
                    .iter()
                    .any(|existing| existing.name.eq_ignore_ascii_case(&theme.name))
                {
                    warnings.push(format!(
                        "Theme `{}` skipped: the name is already used.",
                        theme.name
                    ));
                } else {
                    custom_themes.push(theme);
                }
            }
            Err(error) => warnings.push(format!(
                "Theme `{}` skipped: {error:#}.",
                persisted_theme.name
            )),
        }
    }

    let hotkey = match Hotkey::parse(&persisted.hotkey) {
        Ok(hotkey) => hotkey.to_string(),
        Err(error) => {
            warnings.push(format!(
                "Invalid hotkey: {error:#}. Using {}.",
                DEFAULT_HOTKEY
            ));
            default_hotkey()
        }
    };

    let hold_hotkey = if persisted.hold_hotkey.trim().is_empty() {
        String::new()
    } else {
        match Hotkey::parse(&persisted.hold_hotkey) {
            Ok(hotkey) => hotkey.to_string(),
            Err(error) => {
                warnings.push(format!("Invalid hold key: {error:#}."));
                String::new()
            }
        }
    };

    let theme = parse_theme_choice(
        &persisted.theme,
        &custom_themes,
        &mut warnings,
        Theme::Paper,
    );
    let glass_opacity = persisted
        .glass_opacity
        .clamp(MIN_GLASS_OPACITY, MAX_GLASS_OPACITY);
    let interface_scale =
        if !persisted.interface_scale.is_finite() || persisted.interface_scale <= 0.0 {
            0.0
        } else {
            persisted
                .interface_scale
                .clamp(MIN_INTERFACE_SCALE, MAX_INTERFACE_SCALE)
        };

    let language = match Language::parse(&persisted.language) {
        Some(language) => language,
        None => {
            warnings.push(format!(
                "Unknown language `{}`. Using automatic detection.",
                persisted.language
            ));
            Language::Auto
        }
    };

    let mut sessions = persisted.sessions;
    if sessions.len() > MAX_SESSION_HISTORY {
        let excess = sessions.len() - MAX_SESSION_HISTORY;
        sessions.drain(..excess);
    }
    for record in &mut sessions {
        if StopReason::parse(&record.reason).is_none() {
            record.reason = default_session_reason();
        }
    }

    let config = Config {
        settings,
        hotkey,
        hold_hotkey,
        theme,
        custom_themes,
        random_theme_on_start: persisted.random_theme_on_start,
        reduce_motion: persisted.reduce_motion,
        high_contrast: persisted.high_contrast,
        glass_opacity,
        interface_scale,
        language,
        simple_mode: persisted.simple_mode,
        ui_layout: match UiLayout::parse(&persisted.ui_layout) {
            Some(layout) => layout,
            None => {
                warnings.push(format!(
                    "Unknown UI layout `{}`. Using the unified layout.",
                    persisted.ui_layout
                ));
                UiLayout::Unified
            }
        },
        always_on_top: persisted.always_on_top,
        minimize_to_tray: persisted.minimize_to_tray,
        check_updates: persisted.check_updates,
        chat_experimental: persisted.chat_experimental,
        profiles,
        active_profile,
        sessions,
    };

    Ok(Loaded {
        config,
        warning: (!warnings.is_empty()).then(|| warnings.join("\n")),
    })
}

fn legacy_parallel_mode(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "parallel" | "parallel-points" | "parallel-multi-point"
    )
}

fn parse_settings(persisted: &PersistedClickSettings) -> Result<Settings> {
    let mode = if persisted.mode.trim().is_empty() {
        if persisted.target.is_some() {
            ClickMode::Point
        } else {
            ClickMode::Cursor
        }
    } else if legacy_parallel_mode(&persisted.mode) {
        ClickMode::Sequence
    } else {
        ClickMode::parse(&persisted.mode)
            .ok_or_else(|| anyhow::anyhow!("unknown mode `{}`", persisted.mode))?
    };

    let points = persisted
        .points
        .iter()
        .copied()
        .map(Point::from)
        .collect::<Vec<_>>();
    let key = crate::hotkey::Hotkey::parse(&persisted.key)
        .map(|hotkey| hotkey.combo())
        .unwrap_or_default();
    let interval = if persisted.point_interval_ms == 0 {
        DEFAULT_POINT_INTERVAL_MS
    } else {
        persisted.point_interval_ms
    };
    let random_interval = if (MIN_RANDOM_INTERVAL_MS..=MAX_RANDOM_INTERVAL_MS)
        .contains(&persisted.random_interval_ms)
    {
        persisted.random_interval_ms
    } else {
        DEFAULT_RANDOM_INTERVAL_MS
    };

    Settings::new(
        persisted.cps,
        persisted.button.parse::<Button>()?,
        persisted.hold_ms,
        persisted.jitter_pct,
    )?
    .with_limit(persisted.limit)?
    .with_duration_secs(persisted.duration_secs)?
    .with_delay_ms(persisted.delay_ms)?
    .with_multi_click(persisted.multi_click)?
    .with_mode(mode)
    .with_key(key)
    .with_target(persisted.target.map(Point::from))?
    .with_points(&points)?
    .with_point_interval_ms(interval)
    .and_then(|settings| settings.with_random_interval_ms(random_interval))
    .and_then(|settings| settings.with_spread_px(persisted.spread_px.min(MAX_SPREAD_PX)))
}

/// Environment variable that overrides the application configuration folder.
/// Point it at a folder to keep `gui.toml` and `backgrounds/` next to the
/// executable or on a removable drive.
pub const CONFIG_DIR_ENV: &str = "V_AUTOCLICKER_CONFIG_DIR";

/// Folder that stores imported background images next to `gui.toml`.
pub fn backgrounds_dir() -> Result<PathBuf> {
    let directory = app_config_directory()
        .ok_or_else(|| anyhow::anyhow!("the user configuration directory is not set"))?;
    Ok(directory.join("backgrounds"))
}

pub fn config_path() -> Result<PathBuf> {
    let directory = app_config_directory()
        .ok_or_else(|| anyhow::anyhow!("the user configuration directory is not set"))?;
    Ok(directory.join("gui.toml"))
}

/// Suggested folder for a configuration backup: `~/Documents/v-autoclicker-backup`
/// when Documents exists, otherwise the home or current folder.
pub fn default_backup_dir() -> PathBuf {
    let base = crate::platform::home_dir()
        .map(|home| {
            let documents = home.join("Documents");
            if documents.is_dir() { documents } else { home }
        })
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("v-autoclicker-backup")
}

/// Summary of a configuration backup or restore operation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupSummary {
    pub config: PathBuf,
    pub backgrounds: usize,
}

/// Copies the active `gui.toml` and every file in `backgrounds/` into
/// `directory`. The backup is a plain folder so no archive dependency is
/// needed and it can also be used directly by setting
/// `V_AUTOCLICKER_CONFIG_DIR` to it.
pub fn backup_to(directory: &Path) -> Result<BackupSummary> {
    let config = config_path()?;
    let backgrounds = backgrounds_dir()?;
    backup_paths(&config, &backgrounds, directory)
}

/// Restores a backup made by [`backup_to`] and returns the number of copied
/// background files. The backup configuration is validated before anything is
/// replaced.
pub fn restore_from(directory: &Path) -> Result<BackupSummary> {
    let config = config_path()?;
    let backgrounds = backgrounds_dir()?;
    restore_paths(directory, &config, &backgrounds)
}

fn backup_paths(
    source_config: &Path,
    source_backgrounds: &Path,
    directory: &Path,
) -> Result<BackupSummary> {
    if !source_config.is_file() {
        anyhow::bail!(
            "no configuration file at {}; open the app once to create it",
            source_config.display()
        );
    }
    let source_dir = source_config
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", source_config.display()))?;
    if same_directory(source_dir, directory) {
        anyhow::bail!("the backup directory must differ from the configuration directory");
    }
    fs::create_dir_all(directory)
        .with_context(|| format!("failed to create {}", directory.display()))?;
    let target_config = directory.join("gui.toml");
    fs::copy(source_config, &target_config).with_context(|| {
        format!(
            "failed to copy {} to {}",
            source_config.display(),
            target_config.display()
        )
    })?;
    let target_backgrounds = directory.join("backgrounds");
    let copied = copy_background_files(source_backgrounds, &target_backgrounds)?;
    Ok(BackupSummary {
        config: target_config,
        backgrounds: copied,
    })
}

fn restore_paths(
    directory: &Path,
    target_config: &Path,
    target_backgrounds: &Path,
) -> Result<BackupSummary> {
    let source_config = directory.join("gui.toml");
    let text = fs::read_to_string(&source_config)
        .with_context(|| format!("failed to read {}", source_config.display()))?;
    // Validate TOML and settings before touching the active configuration.
    let _ = parse_config(&text)
        .with_context(|| format!("{} is not a valid configuration", source_config.display()))?;
    let target_dir = target_config
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", target_config.display()))?;
    if same_directory(target_dir, directory) {
        anyhow::bail!("the backup directory must differ from the configuration directory");
    }
    let source_backgrounds = directory.join("backgrounds");
    let backgrounds = copy_background_files(&source_backgrounds, target_backgrounds)?;
    fs::create_dir_all(target_dir)
        .with_context(|| format!("failed to create {}", target_dir.display()))?;
    let temporary = target_dir.join(format!(".gui.toml.{}.tmp", std::process::id()));
    fs::write(&temporary, text)
        .with_context(|| format!("failed to write {}", temporary.display()))?;
    replace_file(&temporary, target_config)?;
    Ok(BackupSummary {
        config: target_config.to_path_buf(),
        backgrounds,
    })
}

fn copy_background_files(source: &Path, target: &Path) -> Result<usize> {
    if !source.is_dir() {
        return Ok(0);
    }
    fs::create_dir_all(target).with_context(|| format!("failed to create {}", target.display()))?;
    let mut copied = 0;
    for entry in fs::read_dir(source)
        .with_context(|| format!("failed to read {}", source.display()))?
        .flatten()
    {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let name = entry.file_name();
        let destination = target.join(&name);
        fs::copy(&path, &destination).with_context(|| {
            format!(
                "failed to copy {} to {}",
                path.display(),
                destination.display()
            )
        })?;
        copied += 1;
    }
    Ok(copied)
}

fn same_directory(left: &Path, right: &Path) -> bool {
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => left == right,
    }
}

/// One entry printed by `v-autoclicker profiles`.
pub struct CliProfileInfo {
    pub name: String,
    pub preset: bool,
    pub active: bool,
}

/// Profiles are stored in `gui.toml`, so the CLI reads the same file as the
/// window instead of keeping a second configuration format.
pub fn cli_profile_list() -> Result<Vec<CliProfileInfo>> {
    let loaded = load();
    let config = loaded.config;
    let mut profiles = Vec::with_capacity(Preset::ALL.len() + config.profiles.len());

    for preset in Preset::ALL {
        profiles.push(CliProfileInfo {
            name: preset.id().to_string(),
            preset: true,
            active: matches!(&config.active_profile, ActiveProfile::Preset(active) if *active == preset),
        });
    }
    for profile in &config.profiles {
        profiles.push(CliProfileInfo {
            name: profile.name.clone(),
            preset: false,
            active: matches!(
                &config.active_profile,
                ActiveProfile::User(active) if active.eq_ignore_ascii_case(&profile.name)
            ),
        });
    }

    Ok(profiles)
}

/// Resolves a profile name for `on`/`run --profile`. The `default` preset is
/// always available, and `user:` can target a custom profile whose name
/// collides with a preset.
pub fn cli_profile_settings(name: &str) -> Result<Settings> {
    let raw = name.trim();
    if raw.is_empty() {
        anyhow::bail!("the profile name is empty");
    }

    if let Some(user) = raw.strip_prefix("user:") {
        let loaded = load();
        return find_cli_profile(&loaded.config.profiles, user);
    }
    if let Some(preset) = raw.strip_prefix("preset:") {
        return Preset::parse(preset)
            .map(Preset::settings)
            .ok_or_else(|| anyhow::anyhow!("unknown preset `{preset}`"));
    }
    if let Some(preset) = Preset::parse(raw) {
        return Ok(preset.settings());
    }

    let loaded = load();
    match find_cli_profile(&loaded.config.profiles, raw) {
        Ok(settings) => Ok(settings),
        Err(_) => {
            let mut available: Vec<String> = Preset::ALL
                .iter()
                .map(|preset| preset.id().to_string())
                .collect();
            available.extend(
                loaded
                    .config
                    .profiles
                    .iter()
                    .map(|profile| profile.name.clone()),
            );
            anyhow::bail!(
                "unknown profile `{raw}`; available profiles: {}",
                available.join(", ")
            )
        }
    }
}

fn find_cli_profile(profiles: &[Profile], name: &str) -> Result<Settings> {
    profiles
        .iter()
        .find(|profile| profile.name.eq_ignore_ascii_case(name.trim()))
        .map(|profile| profile.settings)
        .ok_or_else(|| anyhow::anyhow!("unknown user profile `{name}`"))
}

#[cfg(test)]
pub fn parse(text: &str) -> Result<Settings> {
    let persisted: PersistedSettings =
        toml::from_str(text).context("invalid TOML configuration")?;
    parse_settings(&persisted.click)
}

pub fn serialize(config: &Config) -> Result<String> {
    toml::to_string_pretty(&PersistedSettings::new(config))
        .context("failed to serialize GUI settings")
}

pub fn save(config: &Config) -> Result<()> {
    let path = config_path()?;
    let parent = path
        .parent()
        .ok_or_else(|| anyhow::anyhow!("{} has no parent directory", path.display()))?;
    fs::create_dir_all(parent).with_context(|| format!("failed to create {}", parent.display()))?;

    let text = serialize(config)?;
    let temporary = parent.join(format!(".gui.toml.{}.tmp", std::process::id()));
    fs::write(&temporary, text)
        .with_context(|| format!("failed to write {}", temporary.display()))?;

    replace_file(&temporary, &path)
}

/// Replace `target` with `source`. On Unix `rename` is already atomic. Windows
/// refuses to replace an existing file, so keep a backup and restore it if the
/// second rename fails instead of deleting the previous config first.
fn replace_file(source: &Path, target: &Path) -> Result<()> {
    match fs::rename(source, target) {
        Ok(()) => return Ok(()),
        Err(error) if !cfg!(windows) || !target.exists() => {
            let _ = fs::remove_file(source);
            return Err(error).with_context(|| format!("failed to replace {}", target.display()));
        }
        Err(_) => {}
    }

    let backup = target.with_file_name(format!(".gui.toml.{}.bak", std::process::id()));
    fs::rename(target, &backup)
        .with_context(|| format!("failed to back up {}", target.display()))?;

    match fs::rename(source, target) {
        Ok(()) => {
            let _ = fs::remove_file(&backup);
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(source);
            let _ = fs::rename(&backup, target);
            Err(error).with_context(|| format!("failed to replace {}", target.display()))
        }
    }
}

/// Serializes settings on the UI thread and writes them on a small background
/// thread. Only the newest snapshot is kept, so a slow disk can never build a
/// backlog while a slider is being dragged. Dragging must also never stall a
/// frame on file I/O.
pub struct Saver {
    pending: Arc<Mutex<Option<Config>>>,
    wake: Option<Sender<()>>,
    errors: Receiver<String>,
    handle: Option<thread::JoinHandle<()>>,
    fallback_error: Arc<Mutex<Option<String>>>,
}

impl Saver {
    pub fn new() -> Self {
        let (error_sender, errors) = mpsc::channel();
        let (wake, receiver) = mpsc::channel::<()>();
        let pending = Arc::new(Mutex::new(None));
        let thread_pending = Arc::clone(&pending);
        let handle = thread::Builder::new()
            .name("v-autoclicker-config-save".to_string())
            .spawn(move || {
                while receiver.recv().is_ok() {
                    // Take the latest snapshot just before writing. A snapshot
                    // queued during the write is picked up right after it.
                    loop {
                        let config = thread_pending.lock().ok().and_then(|mut slot| slot.take());
                        let Some(config) = config else {
                            break;
                        };
                        if let Err(error) = save(&config) {
                            let _ = error_sender.send(format!("{error:#}"));
                        }
                    }
                }
            });

        match handle {
            Ok(handle) => Self {
                pending,
                wake: Some(wake),
                errors,
                handle: Some(handle),
                fallback_error: Arc::new(Mutex::new(None)),
            },
            Err(error) => {
                // Extremely unlikely, but never lose the ability to save.
                eprintln!("could not start the config saver: {error}");
                Self {
                    pending,
                    wake: None,
                    errors,
                    handle: None,
                    fallback_error: Arc::new(Mutex::new(Some(format!("{error}")))),
                }
            }
        }
    }

    pub fn save(&self, config: Config) {
        match &self.wake {
            Some(wake) => {
                if let Ok(mut slot) = self.pending.lock() {
                    *slot = Some(config);
                }
                // A notify may arrive a frame late; the writer always takes
                // the newest value from the slot, so extra wakes are harmless.
                let _ = wake.send(());
            }
            None => {
                if let Err(error) = save(&config) {
                    if let Ok(mut slot) = self.fallback_error.lock() {
                        *slot = Some(format!("{error:#}"));
                    }
                }
            }
        }
    }

    pub fn take_error(&self) -> Option<String> {
        if let Ok(mut slot) = self.fallback_error.lock() {
            if let Some(error) = slot.take() {
                return Some(error);
            }
        }
        self.errors.try_recv().ok()
    }
}

impl Default for Saver {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        // Closing the wake channel lets the writer drain the latest pending
        // snapshot and exit; joining guarantees the final state is on disk.
        self.wake.take();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn app_config_directory() -> Option<PathBuf> {
    app_config_directory_from(
        crate::platform::env_dir(CONFIG_DIR_ENV),
        default_config_base(),
    )
}

/// A non-empty `V_AUTOCLICKER_CONFIG_DIR` replaces the platform folder
/// entirely, so `gui.toml` and `backgrounds/` live directly inside it. Without
/// the override the usual `<base>/v-autoclicker` folder is used.
fn app_config_directory_from(
    override_dir: Option<PathBuf>,
    base: Option<PathBuf>,
) -> Option<PathBuf> {
    override_dir.or_else(|| base.map(|base| base.join("v-autoclicker")))
}

#[cfg(unix)]
fn default_config_base() -> Option<PathBuf> {
    crate::platform::env_dir("XDG_CONFIG_HOME")
        .or_else(|| crate::platform::home_dir().map(|home| home.join(".config")))
}

#[cfg(windows)]
fn default_config_base() -> Option<PathBuf> {
    crate::platform::env_dir("APPDATA")
}

#[cfg(not(any(unix, windows)))]
fn default_config_base() -> Option<PathBuf> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_config() -> Config {
        Config {
            settings: Settings::new(123.456, Button::Middle, 7.25, 33.5)
                .unwrap()
                .with_limit(500)
                .unwrap()
                .with_duration_secs(90)
                .unwrap()
                .with_delay_ms(250.0)
                .unwrap()
                .with_multi_click(2)
                .unwrap()
                .with_mode(ClickMode::Sequence)
                .with_points(&[Point::new(10, -20), Point::new(30, 40)])
                .unwrap()
                .with_point_interval_ms(175)
                .unwrap()
                .with_spread_px(24)
                .unwrap(),
            hotkey: "f8".to_string(),
            hold_hotkey: "alt+space".to_string(),
            theme: ThemeChoice::Builtin(Theme::Graphite),
            custom_themes: Vec::new(),
            random_theme_on_start: true,
            reduce_motion: true,
            high_contrast: true,
            glass_opacity: 70,
            interface_scale: 1.25,
            language: Language::De,
            simple_mode: true,
            ui_layout: UiLayout::Classic,
            always_on_top: true,
            minimize_to_tray: true,
            check_updates: false,
            chat_experimental: true,
            profiles: vec![
                Profile::new(
                    "Gaming",
                    Settings::new(100.0, Button::Left, 5.0, 2.0).unwrap(),
                ),
                Profile::new(
                    "Работа",
                    Settings::new(10.0, Button::Left, 40.0, 0.0).unwrap(),
                ),
            ],
            active_profile: ActiveProfile::User("Работа".to_string()),
            sessions: vec![
                SessionRecord::new(210, 12_500, StopReason::Limit),
                SessionRecord::new(45, 1_500, StopReason::Manual),
            ],
        }
    }

    #[test]
    fn session_history_keeps_the_latest_ten_and_sanitizes_reasons() {
        let mut config = sample_config();
        config.sessions = (0..12)
            .map(|index| {
                SessionRecord::new(
                    index,
                    index * 100,
                    if index % 2 == 0 {
                        StopReason::Timer
                    } else {
                        StopReason::Manual
                    },
                )
            })
            .collect();
        let text = serialize(&config).unwrap();
        let loaded = parse_config(&text).unwrap();
        assert_eq!(loaded.config.sessions.len(), MAX_SESSION_HISTORY);
        assert_eq!(loaded.config.sessions[0].clicks, 2);
        assert_eq!(loaded.config.sessions[9].clicks, 11);

        config.sessions = vec![SessionRecord {
            clicks: 4,
            elapsed_ms: 2000,
            reason: "warp".to_string(),
        }];
        let text = serialize(&config).unwrap();
        let loaded = parse_config(&text).unwrap();
        assert_eq!(loaded.config.sessions[0].reason(), StopReason::Manual);
        assert!((loaded.config.sessions[0].average_cps() - 2.0).abs() < 1e-9);
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let config = sample_config();
        let text = serialize(&config).unwrap();
        let parsed: PersistedSettings = toml::from_str(&text).unwrap();

        assert_eq!(parsed.hotkey, "f8");
        assert_eq!(parsed.hold_hotkey, "alt+space");
        assert_eq!(parsed.theme, "graphite");
        assert!(parsed.random_theme_on_start);
        assert!(parsed.reduce_motion);
        assert!(parsed.high_contrast);
        assert_eq!(parsed.glass_opacity, 70);
        assert_eq!(parsed.interface_scale, 1.25);
        assert_eq!(parsed.language, "de");
        assert_eq!(parsed.ui_layout, "classic");
        assert_eq!(parsed.click.multi_click, 2);
        assert_eq!(parsed.click.mode, "sequence");
        assert_eq!(parsed.click.duration_secs, 90);
        assert_eq!(parsed.click.points.len(), 2);
        assert_eq!(parsed.click.point_interval_ms, 175);
        assert_eq!(parsed.click.random_interval_ms, DEFAULT_RANDOM_INTERVAL_MS);
        assert_eq!(parsed.click.spread_px, 24);
        assert!(parsed.simple_mode);
        assert!(parsed.always_on_top);
        assert!(parsed.minimize_to_tray);
        assert!(!parsed.check_updates);
        assert_eq!(parsed.profiles.len(), 2);
        assert_eq!(parsed.active_profile, "user:Работа");
        assert_eq!(parsed.sessions.len(), 2);
        assert_eq!(parsed.sessions[0].clicks, 210);
        assert!(text.contains("[[profiles]]"));
        assert!(text.contains("[[sessions]]"));
        assert!(text.contains("interface_scale = 1.25"));
        assert!(!text.contains("ui_scale"));

        let settings = parse(&text).unwrap();
        assert_eq!(settings.limit, 500);
        assert_eq!(settings.duration_secs(), 90);
        assert!((settings.delay_ms() - 250.0).abs() < 1e-9);
        assert_eq!(settings.multi_click, 2);
        assert_eq!(settings.mode, ClickMode::Sequence);
        assert_eq!(settings.point_count(), 2);
        assert_eq!(settings.point_at(0), Some(Point::new(10, -20)));
        assert!((settings.point_interval_ms() - 175.0).abs() < 1e-9);
        assert_eq!(settings.spread_px, 24);
    }

    #[test]
    fn missing_new_fields_use_defaults() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n";
        let settings = parse(text).unwrap();
        assert_eq!(settings.limit, 0);
        assert_eq!(settings.duration_secs(), 0);
        assert_eq!(settings.delay_ms(), 0.0);
        assert_eq!(settings.multi_click, 1);
        assert_eq!(settings.mode, ClickMode::Cursor);
        assert_eq!(settings.target, None);
        assert_eq!(settings.point_count(), 0);
        assert!((settings.random_interval_ms() - DEFAULT_RANDOM_INTERVAL_MS as f64).abs() < 1e-9);
        assert_eq!(settings.spread_px, 0);

        let persisted: PersistedSettings = toml::from_str(text).unwrap();
        assert!(!persisted.simple_mode);
        assert!(!persisted.always_on_top);
        assert!(!persisted.random_theme_on_start);
        assert!(!persisted.high_contrast);
        assert_eq!(persisted.interface_scale, 0.0);
        assert_eq!(persisted.ui_layout, "unified");
        assert!(persisted.check_updates);
    }

    #[test]
    fn ui_layout_round_trips_and_rejects_unknown_names() {
        assert_eq!(UiLayout::parse("classic"), Some(UiLayout::Classic));
        assert_eq!(UiLayout::parse("OLD"), Some(UiLayout::Classic));
        assert_eq!(UiLayout::parse(" unified "), Some(UiLayout::Unified));
        assert_eq!(UiLayout::parse("something-else"), None);
        assert_eq!(UiLayout::default(), UiLayout::Unified);

        let mut config = sample_config();
        config.ui_layout = UiLayout::Unified;
        let text = serialize(&config).unwrap();
        let loaded = parse_config(&text).unwrap();
        assert_eq!(loaded.config.ui_layout, UiLayout::Unified);
        assert!(text.contains("ui_layout = \"unified\""));
    }

    #[test]
    fn startup_theme_randomizer_avoids_the_current_choice() {
        let current = ThemeChoice::Builtin(Theme::Paper);
        for seed in 0..64 {
            let choice = random_theme_choice(current, &[], seed);
            assert_ne!(choice, current);
            assert!(matches!(choice, ThemeChoice::Builtin(_)));
        }

        let custom = vec![CustomTheme {
            id: 7,
            name: "Mine".to_string(),
            base: Theme::Ocean,
            accent: [1, 2, 3],
            glass: false,
            transparency: 0,
            background: ThemeBackground::None,
            fit: BackgroundFit::Cover,
            dim: 0,
        }];
        let picked_custom = (0..128)
            .map(|seed| random_theme_choice(current, &custom, seed))
            .any(|choice| choice == ThemeChoice::Custom(7));
        assert!(picked_custom, "the custom theme should be in the pool");
    }

    #[test]
    fn startup_theme_randomizer_is_deterministic() {
        let current = ThemeChoice::Builtin(Theme::Graphite);
        let first = random_theme_choice(current, &[], 42);
        let second = random_theme_choice(current, &[], 42);
        assert_eq!(first, second);
    }

    #[test]
    fn gallery_randomizer_handles_filtered_pools() {
        let current = ThemeChoice::Builtin(Theme::Paper);
        assert_eq!(pick_random_theme(current, [], 1), None);
        assert_eq!(
            pick_random_theme(current, [current], 1),
            Some(current),
            "a one-theme filter keeps that theme"
        );
    }

    #[test]
    fn random_interval_round_trips_and_sanitizes() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    mode = \"random\"\nrandom_interval_ms = 1250\n";
        let settings = parse(text).unwrap();
        assert_eq!(settings.mode, ClickMode::Random);
        assert!((settings.random_interval_ms() - 1250.0).abs() < 1e-9);

        let mut config = sample_config();
        config.settings = settings;
        let serialized = serialize(&config).unwrap();
        assert!(serialized.contains("random_interval_ms = 1250"));

        // Out-of-range values fall back to the default instead of failing.
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    mode = \"random\"\nrandom_interval_ms = 1\n";
        let settings = parse(text).unwrap();
        assert!((settings.random_interval_ms() - DEFAULT_RANDOM_INTERVAL_MS as f64).abs() < 1e-9);
    }

    #[test]
    fn duration_and_interface_scale_round_trip_and_clamp() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    duration_secs = 120\ninterface_scale = 1.3\n";
        let loaded = parse_config(text).unwrap();
        assert_eq!(loaded.config.settings.duration_secs(), 120);
        assert!((loaded.config.interface_scale - 1.3).abs() < 1e-6);
        assert!(loaded.warning.is_none());

        // Too large a manual scale is clamped and zero means automatic.
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    interface_scale = 5.0\n";
        let loaded = parse_config(text).unwrap();
        assert!((loaded.config.interface_scale - MAX_INTERFACE_SCALE).abs() < 1e-6);

        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    interface_scale = -1.0\n";
        let loaded = parse_config(text).unwrap();
        assert_eq!(loaded.config.interface_scale, 0.0);

        // Invalid durations are rejected like other click settings.
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    duration_secs = 86401\n";
        let loaded = parse_config(text).unwrap();
        assert_eq!(loaded.config.settings.duration_secs(), 0);
        assert!(loaded.warning.is_some());
    }

    #[test]
    fn legacy_parallel_mode_becomes_sequence() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    mode = \"parallel\"\npoint_interval_ms = 150\n\
                    points = [{ x = 1, y = 2 }, { x = 3, y = 4 }]\n";
        let settings = parse(text).unwrap();

        assert_eq!(settings.mode, ClickMode::Sequence);
        assert_eq!(settings.point_count(), 2);
        assert_eq!(settings.point_at(0), Some(Point::new(1, 2)));
        assert_eq!(settings.point_at(1), Some(Point::new(3, 4)));
        assert!((settings.point_interval_ms() - 150.0).abs() < 1e-9);
    }

    #[test]
    fn legacy_ui_scale_is_ignored() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\nui_scale = 0.8\n";
        let persisted: PersistedSettings = toml::from_str(text).unwrap();
        assert_eq!(persisted.theme, "paper");
        assert!(parse(text).is_ok());
    }

    #[test]
    fn key_mode_round_trips_through_the_config() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\nmode = \"keys\"\nkey = \"ctrl+shift+a\"\n";
        let settings = parse(text).unwrap();
        assert_eq!(settings.mode, ClickMode::Keys);
        assert_eq!(settings.key.to_string(), "ctrl+shift+a");
    }

    #[test]
    fn legacy_target_without_mode_becomes_point_mode() {
        let settings = parse(
            "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\ntarget = { x = 5, y = -6 }\n",
        )
        .unwrap();
        assert_eq!(settings.mode, ClickMode::Point);
        assert_eq!(settings.target, Some(Point::new(5, -6)));
    }

    #[test]
    fn invalid_configuration_is_rejected() {
        assert!(parse("cps = 0\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n").is_err());
        assert!(parse("cps = 50\nbutton = \"side\"\nhold_ms = 10\njitter_pct = 0\n").is_err());
        assert!(parse("cps = 50\nbutton = \"left\"\nhold_ms = 10\n").is_err());
        assert!(parse("not toml at all").is_err());
    }

    #[test]
    fn legacy_profiles_are_migrated() {
        let text = "cps = 100\nbutton = \"right\"\nhold_ms = 8\njitter_pct = 0\nhotkey = \"f8\"\nactive_profile = \"Точный\"\n[[profiles]]\nname = \"Точный\"\ncps = 10.0\nbutton = \"left\"\nhold_ms = 40.0\njitter_pct = 0.0\n";
        let persisted: PersistedSettings = toml::from_str(text).unwrap();
        assert_eq!(persisted.theme, "paper");
        assert_eq!(persisted.hold_hotkey, "");
        assert_eq!(persisted.profiles.len(), 1);

        let settings = parse(text).unwrap();
        assert_eq!(settings.cps, 100.0);
        assert_eq!(settings.button, Button::Right);

        let loaded = parse_config(text).unwrap().config;
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "Точный");
        assert_eq!(loaded.profiles[0].settings.cps, 10.0);
        assert_eq!(
            loaded.active_profile,
            ActiveProfile::User("Точный".to_string())
        );
    }

    #[test]
    fn profiles_round_trip_through_the_config() {
        let config = sample_config();
        let text = serialize(&config).unwrap();
        let loaded = parse_config(&text).unwrap().config;

        assert_eq!(loaded.profiles.len(), 2);
        assert_eq!(loaded.profiles[0].name, "Gaming");
        assert!(
            loaded.profiles[0]
                .settings
                .equivalent(&Settings::new(100.0, Button::Left, 5.0, 2.0).unwrap())
        );
        assert_eq!(
            loaded.active_profile,
            ActiveProfile::User("Работа".to_string())
        );
    }

    #[test]
    fn invalid_and_duplicate_profiles_are_skipped() {
        let text = "cps = 100\nbutton = \"right\"\nhold_ms = 8\njitter_pct = 0\n\
                    active_profile = \"preset:fast\"\n\
                    [[profiles]]\nname = \"Gaming\"\ncps = 10.0\nbutton = \"left\"\nhold_ms = 40.0\njitter_pct = 0.0\n\
                    [[profiles]]\nname = \"gaming\"\ncps = 20.0\nbutton = \"left\"\nhold_ms = 40.0\njitter_pct = 0.0\n\
                    [[profiles]]\nname = \"Bad\"\ncps = 0.0\nbutton = \"left\"\nhold_ms = 40.0\njitter_pct = 0.0\n";
        let loaded = parse_config(text).unwrap();
        assert!(loaded.warning.unwrap().contains("skipped"));
        let loaded = loaded.config;
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].name, "Gaming");
        assert_eq!(
            loaded.active_profile,
            ActiveProfile::Preset(Preset::Default)
        );
    }

    #[test]
    fn theme_aliases_round_trip() {
        assert_eq!(Theme::parse("Тёмная"), Some(Theme::Graphite));
        assert_eq!(Theme::parse("LIGHT"), Some(Theme::Paper));
        assert_eq!(Theme::parse("dark"), Some(Theme::Graphite));
        assert_eq!(Theme::parse("Роза"), Some(Theme::Rose));
        assert_eq!(Theme::parse("ЛАВАНДА"), Some(Theme::Lavender));
        assert_eq!(Theme::parse("норд"), Some(Theme::Nord));
        assert_eq!(Theme::parse("Glacier"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("ледник"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("MINT"), Some(Theme::Mint));
        assert_eq!(Theme::parse("угли"), Some(Theme::Ember));
        assert_eq!(Theme::parse("Plum"), Some(Theme::Plum));
        assert_eq!(Theme::parse("вино"), Some(Theme::Wine));
        assert_eq!(Theme::parse("liquid-glass"), Some(Theme::LiquidGlass));
        assert_eq!(Theme::parse("Стекло"), Some(Theme::LiquidGlass));

        // Removed themes keep working as aliases for their replacement.
        assert_eq!(Theme::parse("midnight"), Some(Theme::Ocean));
        assert_eq!(Theme::parse("coffee"), Some(Theme::Sand));
        assert_eq!(Theme::parse("абрикос"), Some(Theme::Sand));
        assert_eq!(Theme::parse("матча"), Some(Theme::Forest));
        assert_eq!(Theme::parse("neon"), Some(Theme::Ocean));
        assert_eq!(Theme::parse("НЕОН"), Some(Theme::Ocean));
        assert_eq!(Theme::parse("halloween"), Some(Theme::Ember));
        assert_eq!(Theme::parse("хэллоуин"), Some(Theme::Ember));
        assert_eq!(Theme::parse("new-year"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("новый год"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("terminal-green"), Some(Theme::Forest));
        assert_eq!(Theme::parse("терминал"), Some(Theme::Forest));
        assert_eq!(Theme::parse("sakura"), Some(Theme::Rose));
        assert_eq!(Theme::parse("Весна"), Some(Theme::Rose));
        assert_eq!(Theme::parse("beach"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("пляж"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("fall"), Some(Theme::Sand));
        assert_eq!(Theme::parse("осень"), Some(Theme::Sand));
        assert_eq!(Theme::parse("love"), Some(Theme::Rose));
        assert_eq!(Theme::parse("день святого валентина"), Some(Theme::Rose));
        assert_eq!(Theme::parse("space"), Some(Theme::Plum));
        assert_eq!(Theme::parse("космос"), Some(Theme::Plum));
        assert_eq!(Theme::parse("northern lights"), Some(Theme::Ocean));
        assert_eq!(Theme::parse("северное сияние"), Some(Theme::Ocean));

        assert_eq!(Theme::ALL.len(), 15);
        for theme in Theme::ALL {
            assert_eq!(Theme::parse(theme.as_str()), Some(theme));
            assert_eq!(Theme::from_index(theme.index()), theme);
        }
    }

    #[test]
    fn custom_themes_round_trip() {
        let mut config = sample_config();
        config.theme = ThemeChoice::Custom(7);
        config.custom_themes = vec![
            CustomTheme {
                id: 7,
                name: "Night".to_string(),
                base: Theme::Ocean,
                accent: [10, 20, 30],
                glass: true,
                transparency: 15,
                background: ThemeBackground::Color([1, 2, 3]),
                fit: BackgroundFit::Contain,
                dim: 42,
            },
            CustomTheme {
                id: 9,
                name: "Photo".to_string(),
                base: Theme::Paper,
                accent: [200, 100, 50],
                glass: false,
                transparency: 0,
                background: ThemeBackground::Image(PathBuf::from("/tmp/wall.png")),
                fit: BackgroundFit::Cover,
                dim: 20,
            },
        ];

        let text = serialize(&config).unwrap();
        assert!(text.contains("theme = \"custom:7\""));
        let loaded = parse_config(&text).unwrap().config;
        assert_eq!(loaded.theme, ThemeChoice::Custom(7));
        assert_eq!(loaded.custom_themes.len(), 2);
        assert_eq!(loaded.custom_themes[0].name, "Night");
        assert_eq!(loaded.custom_themes[0].base, Theme::Ocean);
        assert_eq!(loaded.custom_themes[0].accent, [10, 20, 30]);
        assert!(loaded.custom_themes[0].glass);
        assert_eq!(loaded.custom_themes[0].transparency, 15);
        assert_eq!(
            loaded.custom_themes[0].background,
            ThemeBackground::Color([1, 2, 3])
        );
        assert_eq!(loaded.custom_themes[0].fit, BackgroundFit::Contain);
        assert_eq!(loaded.custom_themes[0].dim, 42);
        assert_eq!(
            loaded.custom_themes[1].background,
            ThemeBackground::Image(PathBuf::from("/tmp/wall.png"))
        );
    }

    #[test]
    fn legacy_custom_themes_default_to_opaque_and_clamp_transparency() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    theme = \"custom:7\"\n\
                    [[themes]]\nid = 7\nname = \"Old\"\nbase = \"paper\"\nglass = true\n\
                    [[themes]]\nid = 8\nname = \"Clear\"\nbase = \"paper\"\nglass = true\ntransparency = 99\n";
        let loaded = parse_config(text).unwrap().config;
        assert_eq!(loaded.custom_themes[0].transparency, 0);
        assert_eq!(loaded.custom_themes[1].transparency, MAX_THEME_TRANSPARENCY);
    }

    #[test]
    fn high_contrast_keeps_the_selected_theme() {
        let mut config = sample_config();
        config.theme = ThemeChoice::Custom(7);
        config.high_contrast = true;
        config.custom_themes = vec![CustomTheme {
            id: 7,
            name: "Night".to_string(),
            base: Theme::Ocean,
            accent: [10, 20, 30],
            glass: true,
            transparency: 0,
            background: ThemeBackground::Color([1, 2, 3]),
            fit: BackgroundFit::Cover,
            dim: 0,
        }];

        let text = serialize(&config).unwrap();
        let loaded = parse_config(&text).unwrap().config;
        assert!(loaded.high_contrast);
        assert_eq!(loaded.theme, ThemeChoice::Custom(7));
        assert_eq!(loaded.custom_themes.len(), 1);
        assert!(loaded.custom_themes[0].glass);
        assert_eq!(
            loaded.custom_themes[0].background,
            ThemeBackground::Color([1, 2, 3])
        );
    }

    #[test]
    fn missing_custom_theme_falls_back_to_paper() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    theme = \"custom:99\"\n";
        let loaded = parse_config(text).unwrap();
        assert_eq!(loaded.config.theme, ThemeChoice::Builtin(Theme::Paper));
        assert!(loaded.warning.unwrap().contains("Unknown theme"));
    }

    #[test]
    fn invalid_custom_themes_are_skipped() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n\
                    theme = \"custom:1\"\n\
                    [[themes]]\nid = 1\nname = \"  \"\nbase = \"paper\"\n\
                    [[themes]]\nid = 2\nname = \"Good\"\nbase = \"ocean\"\n\
                    [[themes]]\nid = 2\nname = \"Duplicate\"\nbase = \"paper\"\n";
        let loaded = parse_config(text).unwrap();
        assert_eq!(loaded.config.custom_themes.len(), 1);
        assert_eq!(loaded.config.custom_themes[0].name, "Good");
        assert_eq!(loaded.config.theme, ThemeChoice::Builtin(Theme::Paper));
        assert!(loaded.warning.unwrap().contains("skipped"));
    }

    #[test]
    fn cli_profiles_match_names_case_insensitively() {
        let profiles = vec![Profile {
            name: "Gaming".to_string(),
            settings: Settings::new(120.0, Button::Right, 20.0, 5.0).unwrap(),
        }];
        let matched = find_cli_profile(&profiles, "  gaming  ").unwrap();
        assert_eq!(matched.cps, 120.0);
        assert_eq!(matched.button, Button::Right);
        assert!(find_cli_profile(&profiles, "missing").is_err());

        let preset = cli_profile_settings("DEFAULT").unwrap();
        assert_eq!(preset.cps, Settings::default().cps);
        assert!(cli_profile_settings("preset:nope").is_err());
    }

    #[test]
    fn portable_config_directory_override_wins() {
        let base = PathBuf::from("/tmp/base");
        let custom = PathBuf::from("/tmp/portable");
        assert_eq!(
            app_config_directory_from(Some(custom.clone()), Some(base.clone())),
            Some(custom)
        );
        assert_eq!(
            app_config_directory_from(None, Some(base)),
            Some(PathBuf::from("/tmp/base/v-autoclicker"))
        );
        assert_eq!(app_config_directory_from(None, None), None);
    }

    #[test]
    fn backup_and_restore_round_trip_config_and_backgrounds() {
        let root = std::env::temp_dir().join(format!(
            "v-autoclicker-config-backup-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        let source = root.join("source");
        let backup = root.join("backup");
        let restored = root.join("restored");
        fs::create_dir_all(source.join("backgrounds")).unwrap();
        fs::create_dir_all(&restored).unwrap();

        let config = sample_config();
        let text = serialize(&config).unwrap();
        let source_config = source.join("gui.toml");
        fs::write(&source_config, &text).unwrap();
        fs::write(source.join("backgrounds").join("night.png"), b"image").unwrap();

        let summary = backup_paths(&source_config, &source.join("backgrounds"), &backup).unwrap();
        assert_eq!(summary.config, backup.join("gui.toml"));
        assert_eq!(summary.backgrounds, 1);
        assert_eq!(
            fs::read(backup.join("backgrounds").join("night.png")).unwrap(),
            b"image"
        );

        // Restoring through the active paths is covered by the same helper
        // with explicit destinations, so the test never touches the real
        // user configuration folder.
        let target_config = restored.join("gui.toml");
        let target_backgrounds = restored.join("backgrounds");
        let restored_summary = restore_paths(&backup, &target_config, &target_backgrounds).unwrap();
        assert_eq!(restored_summary.backgrounds, 1);
        assert_eq!(fs::read_to_string(&target_config).unwrap(), text);
        assert_eq!(
            fs::read(target_backgrounds.join("night.png")).unwrap(),
            b"image"
        );

        // A broken backup must not replace the target.
        fs::write(backup.join("gui.toml"), "not toml").unwrap();
        assert!(restore_paths(&backup, &target_config, &target_backgrounds).is_err());
        assert_eq!(fs::read_to_string(&target_config).unwrap(), text);

        // Copying onto the active folder itself is rejected.
        assert!(backup_paths(&source_config, &source.join("backgrounds"), &source).is_err());

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn every_theme_has_an_explicit_wallpaper() {
        let mut decorated = 0;
        for theme in Theme::ALL {
            if theme.wallpaper() != Wallpaper::None {
                decorated += 1;
            }
        }
        assert_eq!(decorated, 1);
        assert_eq!(Theme::LiquidGlass.wallpaper(), Wallpaper::Glass);
        assert_eq!(Theme::Paper.wallpaper(), Wallpaper::None);
    }
}
