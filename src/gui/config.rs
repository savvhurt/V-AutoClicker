use std::env;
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
    MAX_RANDOM_INTERVAL_MS, MIN_RANDOM_INTERVAL_MS, Point, Settings,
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
    Midnight,
    Nord,
    Coffee,
    Matcha,
    Glacier,
    Apricot,
    Mint,
    Ember,
    Plum,
    Wine,
    LiquidGlass,
    Halloween,
    Winter,
    Neon,
    TerminalGreen,
    Spring,
    Summer,
    Autumn,
    Valentine,
    Galaxy,
    Aurora,
}

impl Theme {
    pub const ALL: [Self; 29] = [
        Self::Paper,
        Self::Graphite,
        Self::Sand,
        Self::Ocean,
        Self::Forest,
        Self::Contrast,
        Self::Rose,
        Self::Lavender,
        Self::Midnight,
        Self::Nord,
        Self::Coffee,
        Self::Matcha,
        Self::Glacier,
        Self::Apricot,
        Self::Mint,
        Self::Ember,
        Self::Plum,
        Self::Wine,
        Self::LiquidGlass,
        Self::Halloween,
        Self::Winter,
        Self::Neon,
        Self::TerminalGreen,
        Self::Spring,
        Self::Summer,
        Self::Autumn,
        Self::Valentine,
        Self::Galaxy,
        Self::Aurora,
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
            Self::Midnight => "midnight",
            Self::Nord => "nord",
            Self::Coffee => "coffee",
            Self::Matcha => "matcha",
            Self::Glacier => "glacier",
            Self::Apricot => "apricot",
            Self::Mint => "mint",
            Self::Ember => "ember",
            Self::Plum => "plum",
            Self::Wine => "wine",
            Self::LiquidGlass => "liquidglass",
            Self::Halloween => "halloween",
            Self::Winter => "winter",
            Self::Neon => "neon",
            Self::TerminalGreen => "terminal",
            Self::Spring => "spring",
            Self::Summer => "summer",
            Self::Autumn => "autumn",
            Self::Valentine => "valentine",
            Self::Galaxy => "galaxy",
            Self::Aurora => "aurora",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "paper" | "light" | "светлая" | "бумага" => Some(Self::Paper),
            "graphite" | "dark" | "тёмная" | "темная" | "графит" => {
                Some(Self::Graphite)
            }
            "sand" | "песок" => Some(Self::Sand),
            "ocean" | "океан" => Some(Self::Ocean),
            "forest" | "лес" => Some(Self::Forest),
            "contrast" | "контраст" => Some(Self::Contrast),
            "rose" | "роза" => Some(Self::Rose),
            "lavender" | "лаванда" => Some(Self::Lavender),
            "midnight" | "полночь" => Some(Self::Midnight),
            "nord" | "норд" => Some(Self::Nord),
            "coffee" | "кофе" => Some(Self::Coffee),
            "matcha" | "матча" => Some(Self::Matcha),
            "glacier" | "ледник" => Some(Self::Glacier),
            "apricot" | "абрикос" => Some(Self::Apricot),
            "mint" | "мята" => Some(Self::Mint),
            "ember" | "угли" => Some(Self::Ember),
            "plum" | "слива" => Some(Self::Plum),
            "wine" | "вино" => Some(Self::Wine),
            "liquidglass"
            | "liquid-glass"
            | "liquid_glass"
            | "liquid"
            | "glass"
            | "стекло"
            | "жидкое стекло" => Some(Self::LiquidGlass),
            "halloween" | "хэллоуин" | "хеллоуин" => Some(Self::Halloween),
            "winter"
            | "newyear"
            | "new-year"
            | "new_year"
            | "new year"
            | "зима"
            | "новый год"
            | "новогодняя" => Some(Self::Winter),
            "neon" | "неон" => Some(Self::Neon),
            "terminal"
            | "terminalgreen"
            | "terminal-green"
            | "terminal_green"
            | "terminal green"
            | "терминал"
            | "зелёный терминал"
            | "зеленый терминал" => Some(Self::TerminalGreen),
            "spring" | "sakura" | "blossom" | "весна" | "сакура" | "цветение" => {
                Some(Self::Spring)
            }
            "summer" | "beach" | "лето" | "пляж" | "море" => Some(Self::Summer),
            "autumn" | "fall" | "leaves" | "осень" | "листья" => Some(Self::Autumn),
            "valentine"
            | "valentines"
            | "valentine's day"
            | "valentines day"
            | "love"
            | "валентин"
            | "день святого валентина"
            | "любовь" => Some(Self::Valentine),
            "galaxy" | "space" | "cosmos" | "галактика" | "космос" => {
                Some(Self::Galaxy)
            }
            "aurora"
            | "northern lights"
            | "aurora borealis"
            | "аврора"
            | "северное сияние"
            | "сияние" => Some(Self::Aurora),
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
            Self::Midnight => Key::ThemeMidnight,
            Self::Nord => Key::ThemeNord,
            Self::Coffee => Key::ThemeCoffee,
            Self::Matcha => Key::ThemeMatcha,
            Self::Glacier => Key::ThemeGlacier,
            Self::Apricot => Key::ThemeApricot,
            Self::Mint => Key::ThemeMint,
            Self::Ember => Key::ThemeEmber,
            Self::Plum => Key::ThemePlum,
            Self::Wine => Key::ThemeWine,
            Self::LiquidGlass => Key::ThemeLiquidGlass,
            Self::Halloween => Key::ThemeHalloween,
            Self::Winter => Key::ThemeWinter,
            Self::Neon => Key::ThemeNeon,
            Self::TerminalGreen => Key::ThemeTerminalGreen,
            Self::Spring => Key::ThemeSpring,
            Self::Summer => Key::ThemeSummer,
            Self::Autumn => Key::ThemeAutumn,
            Self::Valentine => Key::ThemeValentine,
            Self::Galaxy => Key::ThemeGalaxy,
            Self::Aurora => Key::ThemeAurora,
        }
    }
}

/// The decorative background a theme draws. Keeping this mapping in one place
/// means a new theme cannot silently end up with the wrong backdrop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wallpaper {
    None,
    Glass,
    Halloween,
    Winter,
    Neon,
    Terminal,
    Spring,
    Summer,
    Autumn,
    Valentine,
    Galaxy,
    Aurora,
}

impl Theme {
    pub fn wallpaper(self) -> Wallpaper {
        match self {
            Self::LiquidGlass => Wallpaper::Glass,
            Self::Halloween => Wallpaper::Halloween,
            Self::Winter => Wallpaper::Winter,
            Self::Neon => Wallpaper::Neon,
            Self::TerminalGreen => Wallpaper::Terminal,
            Self::Spring => Wallpaper::Spring,
            Self::Summer => Wallpaper::Summer,
            Self::Autumn => Wallpaper::Autumn,
            Self::Valentine => Wallpaper::Valentine,
            Self::Galaxy => Wallpaper::Galaxy,
            Self::Aurora => Wallpaper::Aurora,
            Self::Paper
            | Self::Graphite
            | Self::Sand
            | Self::Ocean
            | Self::Forest
            | Self::Contrast
            | Self::Rose
            | Self::Lavender
            | Self::Midnight
            | Self::Nord
            | Self::Coffee
            | Self::Matcha
            | Self::Glacier
            | Self::Apricot
            | Self::Mint
            | Self::Ember
            | Self::Plum
            | Self::Wine => Wallpaper::None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub settings: Settings,
    pub hotkey: String,
    pub hold_hotkey: String,
    pub theme: Theme,
    pub language: Language,
    pub simple_mode: bool,
    pub always_on_top: bool,
    pub minimize_to_tray: bool,
    pub check_updates: bool,
    pub profiles: Vec<Profile>,
    pub active_profile: ActiveProfile,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            settings: Settings::default(),
            hotkey: default_hotkey(),
            hold_hotkey: String::new(),
            theme: Theme::Paper,
            language: Language::Auto,
            simple_mode: false,
            always_on_top: false,
            minimize_to_tray: false,
            check_updates: true,
            profiles: Vec::new(),
            active_profile: ActiveProfile::Preset(Preset::Default),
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
}

impl PersistedClickSettings {
    pub(super) fn new(settings: &Settings) -> Self {
        Self {
            cps: settings.cps,
            button: settings.button.to_string(),
            hold_ms: settings.hold_ms(),
            jitter_pct: settings.jitter_pct,
            limit: settings.limit,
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
    #[serde(default = "default_language")]
    language: String,
    #[serde(default)]
    simple_mode: bool,
    #[serde(default)]
    always_on_top: bool,
    #[serde(default)]
    minimize_to_tray: bool,
    #[serde(default = "default_check_updates")]
    check_updates: bool,
    #[serde(default)]
    active_profile: String,
    #[serde(default)]
    profiles: Vec<PersistedProfile>,
}

impl PersistedSettings {
    fn new(config: &Config) -> Self {
        Self {
            click: PersistedClickSettings::new(&config.settings),
            hotkey: config.hotkey.clone(),
            hold_hotkey: config.hold_hotkey.clone(),
            theme: config.theme.as_str().to_string(),
            language: config.language.as_str().to_string(),
            simple_mode: config.simple_mode,
            always_on_top: config.always_on_top,
            minimize_to_tray: config.minimize_to_tray,
            check_updates: config.check_updates,
            active_profile: config.active_profile.encode(),
            profiles: config.profiles.iter().map(PersistedProfile::new).collect(),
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

fn default_hotkey() -> String {
    DEFAULT_HOTKEY.to_string()
}

fn default_theme() -> String {
    Theme::Paper.as_str().to_string()
}

fn default_multi_click() -> u8 {
    1
}

fn default_point_interval() -> u32 {
    DEFAULT_POINT_INTERVAL_MS
}

fn default_random_interval() -> u32 {
    DEFAULT_RANDOM_INTERVAL_MS
}

fn default_language() -> String {
    Language::Auto.as_str().to_string()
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

    let theme = match Theme::parse(&persisted.theme) {
        Some(theme) => theme,
        None => {
            warnings.push(format!("Unknown theme `{}`. Using paper.", persisted.theme));
            Theme::Paper
        }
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

    let config = Config {
        settings,
        hotkey,
        hold_hotkey,
        theme,
        language,
        simple_mode: persisted.simple_mode,
        always_on_top: persisted.always_on_top,
        minimize_to_tray: persisted.minimize_to_tray,
        check_updates: persisted.check_updates,
        profiles,
        active_profile,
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
    .with_delay_ms(persisted.delay_ms)?
    .with_multi_click(persisted.multi_click)?
    .with_mode(mode)
    .with_target(persisted.target.map(Point::from))?
    .with_points(&points)?
    .with_point_interval_ms(interval)
    .and_then(|settings| settings.with_random_interval_ms(random_interval))
}

pub fn config_path() -> Result<PathBuf> {
    let directory = config_directory()
        .ok_or_else(|| anyhow::anyhow!("the user configuration directory is not set"))?;
    Ok(directory.join("v-autoclicker").join("gui.toml"))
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

#[cfg(unix)]
fn config_directory() -> Option<PathBuf> {
    if let Some(directory) = non_empty_env("XDG_CONFIG_HOME") {
        return Some(PathBuf::from(directory));
    }

    non_empty_env("HOME").map(|home| PathBuf::from(home).join(".config"))
}

#[cfg(windows)]
fn config_directory() -> Option<PathBuf> {
    non_empty_env("APPDATA").map(PathBuf::from)
}

fn non_empty_env(name: &str) -> Option<std::ffi::OsString> {
    env::var_os(name).filter(|value| !value.is_empty())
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
                .with_delay_ms(250.0)
                .unwrap()
                .with_multi_click(2)
                .unwrap()
                .with_mode(ClickMode::Sequence)
                .with_points(&[Point::new(10, -20), Point::new(30, 40)])
                .unwrap()
                .with_point_interval_ms(175)
                .unwrap(),
            hotkey: "f8".to_string(),
            hold_hotkey: "alt+space".to_string(),
            theme: Theme::Graphite,
            language: Language::De,
            simple_mode: true,
            always_on_top: true,
            minimize_to_tray: true,
            check_updates: false,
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
        }
    }

    #[test]
    fn settings_round_trip_through_toml() {
        let config = sample_config();
        let text = serialize(&config).unwrap();
        let parsed: PersistedSettings = toml::from_str(&text).unwrap();

        assert_eq!(parsed.hotkey, "f8");
        assert_eq!(parsed.hold_hotkey, "alt+space");
        assert_eq!(parsed.theme, "graphite");
        assert_eq!(parsed.language, "de");
        assert_eq!(parsed.click.multi_click, 2);
        assert_eq!(parsed.click.mode, "sequence");
        assert_eq!(parsed.click.points.len(), 2);
        assert_eq!(parsed.click.point_interval_ms, 175);
        assert_eq!(parsed.click.random_interval_ms, DEFAULT_RANDOM_INTERVAL_MS);
        assert!(parsed.simple_mode);
        assert!(parsed.always_on_top);
        assert!(parsed.minimize_to_tray);
        assert!(!parsed.check_updates);
        assert_eq!(parsed.profiles.len(), 2);
        assert_eq!(parsed.active_profile, "user:Работа");
        assert!(text.contains("[[profiles]]"));
        assert!(!text.contains("ui_scale"));

        let settings = parse(&text).unwrap();
        assert_eq!(settings.limit, 500);
        assert!((settings.delay_ms() - 250.0).abs() < 1e-9);
        assert_eq!(settings.multi_click, 2);
        assert_eq!(settings.mode, ClickMode::Sequence);
        assert_eq!(settings.point_count(), 2);
        assert_eq!(settings.point_at(0), Some(Point::new(10, -20)));
        assert!((settings.point_interval_ms() - 175.0).abs() < 1e-9);
    }

    #[test]
    fn missing_new_fields_use_defaults() {
        let text = "cps = 50\nbutton = \"left\"\nhold_ms = 10\njitter_pct = 0\n";
        let settings = parse(text).unwrap();
        assert_eq!(settings.limit, 0);
        assert_eq!(settings.delay_ms(), 0.0);
        assert_eq!(settings.multi_click, 1);
        assert_eq!(settings.mode, ClickMode::Cursor);
        assert_eq!(settings.target, None);
        assert_eq!(settings.point_count(), 0);
        assert!((settings.random_interval_ms() - DEFAULT_RANDOM_INTERVAL_MS as f64).abs() < 1e-9);

        let persisted: PersistedSettings = toml::from_str(text).unwrap();
        assert!(!persisted.simple_mode);
        assert!(!persisted.always_on_top);
        assert!(persisted.check_updates);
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
        assert_eq!(Theme::parse("Midnight"), Some(Theme::Midnight));
        assert_eq!(Theme::parse("норд"), Some(Theme::Nord));
        assert_eq!(Theme::parse("Coffee"), Some(Theme::Coffee));
        assert_eq!(Theme::parse("матча"), Some(Theme::Matcha));
        assert_eq!(Theme::parse("Glacier"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("ледник"), Some(Theme::Glacier));
        assert_eq!(Theme::parse("абрикос"), Some(Theme::Apricot));
        assert_eq!(Theme::parse("MINT"), Some(Theme::Mint));
        assert_eq!(Theme::parse("угли"), Some(Theme::Ember));
        assert_eq!(Theme::parse("Plum"), Some(Theme::Plum));
        assert_eq!(Theme::parse("вино"), Some(Theme::Wine));
        assert_eq!(Theme::parse("liquid-glass"), Some(Theme::LiquidGlass));
        assert_eq!(Theme::parse("Стекло"), Some(Theme::LiquidGlass));
        assert_eq!(Theme::parse("neon"), Some(Theme::Neon));
        assert_eq!(Theme::parse("НЕОН"), Some(Theme::Neon));
        assert_eq!(Theme::parse("halloween"), Some(Theme::Halloween));
        assert_eq!(Theme::parse("хэллоуин"), Some(Theme::Halloween));
        assert_eq!(Theme::parse("new-year"), Some(Theme::Winter));
        assert_eq!(Theme::parse("новый год"), Some(Theme::Winter));
        assert_eq!(Theme::parse("terminal-green"), Some(Theme::TerminalGreen));
        assert_eq!(Theme::parse("терминал"), Some(Theme::TerminalGreen));
        assert_eq!(Theme::parse("sakura"), Some(Theme::Spring));
        assert_eq!(Theme::parse("Весна"), Some(Theme::Spring));
        assert_eq!(Theme::parse("beach"), Some(Theme::Summer));
        assert_eq!(Theme::parse("пляж"), Some(Theme::Summer));
        assert_eq!(Theme::parse("fall"), Some(Theme::Autumn));
        assert_eq!(Theme::parse("осень"), Some(Theme::Autumn));
        assert_eq!(Theme::parse("love"), Some(Theme::Valentine));
        assert_eq!(
            Theme::parse("день святого валентина"),
            Some(Theme::Valentine)
        );
        assert_eq!(Theme::parse("space"), Some(Theme::Galaxy));
        assert_eq!(Theme::parse("космос"), Some(Theme::Galaxy));
        assert_eq!(Theme::parse("northern lights"), Some(Theme::Aurora));
        assert_eq!(Theme::parse("северное сияние"), Some(Theme::Aurora));

        assert_eq!(Theme::ALL.len(), 29);
        for theme in Theme::ALL {
            assert_eq!(Theme::parse(theme.as_str()), Some(theme));
            assert_eq!(Theme::from_index(theme.index()), theme);
        }
    }

    #[test]
    fn every_theme_has_an_explicit_wallpaper() {
        let mut decorated = 0;
        for theme in Theme::ALL {
            if theme.wallpaper() != Wallpaper::None {
                decorated += 1;
            }
        }
        assert_eq!(decorated, 11);
        assert_eq!(Theme::LiquidGlass.wallpaper(), Wallpaper::Glass);
        assert_eq!(Theme::TerminalGreen.wallpaper(), Wallpaper::Terminal);
        assert_eq!(Theme::Paper.wallpaper(), Wallpaper::None);
    }
}
