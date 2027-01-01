use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::{Duration, Instant};

use egui::{self, Align, Color32, Frame, Layout, Margin, RichText, Sense, Ui, Vec2};
use egui_software_backend::{SoftwareBackend, SoftwareBackendAppConfiguration};

use super::config::{
    self, BackgroundFit, CustomTheme, DEFAULT_THEME_BACKGROUND_COLOR, MAX_CUSTOM_THEMES,
    MAX_THEME_NAME_CHARS, MAX_THEME_TRANSPARENCY, Theme, ThemeBackground, ThemeChoice,
    format_hex_color,
};
use super::profiles::{self, ActiveProfile, Preset, Profile};
use super::worker::{Command, Event, Worker};
use super::{diagnostics, theme, theme_io, widgets};

use crate::chat::{
    self, Action as ChatAction, Change as ChatChange, ChatBot, Intent as ChatIntent,
};
use crate::i18n::{self, Key, Lang, Language};
use crate::state::{
    Button, ClickMode, KeyCombo, MAX_DELAY_MS, MAX_DURATION_SECS, MAX_LIMIT, MAX_POINT_INTERVAL_MS,
    MAX_POINTS, MAX_RANDOM_INTERVAL_MS, MAX_SPREAD_PX, MIN_RANDOM_INTERVAL_MS, Point, Settings,
    Status, StopReason, format_decimal,
};
use crate::update::{self, Release};

const APPLY_DEBOUNCE: Duration = Duration::from_millis(250);
/// How long the Quick target `Paste` button waits for the clipboard event.
/// Without an expiry, an unrelated paste minutes later would be consumed as
/// target coordinates instead of reaching the focused text field.
const QUICK_PASTE_TIMEOUT: Duration = Duration::from_secs(5);
const SYNC_GRACE: Duration = Duration::from_millis(800);
const TOGGLE_TIMEOUT: Duration = Duration::from_secs(3);
const STATUS_STALE_AFTER: Duration = Duration::from_secs(3);
const WORKER_RESTART_COOLDOWN: Duration = Duration::from_secs(10);
const START_GUARD: Duration = Duration::from_millis(1500);
const SIMPLE_CONTENT_WIDTH: f32 = 404.0;
const SIMPLE_WINDOW_SIZE: [f32; 2] = [400.0, 225.0];
const SIMPLE_MIN_WINDOW_SIZE: [f32; 2] = [380.0, 218.0];
const UNIFIED_WINDOW_SIZE: [f32; 2] = [900.0, 580.0];
const UNIFIED_MIN_WINDOW_SIZE: [f32; 2] = [800.0, 500.0];
/// Height of the in-app title bar, in egui points. Window sizing adds this
/// on top of the content size.
const CUSTOM_TITLEBAR_HEIGHT: f32 = 36.0;
const UNIFIED_CONTENT_WIDTH: f32 = 1120.0;
/// Cap on the two workbench panes so a tall tiled window does not stretch two
/// mostly empty cards across the whole screen.
const UNIFIED_CONTENT_HEIGHT: f32 = 640.0;
const UNIFIED_COLUMN_GAP: f32 = 12.0;
const UNIFIED_SETTINGS_MODAL_WIDTH: f32 = 980.0;
const SETTINGS_SIDEBAR_WIDTH: f32 = 236.0;
/// Below this modal width the sidebar collapses into chip tabs so the
/// controls keep their usable row width.
const SETTINGS_WIDE_BREAKPOINT: f32 = 700.0;
/// Space kept between the settings dialog and the viewport edges. The dialog
/// frame itself adds 24 px on every side.
const SETTINGS_MODAL_MARGIN: f32 = 8.0;
/// Tallest settings modal, excluding the dialog frame. Larger windows get
/// extra breathing room instead of stretching the panes indefinitely.
const SETTINGS_MODAL_MAX_INNER_HEIGHT: f32 = 900.0;
/// Reserved heights for the footer rows below the settings body. The actual
/// widgets are measured in the layout tests; a little slack keeps the modal
/// inside the viewport when fonts round slightly differently per platform.
const SETTINGS_DAEMON_FOOTER_HEIGHT: f32 = 60.0;
const SETTINGS_VERSION_FOOTER_HEIGHT: f32 = 26.0;
const SETTINGS_MIN_BODY_HEIGHT: f32 = 180.0;
const SETTINGS_MIN_SCROLL_HEIGHT: f32 = 80.0;
/// Width reserved for the title column. It is wide enough for the longest
/// translations at the normal font size, and labels wrap instead of running
/// into the controls when a language needs more room.
const LABEL_WIDTH: f32 = 136.0;
/// egui memory slot holding the per-view label column width. It is set from
/// the widest label a view can show so every row's control starts on the same
/// grid line while the column stays as narrow as the current language allows.
const ROW_LABEL_WIDTH: &str = "row_label_width";
/// Cache of measured row-label widths keyed by language and the label set of
/// a view, so per-frame layout calls are skipped while moving between the two
/// unified columns.
const ROW_LABEL_WIDTHS: &str = "row_label_widths";
/// Keys whose row labels include a unit suffix. Pre-rendering them once per
/// language keeps the per-frame row drawing allocation-free.
const UNIT_ROW_KEYS: [Key; 8] = [
    Key::RowSpeed,
    Key::RowHold,
    Key::RowDelay,
    Key::RowRandomInterval,
    Key::RowInterval,
    Key::RowJitter,
    Key::RowLimit,
    Key::RowDuration,
];
const ROW_HEIGHT: f32 = widgets::ROW_HEIGHT;
const ROW_GAP: f32 = 3.0;
/// Shared width and height for the language and theme selector pills so both
/// rows line up on the same right edge and baseline.
const CHOICE_PILL_WIDTH: f32 = 190.0;
const CHOICE_PILL_HEIGHT: f32 = 28.0;
const MIN_AUTO_SCALE: f32 = 0.75;
const MAX_AUTO_SCALE: f32 = 1.0;
const SCREEN_MARGIN_X: f32 = 48.0;
const SCREEN_MARGIN_Y: f32 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SettingsTab {
    Hotkeys,
    Interface,
    Behavior,
    Updates,
    System,
}

impl SettingsTab {
    const ALL: [Self; 5] = [
        Self::Hotkeys,
        Self::Interface,
        Self::Behavior,
        Self::Updates,
        Self::System,
    ];

    fn label_key(self) -> Key {
        match self {
            Self::Hotkeys => Key::TabHotkeys,
            Self::Interface => Key::SectionInterface,
            Self::Behavior => Key::SectionBehavior,
            Self::Updates => Key::RowUpdates,
            Self::System => Key::TabSystem,
        }
    }

    fn description_key(self) -> Key {
        match self {
            Self::Hotkeys => Key::TabHotkeysDesc,
            Self::Interface => Key::TabInterfaceDesc,
            Self::Behavior => Key::TabBehaviorDesc,
            Self::Updates => Key::TabUpdatesDesc,
            Self::System => Key::TabSystemDesc,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SettingEntry {
    tab: SettingsTab,
    title: Key,
    hint: Key,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum RecordTarget {
    Toggle,
    Hold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum QuickTarget {
    Screen,
    Window,
    Paste,
    Copy,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PipetteTarget {
    Point,
    Sequence(usize),
    NewSequence,
}

struct Pipette {
    target: PipetteTarget,
    receiver: Receiver<std::result::Result<Option<Point>, String>>,
}

/// State of the System tab's update controls. All network work happens on a
/// background thread and reports back through `UpdateEvent`.
enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading { progress: f32 },
    Ready { release: Release, path: PathBuf },
    Installing,
    Failed(String),
}

enum UpdateEvent {
    Checked(std::result::Result<Option<Release>, String>),
    Progress(f32),
    Downloaded(std::result::Result<(Release, PathBuf), (Release, String)>),
}

struct SliderSpec {
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    decimals: usize,
}

struct Confirmation<'a> {
    id: &'a str,
    title: Key,
    question: Key,
    text: Key,
    confirm: Key,
    solid: bool,
}

enum ProfileDialog {
    SaveAs { name: String },
    Rename { original: String, name: String },
    Duplicate { name: String },
    Export { path: String },
    Import { path: String },
}

enum ConfigDialog {
    Backup { path: String },
    Restore { path: String },
}

enum ThemeDialog {
    Import { path: String },
    Export { id: u32, path: String },
}

struct ChatMessage {
    from_user: bool,
    text: String,
    suggestions: Vec<ChatIntent>,
    /// Parsed intent, confidence and changes, shown only when “Why?” is open.
    details: Option<String>,
    show_details: bool,
    /// True for a diagnostic answer, which offers a copy button.
    diagnostics: bool,
}

impl ChatMessage {
    fn assistant(text: String) -> Self {
        Self {
            from_user: false,
            text,
            suggestions: Vec::new(),
            details: None,
            show_details: false,
            diagnostics: false,
        }
    }

    fn assistant_with_details(text: String, details: String) -> Self {
        Self {
            from_user: false,
            text,
            suggestions: Vec::new(),
            details: Some(details),
            show_details: false,
            diagnostics: false,
        }
    }
}

/// A snapshot taken before the assistant changes anything. Keeping the
/// hotkeys, layout, theme and session history here makes one “undo” restore
/// what the user actually sees, not just the four numeric fields.
#[derive(Clone)]
struct ChatSnapshot {
    settings: DraftSettings,
    hotkey: String,
    hold_hotkey: String,
    theme: ThemeChoice,
    random_theme_on_start: bool,
    language: Language,
    simple_mode: bool,
    interface_scale: f32,
    active_profile: ActiveProfile,
    sessions: Vec<config::SessionRecord>,
}

struct ChatUi {
    open: bool,
    input: String,
    /// Previously sent messages, newest last, for Up/Down recall in the field.
    sent: Vec<String>,
    /// Current position while browsing `sent`; `None` edits a fresh message.
    sent_pos: Option<usize>,
    history: Vec<ChatMessage>,
    bot: Option<ChatBot>,
    training: Option<Receiver<Result<ChatBot, String>>>,
    error: Option<String>,
    confirm_start: bool,
    /// A parsed change set awaiting Apply or Cancel.
    pending_plan: Option<Vec<ChatChange>>,
    undo: Vec<ChatSnapshot>,
    context: chat::Context,
}

impl ChatUi {
    /// Stores a sent message so Up/Down can recall it later.
    fn remember_sent(&mut self, text: &str) {
        const MAX_SENT: usize = 20;
        if self.sent.last().map(String::as_str) != Some(text) {
            self.sent.push(text.to_string());
            if self.sent.len() > MAX_SENT {
                self.sent.remove(0);
            }
        }
        self.sent_pos = None;
    }

    fn recall_previous(&mut self) {
        if self.sent.is_empty() {
            return;
        }
        let next = match self.sent_pos {
            Some(0) => 0,
            Some(index) => index - 1,
            None => self.sent.len() - 1,
        };
        self.sent_pos = Some(next);
        self.input = self.sent[next].clone();
    }

    fn recall_next(&mut self) {
        let Some(index) = self.sent_pos else {
            return;
        };
        if index + 1 < self.sent.len() {
            self.sent_pos = Some(index + 1);
            self.input = self.sent[index + 1].clone();
        } else {
            self.sent_pos = None;
            self.input.clear();
        }
    }
}

impl ChatUi {
    fn new() -> Self {
        Self {
            open: false,
            input: String::new(),
            sent: Vec::new(),
            sent_pos: None,
            history: Vec::new(),
            bot: None,
            training: None,
            error: None,
            confirm_start: false,
            pending_plan: None,
            undo: Vec::new(),
            context: chat::Context::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct DraftSettings {
    cps: f64,
    button: Button,
    hold_ms: f64,
    jitter_pct: f64,
    limit: u64,
    duration_secs: u64,
    delay_ms: f64,
    multi_click: u8,
    mode: ClickMode,
    target: Option<Point>,
    points: [Option<Point>; MAX_POINTS],
    point_interval_ms: f64,
    random_interval_ms: f64,
    spread_px: f64,
    key: KeyCombo,
}

impl From<Settings> for DraftSettings {
    fn from(settings: Settings) -> Self {
        // The GUI only shows and edits whole numbers. Older configs may still
        // hold fractional values, so round them as they enter the draft while
        // keeping the file format (and therefore existing configs) readable.
        Self {
            cps: settings.cps.round().clamp(1.0, 1000.0),
            button: settings.button,
            hold_ms: settings.hold_ms().round().clamp(1.0, 5000.0),
            jitter_pct: settings.jitter_pct.round().clamp(0.0, 100.0),
            limit: settings.limit,
            duration_secs: settings.duration_secs(),
            delay_ms: settings.delay_ms().round().clamp(0.0, MAX_DELAY_MS),
            multi_click: settings.multi_click,
            mode: settings.mode,
            target: settings.target,
            points: settings.points,
            point_interval_ms: settings.point_interval_ms().round(),
            random_interval_ms: settings.random_interval_ms().round(),
            spread_px: f64::from(settings.spread_px),
            key: settings.key,
        }
    }
}

impl DraftSettings {
    fn points_vec(&self) -> Vec<Point> {
        self.points.iter().flatten().copied().collect()
    }

    fn point_count(&self) -> usize {
        self.points.iter().flatten().count()
    }

    fn point_at(&self, index: usize) -> Option<Point> {
        self.points.iter().flatten().nth(index).copied()
    }

    fn set_point(&mut self, index: usize, point: Point) {
        for (current, existing) in self.points.iter_mut().flatten().enumerate() {
            if current == index {
                *existing = point;
                return;
            }
        }
    }

    fn add_point(&mut self, point: Point) -> Option<usize> {
        let slot = self.points.iter_mut().find(|slot| slot.is_none())?;
        *slot = Some(point);
        Some(self.point_count() - 1)
    }

    fn remove_point(&mut self, index: usize) {
        let mut points = self.points_vec();
        if index < points.len() {
            points.remove(index);
        }
        self.points = [None; MAX_POINTS];
        for (slot, point) in self.points.iter_mut().zip(points) {
            *slot = Some(point);
        }
    }

    fn to_settings(self) -> Result<Settings, String> {
        let points = self.points_vec();
        let interval = self
            .point_interval_ms
            .round()
            .clamp(1.0, MAX_POINT_INTERVAL_MS as f64) as u32;
        let random_interval = self
            .random_interval_ms
            .round()
            .clamp(MIN_RANDOM_INTERVAL_MS as f64, MAX_RANDOM_INTERVAL_MS as f64)
            as u32;

        Settings::new(self.cps, self.button, self.hold_ms, self.jitter_pct)
            .and_then(|settings| settings.with_limit(self.limit))
            .and_then(|settings| settings.with_duration_secs(self.duration_secs))
            .and_then(|settings| settings.with_delay_ms(self.delay_ms))
            .and_then(|settings| settings.with_multi_click(self.multi_click))
            .map(|settings| settings.with_mode(self.mode).with_key(self.key))
            .and_then(|settings| settings.with_target(self.target))
            .and_then(|settings| settings.with_points(&points))
            .and_then(|settings| settings.with_point_interval_ms(interval))
            .and_then(|settings| settings.with_random_interval_ms(random_interval))
            .and_then(|settings| {
                settings
                    .with_spread_px(self.spread_px.round().clamp(0.0, MAX_SPREAD_PX as f64) as u32)
            })
            .map_err(|error| format!("{error:#}"))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ThemeBgKind {
    None,
    Color,
    Image,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ThemeFilter {
    #[default]
    All,
    Light,
    Dark,
}

impl ThemeFilter {
    fn matches(self, dark: bool) -> bool {
        match self {
            Self::All => true,
            Self::Light => !dark,
            Self::Dark => dark,
        }
    }
}

#[derive(Clone)]
struct ThemeEditor {
    /// `None` while creating a new theme.
    id: Option<u32>,
    name: String,
    base: Theme,
    accent: Color32,
    glass: bool,
    transparency: u8,
    background: ThemeBgKind,
    color: Color32,
    image: Option<PathBuf>,
    fit: BackgroundFit,
    dim: u8,
    error: Option<String>,
}

impl ThemeEditor {
    fn new(id: Option<u32>, theme: Option<&CustomTheme>, base: Theme) -> Self {
        match theme {
            Some(theme) => {
                let (background, color, image) = match &theme.background {
                    ThemeBackground::None => {
                        (ThemeBgKind::None, Color32::from_rgb(32, 32, 32), None)
                    }
                    ThemeBackground::Color(rgb) => (
                        ThemeBgKind::Color,
                        Color32::from_rgb(rgb[0], rgb[1], rgb[2]),
                        None,
                    ),
                    ThemeBackground::Image(path) => (
                        ThemeBgKind::Image,
                        Color32::from_rgb(32, 32, 32),
                        Some(path.clone()),
                    ),
                };
                Self {
                    id,
                    name: theme.name.clone(),
                    base: theme.base,
                    accent: Color32::from_rgb(theme.accent[0], theme.accent[1], theme.accent[2]),
                    glass: theme.glass,
                    transparency: theme.transparency,
                    background,
                    color,
                    image,
                    fit: theme.fit,
                    dim: theme.dim,
                    error: None,
                }
            }
            None => Self {
                id,
                name: String::new(),
                base,
                accent: theme::preview(base).accent,
                glass: false,
                transparency: theme::default_transparency(base),
                background: ThemeBgKind::None,
                color: Color32::from_rgb(32, 32, 32),
                image: None,
                fit: BackgroundFit::Cover,
                dim: 0,
                error: None,
            },
        }
    }

    fn into_theme(self) -> CustomTheme {
        let background = match self.background {
            ThemeBgKind::None => ThemeBackground::None,
            ThemeBgKind::Color => {
                ThemeBackground::Color([self.color.r(), self.color.g(), self.color.b()])
            }
            ThemeBgKind::Image => match self.image {
                Some(path) => ThemeBackground::Image(path),
                None => ThemeBackground::None,
            },
        };
        CustomTheme {
            id: self.id.unwrap_or(0),
            name: self.name.trim().to_string(),
            base: self.base,
            accent: [self.accent.r(), self.accent.g(), self.accent.b()],
            glass: self.glass,
            transparency: self.transparency,
            background,
            fit: self.fit,
            dim: self.dim,
        }
    }

    fn default_color() -> Color32 {
        let [r, g, b] = DEFAULT_THEME_BACKGROUND_COLOR;
        Color32::from_rgb(r, g, b)
    }

    fn default_accent(&self) -> Color32 {
        theme::preview(self.base).accent
    }

    fn can_reset_accent(&self) -> bool {
        self.accent != self.default_accent()
    }

    fn can_reset_glass(&self) -> bool {
        self.glass
    }

    fn default_transparency(&self) -> u8 {
        theme::default_transparency(self.base)
    }

    fn can_reset_transparency(&self) -> bool {
        self.transparency != self.default_transparency()
    }

    fn can_reset_background(&self) -> bool {
        self.background != ThemeBgKind::None
    }

    fn can_reset_color(&self) -> bool {
        self.color != Self::default_color()
    }

    fn can_reset_fit(&self) -> bool {
        self.fit != BackgroundFit::Cover
    }

    fn can_reset_dim(&self) -> bool {
        self.dim != 0
    }

    fn reset_accent(&mut self) {
        self.accent = self.default_accent();
    }

    fn reset_glass(&mut self) {
        self.glass = false;
    }

    fn reset_transparency(&mut self) {
        self.transparency = self.default_transparency();
    }

    fn reset_background(&mut self) {
        self.background = ThemeBgKind::None;
    }

    fn reset_color(&mut self) {
        self.color = Self::default_color();
    }

    fn reset_fit(&mut self) {
        self.fit = BackgroundFit::Cover;
    }

    fn reset_dim(&mut self) {
        self.dim = 0;
    }
}

struct FilePicker {
    directory: PathBuf,
    selected: Option<PathBuf>,
    error: Option<String>,
}

impl FilePicker {
    fn new(start: PathBuf) -> Self {
        let directory = if start.is_dir() {
            start
        } else {
            start.parent().unwrap_or(Path::new(".")).to_path_buf()
        };
        Self {
            directory,
            selected: None,
            error: None,
        }
    }
}

pub struct GuiApp {
    settings: DraftSettings,
    hotkey: String,
    hold_hotkey: String,
    recording: Option<RecordTarget>,
    theme: ThemeChoice,
    custom_themes: Vec<CustomTheme>,
    random_theme_on_start: bool,
    reduce_motion: bool,
    high_contrast: bool,
    glass_opacity: u8,
    interface_scale: f32,
    theme_filter: ThemeFilter,
    theme_gallery: bool,
    theme_editor: Option<ThemeEditor>,
    theme_delete: Option<(u32, String)>,
    theme_dialog: Option<ThemeDialog>,
    file_picker: Option<FilePicker>,
    theme_thumbs: HashMap<u32, theme::Thumbnail>,
    theme_thumb_failures: HashSet<u32>,
    language: Language,
    lang: Lang,
    row_titles: Vec<Option<String>>,
    applied_scale: Option<f32>,
    simple_mode: bool,
    titlebar_icon: Option<egui::TextureHandle>,
    settings_open: bool,
    settings_tab: SettingsTab,
    settings_search: String,
    always_on_top: bool,
    minimize_to_tray: bool,
    check_updates: bool,
    auto_update: bool,
    chat_experimental: bool,
    chat: ChatUi,
    update: UpdateState,
    update_events: Receiver<UpdateEvent>,
    update_sender: Sender<UpdateEvent>,
    auto_check_pending: bool,
    auto_install_pending: bool,
    auto_check_at: Option<Instant>,
    confirm_update: bool,
    start_hidden: bool,
    #[cfg(windows)]
    elevated: bool,
    tray: Option<super::tray::Tray>,
    tray_snapshot_key: Option<u64>,
    pipette: Option<Pipette>,
    pending_paste_at: Option<Instant>,
    recording_key: bool,
    profiles: Vec<Profile>,
    active_profile: ActiveProfile,
    sessions: Vec<config::SessionRecord>,
    /// True while the daemon reports a live, starting, or paused session, so
    /// the transition back to stopped can be recorded exactly once.
    session_open: bool,
    profile_dialog: Option<ProfileDialog>,
    config_dialog: Option<ConfigDialog>,
    confirm_profile_delete: bool,
    confirm_defaults: bool,
    autostart_enabled: bool,
    online: bool,
    enabled: bool,
    paused: bool,
    actual_cps: f64,
    session_clicks: u64,
    session_elapsed_ms: u64,
    starting: bool,
    delay_left_ms: u64,
    deadline_left_ms: u64,
    stop_reason: Option<StopReason>,
    hold_active: bool,
    daemon_error: Option<String>,
    daemon_hotkey_active: String,
    daemon_hold_hotkey_active: String,
    daemon_hotkey_paused: bool,
    daemon_hotkey_backend: String,
    daemon_hotkey_fallback: String,
    daemon_hotkey_error: Option<String>,
    daemon_settings: Option<Settings>,
    daemon_protocol: u32,
    #[cfg_attr(not(windows), allow(dead_code))]
    legacy_restart_attempted: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    legacy_restart_pending: bool,
    #[cfg_attr(not(windows), allow(dead_code))]
    last_hold_hotkey_sync: Option<Instant>,
    last_hotkey_sync: Option<Instant>,
    last_status_at: Option<Instant>,
    last_worker_restart: Option<Instant>,
    notice: Option<String>,
    offline_reason: Option<String>,
    initialized: bool,
    draft_changed_at: Option<Instant>,
    last_apply_sent: Option<Instant>,
    pending_toggle: Option<(bool, Instant)>,
    start_guard: Option<u64>,
    start_token: Arc<AtomicU64>,
    #[cfg(not(windows))]
    confirm_quit: bool,
    commands: Sender<Command>,
    events: Receiver<Event>,
    worker: Option<thread::JoinHandle<()>>,
    worker_stop: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    saver: config::Saver,
}

/// Unit suffix folded into a row label so numeric fields can stay narrow.
fn row_unit(lang: Lang, key: Key) -> Option<&'static str> {
    match key {
        Key::RowSpeed => Some("CPS"),
        Key::RowHold | Key::RowDelay | Key::RowRandomInterval | Key::RowInterval => {
            Some(i18n::tr(lang, Key::UnitMs))
        }
        Key::RowJitter => Some("%"),
        Key::RowLimit => Some(i18n::tr(lang, Key::UnitPieces)),
        Key::RowDuration => Some(i18n::tr(lang, Key::UnitSeconds)),
        _ => None,
    }
}

fn build_row_titles(lang: Lang) -> Vec<Option<String>> {
    let mut titles = vec![None; Key::ALL.len()];
    for key in UNIT_ROW_KEYS {
        if let Some(unit) = row_unit(lang, key) {
            titles[key as usize] = Some(format!("{} ({unit})", i18n::tr(lang, key)));
        }
    }
    titles
}

/// Set of controls drawn in the top-right corner of the header card. The two
/// layouts differ only in which buttons they show, so width calculation and
/// drawing share this description.
#[derive(Clone, Copy)]
struct HeaderControls {
    gap: f32,
    show_settings: bool,
    show_history: bool,
    show_chat: bool,
    pinned: bool,
    can_pause: bool,
    paused: bool,
}

impl HeaderControls {
    fn width(self) -> f32 {
        let mut width = widgets::LAYOUT_TOGGLE_WIDTH;
        let mut buttons = 1usize;
        if self.show_settings {
            width += widgets::SETTINGS_BUTTON_WIDTH;
            buttons += 1;
        }
        if self.pinned {
            width += widgets::PIN_BUTTON_SIZE;
            buttons += 1;
        }
        if self.show_history {
            width += widgets::ICON_BUTTON_SIZE;
            buttons += 1;
        }
        if self.show_chat {
            width += widgets::ICON_BUTTON_SIZE;
            buttons += 1;
        }
        if self.can_pause {
            width += widgets::ICON_BUTTON_SIZE;
            buttons += 1;
        }
        width + self.gap * (buttons - 1) as f32
    }
}

/// Label of the layout switch shows the layout that is currently active.
fn layout_toggle_label(lang: Lang, simple_mode: bool) -> String {
    let key = if simple_mode {
        Key::ModeSimple
    } else {
        Key::ModeUnified
    };
    i18n::title_case(i18n::tr(lang, key))
}

#[derive(Default)]
struct HeaderActions {
    toggle_settings: bool,
    toggle_layout: bool,
    toggle_pin: bool,
    open_chat: bool,
    pause_resume: bool,
    history: Option<egui::Response>,
}

impl GuiApp {
    fn new(ctx: egui::Context, start_hidden: bool) -> Self {
        let loaded = config::load();
        let config = loaded.config;
        let lang = config.language.resolve();
        let saved_theme = config.theme;
        let initial_theme = if config.random_theme_on_start {
            config::random_theme_choice(saved_theme, &config.custom_themes, random_seed())
        } else {
            saved_theme
        };
        theme::set_high_contrast(config.high_contrast);
        theme::set_reduce_motion(&ctx, config.reduce_motion);
        let _theme_warning = theme::install_choice(&ctx, initial_theme, &config.custom_themes);
        theme::set_glass_opacity(&ctx, config.glass_opacity);
        let titlebar_icon = load_icon().map(|icon| {
            let image = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            ctx.load_texture("titlebar-app-icon", image, egui::TextureOptions::LINEAR)
        });
        let visible = Arc::new(AtomicBool::new(!start_hidden));
        let worker = Worker::spawn(
            ctx.clone(),
            config.hotkey.clone(),
            config.hold_hotkey.clone(),
            config.language,
            visible.clone(),
        )
        .expect("failed to start the V-AutoClicker GUI IPC worker");
        let worker_stop = worker.stop_flag();
        let autostart_enabled = crate::autostart::is_enabled();
        let (update_sender, update_events) = mpsc::channel();
        // A stale `.old-` or `.new-` file from an interrupted update can be
        // removed before the next install starts.
        update::cleanup_stale_files();

        let mut app = Self {
            settings: config.settings.into(),
            hotkey: config.hotkey,
            hold_hotkey: config.hold_hotkey,
            recording: None,
            theme: initial_theme,
            custom_themes: config.custom_themes,
            random_theme_on_start: config.random_theme_on_start,
            reduce_motion: config.reduce_motion,
            high_contrast: config.high_contrast,
            glass_opacity: config.glass_opacity,
            interface_scale: config.interface_scale,
            theme_filter: ThemeFilter::All,
            theme_gallery: false,
            theme_editor: None,
            theme_delete: None,
            theme_dialog: None,
            file_picker: None,
            theme_thumbs: HashMap::new(),
            theme_thumb_failures: HashSet::new(),
            language: config.language,
            lang,
            row_titles: build_row_titles(lang),
            applied_scale: None,
            simple_mode: config.simple_mode,
            titlebar_icon,
            settings_open: false,
            settings_tab: SettingsTab::Hotkeys,
            settings_search: String::new(),
            // Keep the saved preference on unsupported sessions (Wayland) so
            // switching back to X11 or Windows restores it at startup.
            always_on_top: config.always_on_top,
            minimize_to_tray: config.minimize_to_tray,
            check_updates: config.check_updates,
            auto_update: config.auto_update,
            chat_experimental: config.chat_experimental,
            chat: ChatUi::new(),
            update: UpdateState::Idle,
            update_events,
            update_sender,
            auto_check_pending: false,
            auto_install_pending: false,
            auto_check_at: (config.check_updates && update_supported())
                .then(|| Instant::now() + Duration::from_secs(1)),
            confirm_update: false,
            start_hidden,
            #[cfg(windows)]
            elevated: crate::platform::is_elevated(),
            tray: None,
            tray_snapshot_key: None,
            pipette: None,
            pending_paste_at: None,
            recording_key: false,
            profiles: config.profiles,
            active_profile: config.active_profile,
            sessions: config.sessions,
            session_open: false,
            profile_dialog: None,
            config_dialog: None,
            confirm_profile_delete: false,
            confirm_defaults: false,
            autostart_enabled,
            online: false,
            enabled: false,
            paused: false,
            actual_cps: 0.0,
            session_clicks: 0,
            session_elapsed_ms: 0,
            starting: false,
            delay_left_ms: 0,
            deadline_left_ms: 0,
            stop_reason: None,
            hold_active: false,
            daemon_error: None,
            daemon_hotkey_active: String::new(),
            daemon_hold_hotkey_active: String::new(),
            daemon_hotkey_paused: false,
            daemon_hotkey_backend: String::new(),
            daemon_hotkey_fallback: String::new(),
            daemon_hotkey_error: None,
            daemon_settings: None,
            daemon_protocol: 0,
            legacy_restart_attempted: false,
            legacy_restart_pending: false,
            last_hold_hotkey_sync: None,
            last_hotkey_sync: None,
            last_status_at: None,
            last_worker_restart: None,
            notice: loaded.warning,
            offline_reason: None,
            initialized: false,
            draft_changed_at: None,
            last_apply_sent: None,
            pending_toggle: None,
            start_guard: None,
            start_token: Arc::new(AtomicU64::new(0)),
            #[cfg(not(windows))]
            confirm_quit: false,
            commands: worker.commands,
            events: worker.events,
            worker: worker.handle,
            worker_stop,
            visible,
            saver: config::Saver::new(),
        };
        if initial_theme != saved_theme {
            // Persist the shuffle so the current window and the next launch
            // agree even if the process exits before the first config save.
            app.save_config();
        }

        // Start the icon before the first frame: an autostart launch can be
        // hidden, and a hidden winit window does not necessarily receive a
        // natural redraw that would otherwise create the icon.
        app.sync_tray(&ctx);
        if app.start_hidden {
            if app.tray.is_some() {
                ctx.request_repaint();
            } else {
                // The tray icon could not be created. Never leave a hidden
                // process without any way to open or close it. Request a frame
                // so the visible command is actually applied.
                app.start_hidden = false;
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                ctx.request_repaint();
            }
        }

        #[cfg(windows)]
        if !app.elevated {
            let warning = app.t(Key::ElevationWarn).to_string();
            app.notice = Some(match app.notice.take() {
                Some(existing) => format!("{existing}\n{warning}"),
                None => warning,
            });
        }

        app
    }

    fn t(&self, key: Key) -> &'static str {
        i18n::tr(self.lang, key)
    }

    /// Row title with its unit folded into parentheses. Numeric fields no
    /// longer paint the unit beside the box, so it lives in the label where it
    /// stays visible and keeps the field group aligned.
    fn row_title(&self, key: Key) -> Cow<'_, str> {
        if let Some(title) = self.row_titles.get(key as usize).and_then(Option::as_deref) {
            Cow::Borrowed(title)
        } else {
            Cow::Borrowed(self.t(key))
        }
    }

    /// Fill `{}`/`{:.1}` placeholders in a translated template in order.
    fn fill(&self, key: Key, args: &[String]) -> String {
        i18n::fill_placeholders(self.t(key), args)
    }

    fn clear_daemon_state(&mut self) {
        self.online = false;
        self.enabled = false;
        self.paused = false;
        self.actual_cps = 0.0;
        self.starting = false;
        self.session_elapsed_ms = 0;
        self.session_open = false;
        self.delay_left_ms = 0;
        self.deadline_left_ms = 0;
        self.hold_active = false;
        self.stop_reason = None;
        self.daemon_error = None;
        self.daemon_settings = None;
        self.daemon_protocol = 0;
        self.daemon_hotkey_active.clear();
        self.daemon_hold_hotkey_active.clear();
        self.daemon_hotkey_paused = false;
        self.daemon_hotkey_backend.clear();
        self.daemon_hotkey_fallback.clear();
        self.daemon_hotkey_error = None;
        self.last_hotkey_sync = None;
        self.last_hold_hotkey_sync = None;
        self.last_status_at = None;
        self.initialized = false;
        self.last_apply_sent = None;
    }

    /// Restart the IPC thread if it stopped delivering status updates while
    /// the daemon is online. A detached old thread is asked to stop through
    /// its atomic flag; a fresh thread reconnects and brings the window back
    /// to live data without restarting the whole GUI.
    fn restart_worker(&mut self, ctx: &egui::Context) {
        self.worker_stop.store(true, Ordering::Relaxed);
        // Do not join: a stuck old thread must not freeze the interface. The
        // stop flag makes it exit at the next timeout.
        self.worker.take();
        self.last_worker_restart = Some(Instant::now());
        self.last_status_at = None;

        match Worker::spawn(
            ctx.clone(),
            self.hotkey.clone(),
            self.hold_hotkey.clone(),
            self.language,
            self.visible.clone(),
        ) {
            Ok(worker) => {
                self.worker_stop = worker.stop_flag();
                self.commands = worker.commands;
                self.events = worker.events;
                self.worker = worker.handle;
                self.online = false;
            }
            Err(error) => {
                self.notice = Some(format!("{}: {error}", self.t(Key::WorkerReconnect)));
            }
        }
    }

    fn check_worker_health(&mut self, ctx: &egui::Context) {
        if !self.online {
            return;
        }
        // The worker only forwards unchanged statuses as a heartbeat while a
        // session is running. When idle there is nothing to expect, so a quiet
        // worker is healthy and must not be restarted just for being quiet.
        if !(self.enabled || self.starting) {
            return;
        }
        let Some(last) = self.last_status_at else {
            return;
        };
        if last.elapsed() < STATUS_STALE_AFTER {
            return;
        }
        if self
            .last_worker_restart
            .is_some_and(|restart| restart.elapsed() < WORKER_RESTART_COOLDOWN)
        {
            return;
        }

        self.notice = Some(self.t(Key::WorkerReconnect).to_string());
        self.restart_worker(ctx);
    }

    fn cancel_start_guard(&mut self) {
        if self.start_guard.take().is_some() {
            self.start_token.fetch_add(1, Ordering::Relaxed);
            self.notice = None;
        }
    }

    /// In cursor and hold modes the first press lands wherever the pointer is,
    /// which may be the power button itself. Give the user a moment to move
    /// the pointer outside the window before the session starts.
    fn request_start(&mut self) {
        if !matches!(self.settings.mode, ClickMode::Cursor | ClickMode::Hold) {
            self.request_toggle(true);
            return;
        }

        let settings = match self.settings.to_settings() {
            Ok(settings) => settings,
            Err(error) => {
                self.notice = Some(error);
                return;
            }
        };

        let generation = self.start_token.fetch_add(1, Ordering::Relaxed) + 1;
        let token = self.start_token.clone();
        let commands = self.commands.clone();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-start-guard".to_string())
            .spawn(move || {
                thread::sleep(START_GUARD);
                if token.load(Ordering::Relaxed) == generation {
                    let _ = commands.send(Command::Start(settings));
                }
            });

        match spawned {
            Ok(_) => {
                self.start_guard = Some(generation);
                self.notice = Some(self.t(Key::StartGuardNotice).to_string());
            }
            Err(error) => {
                self.start_token.fetch_add(1, Ordering::Relaxed);
                self.notice = Some(format!("{}: {error}", self.t(Key::StartGuardNotice)));
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        while let Ok(event) = self.events.try_recv() {
            match event {
                Event::Status(status) => {
                    self.last_status_at = Some(Instant::now());
                    self.apply_status(&status);
                }
                Event::Offline(reason) => {
                    self.clear_daemon_state();
                    self.offline_reason = Some(reason);
                    self.pending_toggle = None;
                }
                Event::Error(error) => {
                    self.notice = Some(error);
                    self.pending_toggle = None;
                }
                #[cfg(not(windows))]
                Event::Stopped => {
                    self.clear_daemon_state();
                    self.offline_reason = None;
                    self.pending_toggle = None;
                    self.notice = Some(self.t(Key::DaemonStoppedNotice).to_string());
                }
            }
        }

        if self
            .pending_toggle
            .is_some_and(|(_, sent_at)| sent_at.elapsed() > TOGGLE_TIMEOUT)
        {
            self.pending_toggle = None;
            self.notice = Some(self.t(Key::ToggleTimeout).to_string());
        }

        if self.pending_toggle.is_some() || self.starting {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Drain update events and start the delayed startup check when enabled.
    fn poll_updates(&mut self, ctx: &egui::Context) {
        if let Some(at) = self.auto_check_at {
            let now = Instant::now();
            if now >= at {
                self.auto_check_at = None;
                if self.check_updates {
                    self.start_update_check(ctx, true);
                }
            } else {
                ctx.request_repaint_after(at - now);
            }
        }

        while let Ok(event) = self.update_events.try_recv() {
            match event {
                UpdateEvent::Checked(result) => {
                    let automatic = std::mem::take(&mut self.auto_check_pending);
                    self.auto_install_pending = false;
                    self.update = match result {
                        Ok(Some(release)) => UpdateState::Available(release),
                        Ok(None) => UpdateState::UpToDate,
                        Err(_) if automatic => {
                            // A startup check must never interrupt the user
                            // with a network error.
                            UpdateState::Idle
                        }
                        Err(error) => {
                            UpdateState::Failed(self.fill(Key::UpdateCheckFailed, &[error]))
                        }
                    };
                    if automatic
                        && self.auto_update
                        && matches!(self.update, UpdateState::Available(_))
                    {
                        self.auto_install_pending = true;
                        self.start_update_download(ctx);
                    }
                }
                UpdateEvent::Progress(fraction) => {
                    if let UpdateState::Downloading { progress } = &mut self.update {
                        *progress = fraction;
                    }
                }
                UpdateEvent::Downloaded(result) => {
                    let automatic = std::mem::take(&mut self.auto_install_pending);
                    match result {
                        Ok((release, path)) => {
                            self.update = UpdateState::Ready { release, path };
                            if automatic && self.auto_update && !cfg!(debug_assertions) {
                                self.install_update(ctx);
                            }
                        }
                        Err((release, error)) => {
                            if !automatic {
                                self.notice = Some(self.fill(Key::UpdateDownloadFailed, &[error]));
                            }
                            self.update = UpdateState::Available(release);
                        }
                    }
                }
            }
        }

        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Installing
        ) {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    fn start_update_check(&mut self, ctx: &egui::Context, automatic: bool) {
        if matches!(
            self.update,
            UpdateState::Checking | UpdateState::Downloading { .. } | UpdateState::Installing
        ) {
            return;
        }

        self.auto_check_pending = automatic;
        self.update = UpdateState::Checking;
        let sender = self.update_sender.clone();
        let ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-update-check".to_string())
            .spawn(move || {
                let result = update::check().map_err(|error| format!("{error:#}"));
                let _ = sender.send(UpdateEvent::Checked(result));
                ctx.request_repaint();
            });

        if let Err(error) = spawned {
            let detail = format!("{error}");
            self.notice = Some(self.fill(Key::UpdateCheckFailed, &[detail]));
            self.update = UpdateState::Idle;
        }
    }

    fn start_update_download(&mut self, ctx: &egui::Context) {
        let UpdateState::Available(release) = &self.update else {
            return;
        };
        let release = release.clone();
        self.update = UpdateState::Downloading { progress: 0.0 };
        let fallback = release.clone();

        let sender = self.update_sender.clone();
        let progress_sender = sender.clone();
        let progress_ctx = ctx.clone();
        let thread_ctx = ctx.clone();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-update-download".to_string())
            .spawn(move || {
                let mut last = -1.0f32;
                let result = update::download(&release, &mut |fraction| {
                    if fraction - last >= 0.01 || fraction >= 1.0 {
                        last = fraction;
                        let _ = progress_sender.send(UpdateEvent::Progress(fraction));
                        progress_ctx.request_repaint();
                    }
                });
                let event = match result {
                    Ok(path) => UpdateEvent::Downloaded(Ok((release, path))),
                    Err(error) => UpdateEvent::Downloaded(Err((release, format!("{error:#}")))),
                };
                let _ = sender.send(event);
                thread_ctx.request_repaint();
            });

        if let Err(error) = spawned {
            let automatic = std::mem::take(&mut self.auto_install_pending);
            if !automatic {
                let detail = format!("{error}");
                self.notice = Some(self.fill(Key::UpdateDownloadFailed, &[detail]));
            }
            self.update = UpdateState::Available(fallback);
        }
    }

    /// Stop the daemon, replace the executable and relaunch the app.
    fn install_update(&mut self, ctx: &egui::Context) {
        if !matches!(self.update, UpdateState::Ready { .. }) {
            return;
        }
        let UpdateState::Ready { release, path } =
            std::mem::replace(&mut self.update, UpdateState::Installing)
        else {
            unreachable!("state was checked above");
        };

        self.save_config();
        self.notice = Some(self.t(Key::UpdateInstalling).to_string());
        self.auto_check_at = None;

        // Let the worker stop clicking, resume the hotkey and shut the daemon
        // down before the binary it runs is replaced. On Linux the daemon
        // outlives the window, so it needs an explicit QUIT first.
        #[cfg(not(windows))]
        let _ = self.commands.send(Command::QuitDaemon);
        let _ = self.commands.send(Command::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.online = false;
        self.initialized = false;

        // The new window spawns a fresh daemon. Wait for the old one to release
        // its socket or pipe, otherwise the replacement could talk to the old
        // process instead.
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if crate::ipc::send("STATUS").is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }

        match update::install(&path) {
            Ok(executable) => match update::relaunch(&executable) {
                Ok(()) => {
                    let _ = std::fs::remove_file(&path);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Err(error) => {
                    self.restart_worker(ctx);
                    self.notice =
                        Some(self.fill(Key::UpdateRestartFailed, &[format!("{error:#}")]));
                    self.update = UpdateState::Ready { release, path };
                }
            },
            Err(error) => {
                self.restart_worker(ctx);
                self.notice = Some(self.fill(Key::UpdateInstallFailed, &[format!("{error:#}")]));
                self.update = UpdateState::Ready { release, path };
            }
        }
    }

    fn draw_update_confirmation(&mut self, ctx: &egui::Context) {
        if !self.confirm_update {
            return;
        }

        match self.confirmation_modal(
            ctx,
            Confirmation {
                id: "install_update",
                title: Key::UpdateConfirmTitle,
                question: Key::UpdateConfirmQuestion,
                text: Key::UpdateConfirmText,
                confirm: Key::UpdateConfirm,
                solid: false,
            },
        ) {
            Some(true) => {
                self.confirm_update = false;
                self.install_update(ctx);
            }
            Some(false) => self.confirm_update = false,
            None => {}
        }
    }

    fn draw_update_section(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        self.set_row_label_width(
            ui,
            &[Key::RowVersion, Key::UpdateCheckOnStart, Key::UpdateAuto],
        );

        let version = format!("v{}", update::CURRENT_VERSION);
        let mut check_clicked = false;
        let mut install_clicked = false;
        let mut download_clicked = false;
        let mut open_notes: Option<String> = None;
        let mut status: Option<(String, Color32)> = None;
        let mut failure: Option<String> = None;
        let mut show_check = false;
        let mut show_install = false;
        let mut notes_url: Option<String> = None;
        let ready = matches!(self.update, UpdateState::Ready { .. });

        if !update_supported() {
            status = Some((
                self.t(Key::UpdatePlatformUnavailable).to_string(),
                theme::muted(),
            ));
        } else {
            match &self.update {
                UpdateState::Idle => show_check = true,
                UpdateState::Checking => {
                    status = Some((self.t(Key::UpdateChecking).to_string(), theme::muted()));
                }
                UpdateState::UpToDate => {
                    status = Some((self.t(Key::UpdateCurrent).to_string(), theme::muted()));
                    show_check = true;
                }
                UpdateState::Available(release) => {
                    status = Some((
                        self.fill(Key::UpdateAvailable, &[release.version.to_string()]),
                        theme::accent_ink(),
                    ));
                    show_install = true;
                    notes_url = Some(release.page_url.clone());
                }
                UpdateState::Ready { release, .. } => {
                    status = Some((self.t(Key::UpdateReady).to_string(), theme::accent_ink()));
                    show_install = true;
                    notes_url = Some(release.page_url.clone());
                }
                UpdateState::Downloading { progress } => {
                    let percent = (progress * 100.0).round().clamp(0.0, 100.0) as u32;
                    status = Some((
                        self.fill(Key::UpdateDownloading, &[percent.to_string()]),
                        theme::muted(),
                    ));
                }
                UpdateState::Installing => {
                    status = Some((self.t(Key::UpdateInstalling).to_string(), theme::warning()));
                }
                UpdateState::Failed(message) => {
                    failure = Some(message.clone());
                    show_check = true;
                }
            }
        }

        // Version and update state share one row: the label starts the row,
        // while the version, the state and the action stay right-aligned with
        // the other controls in the tab.
        ui.horizontal(|ui| {
            row_surface(ui, ROW_HEIGHT);
            ui.spacing_mut().item_spacing.x = 0.0;
            let _ = row_label(
                ui,
                self.t(Key::RowVersion),
                self.t(Key::HintUpdates),
                ROW_HEIGHT,
            );
            ui.add_space(8.0);
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), ROW_HEIGHT),
                Layout::right_to_left(Align::Center),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if show_check
                        && widgets::text_button(
                            ui,
                            self.t(Key::UpdateCheck),
                            theme::muted(),
                            theme::accent(),
                        )
                        .clicked()
                    {
                        check_clicked = true;
                    }

                    if let Some((text, color)) = &status {
                        ui.add(
                            egui::Label::new(
                                RichText::new(text).font(theme::sans(10.0)).color(*color),
                            )
                            .truncate(),
                        )
                        .on_hover_text(text);
                    }
                    ui.label(
                        RichText::new(&version)
                            .font(theme::mono(9.5))
                            .color(theme::dim()),
                    );
                },
            );
        });

        if let Some(message) = failure {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(message)
                        .font(theme::sans(10.0))
                        .color(theme::warning()),
                )
                .wrap(),
            );
        }

        let mut enabled = self.check_updates;
        let startup_changed = compact_choice_row(
            ui,
            self.t(Key::UpdateCheckOnStart),
            self.t(Key::UpdateCheckOnStartHint),
            |ui| {
                widgets::checkbox(ui, &mut enabled, self.t(Key::Enabled));
                enabled != self.check_updates
            },
        );
        if startup_changed {
            self.check_updates = enabled;
            if enabled {
                self.auto_check_at = Some(Instant::now());
            } else {
                self.auto_check_at = None;
                self.auto_update = false;
                self.auto_install_pending = false;
            }
            self.save_config();
        }

        let mut auto_update = self.auto_update;
        let auto_update_changed = ui
            .add_enabled_ui(self.check_updates, |ui| {
                compact_choice_row(
                    ui,
                    self.t(Key::UpdateAuto),
                    self.t(Key::UpdateAutoHint),
                    |ui| {
                        widgets::checkbox(ui, &mut auto_update, self.t(Key::Enabled));
                        auto_update != self.auto_update
                    },
                )
            })
            .inner;
        if auto_update_changed {
            self.auto_update = auto_update;
            if !auto_update {
                self.auto_install_pending = false;
            }
            self.save_config();
        }

        // Only an available update adds the action row. Keeping it below the
        // startup toggle avoids squeezing two buttons against a long label in
        // languages such as Russian or French.
        if show_install {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_enabled_ui(!cfg!(debug_assertions), |ui| {
                        if widgets::text_button(
                            ui,
                            self.t(Key::UpdateInstall),
                            theme::accent(),
                            theme::accent(),
                        )
                        .clicked()
                        {
                            if ready {
                                install_clicked = true;
                            } else {
                                download_clicked = true;
                            }
                        }
                    });

                    if let Some(url) = &notes_url {
                        if widgets::text_button(
                            ui,
                            self.t(Key::UpdateNotes),
                            theme::muted(),
                            theme::text(),
                        )
                        .clicked()
                        {
                            open_notes = Some(url.clone());
                        }
                    }
                });
            });
        }

        if cfg!(debug_assertions) && show_install {
            ui.add_space(2.0);
            ui.label(
                RichText::new(self.t(Key::UpdateDevBuild))
                    .font(theme::sans(10.0))
                    .color(theme::warning()),
            );
        }

        if check_clicked {
            self.start_update_check(ui.ctx(), false);
        }
        if download_clicked {
            self.start_update_download(ui.ctx());
        }
        if install_clicked {
            self.confirm_update = true;
        }
        if let Some(url) = open_notes {
            if let Err(error) = crate::platform::open_url(&url) {
                self.notice = Some(format!("{error:#}"));
            }
        }
    }

    fn apply_status(&mut self, status: &Status) {
        let first_status = !self.initialized;
        let draft_was_dirty = self.draft_changed_at.is_some();

        self.online = true;
        self.initialized = true;
        self.offline_reason = None;
        self.enabled = status.enabled;
        self.paused = status.paused;
        self.actual_cps = status.actual_cps;
        self.session_clicks = status.session_clicks;
        self.session_elapsed_ms = status.session_elapsed_ms;
        self.starting = status.starting;
        self.delay_left_ms = status.delay_left_ms;
        self.deadline_left_ms = status.deadline_left_ms;
        self.stop_reason = status.stop_reason;
        self.hold_active = status.hold_active;
        if status.enabled || status.starting {
            self.start_guard = None;
        }
        self.daemon_error = status.last_error.clone();
        self.daemon_hotkey_active = status.hotkey_active.clone();
        self.daemon_hold_hotkey_active = status.hold_hotkey_active.clone();
        self.daemon_hotkey_paused = status.hotkey_paused;
        self.daemon_hotkey_backend = status.hotkey_backend.clone();
        self.daemon_hotkey_fallback = status.hotkey_fallback.clone();
        self.daemon_hotkey_error = status.hotkey_error.clone();
        self.daemon_settings = Some(status.settings);
        self.daemon_protocol = status.protocol;

        if status.protocol < crate::state::PROTOCOL && !self.legacy_restart_attempted {
            // Daemons before protocol 2 reject the new click limit and start
            // delay. Restart them once, preserving a running session.
            self.legacy_restart_attempted = true;
            self.legacy_restart_pending = true;
            self.initialized = false;
            self.daemon_settings = None;
            self.daemon_hotkey_error = None;
            let resume = status.enabled.then_some(status.settings);
            self.notice = Some(self.t(Key::LegacyRestart).to_string());
            let _ = self.commands.send(Command::RestartDaemon {
                hotkey: self.hotkey.clone(),
                hold_hotkey: self.hold_hotkey.clone(),
                resume,
            });
            return;
        }

        if self.legacy_restart_pending && status.protocol >= crate::state::PROTOCOL {
            self.legacy_restart_pending = false;
            self.notice = None;
        }

        let session_now_open = status.enabled || status.starting || status.paused;
        let finished_record = (self.session_open && !session_now_open)
            .then_some(status.stop_reason)
            .flatten()
            .map(|reason| {
                config::SessionRecord::new(status.session_clicks, status.session_elapsed_ms, reason)
            });
        self.session_open = session_now_open;

        if status.hotkey == self.hotkey {
            self.last_hotkey_sync = None;
        } else if self
            .last_hotkey_sync
            .is_none_or(|sent_at| sent_at.elapsed() >= SYNC_GRACE)
        {
            let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
            self.last_hotkey_sync = Some(Instant::now());
        }

        if status.hold_hotkey == self.hold_hotkey {
            self.last_hold_hotkey_sync = None;
        } else if self
            .last_hold_hotkey_sync
            .is_none_or(|sent_at| sent_at.elapsed() >= SYNC_GRACE)
        {
            let _ = self
                .commands
                .send(Command::SetHoldHotkey(self.hold_hotkey.clone()));
            self.last_hold_hotkey_sync = Some(Instant::now());
        }

        if first_status {
            if status.enabled {
                if !draft_was_dirty {
                    self.settings = status.settings.into();
                }
            } else if let Ok(current) = self.settings.to_settings() {
                if !current.equivalent(&status.settings) {
                    let _ = self.commands.send(Command::Apply(current));
                    self.last_apply_sent = Some(Instant::now());
                }
            }
        } else if self.draft_changed_at.is_none()
            && self
                .last_apply_sent
                .is_none_or(|sent_at| sent_at.elapsed() >= SYNC_GRACE)
        {
            self.settings = status.settings.into();
        }

        if let Ok(current) = self.settings.to_settings() {
            if current.equivalent(&status.settings) {
                self.last_apply_sent = None;
                if self.draft_changed_at.take().is_some() {
                    self.save_config();
                }
            }
        }

        if self
            .pending_toggle
            .is_some_and(|(expected, _)| expected == status.enabled)
        {
            self.pending_toggle = None;
        }

        if let Some(record) = finished_record {
            self.push_session(record);
        }
    }

    fn push_session(&mut self, record: config::SessionRecord) {
        if record.clicks == 0 && record.elapsed_ms == 0 {
            return;
        }
        self.sessions.push(record);
        let excess = self
            .sessions
            .len()
            .saturating_sub(config::MAX_SESSION_HISTORY);
        if excess > 0 {
            self.sessions.drain(..excess);
        }
        self.save_config();
    }

    fn maybe_apply_settings(&mut self) {
        let Some(changed_at) = self.draft_changed_at else {
            return;
        };
        if changed_at.elapsed() < APPLY_DEBOUNCE {
            return;
        }
        self.flush_settings();
    }

    fn flush_settings(&mut self) {
        let settings = match self.settings.to_settings() {
            Ok(settings) => settings,
            Err(error) => {
                self.draft_changed_at = None;
                self.notice = Some(error);
                return;
            }
        };

        self.draft_changed_at = None;

        if self.online {
            let already_current = self
                .daemon_settings
                .is_some_and(|current| current.equivalent(&settings));
            if !already_current {
                let _ = self.commands.send(Command::Apply(settings));
                self.last_apply_sent = Some(Instant::now());
            }
        }

        self.save_config();
    }

    fn config_snapshot(&self) -> Option<config::Config> {
        self.settings
            .to_settings()
            .ok()
            .map(|settings| config::Config {
                settings,
                hotkey: self.hotkey.clone(),
                hold_hotkey: self.hold_hotkey.clone(),
                theme: self.theme,
                custom_themes: self.custom_themes.clone(),
                random_theme_on_start: self.random_theme_on_start,
                reduce_motion: self.reduce_motion,
                high_contrast: self.high_contrast,
                glass_opacity: self.glass_opacity,
                interface_scale: self.interface_scale,
                language: self.language,
                simple_mode: self.simple_mode,
                always_on_top: self.always_on_top,
                minimize_to_tray: self.minimize_to_tray,
                check_updates: self.check_updates,
                auto_update: self.auto_update,
                chat_experimental: self.chat_experimental,
                profiles: self.profiles.clone(),
                active_profile: self.active_profile.clone(),
                sessions: self.sessions.clone(),
            })
    }

    fn save_config(&mut self) {
        self.poll_save_errors();
        let Some(config) = self.config_snapshot() else {
            return;
        };
        self.saver.save(config);
    }

    fn poll_save_errors(&mut self) {
        if let Some(error) = self.saver.take_error() {
            self.notice = Some(self.fill(Key::SaveFailed, &[error]));
        }
    }

    fn mark_dirty(&mut self) {
        self.draft_changed_at = Some(Instant::now());
        self.notice = None;
    }

    fn apply_theme(&mut self, ctx: &egui::Context, choice: ThemeChoice) {
        let warning = match choice {
            ThemeChoice::Builtin(theme) => {
                theme::set_theme(ctx, theme);
                None
            }
            ThemeChoice::Custom(id) => match self.custom_themes.iter().find(|t| t.id == id) {
                Some(theme) => theme::install_custom(ctx, theme),
                None => {
                    theme::set_theme(ctx, Theme::Paper);
                    Some(self.t(Key::ThemeMissing).to_string())
                }
            },
        };
        self.theme = choice;
        if let Some(warning) = warning {
            self.notice = Some(warning);
        }
    }

    fn set_theme(&mut self, ctx: &egui::Context, theme: ThemeChoice) {
        if theme == self.theme {
            return;
        }
        self.apply_theme(ctx, theme);
        self.save_config();
        if self.notice.is_none() {
            let label = self.theme_label(theme);
            self.notice = Some(self.fill(Key::ThemeNotice, &[label]));
        }
    }

    fn select_gallery_theme(&mut self, ctx: &egui::Context, choice: ThemeChoice) {
        self.set_theme(ctx, choice);
    }

    fn theme_label(&self, theme: ThemeChoice) -> String {
        match theme {
            ThemeChoice::Builtin(theme) => self.t(theme.label_key()).to_string(),
            ThemeChoice::Custom(id) => self
                .custom_themes
                .iter()
                .find(|theme| theme.id == id)
                .map(|theme| theme.name.clone())
                .unwrap_or_else(|| self.t(Key::ThemeMissing).to_string()),
        }
    }

    /// Preview colours for the current theme card in the System tab. A custom
    /// theme that vanished falls back to a readable built-in palette instead
    /// of leaving an empty swatch.
    fn theme_choice_preview(&self, choice: ThemeChoice) -> theme::Preview {
        match choice {
            ThemeChoice::Builtin(theme) => theme::preview(theme),
            ThemeChoice::Custom(id) => self
                .custom_themes
                .iter()
                .find(|theme| theme.id == id)
                .map(theme::preview_custom)
                .unwrap_or_else(|| theme::preview(Theme::Paper)),
        }
    }

    fn theme_choice_thumb(&self, choice: ThemeChoice) -> Option<&theme::Thumbnail> {
        match choice {
            ThemeChoice::Custom(id) => self.theme_thumbs.get(&id),
            ThemeChoice::Builtin(_) => None,
        }
    }

    /// One-line theme selector used by the System tab. The pill carries a
    /// small three-colour preview, the name and a light/dark badge.
    fn draw_theme_choice_row(&mut self, ui: &mut Ui, title: Key, hint: Key, choice: ThemeChoice) {
        let label = self.theme_label(choice);
        let preview = self.theme_choice_preview(choice);
        let thumb = self.theme_choice_thumb(choice);
        let mut clicked = false;
        let _ = compact_choice_row(ui, self.t(title), self.t(hint), |ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                clicked = theme_choice_pill(ui, &label, preview, thumb).clicked();
            });
            false
        });
        if clicked {
            self.theme_gallery = true;
            self.theme_thumb_failures.clear();
            self.refresh_theme_thumbs(ui.ctx());
        }
    }

    fn set_language(&mut self, language: Language) {
        self.language = language;
        self.lang = language.resolve();
        self.row_titles = build_row_titles(self.lang);
        super::tray::set_language(self.lang);
        let _ = self.commands.send(Command::SetLanguage(language));
        self.save_config();
    }

    fn apply_auto_scale(&mut self, ctx: &egui::Context) {
        let monitor = ctx.input(|input| input.viewport().monitor_size);
        let size = window_size(self.simple_mode);
        let current = ctx.zoom_factor();
        let scale = if self.interface_scale > 0.0 {
            manual_scale_for(monitor, current, size, self.interface_scale)
        } else {
            let Some(monitor) = monitor else {
                return;
            };
            auto_scale_for(monitor, current, size)
        };

        if (scale - current).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
        }

        // The zoom factor changes how many winit logical pixels one egui point
        // occupies. Scale the outer window as well so the layout still gets
        // its designed points after zooming.
        if self.applied_scale != Some(scale) {
            self.applied_scale = Some(scale);
            set_viewport_size(ctx, size, min_window_size(self.simple_mode), scale);
        }
    }

    fn set_simple_mode(&mut self, ctx: &egui::Context, simple: bool) {
        if self.simple_mode == simple {
            return;
        }

        self.simple_mode = simple;
        self.save_config();
        if simple {
            self.chat.open = false;
            self.chat.confirm_start = false;
        }

        let scale = ctx.zoom_factor();
        set_viewport_size(ctx, window_size(simple), min_window_size(simple), scale);
    }

    fn set_always_on_top(&mut self, ctx: &egui::Context, enabled: bool) {
        if self.always_on_top == enabled {
            return;
        }

        self.always_on_top = enabled;
        ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if enabled {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        }));
        self.save_config();
    }

    /// Turns the next key press into a key-spam combo. Escape cancels.
    fn poll_key_capture(&mut self, ctx: &egui::Context) -> Option<KeyCombo> {
        if !self.recording_key {
            return None;
        }
        let event = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let (key, modifiers) = event?;
        if key == egui::Key::Escape {
            self.recording_key = false;
            return None;
        }
        let vk = vk_for_key(key)?;
        // Keep the key from also activating a focused widget.
        ctx.input_mut(|input| {
            input
                .events
                .retain(|event| !matches!(event, egui::Event::Key { .. }));
        });
        self.recording_key = false;
        Some(KeyCombo {
            vk,
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            win: false,
        })
    }

    /// Reads a clipboard paste once, when the user asked for it with the
    /// quick-target Paste button. Normal text-field pastes are left alone.
    fn handle_quick_paste(&mut self, ctx: &egui::Context) {
        let Some(started) = self.pending_paste_at else {
            return;
        };
        // Never steal a paste from a focused text field: the click into the
        // field means the request is stale.
        if ctx.egui_wants_keyboard_input() {
            self.pending_paste_at = None;
            return;
        }
        if started.elapsed() > QUICK_PASTE_TIMEOUT {
            self.pending_paste_at = None;
            return;
        }
        let text = ctx.input(|input| {
            input.events.iter().find_map(|event| match event {
                egui::Event::Paste(text) => Some(text.clone()),
                _ => None,
            })
        });
        let Some(text) = text else {
            return;
        };
        self.pending_paste_at = None;
        match parse_point(&text) {
            Some(point) => {
                self.settings.target = Some(point);
                self.mark_dirty();
            }
            None => {
                self.notice = Some(self.t(Key::QuickPasteInvalid).to_string());
            }
        }
    }

    fn start_pipette(&mut self, target: PipetteTarget) {
        if self.pipette.is_some() {
            return;
        }

        let (sender, receiver) = mpsc::channel();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-pipette".to_string())
            .spawn(move || {
                let result = crate::backend::capture_point().map_err(|error| format!("{error:#}"));
                let _ = sender.send(result);
            });

        match spawned {
            Ok(_) => {
                self.pipette = Some(Pipette { target, receiver });
                self.notice = Some(self.t(Key::PickWaiting).to_string());
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::PickFailed, &[format!("{error:#}")]));
            }
        }
    }

    fn poll_pipette(&mut self, ctx: &egui::Context) {
        let (target, result) = match self.pipette.as_ref() {
            Some(pipette) => (pipette.target, pipette.receiver.try_recv()),
            None => return,
        };

        match result {
            Ok(Ok(Some(point))) => {
                self.pipette = None;
                match target {
                    PipetteTarget::Point => {
                        self.settings.mode = ClickMode::Point;
                        self.settings.target = Some(point);
                    }
                    PipetteTarget::Sequence(index) => {
                        self.settings.set_point(index, point);
                    }
                    PipetteTarget::NewSequence => {
                        if self.settings.add_point(point).is_none() {
                            self.notice = Some(self.t(Key::PointsFull).to_string());
                        }
                    }
                }
                self.mark_dirty();
                self.notice = Some(self.fill(
                    Key::CurrentPicked,
                    &[point.x.to_string(), point.y.to_string()],
                ));
            }
            Ok(Ok(None)) => {
                self.pipette = None;
                self.notice = Some(self.t(Key::PickCancelled).to_string());
            }
            Ok(Err(error)) => {
                self.pipette = None;
                self.notice = Some(self.fill(Key::PickFailed, &[error]));
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.pipette = None;
                self.notice = Some(self.t(Key::PickCancelled).to_string());
            }
        }
    }

    fn add_sequence_point(&mut self) {
        if self.settings.point_count() >= MAX_POINTS {
            self.notice = Some(self.t(Key::PointsFull).to_string());
            return;
        }

        self.start_pipette(PipetteTarget::NewSequence);
    }

    fn restore_defaults(&mut self, ctx: &egui::Context) {
        let defaults = Settings::default();
        self.settings = defaults.into();
        self.pipette = None;
        self.recording = None;
        self.hotkey = crate::hotkey::DEFAULT.to_string();
        self.hold_hotkey.clear();
        self.high_contrast = false;
        theme::set_high_contrast(false);
        self.theme = ThemeChoice::Builtin(Theme::Paper);
        theme::set_theme(ctx, Theme::Paper);
        self.random_theme_on_start = false;
        self.reduce_motion = false;
        theme::set_reduce_motion(ctx, false);
        self.glass_opacity = 55;
        theme::set_glass_opacity(ctx, 55);
        self.interface_scale = 0.0;
        self.set_simple_mode(ctx, false);
        self.set_always_on_top(ctx, false);
        self.check_updates = true;
        self.auto_update = false;
        self.auto_install_pending = false;
        self.chat_experimental = false;
        self.language = Language::Auto;
        self.lang = self.language.resolve();
        self.daemon_hotkey_error = None;
        self.last_hotkey_sync = Some(Instant::now());
        self.last_hold_hotkey_sync = Some(Instant::now());
        let _ = self.commands.send(Command::SetLanguage(self.language));
        let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
        let _ = self.commands.send(Command::SetHoldHotkey(String::new()));
        super::tray::set_language(self.lang);
        self.mark_dirty();
        self.flush_settings();
        self.notice = Some(self.t(Key::DefaultsDone).to_string());
    }

    fn tray_running(&self) -> bool {
        self.enabled
            || self.starting
            || self.start_guard.is_some()
            || self.pending_toggle.is_some_and(|(start, _)| start)
            || self.paused
    }

    fn tray_snapshot_key(&self) -> u64 {
        tray_state_key(
            self.online,
            self.tray_running(),
            self.paused,
            self.lang,
            &self.active_profile,
            &self.profiles,
        )
    }

    fn sync_tray(&mut self, ctx: &egui::Context) {
        let mut started = false;
        if self.minimize_to_tray {
            if self.tray.is_none() {
                match super::tray::Tray::start(ctx.clone(), self.lang) {
                    Ok(tray) => {
                        self.tray = Some(tray);
                        started = true;
                        self.notice = Some(self.t(Key::TrayEnabled).to_string());
                    }
                    Err(error) => {
                        self.minimize_to_tray = false;
                        self.tray_snapshot_key = None;
                        self.notice = Some(self.fill(Key::TrayFailed, &[format!("{error:#}")]));
                        self.save_config();
                    }
                }
            }
        } else if self.tray.is_some() {
            self.tray = None;
            self.tray_snapshot_key = None;
        }

        if self.tray.is_some() {
            // Rebuild the tray mirror only when the menu can actually look
            // different. Hashing the small profile list avoids allocating a
            // fresh snapshot every frame.
            let key = self.tray_snapshot_key();
            if started || self.tray_snapshot_key != Some(key) {
                super::tray::set_snapshot(self.tray_snapshot());
                self.tray_snapshot_key = Some(key);
            }
        } else {
            self.tray_snapshot_key = None;
        }
    }

    /// Hide the window in the tray when close-to-tray is active. Returns true
    /// when the close was intercepted.
    fn hide_to_tray(&mut self, ctx: &egui::Context) -> bool {
        if self.minimize_to_tray && self.tray.is_some() && !super::tray::force_exit_requested() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            self.visible.store(false, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    /// Intercept an OS close request when the window should hide to the tray.
    /// The backend translates the close request to an egui viewport event, so
    /// cancelling it works on every platform with the same code path.
    fn handle_close_requested(&mut self, ctx: &egui::Context) {
        if !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        // Persist the draft even if the window is closed before the next
        // debounce tick has a chance to save it.
        self.save_config();
        if self.hide_to_tray(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    /// Close button of the custom title bar. It deliberately goes through the
    /// same close-to-tray decision as an OS close request instead of sending
    /// ViewportCommand::Close directly, which would bypass hiding to the tray.
    fn request_window_close(&mut self, ctx: &egui::Context) {
        self.save_config();
        if !self.hide_to_tray(ctx) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    /// In-app title bar used when native window decorations are disabled.
    fn draw_custom_titlebar(&mut self, ui: &mut Ui) {
        let maximized = ui
            .ctx()
            .input(|input| input.viewport().maximized.unwrap_or(false));
        let mut minimize = false;
        let mut toggle_maximize = false;
        let mut close = false;

        egui::Panel::top("custom_titlebar")
            .exact_size(CUSTOM_TITLEBAR_HEIGHT)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(theme::titlebar_fill()))
            .show_inside(ui, |ui| {
                let rect = ui.max_rect();
                ui.painter().line_segment(
                    [
                        egui::pos2(rect.left(), rect.bottom() - 0.5),
                        egui::pos2(rect.right(), rect.bottom() - 0.5),
                    ],
                    egui::Stroke::new(1.0_f32, theme::line_soft()),
                );

                let controls_width = widgets::TITLEBAR_BUTTON_WIDTH * 3.0;
                let controls_rect = egui::Rect::from_min_max(
                    egui::pos2(rect.right() - controls_width, rect.top()),
                    rect.max,
                );
                let drag_rect = egui::Rect::from_min_max(
                    rect.min,
                    egui::pos2(controls_rect.left(), rect.bottom()),
                );
                let drag = ui.interact(
                    drag_rect,
                    ui.id().with("custom_titlebar_drag"),
                    Sense::click_and_drag(),
                );
                if drag.double_clicked() {
                    toggle_maximize = true;
                } else if drag.drag_started_by(egui::PointerButton::Primary) {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
                }

                let icon_size = 18.0;
                let icon_rect = egui::Rect::from_center_size(
                    egui::pos2(drag_rect.left() + 13.0 + icon_size * 0.5, rect.center().y),
                    Vec2::splat(icon_size),
                );
                if let Some(texture) = &self.titlebar_icon {
                    ui.painter().image(
                        texture.id(),
                        icon_rect,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        Color32::WHITE,
                    );
                } else {
                    ui.painter().circle_filled(
                        icon_rect.center(),
                        icon_size * 0.4,
                        theme::accent(),
                    );
                }

                let title = "V-AutoClicker";
                let galley = ui.painter().layout_no_wrap(
                    title.to_owned(),
                    theme::sans_medium(12.0),
                    theme::text(),
                );
                let title_pos = egui::pos2(
                    icon_rect.right() + 8.0,
                    rect.center().y - galley.size().y * 0.5,
                );
                ui.painter()
                    .with_clip_rect(drag_rect)
                    .galley(title_pos, galley, theme::text());

                let controls_rect = controls_rect.shrink2(egui::vec2(
                    0.0,
                    (rect.height() - widgets::TITLEBAR_BUTTON_HEIGHT) * 0.5,
                ));
                let mut controls = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(controls_rect)
                        .layout(Layout::right_to_left(Align::Center)),
                );
                if widgets::titlebar_button(
                    &mut controls,
                    widgets::TitlebarIcon::Close,
                    self.t(Key::WindowClose),
                )
                .clicked()
                {
                    close = true;
                }
                let (maximize_icon, maximize_tooltip) = if maximized {
                    (widgets::TitlebarIcon::Restore, Key::WindowRestore)
                } else {
                    (widgets::TitlebarIcon::Maximize, Key::WindowMaximize)
                };
                if widgets::titlebar_button(&mut controls, maximize_icon, self.t(maximize_tooltip))
                    .clicked()
                {
                    toggle_maximize = true;
                }
                if widgets::titlebar_button(
                    &mut controls,
                    widgets::TitlebarIcon::Minimize,
                    self.t(Key::WindowMinimize),
                )
                .clicked()
                {
                    minimize = true;
                }
            });

        let ctx = ui.ctx();
        if minimize {
            match minimize_action(tiling_compositor_active(), maximized) {
                MinimizeAction::Restore => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(false));
                }
                MinimizeAction::Minimize => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
            }
        }
        if toggle_maximize {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        if close {
            self.request_window_close(ctx);
        }
    }

    /// Invisible resize borders for the frameless window. They sit on their
    /// own layer so they work even though the central panel fills the window.
    fn draw_resize_handles(&self, ctx: &egui::Context) {
        if ctx.input(|input| input.viewport().maximized.unwrap_or(false)) {
            return;
        }

        use egui::CursorIcon;
        use egui::viewport::ResizeDirection;

        let area = ctx.content_rect();
        let edge = 5.0;
        let corner = 10.0;
        let left = area.left();
        let right = area.right();
        let top = area.top();
        let bottom = area.bottom();
        let zones = [
            (
                egui::Rect::from_min_max(
                    egui::pos2(left, top),
                    egui::pos2(left + corner, top + corner),
                ),
                ResizeDirection::NorthWest,
                CursorIcon::ResizeNorthWest,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(right - corner, top),
                    egui::pos2(right, top + corner),
                ),
                ResizeDirection::NorthEast,
                CursorIcon::ResizeNorthEast,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(left, bottom - corner),
                    egui::pos2(left + corner, bottom),
                ),
                ResizeDirection::SouthWest,
                CursorIcon::ResizeSouthWest,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(right - corner, bottom - corner),
                    egui::pos2(right, bottom),
                ),
                ResizeDirection::SouthEast,
                CursorIcon::ResizeSouthEast,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(left + corner, top),
                    egui::pos2(right - corner, top + edge),
                ),
                ResizeDirection::North,
                CursorIcon::ResizeNorth,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(left + corner, bottom - edge),
                    egui::pos2(right - corner, bottom),
                ),
                ResizeDirection::South,
                CursorIcon::ResizeSouth,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(left, top + corner),
                    egui::pos2(left + edge, bottom - corner),
                ),
                ResizeDirection::West,
                CursorIcon::ResizeWest,
            ),
            (
                egui::Rect::from_min_max(
                    egui::pos2(right - edge, top + corner),
                    egui::pos2(right, bottom - corner),
                ),
                ResizeDirection::East,
                CursorIcon::ResizeEast,
            ),
        ];

        for (index, (rect, direction, cursor)) in zones.into_iter().enumerate() {
            egui::Area::new(egui::Id::new(("custom_resize", index)))
                .order(egui::Order::Middle)
                .fixed_pos(rect.min)
                .show(ctx, |ui| {
                    let response = ui
                        .allocate_exact_size(rect.size(), Sense::click())
                        .1
                        .on_hover_cursor(cursor);
                    let pressed = ui.input(|input| {
                        input.pointer.primary_pressed()
                            && input
                                .pointer
                                .interact_pos()
                                .is_some_and(|pos| rect.contains(pos))
                    });
                    if pressed && response.hovered() {
                        ui.ctx()
                            .send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
                    }
                });
        }
    }

    /// Mirror the parts of the session the tray menu shows: whether clicking
    /// is active and which profile is selected.
    fn tray_snapshot(&self) -> super::tray::Snapshot {
        let mut profiles = Vec::with_capacity(Preset::ALL.len() + self.profiles.len());
        for preset in Preset::ALL {
            let active = ActiveProfile::Preset(preset);
            profiles.push(super::tray::ProfileItem {
                key: active.encode(),
                label: self.t(preset.label_key()).to_string(),
            });
        }
        for profile in &self.profiles {
            profiles.push(super::tray::ProfileItem {
                key: ActiveProfile::User(profile.name.clone()).encode(),
                label: profile.name.clone(),
            });
        }

        super::tray::Snapshot {
            online: self.online,
            running: self.tray_running(),
            paused: self.paused,
            profiles,
            active: self.active_profile.encode(),
        }
    }

    /// Apply the quick actions picked in the tray menu. They run on the GUI
    /// thread so they use the same paths as the window controls.
    fn poll_tray(&mut self, ctx: &egui::Context) {
        let actions = super::tray::take_actions();
        if actions.is_empty() {
            return;
        }
        for action in actions {
            match action {
                super::tray::Action::Toggle => {
                    let active = self.enabled
                        || self.starting
                        || self.paused
                        || self.start_guard.is_some()
                        || self.pending_toggle.is_some_and(|(start, _)| start);
                    if active {
                        self.request_toggle(false);
                    } else {
                        self.request_start();
                    }
                }
                super::tray::Action::Pause => {
                    if self.online && !self.paused && (self.enabled || self.starting) {
                        self.request_pause_resume();
                    }
                }
                super::tray::Action::Resume => {
                    if self.online && self.paused {
                        self.request_pause_resume();
                    }
                }
                super::tray::Action::Profile(key) => {
                    if let Some(active) = self.tray_profile(&key) {
                        self.select_profile(active);
                    }
                }
            }
        }

        // The action changed visible state (profile, notice or session), so
        // make sure the window repaints even when it was hidden in the tray.
        ctx.request_repaint();
    }

    fn tray_profile(&self, key: &str) -> Option<ActiveProfile> {
        let (kind, value) = key.split_once(':')?;
        match kind {
            "preset" => Preset::parse(value).map(ActiveProfile::Preset),
            "user" => self
                .profiles
                .iter()
                .find(|profile| profile.name.eq_ignore_ascii_case(value))
                .map(|profile| ActiveProfile::User(profile.name.clone())),
            _ => None,
        }
    }

    fn start_recording(&mut self, target: RecordTarget) {
        self.recording = Some(target);
        self.notice = None;
        let _ = self.commands.send(Command::PauseHotkey);
    }

    fn stop_recording(&mut self, resume: bool) {
        if self.recording.take().is_none() {
            return;
        }
        if resume {
            let _ = self.commands.send(Command::ResumeHotkey);
        }
    }

    fn capture_hotkey(&mut self, ctx: &egui::Context) {
        let Some(target) = self.recording else {
            return;
        };

        if !ctx.input(|input| input.focused) {
            self.stop_recording(true);
            return;
        }

        let mut pressed = None;
        ctx.input(|input| {
            for event in &input.events {
                if let egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } = event
                {
                    pressed = Some((
                        physical_key.unwrap_or(*key),
                        modifiers.ctrl,
                        modifiers.alt,
                        modifiers.shift,
                    ));
                    break;
                }
            }
        });

        let Some((key, ctrl, alt, shift)) = pressed else {
            return;
        };

        let mut combo = String::new();
        for (enabled, name) in [(ctrl, "ctrl"), (alt, "alt"), (shift, "shift")] {
            if enabled {
                if !combo.is_empty() {
                    combo.push('+');
                }
                combo.push_str(name);
            }
        }
        if !combo.is_empty() {
            combo.push('+');
        }
        combo.push_str(&key.name().to_ascii_lowercase());

        self.apply_binding(target, &combo);
    }

    fn apply_binding(&mut self, target: RecordTarget, combo: &str) {
        let hotkey = match crate::hotkey::Hotkey::parse(combo) {
            Ok(hotkey) => hotkey,
            Err(error) => {
                self.stop_recording(true);
                self.notice = Some(self.fill(Key::BindingFailed, &[format!("{error:#}")]));
                return;
            }
        };
        let combo = hotkey.to_string();

        match target {
            RecordTarget::Toggle => {
                if !self.hold_hotkey.is_empty() && combo == self.hold_hotkey {
                    self.stop_recording(true);
                    self.notice = Some(self.t(Key::KeyAlreadyHold).to_string());
                    return;
                }
                if combo == self.hotkey && self.daemon_hotkey_error.is_none() {
                    self.stop_recording(true);
                    return;
                }
                self.stop_recording(false);
                self.hotkey = combo;
                self.daemon_hotkey_error = None;
                self.last_hotkey_sync = Some(Instant::now());
                let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
                let _ = self.commands.send(Command::ResumeHotkey);
            }
            RecordTarget::Hold => {
                if combo == self.hotkey {
                    self.stop_recording(true);
                    self.notice = Some(self.t(Key::KeyAlreadyToggle).to_string());
                    return;
                }
                if combo == self.hold_hotkey && self.daemon_hotkey_error.is_none() {
                    self.stop_recording(true);
                    return;
                }
                self.stop_recording(false);
                self.hold_hotkey = combo;
                self.daemon_hotkey_error = None;
                self.last_hold_hotkey_sync = Some(Instant::now());
                let _ = self
                    .commands
                    .send(Command::SetHoldHotkey(self.hold_hotkey.clone()));
                let _ = self.commands.send(Command::ResumeHotkey);
            }
        }

        let bound = match target {
            RecordTarget::Toggle => self.hotkey.as_str(),
            RecordTarget::Hold => self.hold_hotkey.as_str(),
        };
        let label = hotkey_label(bound);
        self.notice = Some(
            self.fill(
                Key::BoundNotice,
                &[
                    match target {
                        RecordTarget::Toggle => self.t(Key::RecordTargetToggle),
                        RecordTarget::Hold => self.t(Key::RecordTargetHold),
                    }
                    .to_string(),
                    label,
                ],
            ),
        );
        self.save_config();
    }

    fn clear_hold_hotkey(&mut self) {
        self.hold_hotkey.clear();
        self.daemon_hotkey_error = None;
        self.last_hold_hotkey_sync = Some(Instant::now());
        let _ = self.commands.send(Command::SetHoldHotkey(String::new()));
        self.notice = Some(self.t(Key::HoldDisabled).to_string());
        self.save_config();
    }

    fn request_toggle(&mut self, start: bool) {
        if start {
            match self.settings.to_settings() {
                Ok(settings) => {
                    self.notice = None;
                    self.pending_toggle = Some((true, Instant::now()));
                    let _ = self.commands.send(Command::Start(settings));
                }
                Err(error) => self.notice = Some(error),
            }
        } else {
            self.cancel_start_guard();
            self.notice = None;
            self.pending_toggle = Some((false, Instant::now()));
            let _ = self.commands.send(Command::Stop);
        }
    }

    #[cfg(not(windows))]
    fn request_quit(&mut self) {
        self.pending_toggle = None;
        self.notice = Some(self.t(Key::Quitting).to_string());
        let _ = self.commands.send(Command::QuitDaemon);
    }

    fn request_pause_resume(&mut self) {
        if !self.online {
            return;
        }
        self.notice = None;
        if self.paused {
            let _ = self.commands.send(Command::Resume);
        } else if self.enabled || self.starting {
            self.pending_toggle = None;
            let _ = self.commands.send(Command::Pause);
        }
    }

    fn session_reason_label(&self, reason: StopReason) -> String {
        let key = match reason {
            StopReason::Manual => Key::SessionReasonManual,
            StopReason::Limit => Key::SessionReasonLimit,
            StopReason::Hold => Key::SessionReasonHold,
            StopReason::Quit => Key::SessionReasonQuit,
            StopReason::Error => Key::SessionReasonError,
            StopReason::Timer => Key::SessionReasonTimer,
        };
        self.t(key).to_string()
    }

    fn format_session_row(&self, record: &config::SessionRecord) -> String {
        let clicks = group_digits(record.clicks);
        let elapsed = format_clock(record.elapsed_ms);
        let cps = format!("{:.1}", record.average_cps());
        let reason = self.session_reason_label(record.reason());
        self.fill(Key::SessionRow, &[clicks, elapsed, cps, reason])
    }

    fn session_eta_ms(&self) -> Option<u64> {
        estimate_eta_ms(
            self.session_clicks,
            self.settings.limit,
            self.actual_cps,
            self.settings.cps,
        )
    }

    /// Title, copy/clear actions and recent-session list shown in the unified
    /// top-bar history popover.
    fn draw_session_history_body(&mut self, ui: &mut Ui) {
        let mut copy = false;
        let mut clear = false;
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(i18n::title_case(self.t(Key::SessionSummaryTitle)))
                    .font(theme::sans_medium(10.0))
                    .color(theme::dim()),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(!self.sessions.is_empty(), |ui| {
                    if widgets::text_button(
                        ui,
                        self.t(Key::SessionCopy),
                        theme::muted(),
                        theme::accent(),
                    )
                    .on_hover_text(self.t(Key::SessionCopyHint))
                    .clicked()
                    {
                        copy = true;
                    }
                    ui.add_space(4.0);
                    if widgets::text_button(ui, self.t(Key::Clear), theme::dim(), theme::danger())
                        .on_hover_text(self.t(Key::SessionClearHint))
                        .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });
        ui.add_space(2.0);
        egui::Frame::new()
            .fill(theme::inset())
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(Margin::symmetric(10, 7))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.sessions.is_empty() {
                    ui.label(
                        RichText::new(self.t(Key::SessionEmpty))
                            .font(theme::sans(10.5))
                            .color(theme::muted()),
                    );
                } else {
                    for record in self.sessions.iter().rev() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(self.format_session_row(record))
                                    .font(theme::sans(10.5))
                                    .color(theme::text()),
                            )
                            .truncate(),
                        );
                    }
                }
            });
        if copy {
            let text = self
                .sessions
                .iter()
                .rev()
                .map(|record| self.format_session_row(record))
                .collect::<Vec<_>>()
                .join("\n");
            ui.ctx().copy_text(text);
            self.notice = Some(self.t(Key::SessionCopied).to_string());
        }
        if clear {
            self.sessions.clear();
            self.save_config();
            self.notice = Some(self.t(Key::SessionCleared).to_string());
        }
    }

    fn draw_header(&mut self, ui: &mut Ui) {
        let mut actions = HeaderActions::default();

        // One card holds the report, the power button and the layout switch.
        theme::card_show_compact(ui, |ui| {
            ui.set_width(ui.available_width());

            let controls = HeaderControls {
                gap: 4.0,
                show_settings: false,
                show_history: false,
                show_chat: false,
                pinned: always_on_top_supported(),
                can_pause: self.online && (self.enabled || self.paused),
                paused: self.paused,
            };
            let controls_width = controls.width();
            let controls_rect = egui::Rect::from_min_size(
                egui::pos2(ui.max_rect().right() - controls_width, ui.max_rect().top()),
                Vec2::new(controls_width, 30.0),
            );

            self.draw_hero(ui, controls_width + 10.0);
            actions = self.draw_header_controls(ui, controls_rect, controls);
        });

        if actions.toggle_layout {
            let simple = !self.simple_mode;
            self.set_simple_mode(ui.ctx(), simple);
        }
        if actions.toggle_pin {
            let enabled = !self.always_on_top;
            self.set_always_on_top(ui.ctx(), enabled);
        }
        if actions.pause_resume {
            self.request_pause_resume();
        }
    }

    /// Draws the shared top-right control cluster. Buttons are placed right to
    /// left and only present entries take a slot and a gap, so the reserved
    /// width always matches what is painted.
    fn draw_header_controls(
        &self,
        ui: &mut Ui,
        rect: egui::Rect,
        spec: HeaderControls,
    ) -> HeaderActions {
        let mut actions = HeaderActions::default();
        let mut controls = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::right_to_left(Align::Min)),
        );
        let mut placed = 0usize;
        let mut gap = |ui: &mut Ui| {
            if placed > 0 {
                ui.add_space(spec.gap);
            }
            placed += 1;
        };

        if spec.show_settings {
            gap(&mut controls);
            let label = i18n::title_case(self.t(Key::SettingsTitle));
            if widgets::settings_button(&mut controls, &label)
                .on_hover_text(self.t(Key::SettingsTitle))
                .clicked()
            {
                actions.toggle_settings = true;
            }
        }

        gap(&mut controls);
        let layout_label = layout_toggle_label(self.lang, self.simple_mode);
        if widgets::layout_toggle(&mut controls, &layout_label)
            .on_hover_text(self.t(Key::HintLayout))
            .clicked()
        {
            actions.toggle_layout = true;
        }

        if spec.pinned {
            gap(&mut controls);
            if widgets::pin_button(&mut controls, self.always_on_top)
                .on_hover_text(self.t(Key::RowAlwaysOnTop))
                .clicked()
            {
                actions.toggle_pin = true;
            }
        }

        if spec.show_history {
            gap(&mut controls);
            actions.history = Some(widgets::icon_button(
                &mut controls,
                widgets::Icon::History,
                self.t(Key::SessionSummaryTitle),
                false,
            ));
        }

        if spec.show_chat {
            gap(&mut controls);
            if widgets::icon_button(
                &mut controls,
                widgets::Icon::Chat,
                self.t(Key::ChatOpen),
                false,
            )
            .clicked()
            {
                actions.open_chat = true;
            }
        }

        if spec.can_pause {
            gap(&mut controls);
            let (icon, tooltip) = if spec.paused {
                (widgets::Icon::Play, self.t(Key::Resume))
            } else {
                (widgets::Icon::Pause, self.t(Key::Pause))
            };
            if widgets::icon_button(&mut controls, icon, tooltip, false).clicked() {
                actions.pause_resume = true;
            }
        }

        actions
    }

    /// Unified layout: a wide session bar on top and the merged target and
    /// click-parameter controls in two horizontal columns. Settings live in a
    /// centered modal instead of tabs.
    fn draw_unified_ui(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.set_max_width(ui.available_width().min(UNIFIED_CONTENT_WIDTH));
            self.draw_unified_top_bar(ui);
            ui.add_space(8.0);
            self.draw_unified_columns(ui);
        });
    }

    fn draw_unified_top_bar(&mut self, ui: &mut Ui) {
        let mut actions = HeaderActions::default();

        theme::card_show_compact(ui, |ui| {
            ui.set_width(ui.available_width());

            let controls = HeaderControls {
                gap: 5.0,
                show_settings: true,
                show_history: true,
                show_chat: self.chat_experimental,
                pinned: always_on_top_supported(),
                can_pause: self.online && (self.enabled || self.paused),
                paused: self.paused,
            };
            let controls_width = controls.width();
            let controls_rect = egui::Rect::from_min_size(
                egui::pos2(ui.max_rect().right() - controls_width, ui.max_rect().top()),
                Vec2::new(controls_width, 30.0),
            );

            self.draw_hero(ui, controls_width + 10.0);
            self.draw_unified_metrics(ui);
            actions = self.draw_header_controls(ui, controls_rect, controls);
        });

        if actions.toggle_settings {
            self.settings_open = !self.settings_open;
        }
        if actions.toggle_layout {
            self.set_simple_mode(ui.ctx(), true);
        }
        if actions.toggle_pin {
            let enabled = !self.always_on_top;
            self.set_always_on_top(ui.ctx(), enabled);
        }
        if actions.open_chat {
            self.open_chat(ui.ctx());
        }
        if actions.pause_resume {
            self.request_pause_resume();
        }

        if let Some(response) = actions.history {
            egui::Popup::from_toggle_button_response(&response)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .align(egui::RectAlign::BOTTOM_END)
                .gap(6.0)
                .frame(theme::card())
                .width(360.0)
                .show(|ui| {
                    ui.set_width(ui.available_width());
                    self.draw_session_history_body(ui);
                });
        }
    }

    /// Compact metrics grid for the unified top bar. Two rows of three keep
    /// the labels readable in every language while exposing the full session
    /// picture: rate, progress, elapsed time, countdown/ETA, clicks left and
    /// the active profile.
    fn draw_unified_metrics(&self, ui: &mut Ui) {
        ui.add_space(5.0);
        egui::Frame::new()
            .fill(theme::inset())
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(Margin::symmetric(12, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let active = self.online && self.enabled;
                let paused = self.online && self.paused;
                let timer_remaining = ((active || paused) && self.deadline_left_ms > 0)
                    .then_some(self.deadline_left_ms);
                let eta_remaining = active
                    .then(|| {
                        timer_remaining
                            .is_none()
                            .then(|| self.session_eta_ms())
                            .flatten()
                    })
                    .flatten();
                let limit = self.settings.limit;
                let session = group_digits(self.session_clicks);
                let session_unit = if limit > 0 {
                    format!("/ {}", group_digits(limit))
                } else {
                    self.t(Key::UnitPieces).to_string()
                };
                let progress = (limit > 0)
                    .then(|| (self.session_clicks as f64 / limit as f64).clamp(0.0, 1.0) as f32);
                let (time_label, time_value, time_unit, time_progress) =
                    if let Some(remaining) = timer_remaining {
                        let total = self
                            .daemon_settings
                            .map(|settings| settings.duration.as_millis() as u64)
                            .filter(|&total| remaining <= total)
                            .unwrap_or(0);
                        let unit = if total > 0 {
                            format!("/ {}", format_clock(total))
                        } else {
                            String::new()
                        };
                        let progress = (total > 0).then(|| {
                            (total.saturating_sub(remaining) as f32 / total as f32).clamp(0.0, 1.0)
                        });
                        (
                            self.t(Key::MetricTimeLeft).to_string(),
                            format_clock(remaining),
                            unit,
                            progress,
                        )
                    } else if let Some(remaining) = eta_remaining {
                        (
                            self.t(Key::MetricEta).to_string(),
                            format_clock(remaining),
                            String::new(),
                            None,
                        )
                    } else {
                        (
                            self.t(Key::MetricTimeLeft).to_string(),
                            "—".to_string(),
                            String::new(),
                            None,
                        )
                    };
                let remaining = if limit > 0 {
                    (
                        group_digits(limit.saturating_sub(self.session_clicks)),
                        self.t(Key::UnitPieces).to_string(),
                    )
                } else {
                    ("—".to_string(), String::new())
                };
                let profile = elide(&self.profile_label(&self.active_profile), 16);

                ui.columns(3, |columns| {
                    compact_metric(
                        &mut columns[0],
                        self.t(Key::MetricCps),
                        &format!("{:.0}", self.actual_cps),
                        "CPS",
                        active,
                        None,
                    );
                    compact_metric(
                        &mut columns[1],
                        self.t(if self.settings.mode == ClickMode::Keys {
                            Key::MetricKeyPresses
                        } else {
                            Key::MetricSession
                        }),
                        &session,
                        &session_unit,
                        false,
                        progress,
                    );
                    compact_metric(
                        &mut columns[2],
                        self.t(Key::MetricElapsed),
                        &format_clock(self.session_elapsed_ms),
                        "",
                        false,
                        None,
                    );
                });
                ui.add_space(4.0);
                ui.columns(3, |columns| {
                    compact_metric(
                        &mut columns[0],
                        &time_label,
                        &time_value,
                        &time_unit,
                        false,
                        time_progress,
                    );
                    compact_metric(
                        &mut columns[1],
                        self.t(Key::MetricRemaining),
                        &remaining.0,
                        &remaining.1,
                        false,
                        None,
                    );
                    compact_metric_text(&mut columns[2], self.t(Key::MetricProfile), &profile);
                });
            });
    }

    fn draw_unified_columns(&mut self, ui: &mut Ui) {
        let gap = UNIFIED_COLUMN_GAP;
        let width = ui.available_width();
        let height = ui.available_height().min(UNIFIED_CONTENT_HEIGHT);
        let column_width = ((width - gap) / 2.0).max(240.0);
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(
                Vec2::new(column_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column_width);
                    self.draw_unified_panel(ui, "targets", Self::draw_unified_targets);
                },
            );
            ui.allocate_ui_with_layout(
                Vec2::new(column_width, height),
                Layout::top_down(Align::Min),
                |ui| {
                    ui.set_width(column_width);
                    self.draw_unified_panel(ui, "parameters", Self::draw_clicks_controls);
                },
            );
        });
    }

    fn draw_unified_panel(
        &mut self,
        ui: &mut Ui,
        salt: &'static str,
        body: fn(&mut Self, &mut Ui),
    ) {
        theme::card_show_compact(ui, |ui| {
            ui.set_width(ui.available_width());
            let full_height = ui.available_height();
            ui.set_min_height(full_height);
            let body_height = (full_height - 2.0).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt(("unified_column_scroll", salt))
                .max_height(body_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    body(self, ui);
                });
        });
    }

    /// True while a dialog/modal layer sits above the unified settings drawer.
    /// Escape then belongs to that topmost layer, not the drawer.
    fn overlay_modal_open(&self) -> bool {
        let base = self.profile_dialog.is_some()
            || self.config_dialog.is_some()
            || self.theme_gallery
            || self.theme_editor.is_some()
            || self.theme_delete.is_some()
            || self.theme_dialog.is_some()
            || self.file_picker.is_some()
            || self.chat.open
            || self.confirm_update
            || self.confirm_defaults
            || self.confirm_profile_delete;
        #[cfg(not(windows))]
        let open = base || self.confirm_quit;
        #[cfg(windows)]
        let open = base;
        open
    }

    fn draw_unified_settings(&mut self, ctx: &egui::Context) {
        if !self.settings_open {
            return;
        }
        // Escape belongs to the topmost dialog. While another modal is open we
        // must not consume it while lowering the settings modal first.
        let blocked_by_modal = self.overlay_modal_open();
        let offline_reason = self.offline_reason.clone();
        let (close, quit, _, _) = show_settings_modal(
            ctx,
            self.lang,
            blocked_by_modal,
            settings_has_daemon_footer(),
            self.online,
            offline_reason.as_deref(),
            |ui, body_height, wide| {
                if wide {
                    ui.horizontal(|ui| {
                        let sidebar_inner = body_height - 20.0;
                        ui.allocate_ui_with_layout(
                            Vec2::new(SETTINGS_SIDEBAR_WIDTH, body_height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(SETTINGS_SIDEBAR_WIDTH);
                                ui.set_min_height(body_height);
                                egui::Frame::new()
                                    .fill(theme::inset())
                                    .corner_radius(egui::CornerRadius::same(14))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.set_min_height(sidebar_inner);
                                        self.draw_settings_sidebar(ui, sidebar_inner);
                                    });
                            },
                        );
                        ui.add_space(11.0);
                        let content_width = ui.available_width().max(120.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(content_width, body_height),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(content_width);
                                ui.set_min_height(body_height);
                                egui::ScrollArea::vertical()
                                    .id_salt("unified_settings_scroll")
                                    .max_height(body_height)
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        self.draw_settings_content(ui, true, body_height);
                                        ui.add_space(10.0);
                                    });
                            },
                        );
                    });
                } else {
                    let body_top = ui.cursor().top();
                    self.draw_settings_search_field(ui);
                    ui.add_space(8.0);
                    self.draw_settings_narrow_tabs(ui);
                    ui.add_space(6.0);
                    theme::rule(ui);
                    ui.add_space(8.0);
                    let chrome_height = ui.cursor().top() - body_top;
                    let content_height =
                        (body_height - chrome_height).max(SETTINGS_MIN_SCROLL_HEIGHT);
                    egui::ScrollArea::vertical()
                        .id_salt("unified_settings_scroll")
                        .max_height(content_height)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            self.draw_settings_content(ui, false, content_height);
                            ui.add_space(8.0);
                        });
                }
            },
        );

        if close {
            self.settings_open = false;
            self.settings_search.clear();
        }
        #[cfg(not(windows))]
        if quit {
            self.settings_open = false;
            self.confirm_quit = true;
        }
        #[cfg(windows)]
        let _ = quit;
    }

    fn draw_settings_search_field(&mut self, ui: &mut Ui) {
        let hint = self.t(Key::SettingsSearch);
        let response = widgets::text_field(ui, &mut self.settings_search, hint);
        if ui
            .ctx()
            .input(|input| input.modifiers.command && input.key_pressed(egui::Key::F))
        {
            response.request_focus();
        }
    }

    fn draw_settings_sidebar(&mut self, ui: &mut Ui, height: f32) {
        let top = ui.cursor().top();
        self.draw_settings_search_field(ui);
        ui.add_space(10.0);
        let used = ui.cursor().top() - top;
        let nav_height = settings_sidebar_nav_height(height, used);
        egui::ScrollArea::vertical()
            .id_salt("settings_sidebar_scroll")
            .max_height(nav_height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for tab in SettingsTab::ALL {
                    let label = i18n::title_case(self.t(tab.label_key()));
                    let hint = self.t(tab.description_key());
                    if settings_nav_item(ui, &label, hint, self.settings_tab == tab) {
                        self.settings_tab = tab;
                        self.settings_search.clear();
                    }
                    ui.add_space(4.0);
                }
            });
        draw_settings_sidebar_footer(ui, top, height, self.t(Key::RowVersion));
    }

    fn draw_settings_narrow_tabs(&mut self, ui: &mut Ui) {
        let mut selected = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
            for tab in SettingsTab::ALL {
                let label = i18n::title_case(self.t(tab.label_key()));
                if theme_filter_chip(ui, &label, self.settings_tab == tab) {
                    selected = Some(tab);
                }
            }
        });
        if let Some(tab) = selected {
            self.settings_tab = tab;
            self.settings_search.clear();
        }
    }

    fn draw_settings_content(&mut self, ui: &mut Ui, framed: bool, min_height: f32) {
        let query = self.settings_search.trim().to_string();
        if !query.is_empty() {
            if framed {
                let card_min_height = (min_height - 66.0).max(180.0);
                theme::card_show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height((card_min_height - 22.0).max(120.0));
                    self.draw_settings_search_results(ui, &query);
                });
            } else {
                self.draw_settings_search_results(ui, &query);
            }
            return;
        }
        let label = i18n::title_case(self.t(self.settings_tab.label_key()));
        modal_heading(ui, &label, 19.0);
        ui.add_space(3.0);
        ui.add(
            egui::Label::new(
                RichText::new(self.t(self.settings_tab.description_key()))
                    .font(theme::sans(11.5))
                    .color(theme::muted()),
            )
            .wrap(),
        );
        ui.add_space(10.0);
        if framed {
            let card_min_height = (min_height - 66.0).max(180.0);
            theme::card_show(ui, |ui| {
                ui.set_width(ui.available_width());
                let content_top = ui.cursor().top();
                self.draw_settings_tab_body(ui);
                let body_height = ui.cursor().top() - content_top;
                let inner_height = (card_min_height - 22.0).max(140.0);
                let footer_height = 30.0;
                ui.add_space((inner_height - body_height - footer_height).max(6.0));
                row_divider(ui);
                ui.add_space(5.0);
                ui.label(
                    RichText::new(self.t(Key::NoticeAutoApply))
                        .font(theme::sans(10.0))
                        .color(theme::dim()),
                );
            });
        } else {
            self.draw_settings_tab_body(ui);
        }
    }

    fn draw_settings_tab_body(&mut self, ui: &mut Ui) {
        match self.settings_tab {
            SettingsTab::Hotkeys => self.draw_hotkeys_tab(ui),
            SettingsTab::Interface => self.draw_interface_tab(ui),
            SettingsTab::Behavior => self.draw_behavior_tab(ui),
            SettingsTab::Updates => self.draw_update_section(ui),
            SettingsTab::System => self.draw_system_tab(ui),
        }
    }

    fn settings_entries(&self) -> Vec<SettingEntry> {
        let mut entries = Vec::with_capacity(18);
        let mut push = |tab: SettingsTab, title: Key, hint: Key| {
            entries.push(SettingEntry { tab, title, hint });
        };

        #[cfg(not(windows))]
        if crate::backend::hotkey_supported() {
            push(
                SettingsTab::Hotkeys,
                Key::RowToggleHotkey,
                Key::HintToggleHotkey,
            );
            push(
                SettingsTab::Hotkeys,
                Key::RowHoldHotkey,
                Key::HintHoldHotkey,
            );
        } else {
            push(SettingsTab::Hotkeys, Key::RowGlobal, Key::HintGlobal);
        }
        #[cfg(windows)]
        {
            push(
                SettingsTab::Hotkeys,
                Key::RowToggleHotkey,
                Key::HintToggleHotkey,
            );
            push(
                SettingsTab::Hotkeys,
                Key::RowHoldHotkey,
                Key::HintHoldHotkey,
            );
        }

        push(SettingsTab::Interface, Key::RowLanguage, Key::HintLanguage);
        push(
            SettingsTab::Interface,
            Key::RowInterfaceScale,
            Key::HintInterfaceScale,
        );
        push(SettingsTab::Interface, Key::RowTheme, Key::HintTheme);
        push(
            SettingsTab::Interface,
            Key::RowRandomTheme,
            Key::HintRandomTheme,
        );
        push(
            SettingsTab::Interface,
            Key::RowReduceMotion,
            Key::HintReduceMotion,
        );
        push(
            SettingsTab::Interface,
            Key::RowHighContrast,
            Key::HintHighContrast,
        );
        if theme::glass() {
            push(
                SettingsTab::Interface,
                Key::RowGlassOpacity,
                Key::HintGlassOpacity,
            );
        }

        if always_on_top_supported() {
            push(
                SettingsTab::Behavior,
                Key::RowAlwaysOnTop,
                Key::HintAlwaysOnTop,
            );
        }
        if crate::autostart::SUPPORTED {
            push(SettingsTab::Behavior, Key::RowAutostart, Key::HintAutostart);
        }
        if super::tray::SUPPORTED {
            push(
                SettingsTab::Behavior,
                Key::RowMinimizeTray,
                Key::HintMinimizeTray,
            );
        }

        push(SettingsTab::Updates, Key::RowVersion, Key::HintUpdates);
        push(
            SettingsTab::Updates,
            Key::UpdateCheckOnStart,
            Key::UpdateCheckOnStartHint,
        );
        push(SettingsTab::Updates, Key::UpdateAuto, Key::UpdateAutoHint);

        push(SettingsTab::System, Key::RowProfile, Key::HintProfile);
        push(
            SettingsTab::System,
            Key::ChatExperimental,
            Key::HintChatExperimental,
        );
        push(
            SettingsTab::System,
            Key::ConfigBackup,
            Key::ConfigBackupQuestion,
        );
        push(
            SettingsTab::System,
            Key::ConfigRestore,
            Key::ConfigRestoreQuestion,
        );
        push(SettingsTab::System, Key::DefaultsButton, Key::DefaultsText);
        entries
    }

    fn draw_settings_search_results(&mut self, ui: &mut Ui, query: &str) {
        let query = query.to_lowercase();
        let terms: Vec<&str> = query.split_whitespace().collect();
        let entries = self.settings_entries();
        let mut matches = Vec::new();
        for entry in entries {
            let title = i18n::tr(self.lang, entry.title);
            let hint = i18n::tr(self.lang, entry.hint);
            let tab = i18n::title_case(i18n::tr(self.lang, entry.tab.label_key()));
            if search_terms_match(&terms, title, hint, &tab) {
                matches.push(entry);
            }
        }

        let results_label = i18n::title_case(self.t(Key::SettingsSearchResults));
        modal_heading(ui, &results_label, 15.0);
        ui.add_space(8.0);
        if matches.is_empty() {
            ui.add_space(10.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::SettingsSearchEmpty))
                        .font(theme::sans(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            return;
        }

        let mut selected = None;
        for entry in matches {
            let title = i18n::tr(self.lang, entry.title);
            let hint = i18n::tr(self.lang, entry.hint);
            let tab = i18n::title_case(i18n::tr(self.lang, entry.tab.label_key()));
            let subtitle = format!("{tab} · {hint}");
            if settings_search_result_row(ui, title, &subtitle) {
                selected = Some(entry.tab);
            }
            ui.add_space(2.0);
        }
        if let Some(tab) = selected {
            self.settings_tab = tab;
            self.settings_search.clear();
        }
    }

    /// Chooses the label column shared by the rows of the current view. The
    /// widest label the view can show sets the column, so all sliders in that
    /// view have the same width and no row wastes space on a wider column than
    /// the current language needs.
    fn set_row_label_width(&self, ui: &mut Ui, keys: &[Key]) {
        let mut hasher = DefaultHasher::new();
        self.lang.hash(&mut hasher);
        keys.hash(&mut hasher);
        let signature = hasher.finish();
        let cached = ui.data_mut(|data| {
            data.get_temp_mut_or_default::<HashMap<u64, f32>>(egui::Id::new(ROW_LABEL_WIDTHS))
                .get(&signature)
                .copied()
        });
        let width = match cached {
            Some(width) => width,
            None => {
                let mut width = 0.0_f32;
                for &key in keys {
                    let galley = ui.painter().layout(
                        self.row_title(key).into_owned(),
                        theme::sans_medium(13.0),
                        theme::text(),
                        LABEL_WIDTH,
                    );
                    width = width.max(galley.size().x);
                }
                let width = width.clamp(24.0, LABEL_WIDTH);
                ui.data_mut(|data| {
                    data.get_temp_mut_or_default::<HashMap<u64, f32>>(egui::Id::new(
                        ROW_LABEL_WIDTHS,
                    ))
                    .insert(signature, width);
                });
                width
            }
        };
        ui.data_mut(|data| {
            data.insert_temp(egui::Id::new(ROW_LABEL_WIDTH), width);
        });
    }

    fn draw_simple_body(&mut self, ui: &mut Ui) {
        // The report card is drawn by `draw_header`; this card keeps only the
        // compact controls. Notices are folded into the hero subtitle in
        // Simple mode so the controls always fit inside the compact window.
        match self.settings.mode {
            ClickMode::Keys => {
                self.set_row_label_width(ui, &[Key::RowKey, Key::RowSpeed]);
            }
            ClickMode::Random => {
                self.set_row_label_width(ui, &[Key::RowButton, Key::RowRandomInterval]);
            }
            ClickMode::Hold => {
                self.set_row_label_width(ui, &[Key::RowButton]);
            }
            _ => {
                self.set_row_label_width(ui, &[Key::RowButton, Key::RowSpeed]);
            }
        }
        theme::card_show(ui, |ui| {
            ui.set_width(ui.available_width());
            let mut draft = self.settings;
            let mut changed = false;

            if draft.mode == ClickMode::Keys {
                // Keys mode has no mouse button; show the configured key
                // instead so Simple mode still describes what will be sent.
                let label = draft.key.label();
                let _ = compact_choice_row(
                    ui,
                    self.t(Key::RowKey),
                    self.t(Key::HintKeyReadOnly),
                    |ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(&label)
                                    .font(theme::mono_medium(12.0))
                                    .color(theme::text()),
                            );
                        });
                        false
                    },
                );
            } else {
                changed |= compact_stacked_choice_row(
                    ui,
                    self.t(Key::RowButton),
                    self.t(Key::HintButton),
                    |ui| {
                        let options = self.button_options();
                        widgets::segmented(ui, "simple_mouse_button", &mut draft.button, &options)
                    },
                );
            }

            ui.add_space(4.0);
            changed |= if draft.mode == ClickMode::Random {
                compact_slider_row_simple(
                    ui,
                    &self.row_title(Key::RowRandomInterval),
                    self.t(Key::HintRandomInterval),
                    &mut draft.random_interval_ms,
                    SliderSpec {
                        range: MIN_RANDOM_INTERVAL_MS as f64..=MAX_RANDOM_INTERVAL_MS as f64,
                        step: 1.0,
                        decimals: 0,
                    },
                )
            } else if draft.mode == ClickMode::Hold {
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(Key::HintHoldMode))
                            .font(theme::sans(10.0))
                            .color(theme::muted()),
                    )
                    .wrap(),
                );
                false
            } else {
                let speed_hint = if draft.mode == ClickMode::Keys {
                    self.t(Key::HintKeyRate)
                } else {
                    self.t(Key::HintSpeed)
                };
                compact_slider_row_simple(
                    ui,
                    &self.row_title(Key::RowSpeed),
                    speed_hint,
                    &mut draft.cps,
                    SliderSpec {
                        range: 1.0..=1000.0,
                        step: 1.0,
                        decimals: 0,
                    },
                )
            };

            if changed {
                self.settings = draft;
                self.mark_dirty();
            }
        });
    }

    fn stopped_hint(&self) -> String {
        // The hero already says "Clicks stopped", so do not repeat an
        // imperative hint. A short readiness word keeps the second line from
        // collapsing while still reading as status rather than instruction.
        #[cfg(windows)]
        let key = Key::NoticeReady;
        #[cfg(not(windows))]
        let key = if self.online {
            Key::NoticeReady
        } else {
            Key::HeroDaemonAuto
        };

        i18n::title_case(self.t(key))
    }

    fn draw_hero(&mut self, ui: &mut Ui, right_inset: f32) {
        let active = self.online && self.enabled;
        let pending = self.pending_toggle.map(|(start, _)| start);
        let (title, description) = if let Some(start) = pending {
            (
                if start {
                    self.t(Key::HeroStarting)
                } else {
                    self.t(Key::HeroStopping)
                }
                .to_string(),
                self.t(Key::HeroWaitDaemon).to_string(),
            )
        } else if self.paused {
            (
                self.t(Key::HeroPausedTitle).to_string(),
                self.t(Key::HeroPausedText).to_string(),
            )
        } else if self.start_guard.is_some() {
            (
                self.t(Key::HeroMovePointer).to_string(),
                self.t(Key::StartGuardText).to_string(),
            )
        } else if self.starting {
            (
                self.fill(
                    Key::HeroDelayTitle,
                    &[format!("{:.0}", self.delay_left_ms as f64 / 1000.0)],
                ),
                self.t(Key::HeroDelayText).to_string(),
            )
        } else if active && self.settings.mode == ClickMode::Hold {
            (
                self.t(Key::HeroButtonHeldTitle).to_string(),
                self.t(Key::HeroButtonHeldText).to_string(),
            )
        } else if self.hold_active {
            (
                self.t(Key::HeroHoldTitle).to_string(),
                self.t(Key::HeroHoldText).to_string(),
            )
        } else if active {
            let keys = self.settings.mode == ClickMode::Keys;
            let description = if self.settings.limit > 0 {
                self.fill(
                    if keys {
                        Key::HeroKeyProgress
                    } else {
                        Key::HeroSessionProgress
                    },
                    &[
                        group_digits(self.session_clicks),
                        group_digits(self.settings.limit),
                    ],
                )
            } else if keys {
                self.t(Key::HeroKeysDescription).to_string()
            } else if self.settings.mode == ClickMode::Sequence {
                self.fill(
                    Key::HeroSequenceClicks,
                    &[self.settings.point_count().to_string()],
                )
            } else if self.settings.mode == ClickMode::Random {
                self.t(Key::HeroRandomClicks).to_string()
            } else if self.settings.target.is_some() {
                self.t(Key::HeroTargetClicks).to_string()
            } else {
                self.t(Key::HeroCursorClicks).to_string()
            };
            (
                self.t(if keys {
                    Key::HeroKeysActive
                } else {
                    Key::HeroClicking
                })
                .to_string(),
                description,
            )
        } else if self.stop_reason == Some(StopReason::Timer) {
            (
                self.t(Key::HeroTimeDone).to_string(),
                self.fill(
                    if self.settings.mode == ClickMode::Keys {
                        Key::HeroKeyTimeText
                    } else {
                        Key::HeroTimeText
                    },
                    &[group_digits(self.session_clicks)],
                ),
            )
        } else if self.stop_reason == Some(StopReason::Limit) {
            (
                self.t(Key::HeroLimitDone).to_string(),
                self.fill(
                    if self.settings.mode == ClickMode::Keys {
                        Key::HeroKeyLimitText
                    } else {
                        Key::HeroLimitText
                    },
                    &[group_digits(self.session_clicks)],
                ),
            )
        } else {
            (
                self.t(if self.settings.mode == ClickMode::Keys {
                    Key::HeroKeysStopped
                } else {
                    Key::HeroStopped
                })
                .to_string(),
                self.stopped_hint().to_string(),
            )
        };

        let timer_note = if self.simple_mode && (active || self.starting || self.paused) {
            if self.deadline_left_ms > 0 {
                Some(self.fill(Key::HeroTimeLeft, &[format_clock(self.deadline_left_ms)]))
            } else if active {
                self.session_eta_ms()
                    .map(|eta| self.fill(Key::HeroTimeLeft, &[format_clock(eta)]))
            } else {
                None
            }
        } else {
            None
        };
        // Notices and errors live right under the headline in the hero
        // subtitle so they never push the controls around or need a separate
        // strip in any layout.
        let notice = if self.notice_visible() {
            let (tone, label, text) = self.notice_data();
            let mut text = format!("{label} · {text}");
            if let Some(note) = &timer_note {
                text = format!("{text} · {note}");
            }
            Some((tone, text))
        } else {
            None
        };
        let description = match &notice {
            Some(_) => description,
            None => match &timer_note {
                Some(note) => format!("{note} · {description}"),
                None => description,
            },
        };

        let description_text = notice
            .as_ref()
            .map(|(_, text)| text.as_str())
            .unwrap_or(description.as_str());
        let description_color = notice.as_ref().map(|(tone, _)| *tone).unwrap_or_else(|| {
            if self.paused {
                theme::warning()
            } else {
                theme::muted()
            }
        });

        // The title bar already carries the product name. In the unified
        // header, use the freed headline for the global key hint and keep the
        // session state on the status line below it.
        let keybind_hint = if self.simple_mode {
            None
        } else {
            self.keybind_hint()
        };
        let display_title = keybind_hint.as_deref().unwrap_or(title.as_str());
        let show_keybind_hint = keybind_hint.is_some();
        let subtitle = if show_keybind_hint && notice.is_none() {
            format!("{title} · {description}")
        } else {
            description_text.to_string()
        };

        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let busy = pending.is_some() || self.start_guard.is_some();
            let response = widgets::power_button(ui, active, busy, 46.0);
            if response.clicked() && pending.is_none() {
                if self.start_guard.is_some() {
                    self.cancel_start_guard();
                } else if self.paused {
                    self.request_pause_resume();
                } else if active {
                    self.request_toggle(false);
                } else {
                    self.request_start();
                }
            }

            ui.add_space(12.0);
            // Only the headline has to avoid the layout switch in the
            // top-right corner. The status line sits below it and can use the
            // full width, which keeps normal hints from being cut off.
            let full_width = ui.available_width();
            let title_width = (full_width - right_inset).max(80.0);
            ui.allocate_ui_with_layout(
                Vec2::new(full_width, 46.0),
                Layout::top_down(Align::LEFT),
                |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.add_space(2.0);
                    let title_response = ui
                        .allocate_ui_with_layout(
                            Vec2::new(title_width, 22.0),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(display_title)
                                            .font(theme::sans_semibold(if show_keybind_hint {
                                                14.0
                                            } else {
                                                17.0
                                            }))
                                            .color(theme::text()),
                                    )
                                    .truncate(),
                                )
                            },
                        )
                        .inner;
                    let _ = title_response.on_hover_text(display_title);

                    ui.add_space(5.0);
                    let response = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let (dot, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot.center(), 3.0, description_color);

                            ui.add(
                                egui::Label::new(
                                    RichText::new(&subtitle)
                                        .font(theme::sans(11.5))
                                        .color(description_color),
                                )
                                .truncate(),
                            )
                        })
                        .inner;
                    if show_keybind_hint {
                        response.on_hover_text(&subtitle);
                    } else if let Some((_, text)) = &notice {
                        response.on_hover_text(text);
                    }
                },
            );
        });
    }

    fn keybind_hint(&self) -> Option<String> {
        format_keybind_hint(&self.hotkey, &self.hold_hotkey, self.lang)
    }

    fn notice_data(&self) -> (Color32, &'static str, Cow<'_, str>) {
        if let Some(error) = &self.daemon_error {
            return (
                theme::danger(),
                self.t(Key::NoticeError),
                Cow::Borrowed(error),
            );
        }
        if let Some(notice) = &self.notice {
            return (
                theme::warning(),
                self.t(Key::NoticeSystem),
                Cow::Borrowed(notice),
            );
        }
        if let Some(error) = &self.daemon_hotkey_error {
            return (
                theme::danger(),
                self.t(Key::NoticeHotkey),
                Cow::Borrowed(error),
            );
        }
        if self.starting {
            return (
                theme::warning(),
                self.t(Key::NoticeStart),
                Cow::Owned(self.fill(
                    Key::NoticeStartsIn,
                    &[format!("{:.0}", self.delay_left_ms as f64 / 1000.0)],
                )),
            );
        }
        if self.stop_reason == Some(StopReason::Timer) && !self.enabled {
            return (
                theme::warning(),
                self.t(Key::NoticeTime),
                Cow::Owned(self.fill(Key::NoticeTimeDone, &[group_digits(self.session_clicks)])),
            );
        }
        if self.stop_reason == Some(StopReason::Limit) && !self.enabled {
            return (
                theme::warning(),
                self.t(Key::NoticeLimit),
                Cow::Owned(self.fill(Key::NoticeLimitDone, &[group_digits(self.session_clicks)])),
            );
        }
        if !self.online {
            let detail = self
                .offline_reason
                .as_deref()
                .map(Cow::Borrowed)
                .unwrap_or_else(|| Cow::Borrowed(self.t(Key::NoticeDaemonDown)));
            return (theme::dim(), self.t(Key::NoticeDaemon), detail);
        }
        (
            theme::dim(),
            self.t(Key::NoticeReady),
            Cow::Borrowed(self.t(Key::NoticeAutoApply)),
        )
    }

    fn notice_visible(&self) -> bool {
        let (_, title, _) = self.notice_data();
        title != self.t(Key::NoticeReady)
    }

    /// Click-parameter controls for the right-hand unified column.
    fn draw_clicks_controls(&mut self, ui: &mut Ui) {
        // The mode-specific rows plus their hints should fit without scrolling
        // at the default window sizes. The card layout adds padding, so use the
        // compact rhythm below 600 px and let only the minimum-height window
        // scroll.
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        match self.settings.mode {
            ClickMode::Hold => {
                self.set_row_label_width(ui, &[Key::RowButton, Key::RowDuration, Key::RowDelay]);
            }
            ClickMode::Random => {
                self.set_row_label_width(
                    ui,
                    &[
                        Key::RowRandomInterval,
                        Key::RowButton,
                        Key::RowLimit,
                        Key::RowDuration,
                        Key::RowDelay,
                    ],
                );
            }
            ClickMode::Keys => {
                self.set_row_label_width(
                    ui,
                    &[
                        Key::RowSpeed,
                        Key::RowHold,
                        Key::RowJitter,
                        Key::RowLimit,
                        Key::RowDuration,
                        Key::RowDelay,
                    ],
                );
            }
            _ => {
                self.set_row_label_width(
                    ui,
                    &[
                        Key::RowSpeed,
                        Key::RowButton,
                        Key::RowHold,
                        Key::RowJitter,
                        Key::RowLimit,
                        Key::RowDuration,
                        Key::RowDelay,
                    ],
                );
            }
        }
        let mut draft = self.settings;
        let mut changed = false;
        let hold_mode = draft.mode == ClickMode::Hold;

        if hold_mode {
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::HintHoldMode))
                        .font(theme::sans(10.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
        } else if draft.mode == ClickMode::Random {
            let random_hint = format!(
                "{} {}",
                self.t(Key::HintRandomInterval),
                self.t(Key::HintRandomClicks)
            );
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowRandomInterval),
                &random_hint,
                &mut draft.random_interval_ms,
                SliderSpec {
                    range: MIN_RANDOM_INTERVAL_MS as f64..=MAX_RANDOM_INTERVAL_MS as f64,
                    step: 1.0,
                    decimals: 0,
                },
            );
        } else {
            let speed_hint = if draft.mode == ClickMode::Keys {
                self.t(Key::HintKeyRate).to_string()
            } else if draft.mode == ClickMode::Sequence {
                format!(
                    "{} {}",
                    self.t(Key::HintSpeed),
                    self.t(Key::SequenceSpeedHint)
                )
            } else {
                self.t(Key::HintSpeed).to_string()
            };
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowSpeed),
                &speed_hint,
                &mut draft.cps,
                SliderSpec {
                    range: 1.0..=1000.0,
                    step: 1.0,
                    decimals: 0,
                },
            );
        }

        if draft.mode != ClickMode::Keys {
            row_divider(ui);
            changed |= compact_stacked_choice_row(
                ui,
                self.t(Key::RowButton),
                self.t(Key::HintButton),
                |ui| {
                    let options = self.button_options();
                    widgets::segmented(ui, "mouse_button", &mut draft.button, &options)
                },
            );
        }

        row_divider(ui);
        if !hold_mode && draft.mode != ClickMode::Random {
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowHold),
                self.t(Key::HintHold),
                &mut draft.hold_ms,
                SliderSpec {
                    range: 1.0..=5000.0,
                    step: 1.0,
                    decimals: 0,
                },
            );

            row_divider(ui);
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowJitter),
                self.t(Key::HintJitter),
                &mut draft.jitter_pct,
                SliderSpec {
                    range: 0.0..=100.0,
                    step: 1.0,
                    decimals: 0,
                },
            );
        }

        if !hold_mode {
            if draft.mode != ClickMode::Random {
                row_divider(ui);
            }
            changed |= compact_integer_row(
                ui,
                &self.row_title(Key::RowLimit),
                self.t(Key::HintLimit),
                &mut draft.limit,
                0..=MAX_LIMIT,
            );
        }

        row_divider(ui);
        changed |= compact_integer_row(
            ui,
            &self.row_title(Key::RowDuration),
            self.t(Key::HintDuration),
            &mut draft.duration_secs,
            0..=MAX_DURATION_SECS,
        );

        row_divider(ui);
        changed |= compact_slider_row(
            ui,
            &self.row_title(Key::RowDelay),
            self.t(Key::HintDelay),
            &mut draft.delay_ms,
            SliderSpec {
                range: 0.0..=MAX_DELAY_MS,
                step: 10.0,
                decimals: 0,
            },
        );

        let period_ms = match draft.mode {
            ClickMode::Sequence => draft.point_interval_ms,
            ClickMode::Random => draft.random_interval_ms,
            ClickMode::Cursor | ClickMode::Point | ClickMode::Keys => 1000.0 / draft.cps.max(0.2),
            ClickMode::Hold => 1000.0,
        };
        let effective_hold = draft.hold_ms.min((period_ms - 0.2).max(0.1));
        let feedback = if !hold_mode
            && draft.mode != ClickMode::Random
            && draft.hold_ms > effective_hold + 0.001
        {
            Some((
                theme::warning(),
                self.fill(
                    Key::HintHoldClamped,
                    &[format_decimal(effective_hold.round(), 0)],
                ),
            ))
        } else if draft.duration_secs > 0 {
            Some((
                theme::muted(),
                self.fill(
                    Key::HintDurationOn,
                    &[format_clock(draft.duration_secs * 1000)],
                ),
            ))
        } else if !hold_mode && draft.limit > 0 {
            Some((
                theme::muted(),
                self.fill(Key::HintLimitOn, &[group_digits(draft.limit)]),
            ))
        } else {
            None
        };
        if let Some((color, text)) = feedback {
            ui.add_space(3.0);
            theme::notice_frame(color).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(RichText::new(text).font(theme::sans(10.5)).color(color))
                        .wrap(),
                );
            });
        }

        if changed {
            self.settings = draft;
            self.mark_dirty();
        }
    }

    /// Target and mode controls for the left-hand unified column. The panel
    /// heading already names the card, so no inner label is needed.
    fn draw_unified_targets(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        self.set_row_label_width(
            ui,
            &[
                Key::RowKey,
                Key::RowModifiers,
                Key::RowInterval,
                Key::RowPoints,
                Key::RowCoords,
                Key::RowSpread,
                Key::RowMulti,
            ],
        );
        let mut draft = self.settings;
        let mut changed = false;
        let mut pipette_target = None;
        let mut add_point = false;
        let mut remove_point = None;

        if let Some(combo) = self.poll_key_capture(ui.ctx()) {
            draft.key = combo;
            changed = true;
        }
        if draft.mode != ClickMode::Keys {
            self.recording_key = false;
        }

        let mut mode = draft.mode;
        let target_hint = match draft.mode {
            ClickMode::Cursor => format!(
                "{} · {}",
                self.t(Key::HintTarget),
                self.t(Key::CursorModeHint)
            ),
            ClickMode::Random => format!(
                "{} · {}",
                self.t(Key::HintTarget),
                self.t(Key::HintRandomMode)
            ),
            ClickMode::Hold => format!(
                "{} · {}",
                self.t(Key::HintTarget),
                self.t(Key::ModeHoldHint)
            ),
            ClickMode::Keys => self.t(Key::ModeKeysHint).to_string(),
            _ => self.t(Key::HintTarget).to_string(),
        };
        let mode_options = [
            (
                ClickMode::Cursor,
                i18n::title_case(self.t(Key::TargetCursor)),
            ),
            (ClickMode::Point, i18n::title_case(self.t(Key::TargetPoint))),
            (
                ClickMode::Sequence,
                i18n::title_case(self.t(Key::TargetSequence)),
            ),
            (
                ClickMode::Random,
                i18n::title_case(self.t(Key::TargetRandom)),
            ),
            (ClickMode::Hold, i18n::title_case(self.t(Key::TargetHold))),
            (ClickMode::Keys, i18n::title_case(self.t(Key::TargetKeys))),
        ];
        let mode_changed = widgets::choice_grid(ui, "click_mode", &mut mode, &mode_options);
        ui.add_space(4.0);
        let hint_response = ui.add(
            egui::Label::new(
                RichText::new(&target_hint)
                    .font(theme::sans(10.5))
                    .color(theme::muted()),
            )
            .wrap(),
        );
        let _ = hint_response.on_hover_text(&target_hint);
        if mode_changed {
            match mode {
                ClickMode::Point if draft.target.is_none() => {
                    draft.target = crate::backend::cursor_position().ok();
                }
                ClickMode::Sequence if draft.point_count() == 0 => {
                    // Leave the list empty: the user adds points with the
                    // eyedropper, and readiness asks for two before starting.
                }
                _ => {}
            }
            draft.mode = mode;
            changed = true;
        }

        if draft.mode == ClickMode::Keys {
            ui.add_space(6.0);
            let label = if self.recording_key {
                self.t(Key::KeyRecord).to_string()
            } else {
                draft.key.label()
            };
            let key_row = ui.horizontal(|ui| {
                row_surface(ui, ROW_HEIGHT);
                ui.spacing_mut().item_spacing.x = 6.0;
                let _ = row_label_bare(ui, self.t(Key::RowKey), ROW_HEIGHT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let response = widgets::text_button(
                        ui,
                        &label,
                        theme::muted(),
                        if self.recording_key {
                            theme::accent()
                        } else {
                            theme::text()
                        },
                    );
                    if response.clicked() {
                        self.recording_key = true;
                    }
                });
            });
            let _ = key_row.response.on_hover_text(self.t(Key::HintKey));

            row_divider(ui);
            let modifiers_row = ui.horizontal(|ui| {
                row_surface(ui, ROW_HEIGHT);
                ui.spacing_mut().item_spacing.x = 8.0;
                let _ = row_label_bare(ui, self.t(Key::RowModifiers), ROW_HEIGHT);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut win = draft.key.win;
                    let mut shift = draft.key.shift;
                    let mut alt = draft.key.alt;
                    let mut ctrl = draft.key.ctrl;
                    let mut toggled = false;
                    toggled |= widgets::checkbox(ui, &mut win, "Win").clicked();
                    toggled |= widgets::checkbox(ui, &mut shift, "Shift").clicked();
                    toggled |= widgets::checkbox(ui, &mut alt, "Alt").clicked();
                    toggled |= widgets::checkbox(ui, &mut ctrl, "Ctrl").clicked();
                    if toggled {
                        draft.key.win = win;
                        draft.key.shift = shift;
                        draft.key.alt = alt;
                        draft.key.ctrl = ctrl;
                        changed = true;
                    }
                });
            });
            let _ = modifiers_row
                .response
                .on_hover_text(self.t(Key::HintModifiers));
        }

        let blocked = self.target_blocked_reason();
        let target_mode = matches!(draft.mode, ClickMode::Point | ClickMode::Sequence);
        if blocked.is_some() && target_mode {
            if let Some(reason) = blocked {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(reason))
                            .font(theme::sans(10.0))
                            .color(theme::warning()),
                    )
                    .wrap(),
                );
            }
        }

        if draft.mode == ClickMode::Point && draft.target.is_none() {
            draft.target = Some(crate::backend::cursor_position().unwrap_or(Point::new(0, 0)));
            changed = true;
        }

        if draft.mode == ClickMode::Sequence {
            ui.add_space(6.0);
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowInterval),
                self.t(Key::HintInterval),
                &mut draft.point_interval_ms,
                SliderSpec {
                    range: 1.0..=MAX_POINT_INTERVAL_MS as f64,
                    step: 1.0,
                    decimals: 0,
                },
            );

            ui.add_space(4.0);
            let points_row = ui.horizontal(|ui| {
                row_surface(ui, ROW_HEIGHT);
                ui.spacing_mut().item_spacing.x = 6.0;
                let _ = row_label_bare(ui, self.t(Key::RowPoints), ROW_HEIGHT);

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let enabled = draft.point_count() < MAX_POINTS;
                    ui.add_enabled_ui(enabled, |ui| {
                        if widgets::text_button(
                            ui,
                            self.t(Key::AddPoint),
                            theme::muted(),
                            theme::accent(),
                        )
                        .clicked()
                        {
                            add_point = true;
                        }
                    });
                    ui.label(
                        RichText::new(format!("{} / {}", draft.point_count(), MAX_POINTS))
                            .font(theme::mono(9.0))
                            .color(theme::dim()),
                    );
                });
            });
            let _ = points_row.response.on_hover_text(self.t(Key::HintPoints));

            if draft.point_count() == 0 {
                ui.add_space(2.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(Key::PointsEmpty))
                            .font(theme::sans(10.0))
                            .color(theme::muted()),
                    )
                    .wrap(),
                );
            }

            for index in 0..draft.point_count() {
                let Some(mut point) = draft.point_at(index) else {
                    continue;
                };
                let original = point;
                let active = self
                    .pipette
                    .as_ref()
                    .is_some_and(|pipette| pipette.target == PipetteTarget::Sequence(index));

                ui.horizontal(|ui| {
                    row_surface(ui, ROW_HEIGHT);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(
                        RichText::new(format!("{:02}", index + 1))
                            .font(theme::mono_medium(9.5))
                            .color(if active {
                                theme::accent()
                            } else {
                                theme::dim()
                            }),
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(blocked.is_none(), |ui| {
                            let response = widgets::pipette_button(ui, active);
                            let response = response.on_hover_text(self.t(Key::PickHint));
                            if response.clicked() {
                                pipette_target = Some(PipetteTarget::Sequence(index));
                            }
                        });
                        if widgets::text_button(ui, "×", theme::dim(), theme::danger())
                            .on_hover_text(self.t(Key::RemovePoint))
                            .clicked()
                        {
                            remove_point = Some(index);
                        }

                        let remaining = ui.available_width();
                        ui.allocate_ui_with_layout(
                            Vec2::new(remaining, ROW_HEIGHT),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                changed |= widgets::coordinate_field(ui, &mut point.x, "X");
                                changed |= widgets::coordinate_field(ui, &mut point.y, "Y");
                            },
                        );
                    });
                });

                if point != original {
                    draft.set_point(index, point);
                    changed = true;
                }
            }
        } else if draft.mode == ClickMode::Point {
            if let Some(point) = &mut draft.target {
                ui.add_space(6.0);
                let active = self
                    .pipette
                    .as_ref()
                    .is_some_and(|pipette| pipette.target == PipetteTarget::Point);
                let mut point_value = *point;

                let coords_row = ui.horizontal(|ui| {
                    row_surface(ui, ROW_HEIGHT);
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let _ = row_label_bare(ui, self.t(Key::RowCoords), ROW_HEIGHT);

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.add_enabled_ui(blocked.is_none(), |ui| {
                            let response = widgets::pipette_button(ui, active);
                            let response = response.on_hover_text(self.t(Key::PickHint));
                            if response.clicked() {
                                pipette_target = Some(PipetteTarget::Point);
                            }
                        });
                        let remaining = ui.available_width();
                        ui.allocate_ui_with_layout(
                            Vec2::new(remaining, ROW_HEIGHT),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                changed |= widgets::coordinate_field(ui, &mut point_value.x, "X");
                                changed |= widgets::coordinate_field(ui, &mut point_value.y, "Y");
                            },
                        );
                    });
                });
                let _ = coords_row.response.on_hover_text(self.t(Key::HintCoords));

                ui.add_space(3.0);
                let mut quick = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.add_enabled_ui(blocked.is_none(), |ui| {
                        if quick_button(ui, self.t(Key::QuickScreen), self.t(Key::QuickScreenHint))
                        {
                            quick = Some(QuickTarget::Screen);
                        }
                        if quick_button(ui, self.t(Key::QuickWindow), self.t(Key::QuickWindowHint))
                        {
                            quick = Some(QuickTarget::Window);
                        }
                    });
                    if quick_button(ui, self.t(Key::QuickPaste), self.t(Key::QuickPasteHint)) {
                        quick = Some(QuickTarget::Paste);
                    }
                    if quick_button(ui, self.t(Key::QuickCopy), self.t(Key::QuickCopyHint)) {
                        quick = Some(QuickTarget::Copy);
                    }
                });

                if let Some(target) = quick {
                    match target {
                        QuickTarget::Screen => match crate::backend::screen_center() {
                            Ok(center) => point_value = center,
                            Err(_) => {
                                self.notice = Some(self.t(Key::QuickUnavailable).to_string());
                            }
                        },
                        QuickTarget::Window => match crate::backend::active_window_center() {
                            Ok(center) => point_value = center,
                            Err(_) => {
                                self.notice = Some(self.t(Key::QuickWindowFocus).to_string());
                            }
                        },
                        QuickTarget::Paste => {
                            self.pending_paste_at = Some(Instant::now());
                            ui.ctx()
                                .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                        }
                        QuickTarget::Copy => {
                            ui.ctx().copy_text(format_point(point_value));
                            self.notice = Some(self.t(Key::QuickCopied).to_string());
                        }
                    }
                }

                if point_value != *point {
                    *point = point_value;
                    changed = true;
                }
            }
        }

        if matches!(
            draft.mode,
            ClickMode::Point | ClickMode::Sequence | ClickMode::Random
        ) {
            ui.add_space(6.0);
            changed |= compact_slider_row(
                ui,
                &self.row_title(Key::RowSpread),
                self.t(Key::HintSpread),
                &mut draft.spread_px,
                SliderSpec {
                    range: 0.0..=MAX_SPREAD_PX as f64,
                    step: 1.0,
                    decimals: 0,
                },
            );
        }

        if !matches!(
            draft.mode,
            ClickMode::Random | ClickMode::Hold | ClickMode::Keys
        ) {
            ui.add_space(6.0);

            let mut multi = draft.multi_click;
            let multi_hint = format!("{} {}", self.t(Key::HintMulti), self.t(Key::MultiHint));
            let multi_changed = compact_choice_row(ui, self.t(Key::RowMulti), &multi_hint, |ui| {
                let options = [
                    (1, i18n::title_case(self.t(Key::MultiOne))),
                    (2, i18n::title_case(self.t(Key::MultiDouble))),
                    (3, i18n::title_case(self.t(Key::MultiTriple))),
                ];
                widgets::segmented(ui, "multi_click", &mut multi, &options)
            });
            if multi_changed {
                draft.multi_click = multi;
                changed = true;
            }
        }

        if let Some(index) = remove_point {
            draft.remove_point(index);
            changed = true;
            if self
                .pipette
                .as_ref()
                .is_some_and(|pipette| pipette.target == PipetteTarget::Sequence(index))
            {
                self.pipette = None;
            }
        }

        if changed {
            self.settings = draft;
            self.mark_dirty();
        }

        if add_point {
            self.add_sequence_point();
        } else if let Some(target) = pipette_target {
            self.start_pipette(target);
        }
    }

    fn profile_label(&self, active: &ActiveProfile) -> String {
        match active {
            ActiveProfile::Preset(preset) => self.t(preset.label_key()).to_string(),
            ActiveProfile::User(name) => name.clone(),
        }
    }

    fn active_profile_settings(&self) -> Option<Settings> {
        match &self.active_profile {
            ActiveProfile::Preset(preset) => Some(preset.settings()),
            ActiveProfile::User(name) => self
                .profiles
                .iter()
                .find(|profile| profile.name.eq_ignore_ascii_case(name))
                .map(|profile| profile.settings),
        }
    }

    fn profile_modified(&self) -> bool {
        let Ok(current) = self.settings.to_settings() else {
            return true;
        };
        match self.active_profile_settings() {
            Some(saved) => !current.equivalent(&saved),
            None => true,
        }
    }

    fn button_options(&self) -> Vec<(Button, String)> {
        [
            (Button::Left, Key::ButtonLeft),
            (Button::Right, Key::ButtonRight),
            (Button::Middle, Key::ButtonMiddle),
            (Button::Back, Key::ButtonBack),
            (Button::Forward, Key::ButtonForward),
        ]
        .into_iter()
        .map(|(button, key)| (button, i18n::title_case(self.t(key))))
        .collect()
    }

    fn button_label(&self, button: Button) -> &'static str {
        self.t(match button {
            Button::Left => Key::ButtonLeft,
            Button::Right => Key::ButtonRight,
            Button::Middle => Key::ButtonMiddle,
            Button::Back => Key::ButtonBack,
            Button::Forward => Key::ButtonForward,
        })
    }

    fn profile_summary(&self) -> Option<String> {
        let settings = self.settings.to_settings().ok()?;
        Some(format!(
            "{} CPS · {} · {} ms",
            format_decimal(settings.cps, 0),
            i18n::title_case(self.button_label(settings.button)),
            format_decimal(settings.hold_ms(), 0)
        ))
    }

    fn select_profile(&mut self, active: ActiveProfile) {
        let settings = match &active {
            ActiveProfile::Preset(preset) => preset.settings(),
            ActiveProfile::User(name) => {
                let Some(profile) = self
                    .profiles
                    .iter()
                    .find(|profile| profile.name.eq_ignore_ascii_case(name))
                else {
                    return;
                };
                profile.settings
            }
        };

        self.settings = settings.into();
        self.active_profile = active;
        self.mark_dirty();
        let label = self.profile_label(&self.active_profile);
        self.notice = Some(self.fill(Key::ProfileApplied, &[label]));
    }

    fn open_chat(&mut self, ctx: &egui::Context) {
        if !self.chat_experimental {
            return;
        }
        self.chat.open = true;
        self.chat.error = None;
        if self.chat.history.is_empty() {
            self.chat
                .history
                .push(ChatMessage::assistant(chat::welcome(self.lang)));
        }
        self.start_chat_training(ctx);
    }

    fn start_chat_training(&mut self, ctx: &egui::Context) {
        if self.chat.bot.is_some() || self.chat.training.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        let repaint = ctx.clone();
        let spawned = thread::Builder::new()
            .name("v-autoclicker-chat-train".to_string())
            .spawn(move || {
                let result = std::panic::catch_unwind(ChatBot::train)
                    .map_err(|_| "the training thread panicked".to_string());
                let _ = sender.send(result);
                repaint.request_repaint();
            });
        match spawned {
            Ok(_) => self.chat.training = Some(receiver),
            Err(error) => self.chat.error = Some(format!("{error}")),
        }
    }

    fn poll_chat_training(&mut self, ctx: &egui::Context) {
        let Some(result) = self.chat.training.as_ref().map(Receiver::try_recv) else {
            return;
        };
        match result {
            Ok(Ok(bot)) => {
                self.chat.bot = Some(bot);
                self.chat.training = None;
                self.chat.error = None;
            }
            Ok(Err(error)) => {
                self.chat.training = None;
                self.chat.error = Some(error);
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(120));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.chat.training = None;
                self.chat.error = Some("the training thread stopped".to_string());
            }
        }
    }

    /// Records a message the user just sent and clears the input field.
    fn push_user_message(&mut self, text: String) {
        self.chat.remember_sent(&text);
        self.chat.input.clear();
        self.chat.history.push(ChatMessage {
            from_user: true,
            text,
            suggestions: Vec::new(),
            details: None,
            show_details: false,
            diagnostics: false,
        });
    }

    fn send_chat(&mut self, ctx: &egui::Context) {
        let text = self.chat.input.trim().to_string();
        if text.is_empty() {
            return;
        }
        // While a plan or the start prompt is waiting, a short “yes” or “no”
        // answers it directly instead of going through the classifier.
        if self.chat.pending_plan.is_some() || self.chat.confirm_start {
            if let Some(confirm) = chat::confirmation(&text) {
                self.push_user_message(text);
                self.chat.confirm_start = false;
                if confirm {
                    let reply = match self.chat.pending_plan.take() {
                        Some(changes) => {
                            self.record_undo();
                            self.apply_chat_plan(ctx, &changes)
                        }
                        None => {
                            self.chat.open = false;
                            self.request_start();
                            chat::starting(self.lang)
                        }
                    };
                    self.chat.history.push(ChatMessage::assistant(reply));
                } else {
                    self.chat.pending_plan = None;
                    self.chat
                        .history
                        .push(ChatMessage::assistant(chat::cancelled(self.lang)));
                }
                return;
            }
        }
        let response = {
            let Some(bot) = self.chat.bot.as_ref() else {
                return;
            };
            bot.respond_with(&text, self.lang, &mut self.chat.context)
        };
        let details = self.chat_details(&response);

        self.push_user_message(text);

        let mut reply = response.reply;
        let mut suggestions = Vec::new();
        let mut is_diagnostics = false;
        match &response.action {
            ChatAction::Apply(change) => {
                self.record_undo();
                if let Some(updated) = self.apply_chat_change(ctx, change) {
                    reply = updated;
                }
                self.chat.pending_plan = None;
                self.chat.confirm_start = false;
            }
            ChatAction::ApplyMany(changes) => {
                let changes = changes.clone();
                self.record_undo();
                for change in &changes {
                    if let Some(updated) = self.apply_chat_change(ctx, change) {
                        reply = updated;
                    }
                }
                self.chat.pending_plan = None;
                self.chat.confirm_start = false;
            }
            ChatAction::Plan { changes } => {
                self.chat.pending_plan = Some(changes.clone());
                self.chat.confirm_start = false;
            }
            ChatAction::Undo => {
                reply = self.undo_chat(ctx);
                self.chat.pending_plan = None;
                self.chat.confirm_start = false;
            }
            ChatAction::Cancel => {
                self.chat.pending_plan = None;
                self.chat.confirm_start = false;
            }
            ChatAction::Start => {
                self.chat.confirm_start = true;
            }
            ChatAction::Stop => {
                if self.clicking_active() {
                    self.request_toggle(false);
                } else {
                    reply = chat::not_running(self.lang);
                }
            }
            ChatAction::Pause => {
                if self.paused {
                    reply = chat::paused(self.lang);
                } else if self.online && (self.enabled || self.starting) {
                    self.request_pause_resume();
                } else {
                    reply = chat::not_running(self.lang);
                }
                self.chat.confirm_start = false;
            }
            ChatAction::Resume => {
                if self.paused {
                    self.request_pause_resume();
                } else {
                    reply = chat::not_paused(self.lang);
                }
                self.chat.confirm_start = false;
            }
            ChatAction::Unknown {
                suggestions: ranked,
            } => suggestions = ranked.clone(),
            ChatAction::Answer(kind) => {
                is_diagnostics = matches!(kind, chat::QueryKind::Diagnostics);
                reply = self.answer_query(*kind);
                self.chat.confirm_start = false;
            }
            ChatAction::Help | ChatAction::Ask { .. } | ChatAction::None => {}
        }

        let mut message = ChatMessage::assistant_with_details(reply, details);
        message.diagnostics = is_diagnostics;
        self.chat.history.push(message);
        let message = self
            .chat
            .history
            .last_mut()
            .expect("message was just pushed");
        message.suggestions = suggestions;
    }

    fn clicking_active(&self) -> bool {
        self.enabled
            || self.starting
            || self.start_guard.is_some()
            || self.pending_toggle.is_some_and(|(start, _)| !start)
    }

    /// Local explanation for the “Why?” button: which intent was recognised,
    /// how sure the tiny model was, and which changes were parsed.
    fn chat_details(&self, response: &chat::Response) -> String {
        let changes: Vec<String> = match &response.action {
            ChatAction::Apply(change) => vec![chat::applied(self.lang, change)],
            ChatAction::ApplyMany(changes) | ChatAction::Plan { changes } => changes
                .iter()
                .map(|change| chat::applied(self.lang, change))
                .collect(),
            _ => Vec::new(),
        };
        let changes_text = if changes.is_empty() {
            String::new()
        } else {
            self.fill(Key::ChatWhyChanges, &[changes.join("; ")])
        };
        let intent = response.intent.label(self.lang);
        let confidence = format!("{:.0}", response.confidence * 100.0);
        self.fill(Key::ChatWhyDetails, &[intent, confidence, changes_text])
    }

    fn record_undo(&mut self) {
        const MAX_UNDO: usize = 8;
        self.chat.undo.push(ChatSnapshot {
            settings: self.settings,
            hotkey: self.hotkey.clone(),
            hold_hotkey: self.hold_hotkey.clone(),
            theme: self.theme,
            random_theme_on_start: self.random_theme_on_start,
            language: self.language,
            simple_mode: self.simple_mode,
            interface_scale: self.interface_scale,
            active_profile: self.active_profile.clone(),
            sessions: self.sessions.clone(),
        });
        if self.chat.undo.len() > MAX_UNDO {
            self.chat.undo.remove(0);
        }
    }

    fn apply_chat_plan(&mut self, ctx: &egui::Context, changes: &[ChatChange]) -> String {
        let mut updated = None;
        for change in changes {
            if let Some(reply) = self.apply_chat_change(ctx, change) {
                updated = Some(reply);
            }
        }
        self.chat.context.remember(changes);
        updated.unwrap_or_else(|| match changes {
            [change] => chat::applied(self.lang, change),
            _ => chat::applied_many(self.lang, changes),
        })
    }

    fn undo_chat(&mut self, ctx: &egui::Context) -> String {
        let Some(snapshot) = self.chat.undo.pop() else {
            return chat::nothing_to_undo(self.lang);
        };

        self.settings = snapshot.settings;
        if self.hotkey != snapshot.hotkey {
            self.hotkey = snapshot.hotkey;
            let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
        }
        if self.hold_hotkey != snapshot.hold_hotkey {
            self.hold_hotkey = snapshot.hold_hotkey;
            let _ = self
                .commands
                .send(Command::SetHoldHotkey(self.hold_hotkey.clone()));
        }
        self.random_theme_on_start = snapshot.random_theme_on_start;
        self.active_profile = snapshot.active_profile;
        if self.language != snapshot.language {
            self.set_language(snapshot.language);
        }
        if self.simple_mode != snapshot.simple_mode {
            self.set_simple_mode(ctx, snapshot.simple_mode);
        }
        if (self.interface_scale - snapshot.interface_scale).abs() > 0.001 {
            self.interface_scale = snapshot.interface_scale;
            self.apply_auto_scale(ctx);
        }
        if self.theme != snapshot.theme {
            self.apply_theme(ctx, snapshot.theme);
        }
        self.sessions = snapshot.sessions;
        self.flush_settings();
        self.save_config();
        chat::undo_done(self.lang)
    }

    /// Read-only answers are built from the GUI draft, so they match what the
    /// user sees even before the daemon acknowledges a change.
    fn answer_query(&self, kind: chat::QueryKind) -> String {
        match kind {
            chat::QueryKind::Speed => chat::answer_speed(self.lang, self.settings.cps),
            chat::QueryKind::Clicks => {
                chat::answer_clicks(self.lang, self.session_clicks, self.settings.limit)
            }
            chat::QueryKind::Status => chat::answer_status(
                self.lang,
                self.enabled,
                self.starting || self.start_guard.is_some(),
                self.paused,
                self.settings.cps,
                self.session_clicks,
            ),
            chat::QueryKind::Profile => {
                chat::answer_profile(self.lang, &self.profile_label(&self.active_profile))
            }
            chat::QueryKind::Settings => chat::answer_settings(self.lang, &self.settings_details()),
            chat::QueryKind::Explain => chat::answer_explain(self.lang, &self.settings_details()),
            chat::QueryKind::Diagnostics => self.diagnostics_text(),
        }
    }

    fn settings_details(&self) -> chat::SettingsDetails {
        chat::SettingsDetails {
            cps: self.settings.cps,
            hold_ms: self.settings.hold_ms,
            jitter_pct: self.settings.jitter_pct,
            delay_ms: self.settings.delay_ms,
            limit: self.settings.limit,
            duration_secs: self.settings.duration_secs,
            multi_click: self.settings.multi_click,
            mode: self.settings.mode,
            button: self.settings.button,
            target: self.settings.target.map(|point| (point.x, point.y)),
            point_count: self.settings.point_count(),
            point_interval_ms: self.settings.point_interval_ms.round() as u32,
            random_interval_ms: self.settings.random_interval_ms.round() as u32,
            key: self.settings.key.to_string(),
            hotkey: self.hotkey.clone(),
            hold_hotkey: self.hold_hotkey.clone(),
            profile: self.profile_label(&self.active_profile),
            theme: self.theme_label(self.theme),
            language: self.language.native_label().to_string(),
            simple: self.simple_mode,
            high_contrast: self.high_contrast,
            interface_scale: self.interface_scale,
            running: self.enabled,
            starting: self.starting || self.start_guard.is_some(),
            paused: self.paused,
            session_clicks: self.session_clicks,
        }
    }

    fn diagnostics_text(&self) -> String {
        let (display, uinput_access, uinput_module, udev_rule, input_rule) = diagnostics::probes();
        let (config_path, config_writable) = diagnostics::config_status();
        let runtime = diagnostics::Runtime {
            version: env!("CARGO_PKG_VERSION").to_string(),
            platform: diagnostics::platform_label(),
            online: self.online,
            daemon_error: self.daemon_error.clone(),
            protocol: self.daemon_protocol,
            expected_protocol: crate::state::PROTOCOL,
            clicking: self.enabled,
            starting: self.starting || self.start_guard.is_some(),
            hotkey_backend: self.daemon_hotkey_backend.clone(),
            hotkey_fallback: self.daemon_hotkey_fallback.clone(),
            hotkey_error: self.daemon_hotkey_error.clone(),
            profile: self.profile_label(&self.active_profile),
            cps: self.settings.cps,
            clicks: self.session_clicks,
            limit: self.settings.limit,
            config_path,
            config_writable,
            display,
            uinput_access,
            uinput_module,
            udev_rule,
            input_rule,
            elevated: diagnostics::elevation_probe(),
        };
        chat::answer_diagnostics(self.lang, &diagnostics::collect(&runtime))
    }

    fn apply_chat_change(&mut self, ctx: &egui::Context, change: &ChatChange) -> Option<String> {
        match change {
            ChatChange::Cps(value) => self.settings.cps = value.clamp(0.2, 1000.0),
            ChatChange::HoldMs(value) => self.settings.hold_ms = value.clamp(1.0, 5000.0).round(),
            ChatChange::Jitter(value) => self.settings.jitter_pct = value.clamp(0.0, 100.0).round(),
            ChatChange::DelayMs(value) => {
                self.settings.delay_ms = value.clamp(0.0, MAX_DELAY_MS).round()
            }
            ChatChange::Limit(value) => self.settings.limit = (*value).min(MAX_LIMIT),
            ChatChange::DurationSecs(value) => {
                self.settings.duration_secs = (*value).min(MAX_DURATION_SECS);
            }
            ChatChange::InterfaceScale(scale) => {
                self.interface_scale = if *scale <= 0.0 {
                    0.0
                } else {
                    scale.clamp(config::MIN_INTERFACE_SCALE, config::MAX_INTERFACE_SCALE)
                };
                self.save_config();
                self.apply_auto_scale(ctx);
                return None;
            }
            ChatChange::PointInterval(value) => self.settings.point_interval_ms = f64::from(*value),
            ChatChange::RandomInterval(value) => {
                self.settings.random_interval_ms = f64::from(*value)
            }
            ChatChange::Button(button) => self.settings.button = *button,
            ChatChange::Mode(mode) => self.settings.mode = *mode,
            ChatChange::Point(point) => {
                self.settings.target = Some(*point);
                self.settings.mode = ClickMode::Point;
            }
            ChatChange::Key(key) => {
                self.settings.key = *key;
                self.settings.mode = ClickMode::Keys;
            }
            ChatChange::MultiClick(value) => self.settings.multi_click = (*value).clamp(1, 3),
            ChatChange::Faster => self.settings.cps = (self.settings.cps * 1.25).clamp(0.2, 1000.0),
            ChatChange::Slower => self.settings.cps = (self.settings.cps * 0.8).clamp(0.2, 1000.0),
            ChatChange::Hotkey(text) => {
                match crate::hotkey::Hotkey::parse(text) {
                    Ok(hotkey) => {
                        self.hotkey = hotkey.to_string();
                        let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
                        self.save_config();
                    }
                    Err(error) => return Some(format!("{error:#}")),
                }
                return None;
            }
            ChatChange::Language(code) => {
                if let Some(language) = Language::parse(code) {
                    self.set_language(language);
                    // Build the confirmation after switching so it appears in
                    // the newly selected interface language.
                    return Some(chat::applied(self.lang, change));
                }
                return None;
            }
            ChatChange::Theme(id) => {
                if let Some(theme) = Theme::parse(id) {
                    self.set_theme(ctx, ThemeChoice::Builtin(theme));
                } else {
                    return Some(self.t(Key::ThemeMissing).to_string());
                }
                return None;
            }
            ChatChange::Profile(name) => {
                if let Some(profile) = self
                    .profiles
                    .iter()
                    .find(|profile| profile.name.eq_ignore_ascii_case(name))
                    .map(|profile| profile.name.clone())
                {
                    self.select_profile(ActiveProfile::User(profile));
                    return None;
                }
                if let Some(preset) = Preset::parse(name) {
                    self.select_profile(ActiveProfile::Preset(preset));
                    return None;
                }
                return Some(chat::profile_missing(self.lang, name));
            }
            ChatChange::Simple(simple) => {
                self.set_simple_mode(ctx, *simple);
                return None;
            }
            ChatChange::ClearHistory => {
                self.sessions.clear();
                self.save_config();
                self.notice = Some(self.t(Key::SessionCleared).to_string());
                return None;
            }
            ChatChange::RandomTheme(enabled) => {
                self.random_theme_on_start = *enabled;
                self.save_config();
                return None;
            }
        }

        if let Err(error) = self.settings.to_settings() {
            return Some(error);
        }
        self.flush_settings();
        if matches!(change, ChatChange::Faster | ChatChange::Slower) {
            return Some(chat::applied(
                self.lang,
                &ChatChange::Cps(self.settings.cps),
            ));
        }
        None
    }

    fn draw_chat(&mut self, ctx: &egui::Context) {
        if !self.chat.open {
            return;
        }
        if !self.chat_experimental {
            self.chat.open = false;
            return;
        }

        let mut closed = false;
        let mut send = false;
        let mut clear = false;
        let mut confirm_start = false;
        let mut plan_apply = false;
        let mut plan_cancel = false;
        let mut toggle_why: Option<usize> = None;
        let mut copy_diagnostics: Option<usize> = None;
        let mut picked: Option<String> = None;
        let mut quick_help = false;
        let mut quick_explain = false;
        let mut quick_diagnostics = false;
        let mut quick_toggle = false;
        let mut quick_undo = false;
        let close_label = self.t(Key::ChatClose);
        let memory = self.t(Key::ChatMemory);
        let training = self.t(Key::ChatTraining);
        let placeholder = self.t(Key::ChatPlaceholder);
        let send_label = self.t(Key::ChatSend);
        let clear_label = self.t(Key::Clear);
        let cancel_label = self.t(Key::Cancel);
        let start_label = self.t(Key::ChatConfirmStart);
        let why_label = self.t(Key::ChatWhy);
        let apply_label = self.t(Key::ChatApply);
        let title = self.t(Key::ChatTitle);
        let quick_help_label = self.t(Key::ChatQuickHelp);
        let quick_explain_label = self.t(Key::ChatQuickExplain);
        let quick_diagnostics_label = self.t(Key::ChatQuickDiagnostics);
        let quick_undo_label = self.t(Key::ChatQuickUndo);
        let copy_diagnostics_label = self.t(Key::ChatCopyDiagnostics);
        let quick_toggle_label = if self.clicking_active() {
            self.t(Key::TrayStop)
        } else {
            self.t(Key::TrayStart)
        };
        let has_undo = !self.chat.undo.is_empty();
        // The dialog frame adds 24 px of margin on each side; keep the modal
        // inside the narrow Simple window as well as the Advanced one.
        let width = (ctx.content_rect().width() - 64.0).clamp(280.0, 392.0);

        let modal = show_modal(ctx, egui::Id::new("chat_assistant"), |ui| {
            ui.set_width(width);
            ui.horizontal(|ui| {
                modal_eyebrow(ui, title);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::text_button(ui, close_label, theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(memory)
                    .font(theme::sans(10.0))
                    .color(theme::dim()),
            );
            ui.add_space(10.0);

            if self.chat.training.is_some() {
                ui.add_space(28.0);
                ui.vertical_centered(|ui| {
                    ui.label(
                        RichText::new(training)
                            .font(theme::sans_medium(13.0))
                            .color(theme::text()),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(memory)
                            .font(theme::sans(10.0))
                            .color(theme::dim()),
                    );
                });
                ui.add_space(28.0);
                return;
            }

            if let Some(error) = &self.chat.error {
                ui.label(
                    RichText::new(self.fill(Key::ChatError, std::slice::from_ref(error)))
                        .font(theme::sans(10.5))
                        .color(theme::danger()),
                );
                ui.add_space(8.0);
            }

            egui::ScrollArea::vertical()
                .id_salt("chat_history")
                .max_height(260.0)
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    for (index, message) in self.chat.history.iter().enumerate() {
                        let (author, color) = if message.from_user {
                            ("YOU", theme::muted())
                        } else {
                            ("AI", theme::accent())
                        };
                        ui.label(
                            RichText::new(author)
                                .font(theme::mono_medium(8.0))
                                .color(color),
                        );
                        ui.add(
                            egui::Label::new(
                                RichText::new(&message.text)
                                    .font(theme::sans(12.0))
                                    .color(theme::text()),
                            )
                            .wrap(),
                        );
                        if let Some(details) = &message.details {
                            if message.show_details {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(details)
                                            .font(theme::sans(10.0))
                                            .color(theme::dim()),
                                    )
                                    .wrap(),
                                );
                            }
                            if widgets::text_button(ui, why_label, theme::muted(), theme::dim())
                                .clicked()
                            {
                                toggle_why = Some(index);
                            }
                        }
                        if message.diagnostics
                            && widgets::text_button(
                                ui,
                                copy_diagnostics_label,
                                theme::muted(),
                                theme::accent(),
                            )
                            .clicked()
                        {
                            copy_diagnostics = Some(index);
                        }
                        if !message.suggestions.is_empty() {
                            ui.add_space(2.0);
                            ui.horizontal_wrapped(|ui| {
                                for suggestion in &message.suggestions {
                                    let label = suggestion.label(self.lang);
                                    if widgets::text_button(
                                        ui,
                                        &label,
                                        theme::muted(),
                                        theme::accent(),
                                    )
                                    .clicked()
                                    {
                                        picked = Some(label);
                                    }
                                }
                            });
                        }
                        ui.add_space(9.0);
                    }
                    if !self.chat.history.iter().any(|message| message.from_user) {
                        ui.add_space(2.0);
                        ui.horizontal_wrapped(|ui| {
                            for command in chat::quick_commands(self.lang) {
                                if widgets::text_button(
                                    ui,
                                    command,
                                    theme::muted(),
                                    theme::accent(),
                                )
                                .clicked()
                                {
                                    picked = Some(command.to_string());
                                }
                            }
                        });
                    }
                });

            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::text_button(ui, quick_help_label, theme::muted(), theme::accent())
                    .clicked()
                {
                    quick_help = true;
                }
                if widgets::text_button(ui, quick_explain_label, theme::muted(), theme::accent())
                    .clicked()
                {
                    quick_explain = true;
                }
                if widgets::text_button(
                    ui,
                    quick_diagnostics_label,
                    theme::muted(),
                    theme::accent(),
                )
                .clicked()
                {
                    quick_diagnostics = true;
                }
                if widgets::text_button(
                    ui,
                    quick_toggle_label,
                    theme::muted(),
                    if self.clicking_active() {
                        theme::danger()
                    } else {
                        theme::accent()
                    },
                )
                .clicked()
                {
                    quick_toggle = true;
                }
                if has_undo
                    && widgets::text_button(ui, quick_undo_label, theme::muted(), theme::accent())
                        .clicked()
                {
                    quick_undo = true;
                }
            });

            if self.chat.confirm_start {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::solid_button(ui, start_label, theme::accent(), theme::on_accent())
                        .clicked()
                    {
                        confirm_start = true;
                    }
                    if widgets::text_button(ui, cancel_label, theme::muted(), theme::text())
                        .clicked()
                    {
                        self.chat.confirm_start = false;
                    }
                });
            }

            if self.chat.pending_plan.is_some() {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if widgets::solid_button(ui, apply_label, theme::accent(), theme::on_accent())
                        .clicked()
                    {
                        plan_apply = true;
                    }
                    if widgets::text_button(ui, cancel_label, theme::muted(), theme::text())
                        .clicked()
                    {
                        plan_cancel = true;
                    }
                });
            }

            ui.add_space(10.0);
            let response = widgets::text_field(ui, &mut self.chat.input, placeholder);
            if (response.has_focus() || response.lost_focus())
                && ui.input(|input| input.key_pressed(egui::Key::Enter))
            {
                send = true;
            }
            if response.has_focus() {
                let (up, down) = ui.input(|input| {
                    (
                        input.key_pressed(egui::Key::ArrowUp),
                        input.key_pressed(egui::Key::ArrowDown),
                    )
                });
                if up {
                    self.chat.recall_previous();
                } else if down {
                    self.chat.recall_next();
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(ui, send_label, theme::accent(), theme::on_accent())
                        .clicked()
                    {
                        send = true;
                    }
                    if widgets::text_button(ui, clear_label, theme::muted(), theme::text())
                        .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }
        if clear {
            self.chat.history.clear();
            self.chat
                .history
                .push(ChatMessage::assistant(chat::welcome(self.lang)));
            self.chat.input.clear();
            self.chat.confirm_start = false;
            self.chat.pending_plan = None;
            self.chat.undo.clear();
            self.chat.context.clear();
        }
        if let Some(index) = toggle_why {
            if let Some(message) = self.chat.history.get_mut(index) {
                message.show_details = !message.show_details;
            }
        }
        if let Some(index) = copy_diagnostics {
            if let Some(message) = self.chat.history.get(index) {
                ctx.copy_text(message.text.clone());
            }
        }
        if quick_help {
            self.chat
                .history
                .push(ChatMessage::assistant(chat::help(self.lang)));
        }
        if quick_explain {
            let reply = self.answer_query(chat::QueryKind::Explain);
            self.chat.history.push(ChatMessage::assistant(reply));
        }
        if quick_diagnostics {
            let reply = self.answer_query(chat::QueryKind::Diagnostics);
            let mut message = ChatMessage::assistant(reply);
            message.diagnostics = true;
            self.chat.history.push(message);
        }
        if quick_toggle {
            if self.clicking_active() {
                self.request_toggle(false);
                self.chat
                    .history
                    .push(ChatMessage::assistant(chat::stopping(self.lang)));
            } else {
                self.chat.confirm_start = true;
                self.chat
                    .history
                    .push(ChatMessage::assistant(chat::start(self.lang)));
            }
        }
        if quick_undo {
            self.chat.pending_plan = None;
            self.chat.confirm_start = false;
            let reply = self.undo_chat(ctx);
            self.chat.history.push(ChatMessage::assistant(reply));
        }
        if plan_cancel {
            self.chat.pending_plan = None;
            self.chat
                .history
                .push(ChatMessage::assistant(chat::cancelled(self.lang)));
        } else if plan_apply {
            if let Some(changes) = self.chat.pending_plan.take() {
                self.record_undo();
                let reply = self.apply_chat_plan(ctx, &changes);
                self.chat.history.push(ChatMessage::assistant(reply));
            }
        }
        if let Some(text) = picked {
            self.chat.input = text;
            self.send_chat(ctx);
        } else if send {
            self.send_chat(ctx);
        }
        if confirm_start {
            self.chat.confirm_start = false;
            self.chat.open = false;
            self.request_start();
        }
        if closed {
            self.chat.open = false;
            self.chat.confirm_start = false;
            self.chat.pending_plan = None;
            self.chat.context.clear();
        }
    }

    fn save_current_profile(&mut self) {
        let ActiveProfile::User(name) = self.active_profile.clone() else {
            self.open_save_as();
            return;
        };
        let Ok(settings) = self.settings.to_settings() else {
            return;
        };
        if let Some(profile) = self
            .profiles
            .iter_mut()
            .find(|profile| profile.name.eq_ignore_ascii_case(&name))
        {
            profile.settings = settings;
        }
        self.notice = Some(self.t(Key::ProfileSaved).to_string());
        self.save_config();
    }

    fn profile_name_reserved(&self, name: &str) -> bool {
        Preset::ALL.iter().any(|preset| {
            self.t(preset.label_key()).eq_ignore_ascii_case(name)
                || preset.id().eq_ignore_ascii_case(name)
        })
    }

    fn unique_profile_name(&self, base: &str) -> String {
        profiles::unique_profile_name(base, &self.profiles, |name| {
            self.profile_name_reserved(name)
        })
    }

    fn open_save_as(&mut self) {
        let name = match &self.active_profile {
            ActiveProfile::Preset(preset) => self.t(preset.label_key()).to_string(),
            ActiveProfile::User(name) => name.clone(),
        };
        self.profile_dialog = Some(ProfileDialog::SaveAs { name });
    }

    fn open_rename(&mut self) {
        let ActiveProfile::User(original) = self.active_profile.clone() else {
            return;
        };
        self.profile_dialog = Some(ProfileDialog::Rename {
            name: original.clone(),
            original,
        });
    }

    fn open_duplicate(&mut self) {
        let base = match &self.active_profile {
            ActiveProfile::Preset(preset) => self.t(preset.label_key()).to_string(),
            ActiveProfile::User(name) => name.clone(),
        };
        let name = self.unique_profile_name(&base);
        self.profile_dialog = Some(ProfileDialog::Duplicate { name });
    }

    fn open_export(&mut self) {
        let name = self.profile_label(&self.active_profile);
        let path = profiles::default_export_path(&name);
        self.profile_dialog = Some(ProfileDialog::Export {
            path: path.to_string_lossy().into_owned(),
        });
    }

    fn commit_save_as(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.notice = Some(self.t(Key::ProfileNameEmpty).to_string());
            return false;
        }
        if name.chars().count() > profiles::MAX_PROFILE_NAME_CHARS {
            self.notice = Some(self.t(Key::ProfileNameTooLong).to_string());
            return false;
        }
        let Ok(settings) = self.settings.to_settings() else {
            return false;
        };

        let name = self.unique_profile_name(name);
        self.profiles.push(Profile::new(name.clone(), settings));
        self.active_profile = ActiveProfile::User(name.clone());
        self.notice = Some(self.fill(Key::ProfileSavedAs, &[name]));
        self.save_config();
        true
    }

    fn profile_name_error(&mut self, error: profiles::NameError) -> bool {
        match error {
            profiles::NameError::Empty => {
                self.notice = Some(self.t(Key::ProfileNameEmpty).to_string());
                false
            }
            profiles::NameError::TooLong => {
                self.notice = Some(self.t(Key::ProfileNameTooLong).to_string());
                false
            }
            profiles::NameError::Taken | profiles::NameError::Reserved => {
                self.notice = Some(self.t(Key::ProfileNameTaken).to_string());
                false
            }
            profiles::NameError::Missing => true,
        }
    }

    fn commit_rename(&mut self, original: &str, name: &str) -> bool {
        let Some(original) = self
            .profiles
            .iter()
            .find(|profile| profile.name.eq_ignore_ascii_case(original))
            .map(|profile| profile.name.clone())
        else {
            return true;
        };
        let reserved_names: Vec<String> = Preset::ALL
            .iter()
            .flat_map(|preset| {
                [
                    self.t(preset.label_key()).to_string(),
                    preset.id().to_string(),
                ]
            })
            .map(|name| name.to_ascii_lowercase())
            .collect();
        let reserved = |candidate: &str| {
            reserved_names
                .iter()
                .any(|name| name.eq_ignore_ascii_case(candidate))
        };
        match profiles::rename(
            &mut self.profiles,
            &mut self.active_profile,
            &original,
            name,
            reserved,
        ) {
            Ok(new_name) => {
                self.notice = Some(self.fill(Key::ProfileRenamed, &[new_name]));
                self.save_config();
                true
            }
            Err(error) => self.profile_name_error(error),
        }
    }

    fn commit_duplicate(&mut self, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() {
            self.notice = Some(self.t(Key::ProfileNameEmpty).to_string());
            return false;
        }
        if name.chars().count() > profiles::MAX_PROFILE_NAME_CHARS {
            self.notice = Some(self.t(Key::ProfileNameTooLong).to_string());
            return false;
        }
        let Ok(settings) = self.settings.to_settings() else {
            return false;
        };
        let name = self.unique_profile_name(name);
        self.profiles.push(Profile::new(name.clone(), settings));
        self.active_profile = ActiveProfile::User(name.clone());
        self.notice = Some(self.fill(Key::ProfileDuplicated, &[name]));
        self.save_config();
        true
    }

    fn commit_export(&mut self, path: &str) -> bool {
        let name = self.profile_label(&self.active_profile);
        let result = profiles::resolve_text_path(path, &name).and_then(|path| {
            let Ok(settings) = self.settings.to_settings() else {
                anyhow::bail!("the click settings are invalid");
            };
            profiles::export_file(&path, &name, &settings)
        });

        match result {
            Ok(path) => {
                self.notice =
                    Some(self.fill(Key::ProfileExported, &[path.to_string_lossy().into_owned()]));
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ProfileExportFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    fn commit_import(&mut self, path: &str) -> bool {
        let result = profiles::resolve_text_path(path, "profile")
            .and_then(|path| profiles::import_file(&path));

        match result {
            Ok(profile) => {
                let name = self.unique_profile_name(&profile.name);
                let settings = profile.settings;
                self.profiles.push(Profile::new(name.clone(), settings));
                self.settings = settings.into();
                self.active_profile = ActiveProfile::User(name.clone());
                self.mark_dirty();
                self.notice = Some(self.fill(Key::ProfileImported, &[name]));
                self.save_config();
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ProfileImportFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    fn draw_profile_section(&mut self, ui: &mut Ui) {
        let entries: Vec<(ActiveProfile, String)> = Preset::ALL
            .iter()
            .map(|preset| ActiveProfile::Preset(*preset))
            .chain(
                self.profiles
                    .iter()
                    .map(|profile| ActiveProfile::User(profile.name.clone())),
            )
            .map(|active| {
                let label = self.profile_label(&active);
                (active, label)
            })
            .collect();

        let mut selected = self.active_profile.clone();
        let selected_text = self.profile_label(&selected);
        let profile_label = i18n::title_case(self.t(Key::RowProfile));
        let _ = compact_choice_row(ui, &profile_label, self.t(Key::HintProfile), |ui| {
            let width = ui.available_width().min(168.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let response = egui::ComboBox::from_id_salt("profile")
                    .width(width)
                    .selected_text(RichText::new(selected_text.clone()).font(theme::sans(12.5)))
                    .show_ui(ui, |ui| {
                        for (active, label) in &entries {
                            ui.selectable_value(&mut selected, active.clone(), label);
                        }
                    });
                let _ = response.response.on_hover_text(&selected_text);
            });
            false
        });
        if selected != self.active_profile {
            self.select_profile(selected);
        }

        let is_user = matches!(self.active_profile, ActiveProfile::User(_));
        let can_duplicate = self.settings.to_settings().is_ok();
        let mut save = false;
        let mut save_as = false;
        let mut rename = false;
        let mut duplicate = false;
        let mut export = false;
        let mut import = false;
        let mut delete = false;

        let actions_width = 7.0 * widgets::ICON_BUTTON_SIZE + 6.0 * 6.0;
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if let Some(summary) = self.profile_summary() {
                let modified = self.profile_modified();
                let modified_width = if modified {
                    ui.painter()
                        .layout_no_wrap(
                            self.t(Key::ProfileModified).to_owned(),
                            theme::mono_medium(8.0),
                            theme::warning(),
                        )
                        .size()
                        .x
                        + 6.0
                } else {
                    0.0
                };
                let summary_width = (ui.available_width() - actions_width - 8.0).max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(summary_width, widgets::ICON_BUTTON_SIZE),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // Reserve the tag's width up front: truncating the
                        // summary to the full block used to clip the last digit
                        // of the CPS/hold values when the profile was modified.
                        let text_width = (summary_width - modified_width).max(0.0);
                        // Keep the summary flush with the row labels: a sized
                        // label would centre itself in the reserved width and
                        // leave a visible indent under the profile selector.
                        ui.allocate_ui_with_layout(
                            Vec2::new(text_width, widgets::ICON_BUTTON_SIZE),
                            Layout::left_to_right(Align::Center),
                            |ui| {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(summary)
                                            .font(theme::sans(10.5))
                                            .color(theme::muted()),
                                    )
                                    .truncate(),
                                );
                            },
                        );
                        if modified {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(self.t(Key::ProfileModified))
                                    .font(theme::mono_medium(8.0))
                                    .color(theme::warning()),
                            );
                        }
                    },
                );
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.add_enabled_ui(is_user, |ui| {
                    if widgets::icon_button(
                        ui,
                        widgets::Icon::Delete,
                        self.t(Key::ProfileDelete),
                        true,
                    )
                    .clicked()
                    {
                        delete = true;
                    }
                });
                if widgets::icon_button(
                    ui,
                    widgets::Icon::Import,
                    self.t(Key::ProfileImport),
                    false,
                )
                .clicked()
                {
                    import = true;
                }
                if widgets::icon_button(
                    ui,
                    widgets::Icon::Export,
                    self.t(Key::ProfileExport),
                    false,
                )
                .clicked()
                {
                    export = true;
                }
                ui.add_enabled_ui(can_duplicate, |ui| {
                    if widgets::icon_button(
                        ui,
                        widgets::Icon::Duplicate,
                        self.t(Key::ProfileDuplicate),
                        false,
                    )
                    .clicked()
                    {
                        duplicate = true;
                    }
                });
                ui.add_enabled_ui(is_user, |ui| {
                    if widgets::icon_button(
                        ui,
                        widgets::Icon::Rename,
                        self.t(Key::ProfileRename),
                        false,
                    )
                    .clicked()
                    {
                        rename = true;
                    }
                });
                if widgets::icon_button(
                    ui,
                    widgets::Icon::SaveAs,
                    self.t(Key::ProfileSaveAs),
                    false,
                )
                .clicked()
                {
                    save_as = true;
                }
                if widgets::icon_button(ui, widgets::Icon::Save, self.t(Key::ProfileSave), false)
                    .clicked()
                {
                    save = true;
                }
            });
        });

        if save {
            self.save_current_profile();
        }
        if save_as {
            self.open_save_as();
        }
        if rename {
            self.open_rename();
        }
        if duplicate {
            self.open_duplicate();
        }
        if export {
            self.open_export();
        }
        if import {
            self.profile_dialog = Some(ProfileDialog::Import {
                path: String::new(),
            });
        }
        if delete {
            self.confirm_profile_delete = true;
        }
    }

    fn draw_profile_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.profile_dialog.take() else {
            return;
        };

        let (id, title, question, text, label, action, hint) = match &dialog {
            ProfileDialog::SaveAs { .. } => (
                "profile_save_as",
                Key::ProfileSaveAsTitle,
                Key::ProfileSaveAsQuestion,
                Key::ProfileSaveAsText,
                Key::ProfileNameLabel,
                Key::ProfileDialogSave,
                self.t(Key::ProfileNameHint),
            ),
            ProfileDialog::Rename { .. } => (
                "profile_rename",
                Key::ProfileRenameTitle,
                Key::ProfileRenameQuestion,
                Key::ProfileRenameText,
                Key::ProfileNameLabel,
                Key::ProfileDialogSave,
                self.t(Key::ProfileNameHint),
            ),
            ProfileDialog::Duplicate { .. } => (
                "profile_duplicate",
                Key::ProfileDuplicateTitle,
                Key::ProfileDuplicateQuestion,
                Key::ProfileSaveAsText,
                Key::ProfileNameLabel,
                Key::ProfileDialogSave,
                self.t(Key::ProfileNameHint),
            ),
            ProfileDialog::Export { .. } => (
                "profile_export",
                Key::ProfileExportTitle,
                Key::ProfileExportQuestion,
                Key::ProfileExportText,
                Key::ProfilePathLabel,
                Key::ProfileDialogSave,
                self.t(Key::ProfilePathHint),
            ),
            ProfileDialog::Import { .. } => (
                "profile_import",
                Key::ProfileImportTitle,
                Key::ProfileImportQuestion,
                Key::ProfileImportText,
                Key::ProfilePathLabel,
                Key::ProfileDialogOpen,
                self.t(Key::ProfilePathHint),
            ),
        };

        let overwrite = match &dialog {
            ProfileDialog::Export { path } => {
                profiles::resolve_text_path(path, "profile").is_ok_and(|path| path.exists())
            }
            _ => false,
        };

        let mut confirmed = false;
        let mut closed = false;
        let modal = show_modal(ctx, egui::Id::new(id), |ui| {
            ui.set_width(380.0);
            modal_eyebrow(ui, self.t(title));
            ui.add_space(6.0);
            modal_heading(ui, self.t(question), 20.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(text))
                        .font(theme::sans(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(14.0);
            ui.label(
                RichText::new(self.t(label))
                    .font(theme::mono_medium(8.0))
                    .color(theme::dim()),
            );
            ui.add_space(4.0);

            let response = match &mut dialog {
                ProfileDialog::SaveAs { name }
                | ProfileDialog::Rename { name, .. }
                | ProfileDialog::Duplicate { name }
                | ProfileDialog::Export { path: name }
                | ProfileDialog::Import { path: name } => widgets::text_field(ui, name, hint),
            };

            if overwrite {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(Key::ProfileOverwriteWarning))
                            .font(theme::sans(10.0))
                            .color(theme::warning()),
                    )
                    .wrap(),
                );
            }

            if response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                confirmed = true;
            }

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(
                        ui,
                        self.t(action),
                        theme::accent(),
                        theme::on_accent(),
                    )
                    .clicked()
                    {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }

        let mut keep = !confirmed && !closed;
        if confirmed {
            keep = match &dialog {
                ProfileDialog::SaveAs { name } => !self.commit_save_as(name),
                ProfileDialog::Rename { original, name } => !self.commit_rename(original, name),
                ProfileDialog::Duplicate { name } => !self.commit_duplicate(name),
                ProfileDialog::Export { path } => !self.commit_export(path),
                ProfileDialog::Import { path } => !self.commit_import(path),
            };
        }

        if keep {
            self.profile_dialog = Some(dialog);
        }
    }

    fn resolve_backup_dir(text: &str) -> anyhow::Result<PathBuf> {
        let text = text.trim();
        if text.is_empty() {
            anyhow::bail!("the backup folder is empty");
        }
        Ok(profiles::expand_path(text))
    }

    fn commit_backup(&mut self, path: &str) -> bool {
        let result = Self::resolve_backup_dir(path).and_then(|path| config::backup_to(&path));
        match result {
            Ok(summary) => {
                self.notice = Some(self.fill(
                    Key::ConfigBackedUp,
                    &[
                        summary.config.to_string_lossy().into_owned(),
                        summary.backgrounds.to_string(),
                    ],
                ));
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ConfigBackupFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    fn commit_restore(&mut self, ctx: &egui::Context, path: &str) -> bool {
        let result = Self::resolve_backup_dir(path).and_then(|path| config::restore_from(&path));
        match result {
            Ok(summary) => {
                self.reload_config_after_restore(ctx);
                self.notice = Some(self.fill(
                    Key::ConfigRestored,
                    &[
                        summary.config.to_string_lossy().into_owned(),
                        summary.backgrounds.to_string(),
                    ],
                ));
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ConfigRestoreFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    /// Applies a restored `gui.toml` to the running window so the old draft
    /// cannot later overwrite the restored file.
    fn reload_config_after_restore(&mut self, ctx: &egui::Context) {
        let loaded = config::load();
        let config = loaded.config;
        let simple_changed = self.simple_mode != config.simple_mode;
        let on_top_changed = self.always_on_top != config.always_on_top;
        let hotkey_changed = self.hotkey != config.hotkey;
        let hold_hotkey_changed = self.hold_hotkey != config.hold_hotkey;

        self.settings = config.settings.into();
        self.hotkey = config.hotkey;
        self.hold_hotkey = config.hold_hotkey;
        self.custom_themes = config.custom_themes;
        self.random_theme_on_start = config.random_theme_on_start;
        self.reduce_motion = config.reduce_motion;
        self.high_contrast = config.high_contrast;
        self.glass_opacity = config.glass_opacity;
        self.interface_scale = config.interface_scale;
        self.language = config.language;
        self.lang = self.language.resolve();
        self.simple_mode = config.simple_mode;
        self.settings_open = false;
        self.always_on_top = config.always_on_top;
        self.minimize_to_tray = config.minimize_to_tray;
        self.check_updates = config.check_updates;
        self.auto_update = config.auto_update;
        self.auto_install_pending = false;
        self.chat_experimental = config.chat_experimental;
        self.profiles = config.profiles;
        self.active_profile = config.active_profile;
        self.sessions = config.sessions;
        if !self.chat_experimental {
            self.chat.open = false;
        }
        self.chat.pending_plan = None;
        self.chat.confirm_start = false;
        self.chat.undo.clear();
        self.chat.context.clear();
        self.recording = None;
        self.recording_key = false;
        self.pipette = None;
        self.draft_changed_at = None;
        self.theme_editor = None;
        self.theme_delete = None;
        self.theme_dialog = None;
        self.file_picker = None;

        theme::set_high_contrast(config.high_contrast);
        theme::set_reduce_motion(ctx, config.reduce_motion);
        theme::set_glass_opacity(ctx, config.glass_opacity);
        self.apply_theme(ctx, config.theme);
        if simple_changed {
            let scale = ctx.zoom_factor();
            set_viewport_size(
                ctx,
                window_size(self.simple_mode),
                min_window_size(self.simple_mode),
                scale,
            );
        }
        if on_top_changed {
            ctx.send_viewport_cmd(egui::ViewportCommand::WindowLevel(if self.always_on_top {
                egui::WindowLevel::AlwaysOnTop
            } else {
                egui::WindowLevel::Normal
            }));
        }
        super::tray::set_language(self.lang);
        let _ = self.commands.send(Command::SetLanguage(self.language));
        if hotkey_changed {
            let _ = self.commands.send(Command::SetHotkey(self.hotkey.clone()));
            self.last_hotkey_sync = Some(Instant::now());
        }
        if hold_hotkey_changed {
            let _ = self
                .commands
                .send(Command::SetHoldHotkey(self.hold_hotkey.clone()));
            self.last_hold_hotkey_sync = Some(Instant::now());
        }
        self.flush_settings();
        self.apply_auto_scale(ctx);
    }

    fn draw_config_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.config_dialog.take() else {
            return;
        };
        let restoring = matches!(dialog, ConfigDialog::Restore { .. });
        let (id, title, question, text, action) = if restoring {
            (
                "config_restore",
                Key::ConfigRestoreTitle,
                Key::ConfigRestoreQuestion,
                Key::ConfigRestoreText,
                Key::ConfigRestoreAction,
            )
        } else {
            (
                "config_backup",
                Key::ConfigBackupTitle,
                Key::ConfigBackupQuestion,
                Key::ConfigBackupText,
                Key::ConfigBackupAction,
            )
        };
        let mut confirmed = false;
        let mut closed = false;
        let modal = show_modal(ctx, egui::Id::new(id), |ui| {
            ui.set_width(380.0);
            modal_eyebrow(ui, self.t(title));
            ui.add_space(6.0);
            modal_heading(ui, self.t(question), 20.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(RichText::new(self.t(text)).font(theme::sans(11.5)).color(
                    if restoring {
                        theme::warning()
                    } else {
                        theme::muted()
                    },
                ))
                .wrap(),
            );
            ui.add_space(14.0);
            ui.label(
                RichText::new(self.t(Key::ConfigBackupLabel))
                    .font(theme::mono_medium(8.0))
                    .color(theme::dim()),
            );
            ui.add_space(4.0);
            let path = match &mut dialog {
                ConfigDialog::Backup { path } | ConfigDialog::Restore { path } => path,
            };
            let response = widgets::text_field(ui, path, self.t(Key::ConfigBackupHint));
            if response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                confirmed = true;
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let clicked = if restoring {
                        widgets::solid_button(ui, self.t(action), theme::danger(), theme::panel())
                            .clicked()
                    } else {
                        widgets::solid_button(
                            ui,
                            self.t(action),
                            theme::accent(),
                            theme::on_accent(),
                        )
                        .clicked()
                    };
                    if clicked {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }
        let mut keep = !confirmed && !closed;
        if confirmed {
            keep = match &dialog {
                ConfigDialog::Backup { path } => !self.commit_backup(path),
                ConfigDialog::Restore { path } => !self.commit_restore(ctx, path),
            };
        }
        if keep {
            self.config_dialog = Some(dialog);
        }
    }

    fn draw_profile_delete(&mut self, ctx: &egui::Context) {
        if !self.confirm_profile_delete {
            return;
        }
        let ActiveProfile::User(name) = self.active_profile.clone() else {
            self.confirm_profile_delete = false;
            return;
        };

        let question = self.fill(Key::ProfileDeleteQuestion, std::slice::from_ref(&name));
        let mut confirmed = false;
        let mut closed = false;
        let modal = show_modal(ctx, egui::Id::new("profile_delete"), |ui| {
            ui.set_width(360.0);
            modal_eyebrow(ui, self.t(Key::ProfileDeleteTitle));
            ui.add_space(6.0);
            modal_heading(ui, &question, 22.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::ProfileDeleteText))
                        .font(theme::sans(12.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(
                        ui,
                        self.t(Key::ProfileDelete),
                        theme::danger(),
                        theme::panel(),
                    )
                    .clicked()
                    {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }

        if confirmed {
            self.profiles
                .retain(|profile| !profile.name.eq_ignore_ascii_case(&name));
            self.active_profile = ActiveProfile::Preset(Preset::Default);
            self.notice = Some(self.fill(Key::ProfileDeleted, &[name]));
            self.save_config();
            self.confirm_profile_delete = false;
        } else if closed {
            self.confirm_profile_delete = false;
        }
    }

    fn draw_interface_tab(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        self.set_row_label_width(
            ui,
            &[
                Key::RowLanguage,
                Key::RowInterfaceScale,
                Key::RowTheme,
                Key::RowRandomTheme,
                Key::RowReduceMotion,
                Key::RowHighContrast,
                Key::RowGlassOpacity,
            ],
        );

        let mut selected = self.language;
        let _ = compact_choice_row(
            ui,
            self.t(Key::RowLanguage),
            self.t(Key::HintLanguage),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    language_choice_pill(ui, &mut selected);
                });
                false
            },
        );
        if selected != self.language {
            self.set_language(selected);
        }

        let mut scale = self.interface_scale;
        let scale_changed = compact_choice_row(
            ui,
            self.t(Key::RowInterfaceScale),
            self.t(Key::HintInterfaceScale),
            |ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    interface_scale_pill(ui, &mut scale, self.t(Key::ScaleAuto));
                });
                scale != self.interface_scale
            },
        );
        if scale_changed {
            self.interface_scale = scale;
            self.save_config();
        }

        self.refresh_theme_thumbs(ui.ctx());
        self.draw_theme_choice_row(ui, Key::RowTheme, Key::HintTheme, self.theme);

        let mut random_theme = self.random_theme_on_start;
        let random_changed = compact_choice_row(
            ui,
            self.t(Key::RowRandomTheme),
            self.t(Key::HintRandomTheme),
            |ui| {
                widgets::checkbox(ui, &mut random_theme, self.t(Key::Enabled));
                random_theme != self.random_theme_on_start
            },
        );
        if random_changed {
            self.random_theme_on_start = random_theme;
            self.save_config();
        }

        let mut reduce_motion = self.reduce_motion;
        let motion_changed = compact_choice_row(
            ui,
            self.t(Key::RowReduceMotion),
            self.t(Key::HintReduceMotion),
            |ui| {
                widgets::checkbox(ui, &mut reduce_motion, self.t(Key::Enabled));
                reduce_motion != self.reduce_motion
            },
        );
        if motion_changed {
            self.reduce_motion = reduce_motion;
            theme::set_reduce_motion(ui.ctx(), reduce_motion);
            self.save_config();
        }

        let mut high_contrast = self.high_contrast;
        let contrast_changed = compact_choice_row(
            ui,
            self.t(Key::RowHighContrast),
            self.t(Key::HintHighContrast),
            |ui| {
                widgets::checkbox(ui, &mut high_contrast, self.t(Key::Enabled));
                high_contrast != self.high_contrast
            },
        );
        if contrast_changed {
            self.high_contrast = high_contrast;
            theme::set_high_contrast(high_contrast);
            self.apply_theme(ui.ctx(), self.theme);
            self.save_config();
        }

        if theme::glass() {
            let mut opacity = self.glass_opacity as f64;
            let opacity_changed = compact_choice_row(
                ui,
                self.t(Key::RowGlassOpacity),
                self.t(Key::HintGlassOpacity),
                |ui| {
                    let mut value = opacity;
                    let changed = percent_slider(ui, &mut value, 10.0..=100.0, 1.0);
                    opacity = value;
                    changed
                },
            );
            if opacity_changed {
                self.glass_opacity = opacity.round() as u8;
                theme::set_glass_opacity(ui.ctx(), self.glass_opacity);
                self.save_config();
            }
        }
    }

    fn draw_behavior_tab(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        self.set_row_label_width(
            ui,
            &[Key::RowAlwaysOnTop, Key::RowAutostart, Key::RowMinimizeTray],
        );

        if always_on_top_supported() {
            let mut enabled = self.always_on_top;
            let changed = compact_choice_row(
                ui,
                self.t(Key::RowAlwaysOnTop),
                self.t(Key::HintAlwaysOnTop),
                |ui| {
                    widgets::checkbox(ui, &mut enabled, self.t(Key::Enabled));
                    enabled != self.always_on_top
                },
            );

            if changed {
                self.set_always_on_top(ui.ctx(), enabled);
            }
        }

        if crate::autostart::SUPPORTED {
            let mut enabled = self.autostart_enabled;
            let hint = format!(
                "{} {}",
                self.t(Key::HintAutostart),
                self.t(Key::AutostartHint)
            );
            let changed = compact_choice_row(ui, self.t(Key::RowAutostart), &hint, |ui| {
                widgets::checkbox(ui, &mut enabled, self.t(Key::Enabled));
                enabled != self.autostart_enabled
            });

            if changed && enabled != self.autostart_enabled {
                let start_hidden = enabled && self.minimize_to_tray;
                match crate::autostart::set_enabled(enabled, start_hidden) {
                    Ok(()) => {
                        self.autostart_enabled = enabled;
                        self.notice = Some(
                            self.t(if enabled {
                                Key::AutostartOn
                            } else {
                                Key::AutostartOff
                            })
                            .to_string(),
                        );
                    }
                    Err(error) => {
                        self.notice =
                            Some(self.fill(Key::AutostartFailed, &[format!("{error:#}")]));
                    }
                }
            }
        } else {
            let _ = row_label(
                ui,
                self.t(Key::RowAutostart),
                self.t(Key::HintAutostart),
                22.0,
            );
            ui.add_space(3.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::AutostartUnavailable))
                        .font(theme::sans(10.0))
                        .color(theme::warning()),
                )
                .wrap(),
            );
        }

        if super::tray::SUPPORTED {
            let mut tray = self.minimize_to_tray;
            let changed = compact_choice_row(
                ui,
                self.t(Key::RowMinimizeTray),
                self.t(Key::HintMinimizeTray),
                |ui| {
                    widgets::checkbox(ui, &mut tray, self.t(Key::Enabled));
                    tray != self.minimize_to_tray
                },
            );
            if changed {
                self.minimize_to_tray = tray;
                self.sync_tray(ui.ctx());
                if self.autostart_enabled {
                    // Keep the autostart entry in sync with the new tray
                    // preference, otherwise it would open a hidden window
                    // without a tray icon (or show a window unexpectedly).
                    let _ = crate::autostart::set_enabled(true, tray);
                }
                self.save_config();
            }
        }
    }

    fn draw_system_tab(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = ROW_GAP;
        ui.add_space(2.0);
        self.set_row_label_width(ui, &[Key::RowProfile, Key::ChatExperimental]);

        self.draw_profile_section(ui);

        #[cfg(windows)]
        if !self.elevated {
            ui.add_space(2.0);
            let mut restart = false;
            // A warning frame matches the strips used by the other tabs
            // instead of a loose red paragraph with a floating link.
            theme::notice_frame(theme::warning()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(Key::ElevationWarn))
                            .font(theme::sans(10.0))
                            .color(theme::warning()),
                    )
                    .wrap(),
                );
                ui.add_space(2.0);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    restart = widgets::text_button(
                        ui,
                        self.t(Key::ElevationRestart),
                        theme::accent(),
                        theme::accent(),
                    )
                    .clicked();
                });
            });
            if restart {
                match crate::platform::restart_elevated() {
                    Ok(()) => {
                        self.notice = Some(self.t(Key::ElevationRestarting).to_string());
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    Err(error) => {
                        self.notice =
                            Some(self.fill(Key::ElevationFailed, &[format!("{error:#}")]));
                    }
                }
            }
        }

        section_label(ui, self.t(Key::SectionExperimental));
        let mut chat_enabled = self.chat_experimental;
        let chat_changed = compact_choice_row(
            ui,
            self.t(Key::ChatExperimental),
            self.t(Key::HintChatExperimental),
            |ui| {
                widgets::checkbox(ui, &mut chat_enabled, self.t(Key::Enabled));
                chat_enabled != self.chat_experimental
            },
        );
        if chat_changed {
            self.chat_experimental = chat_enabled;
            if !chat_enabled {
                self.chat.open = false;
                self.chat.confirm_start = false;
            }
            self.save_config();
        }

        ui.add_space(4.0);
        row_divider(ui);
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if widgets::text_button(ui, self.t(Key::ConfigBackup), theme::muted(), theme::text())
                .clicked()
            {
                let path = config::default_backup_dir();
                self.config_dialog = Some(ConfigDialog::Backup {
                    path: path.to_string_lossy().into_owned(),
                });
            }
            if widgets::text_button(
                ui,
                self.t(Key::ConfigRestore),
                theme::muted(),
                theme::text(),
            )
            .clicked()
            {
                let path = config::default_backup_dir();
                self.config_dialog = Some(ConfigDialog::Restore {
                    path: path.to_string_lossy().into_owned(),
                });
            }
        });
        ui.add_space(4.0);
        let reset = widgets::text_button(
            ui,
            self.t(Key::DefaultsButton),
            theme::muted(),
            theme::danger(),
        );
        // The confirmation modal spells out exactly what is reset; the tooltip
        // keeps the entry discoverable without adding another section.
        if reset.on_hover_text(self.t(Key::DefaultsText)).clicked() {
            self.confirm_defaults = true;
        }
        ui.add_space(2.0);
    }

    fn refresh_theme_thumbs(&mut self, ctx: &egui::Context) {
        let wanted: Vec<(u32, PathBuf)> = self
            .custom_themes
            .iter()
            .filter_map(|theme| {
                let path = theme::custom_background_image(theme)?;
                if self.theme_thumbs.contains_key(&theme.id)
                    || self.theme_thumb_failures.contains(&theme.id)
                {
                    return None;
                }
                Some((theme.id, path.to_path_buf()))
            })
            .collect();
        for (id, path) in wanted {
            match theme::load_thumbnail(ctx, &path) {
                Ok(thumb) => {
                    self.theme_thumbs.insert(id, thumb);
                    self.theme_thumb_failures.remove(&id);
                }
                Err(_) => {
                    self.theme_thumb_failures.insert(id);
                }
            }
        }
    }

    fn next_theme_id(&self) -> u32 {
        self.custom_themes
            .iter()
            .map(|theme| theme.id)
            .max()
            .unwrap_or(0)
            .saturating_add(1)
    }

    fn unique_theme_name(&self, base: &str) -> String {
        let base: String = base.trim().chars().take(MAX_THEME_NAME_CHARS).collect();
        let base = if base.trim().is_empty() {
            "Theme".to_string()
        } else {
            base.trim().to_string()
        };
        let taken = |name: &str| {
            self.custom_themes
                .iter()
                .any(|theme| theme.name.eq_ignore_ascii_case(name))
        };
        if !taken(&base) {
            return base;
        }
        for suffix in 2..=9999 {
            let suffix = format!(" {suffix}");
            let room = MAX_THEME_NAME_CHARS.saturating_sub(suffix.chars().count());
            let prefix: String = base.chars().take(room).collect();
            let candidate = format!("{}{suffix}", prefix.trim_end());
            if !taken(&candidate) {
                return candidate;
            }
        }
        base.chars().take(MAX_THEME_NAME_CHARS).collect()
    }

    fn default_editor_base(&self) -> Theme {
        match self.theme {
            ThemeChoice::Builtin(theme) => theme,
            ThemeChoice::Custom(id) => self
                .custom_themes
                .iter()
                .find(|theme| theme.id == id)
                .map(|theme| theme.base)
                .unwrap_or(Theme::Paper),
        }
    }

    fn draw_theme_gallery(&mut self, ctx: &egui::Context) {
        if !self.theme_gallery {
            return;
        }
        self.refresh_theme_thumbs(ctx);

        let mut chosen = None;
        let mut close = false;
        let mut create = false;
        let mut random = false;
        let mut import = false;
        let mut edit: Option<u32> = None;
        let mut duplicate: Option<u32> = None;
        let mut delete: Option<(u32, String)> = None;

        let filter = self.theme_filter;
        let builtin_themes: Vec<Theme> = Theme::ALL
            .iter()
            .copied()
            .filter(|theme| filter.matches(theme::preview(*theme).dark))
            .collect();
        let custom_themes: Vec<CustomTheme> = self
            .custom_themes
            .iter()
            .filter(|theme| filter.matches(theme::preview_custom(theme).dark))
            .cloned()
            .collect();

        let modal = show_modal(ctx, egui::Id::new("theme_gallery"), |ui| {
            let width = modal_width(ui.ctx(), 520.0);
            ui.set_width(width);
            modal_eyebrow(ui, self.t(Key::ThemeGalleryTitle));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::ThemeGalleryHint))
                        .font(theme::sans(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                for (filter, key) in [
                    (ThemeFilter::All, Key::ThemeFilterAll),
                    (ThemeFilter::Light, Key::ThemeFilterLight),
                    (ThemeFilter::Dark, Key::ThemeFilterDark),
                ] {
                    if theme_filter_chip(ui, self.t(key), self.theme_filter == filter) {
                        self.theme_filter = filter;
                    }
                }
            });
            ui.add_space(10.0);
            let max_height = modal_max_height(ui.ctx());
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if builtin_themes.is_empty() && custom_themes.is_empty() {
                        ui.add_space(18.0);
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(self.t(Key::ThemeFilterEmpty))
                                    .font(theme::sans(11.5))
                                    .color(theme::muted()),
                            );
                        });
                        ui.add_space(18.0);
                        return;
                    }
                    let gap = 6.0;
                    let columns = if width >= 500.0 {
                        4
                    } else if width >= 380.0 {
                        3
                    } else {
                        2
                    };
                    let card_width =
                        (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
                    let name_budget = (((width - 46.0 - 175.0) / 7.0).max(8.0)) as usize;
                    for chunk in builtin_themes.chunks(columns) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for theme in chunk {
                                let choice = ThemeChoice::Builtin(*theme);
                                let selected = choice == self.theme;
                                let response = theme_card(
                                    ui,
                                    self.t(theme.label_key()),
                                    theme::preview(*theme),
                                    None,
                                    selected,
                                    card_width,
                                );
                                if response.clicked() {
                                    chosen = Some(choice);
                                }
                            }
                            for _ in chunk.len()..columns {
                                let _ = ui.allocate_exact_size(
                                    Vec2::new(card_width, THEME_CARD_HEIGHT),
                                    Sense::hover(),
                                );
                            }
                        });
                        ui.add_space(gap);
                    }

                    if !custom_themes.is_empty() {
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(self.t(Key::ThemeMine))
                                .font(theme::mono_medium(8.0))
                                .color(theme::dim()),
                        );
                        ui.add_space(4.0);
                        for custom in &custom_themes {
                            let choice = ThemeChoice::Custom(custom.id);
                            let selected = choice == self.theme;
                            let preview = theme::preview_custom(custom);
                            let thumb = self.theme_thumbs.get(&custom.id);
                            let display_name = elide(&custom.name, name_budget);
                            ui.horizontal(|ui| {
                                let (rect, response) =
                                    ui.allocate_exact_size(Vec2::new(46.0, 32.0), Sense::click());
                                paint_theme_swatch(ui.painter(), rect, preview, thumb);
                                if response.clicked() {
                                    chosen = Some(choice);
                                }
                                let name_label = ui
                                    .selectable_label(selected, display_name.as_str())
                                    .on_hover_text(&custom.name);
                                if name_label.clicked() {
                                    chosen = Some(choice);
                                }
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::text_button(
                                        ui,
                                        self.t(Key::ThemeDelete),
                                        theme::muted(),
                                        theme::danger(),
                                    )
                                    .clicked()
                                    {
                                        delete = Some((custom.id, custom.name.clone()));
                                    }
                                    if widgets::text_button(
                                        ui,
                                        self.t(Key::ThemeDuplicate),
                                        theme::muted(),
                                        theme::text(),
                                    )
                                    .clicked()
                                    {
                                        duplicate = Some(custom.id);
                                    }
                                    if widgets::text_button(
                                        ui,
                                        self.t(Key::ThemeEdit),
                                        theme::muted(),
                                        theme::text(),
                                    )
                                    .clicked()
                                    {
                                        edit = Some(custom.id);
                                    }
                                });
                            });
                            ui.add_space(2.0);
                        }
                    }
                });

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if widgets::solid_button(
                    ui,
                    self.t(Key::ThemeCreate),
                    theme::accent(),
                    theme::on_accent(),
                )
                .clicked()
                {
                    create = true;
                }
                if widgets::text_button(ui, self.t(Key::ThemeRandom), theme::muted(), theme::text())
                    .clicked()
                {
                    random = true;
                }
                if widgets::text_button(ui, self.t(Key::ThemeImport), theme::muted(), theme::text())
                    .clicked()
                {
                    import = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });

        if modal.should_close() {
            close = true;
        }

        if let Some(choice) = chosen {
            self.select_gallery_theme(ctx, choice);
            close = true;
        }
        if random {
            let pool = Theme::ALL
                .iter()
                .copied()
                .filter(|theme| self.theme_filter.matches(theme::preview(*theme).dark))
                .map(ThemeChoice::Builtin)
                .chain(
                    self.custom_themes
                        .iter()
                        .filter(|theme| {
                            self.theme_filter.matches(theme::preview_custom(theme).dark)
                        })
                        .map(|theme| ThemeChoice::Custom(theme.id)),
                );
            if let Some(choice) = config::pick_random_theme(self.theme, pool, random_seed()) {
                self.select_gallery_theme(ctx, choice);
            }
            close = true;
        }
        if import {
            if self.custom_themes.len() >= MAX_CUSTOM_THEMES {
                self.notice = Some(self.t(Key::ThemeLimitReached).to_string());
            } else {
                self.theme_dialog = Some(ThemeDialog::Import {
                    path: String::new(),
                });
            }
            return;
        }
        if create {
            let id = self.next_theme_id();
            let base = self.default_editor_base();
            self.theme_gallery = false;
            self.theme_editor = Some(ThemeEditor::new(Some(id), None, base));
            return;
        }
        if let Some(id) = edit {
            if let Some(custom) = self.custom_themes.iter().find(|theme| theme.id == id) {
                self.theme_editor = Some(ThemeEditor::new(Some(id), Some(custom), custom.base));
                self.theme_gallery = false;
                return;
            }
        }
        if let Some(id) = duplicate {
            if let Some(source) = self.custom_themes.iter().find(|theme| theme.id == id) {
                let mut copy = source.clone();
                copy.id = self.next_theme_id();
                copy.name = self.unique_theme_name(&format!("{} copy", source.name));
                if copy.name.chars().count() > MAX_THEME_NAME_CHARS {
                    copy.name = self.unique_theme_name(&source.name);
                }
                let copy_id = copy.id;
                self.custom_themes.push(copy);
                self.save_config();
                self.refresh_theme_thumbs(ctx);
                self.theme_gallery = false;
                let custom = self
                    .custom_themes
                    .iter()
                    .find(|theme| theme.id == copy_id)
                    .cloned();
                self.theme_editor = Some(ThemeEditor::new(
                    Some(copy_id),
                    custom.as_ref(),
                    self.default_editor_base(),
                ));
                return;
            }
        }
        if let Some((id, name)) = delete {
            self.theme_gallery = false;
            self.theme_delete = Some((id, name));
            return;
        }
        if close {
            self.theme_gallery = false;
        }
    }

    fn draw_theme_editor(&mut self, ctx: &egui::Context) {
        let Some(mut editor) = self.theme_editor.take() else {
            return;
        };

        let mut save = false;
        let mut close = false;
        let mut pick = false;
        let mut export = false;
        let existing = editor
            .id
            .is_some_and(|id| self.custom_themes.iter().any(|theme| theme.id == id));
        let title = if existing {
            Key::ThemeEditTitle
        } else {
            Key::ThemeNewTitle
        };
        let reset_hint = self.t(Key::ThemeResetField);

        let modal = show_modal(ctx, egui::Id::new("theme_editor"), |ui| {
            ui.set_width(modal_width(ui.ctx(), 480.0));
            modal_eyebrow(ui, self.t(Key::ThemeGalleryTitle));
            ui.add_space(4.0);
            modal_heading(ui, self.t(title), 20.0);
            ui.add_space(12.0);
            let max_height = modal_max_height(ui.ctx());
            egui::ScrollArea::vertical()
                .max_height(max_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(self.t(Key::ThemeNameLabel))
                            .font(theme::mono_medium(8.0))
                            .color(theme::dim()),
                    );
                    ui.add_space(3.0);
                    let name =
                        widgets::text_field(ui, &mut editor.name, self.t(Key::ThemeNameHint));
                    if !name.has_focus() && editor.name.trim().is_empty() {
                        // Do not nag before the user has a chance to type.
                    }
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.t(Key::ThemeBaseLabel))
                                .font(theme::sans(11.0))
                                .color(theme::muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut base = editor.base;
                            egui::ComboBox::from_id_salt("theme_base")
                                .width(180.0)
                                .selected_text(self.t(base.label_key()))
                                .show_ui(ui, |ui| {
                                    for theme in Theme::ALL {
                                        ui.selectable_value(
                                            &mut base,
                                            theme,
                                            self.t(theme.label_key()),
                                        );
                                    }
                                });
                            if base != editor.base {
                                editor.base = base;
                                editor.accent = theme::preview(base).accent;
                            }
                        });
                    });
                    ui.add_space(6.0);

                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(self.t(Key::ThemeAccentLabel))
                                .font(theme::sans(11.0))
                                .color(theme::muted()),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if reset_field_button(ui, editor.can_reset_accent(), reset_hint) {
                                editor.reset_accent();
                            }
                            let hex = format_hex_color([
                                editor.accent.r(),
                                editor.accent.g(),
                                editor.accent.b(),
                            ]);
                            ui.color_edit_button_srgba(&mut editor.accent);
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(&hex)
                                            .font(theme::mono(9.5))
                                            .color(theme::dim()),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text(hex.clone())
                                .clicked()
                            {
                                ui.ctx().copy_text(hex);
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.t(Key::ThemeAccentHint))
                                .font(theme::sans(9.5))
                                .color(theme::dim()),
                        )
                        .wrap(),
                    );
                    ui.add_space(8.0);

                    ui.horizontal(|ui| {
                        widgets::checkbox(ui, &mut editor.glass, self.t(Key::ThemeGlassLabel));
                        if reset_field_button(ui, editor.can_reset_glass(), reset_hint) {
                            editor.reset_glass();
                        }
                    });
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.t(Key::ThemeGlassHint))
                                .font(theme::sans(9.5))
                                .color(theme::dim()),
                        )
                        .wrap(),
                    );
                    if editor.glass || editor.base == Theme::LiquidGlass {
                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let button_span = widgets::ICON_BUTTON_SIZE + 6.0;
                            let width = (ui.available_width() - button_span).max(80.0);
                            ui.allocate_ui_with_layout(
                                Vec2::new(width, ROW_HEIGHT),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    ui.set_width(width);
                                    ui.label(
                                        RichText::new(self.t(Key::ThemeTransparencyLabel))
                                            .font(theme::sans(11.0))
                                            .color(theme::muted()),
                                    );
                                    let mut transparency = editor.transparency as f64;
                                    ui.add_space(8.0);
                                    if percent_slider(
                                        ui,
                                        &mut transparency,
                                        0.0..=MAX_THEME_TRANSPARENCY as f64,
                                        1.0,
                                    ) {
                                        editor.transparency = transparency.round() as u8;
                                    }
                                },
                            );
                            if reset_field_button(ui, editor.can_reset_transparency(), reset_hint) {
                                editor.reset_transparency();
                            }
                        });
                        ui.add(
                            egui::Label::new(
                                RichText::new(self.t(Key::ThemeTransparencyHint))
                                    .font(theme::sans(9.5))
                                    .color(theme::dim()),
                            )
                            .wrap(),
                        );
                    }
                    ui.add_space(10.0);

                    ui.horizontal(|ui| {
                        let button_span = widgets::ICON_BUTTON_SIZE + 6.0;
                        let grid_width = (ui.available_width() - button_span).max(80.0);
                        ui.allocate_ui_with_layout(
                            Vec2::new(grid_width, 34.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_width(grid_width);
                                let _ = widgets::choice_grid(
                                    ui,
                                    "theme_background",
                                    &mut editor.background,
                                    &[
                                        (ThemeBgKind::None, self.t(Key::ThemeBgNone).to_string()),
                                        (ThemeBgKind::Color, self.t(Key::ThemeBgColor).to_string()),
                                        (ThemeBgKind::Image, self.t(Key::ThemeBgImage).to_string()),
                                    ],
                                );
                            },
                        );
                        if reset_field_button(ui, editor.can_reset_background(), reset_hint) {
                            editor.reset_background();
                        }
                    });
                    ui.add_space(6.0);

                    match editor.background {
                        ThemeBgKind::None => {}
                        ThemeBgKind::Color => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(self.t(Key::ThemeBgColorLabel))
                                        .font(theme::sans(11.0))
                                        .color(theme::muted()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if reset_field_button(ui, editor.can_reset_color(), reset_hint)
                                    {
                                        editor.reset_color();
                                    }
                                    ui.color_edit_button_srgba(&mut editor.color);
                                });
                            });
                        }
                        ThemeBgKind::Image => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(self.t(Key::ThemeBgImageLabel))
                                        .font(theme::sans(11.0))
                                        .color(theme::muted()),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if widgets::text_button(
                                        ui,
                                        self.t(Key::ThemePickImage),
                                        theme::muted(),
                                        theme::text(),
                                    )
                                    .clicked()
                                    {
                                        pick = true;
                                    }
                                });
                            });
                            match &editor.image {
                                Some(path) => {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(path.display().to_string())
                                                .font(theme::mono(9.0))
                                                .color(if path.exists() {
                                                    theme::muted()
                                                } else {
                                                    theme::danger()
                                                }),
                                        )
                                        .truncate(),
                                    );
                                    if !path.exists() {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(self.fill(
                                                    Key::ThemeImageMissing,
                                                    &[path.display().to_string()],
                                                ))
                                                .font(theme::sans(9.5))
                                                .color(theme::danger()),
                                            )
                                            .wrap(),
                                        );
                                    }
                                }
                                None => {
                                    ui.add(
                                        egui::Label::new(
                                            RichText::new(self.t(Key::ThemeImagePathHint))
                                                .font(theme::sans(9.5))
                                                .color(theme::dim()),
                                        )
                                        .wrap(),
                                    );
                                }
                            }
                            ui.add_space(6.0);
                            let mut fit = editor.fit;
                            ui.horizontal(|ui| {
                                let button_span = widgets::ICON_BUTTON_SIZE + 6.0;
                                let grid_width = (ui.available_width() - button_span).max(80.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(grid_width, 34.0),
                                    Layout::top_down(Align::Min),
                                    |ui| {
                                        ui.set_width(grid_width);
                                        let _ = widgets::choice_grid(
                                            ui,
                                            "theme_fit",
                                            &mut fit,
                                            &[
                                                (
                                                    BackgroundFit::Cover,
                                                    self.t(Key::ThemeFitCover).to_string(),
                                                ),
                                                (
                                                    BackgroundFit::Contain,
                                                    self.t(Key::ThemeFitContain).to_string(),
                                                ),
                                                (
                                                    BackgroundFit::Center,
                                                    self.t(Key::ThemeFitCenter).to_string(),
                                                ),
                                            ],
                                        );
                                    },
                                );
                                if reset_field_button(ui, editor.can_reset_fit(), reset_hint) {
                                    editor.reset_fit();
                                    fit = editor.fit;
                                }
                            });
                            editor.fit = fit;
                            ui.add_space(6.0);
                            ui.horizontal(|ui| {
                                let button_span = widgets::ICON_BUTTON_SIZE + 6.0;
                                let width = (ui.available_width() - button_span).max(80.0);
                                ui.allocate_ui_with_layout(
                                    Vec2::new(width, ROW_HEIGHT),
                                    Layout::left_to_right(Align::Center),
                                    |ui| {
                                        ui.set_width(width);
                                        ui.label(
                                            RichText::new(self.t(Key::ThemeDimLabel))
                                                .font(theme::sans(11.0))
                                                .color(theme::muted()),
                                        );
                                        let mut dim = editor.dim as f64;
                                        ui.add_space(8.0);
                                        if percent_slider(ui, &mut dim, 0.0..=80.0, 1.0) {
                                            editor.dim = dim.round() as u8;
                                        }
                                    },
                                );
                                if reset_field_button(ui, editor.can_reset_dim(), reset_hint) {
                                    editor.reset_dim();
                                }
                            });
                            ui.add(
                                egui::Label::new(
                                    RichText::new(self.t(Key::ThemeDimHint))
                                        .font(theme::sans(9.5))
                                        .color(theme::dim()),
                                )
                                .wrap(),
                            );
                        }
                    }

                    if let Some(error) = &editor.error {
                        ui.add_space(8.0);
                        ui.add(
                            egui::Label::new(
                                RichText::new(error)
                                    .font(theme::sans(10.5))
                                    .color(theme::danger()),
                            )
                            .wrap(),
                        );
                    }
                });
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if existing
                    && widgets::text_button(
                        ui,
                        self.t(Key::ThemeExport),
                        theme::muted(),
                        theme::text(),
                    )
                    .clicked()
                {
                    export = true;
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(
                        ui,
                        self.t(Key::ThemeSave),
                        theme::accent(),
                        theme::on_accent(),
                    )
                    .clicked()
                    {
                        save = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });

        if modal.should_close() {
            close = true;
        }

        if export {
            self.theme_editor = Some(editor);
            if let Some(id) = self.theme_editor.as_ref().and_then(|editor| editor.id) {
                self.open_theme_export(id);
            }
            return;
        }

        if pick {
            let start = editor
                .image
                .as_ref()
                .and_then(|path| path.parent().map(Path::to_path_buf))
                .or_else(|| config::backgrounds_dir().ok())
                .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
                .unwrap_or_else(|| PathBuf::from("."));
            self.file_picker = Some(FilePicker::new(start));
            self.theme_editor = Some(editor);
            return;
        }

        if save {
            self.theme_editor = Some(editor);
            self.save_theme_editor(ctx);
            return;
        }

        if !close {
            self.theme_editor = Some(editor);
        }
    }

    fn save_theme_editor(&mut self, ctx: &egui::Context) {
        let Some(editor) = self.theme_editor.as_ref() else {
            return;
        };
        let name = editor.name.trim().to_string();
        let required = self.t(Key::ThemeNameRequired).to_string();
        let taken = self.t(Key::ThemeNameTaken).to_string();
        let editor_id = editor.id;
        if name.is_empty() || name.chars().count() > MAX_THEME_NAME_CHARS {
            if let Some(editor) = self.theme_editor.as_mut() {
                editor.error = Some(required);
            }
            return;
        }
        if self
            .custom_themes
            .iter()
            .any(|theme| Some(theme.id) != editor_id && theme.name.eq_ignore_ascii_case(&name))
        {
            if let Some(editor) = self.theme_editor.as_mut() {
                editor.error = Some(taken);
            }
            return;
        }

        let mut theme = editor.clone().into_theme();
        let id = theme.id;
        let old_background = self
            .custom_themes
            .iter()
            .find(|existing| existing.id == id)
            .and_then(|existing| match &existing.background {
                ThemeBackground::Image(path) => Some(path.clone()),
                ThemeBackground::Color(_) | ThemeBackground::None => None,
            });
        if let ThemeBackground::Image(path) = &theme.background {
            match import_theme_background(theme.id, path) {
                Ok(path) => theme.background = ThemeBackground::Image(path),
                Err(error) => {
                    if let Some(editor) = self.theme_editor.as_mut() {
                        editor.error = Some(error);
                    }
                    return;
                }
            }
        }

        match self
            .custom_themes
            .iter_mut()
            .find(|existing| existing.id == id)
        {
            Some(existing) => *existing = theme.clone(),
            None => self.custom_themes.push(theme.clone()),
        }
        if let Some(old_background) = old_background {
            let still_used = matches!(
                &theme.background,
                ThemeBackground::Image(path) if path == &old_background
            );
            if !still_used {
                remove_unused_background(&self.custom_themes, &old_background);
            }
        }
        self.theme_thumbs.remove(&id);
        self.theme_thumb_failures.remove(&id);
        self.theme_editor = None;
        self.refresh_theme_thumbs(ctx);
        if self.theme == ThemeChoice::Custom(id) {
            self.apply_theme(ctx, ThemeChoice::Custom(id));
        }
        self.save_config();
        let name = theme.name.clone();
        self.notice = Some(self.fill(Key::ThemeSaved, &[name]));
    }

    fn open_theme_export(&mut self, id: u32) {
        let Some(theme) = self.custom_themes.iter().find(|theme| theme.id == id) else {
            return;
        };
        let path = theme_io::default_export_path(&theme.name);
        self.theme_dialog = Some(ThemeDialog::Export {
            id,
            path: path.to_string_lossy().into_owned(),
        });
    }

    fn commit_theme_export(&mut self, id: u32, path: &str) -> bool {
        let Some(theme) = self
            .custom_themes
            .iter()
            .find(|theme| theme.id == id)
            .cloned()
        else {
            self.notice = Some(self.t(Key::ThemeMissing).to_string());
            return false;
        };
        let result = theme_io::resolve_text_path(path, &theme.name)
            .and_then(|path| theme_io::export_file(&path, &theme));
        match result {
            Ok(path) => {
                self.notice =
                    Some(self.fill(Key::ThemeExported, &[path.to_string_lossy().into_owned()]));
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ThemeExportFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    fn commit_theme_import(&mut self, path: &str) -> bool {
        if self.custom_themes.len() >= MAX_CUSTOM_THEMES {
            self.notice = Some(self.t(Key::ThemeLimitReached).to_string());
            return false;
        }
        let id = self.next_theme_id();
        let result =
            theme_io::resolve_import_path(path).and_then(|path| theme_io::import_file(&path, id));
        match result {
            Ok(mut theme) => {
                theme.name = self.unique_theme_name(&theme.name);
                let name = theme.name.clone();
                self.custom_themes.push(theme);
                self.save_config();
                self.notice = Some(self.fill(Key::ThemeImported, &[name]));
                true
            }
            Err(error) => {
                self.notice = Some(self.fill(Key::ThemeImportFailed, &[format!("{error:#}")]));
                false
            }
        }
    }

    fn draw_theme_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.theme_dialog.take() else {
            return;
        };

        let (id, title, question, text, action, hint) = match &dialog {
            ThemeDialog::Import { .. } => (
                "theme_import",
                Key::ThemeImportTitle,
                Key::ThemeImportQuestion,
                Key::ThemeImportText,
                Key::ProfileDialogOpen,
                self.t(Key::ThemePathHint),
            ),
            ThemeDialog::Export { .. } => (
                "theme_export",
                Key::ThemeExportTitle,
                Key::ThemeExportQuestion,
                Key::ThemeExportText,
                Key::ProfileDialogSave,
                self.t(Key::ThemePathHint),
            ),
        };

        let overwrite = match &dialog {
            ThemeDialog::Export { id, path } => self
                .custom_themes
                .iter()
                .find(|theme| theme.id == *id)
                .is_some_and(|theme| {
                    theme_io::resolve_text_path(path, &theme.name)
                        .is_ok_and(|path| theme_io::would_overwrite(&path, theme))
                }),
            ThemeDialog::Import { .. } => false,
        };

        let mut confirmed = false;
        let mut closed = false;
        let modal = show_modal(ctx, egui::Id::new(id), |ui| {
            ui.set_width(380.0);
            modal_eyebrow(ui, self.t(title));
            ui.add_space(6.0);
            modal_heading(ui, self.t(question), 20.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(text))
                        .font(theme::sans(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(14.0);
            ui.label(
                RichText::new(self.t(Key::ProfilePathLabel))
                    .font(theme::mono_medium(8.0))
                    .color(theme::dim()),
            );
            ui.add_space(4.0);

            let response = match &mut dialog {
                ThemeDialog::Import { path } | ThemeDialog::Export { path, .. } => {
                    widgets::text_field(ui, path, hint)
                }
            };

            if overwrite {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(self.t(Key::ProfileOverwriteWarning))
                            .font(theme::sans(10.0))
                            .color(theme::warning()),
                    )
                    .wrap(),
                );
            }

            if response.has_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter)) {
                confirmed = true;
            }

            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(
                        ui,
                        self.t(action),
                        theme::accent(),
                        theme::on_accent(),
                    )
                    .clicked()
                    {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }

        let mut keep = !confirmed && !closed;
        if confirmed {
            keep = match &dialog {
                ThemeDialog::Import { path } => !self.commit_theme_import(path),
                ThemeDialog::Export { id, path } => !self.commit_theme_export(*id, path),
            };
        }

        if keep {
            self.theme_dialog = Some(dialog);
        }
    }

    fn draw_theme_delete(&mut self, ctx: &egui::Context) {
        let Some((id, name)) = self.theme_delete.clone() else {
            return;
        };
        let question = self.fill(Key::ThemeDeleteQuestion, std::slice::from_ref(&name));
        let mut confirmed = false;
        let mut closed = false;
        let modal = show_modal(ctx, egui::Id::new("theme_delete"), |ui| {
            ui.set_width(360.0);
            modal_eyebrow(ui, self.t(Key::ThemeDeleteTitle));
            ui.add_space(6.0);
            modal_heading(ui, &question, 22.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::ThemeDeleteText))
                        .font(theme::sans(11.5))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if widgets::solid_button(
                        ui,
                        self.t(Key::ThemeDelete),
                        theme::danger(),
                        Color32::from_rgb(255, 250, 248),
                    )
                    .clicked()
                    {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        closed = true;
                    }
                });
            });
        });

        if modal.should_close() {
            closed = true;
        }

        if confirmed {
            let background = self
                .custom_themes
                .iter()
                .find(|theme| theme.id == id)
                .and_then(|theme| match &theme.background {
                    ThemeBackground::Image(path) => Some(path.clone()),
                    ThemeBackground::Color(_) | ThemeBackground::None => None,
                });
            self.custom_themes.retain(|theme| theme.id != id);
            self.theme_thumbs.remove(&id);
            self.theme_thumb_failures.remove(&id);
            if self.theme == ThemeChoice::Custom(id) {
                self.apply_theme(ctx, ThemeChoice::Builtin(Theme::Paper));
            }
            if let Some(path) = background {
                remove_unused_background(&self.custom_themes, &path);
            }
            self.theme_delete = None;
            self.save_config();
            self.notice = Some(self.fill(Key::ThemeDeleted, &[name]));
        } else if closed {
            self.theme_delete = None;
        }
    }

    fn draw_file_picker(&mut self, ctx: &egui::Context) {
        let Some(mut picker) = self.file_picker.take() else {
            return;
        };

        let mut open = None;
        let mut close = false;
        let mut navigate = None;

        let modal = show_modal(ctx, egui::Id::new("theme_file_picker"), |ui| {
            ui.set_width(modal_width(ui.ctx(), 460.0));
            modal_eyebrow(ui, self.t(Key::ThemePickTitle));
            ui.add_space(4.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(Key::ThemePickHint))
                        .font(theme::sans(11.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(8.0);

            ui.horizontal(|ui| {
                if widgets::text_button(ui, self.t(Key::ThemeUp), theme::muted(), theme::text())
                    .clicked()
                {
                    if let Some(parent) = picker.directory.parent() {
                        navigate = Some(parent.to_path_buf());
                    }
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(picker.directory.display().to_string())
                            .font(theme::mono(9.0))
                            .color(theme::dim()),
                    )
                    .truncate(),
                );
            });
            ui.add_space(4.0);

            let mut directories = Vec::new();
            let mut files = Vec::new();
            match fs::read_dir(&picker.directory) {
                Ok(entries) => {
                    for entry in entries.flatten().take(2000) {
                        let path = entry.path();
                        if path.is_dir() {
                            directories.push(path);
                        } else if path
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .is_some_and(|ext| {
                                matches!(
                                    ext.to_ascii_lowercase().as_str(),
                                    "png" | "jpg" | "jpeg" | "webp"
                                )
                            })
                        {
                            files.push(path);
                        }
                    }
                    picker.error = None;
                }
                Err(error) => {
                    picker.error = Some(format!("{error}"));
                }
            }
            directories.sort();
            files.sort();

            egui::ScrollArea::vertical()
                .max_height(260.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for directory in &directories {
                        let name = directory
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui.selectable_label(false, format!("▸ {name}")).clicked() {
                            navigate = Some(directory.clone());
                        }
                    }
                    if directories.is_empty() && files.is_empty() {
                        ui.add(
                            egui::Label::new(
                                RichText::new(self.t(Key::ThemeNoImages))
                                    .font(theme::sans(11.0))
                                    .color(theme::dim()),
                            )
                            .wrap(),
                        );
                    }
                    for file in &files {
                        let name = file
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        let selected = picker.selected.as_ref() == Some(file);
                        if ui.selectable_label(selected, name).clicked() {
                            picker.selected = Some(file.clone());
                        }
                    }
                });

            if let Some(error) = &picker.error {
                ui.add_space(6.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(error)
                            .font(theme::sans(10.0))
                            .color(theme::danger()),
                    )
                    .wrap(),
                );
            }

            ui.add_space(14.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let can_open = picker.selected.is_some();
                    if widgets::solid_button(
                        ui,
                        self.t(Key::ThemeOpen),
                        if can_open {
                            theme::accent()
                        } else {
                            theme::line_soft()
                        },
                        if can_open {
                            theme::on_accent()
                        } else {
                            theme::dim()
                        },
                    )
                    .clicked()
                        && can_open
                    {
                        open = picker.selected.clone();
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });

        if modal.should_close() {
            close = true;
        }

        if let Some(path) = open {
            if let Some(editor) = self.theme_editor.as_mut() {
                editor.image = Some(path);
                editor.background = ThemeBgKind::Image;
            }
            return;
        }

        if let Some(directory) = navigate {
            picker.directory = directory;
            picker.selected = None;
            self.file_picker = Some(picker);
            return;
        }

        if !close {
            self.file_picker = Some(picker);
        }
    }

    /// Shared layout for the two destructive confirmations. Returns
    /// `Some(true)` for the primary action, `Some(false)` when the modal was
    /// dismissed, and `None` while it stays open.
    fn confirmation_modal(&self, ctx: &egui::Context, spec: Confirmation<'_>) -> Option<bool> {
        let mut close = false;
        let mut confirmed = false;

        let modal = show_modal(ctx, egui::Id::new(spec.id), |ui| {
            ui.set_width(360.0);
            modal_eyebrow(ui, self.t(spec.title));
            ui.add_space(6.0);
            modal_heading(ui, self.t(spec.question), 22.0);
            ui.add_space(8.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.t(spec.text))
                        .font(theme::sans(12.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let response = if spec.solid {
                        widgets::solid_button(
                            ui,
                            self.t(spec.confirm),
                            theme::danger(),
                            theme::panel(),
                        )
                    } else {
                        widgets::text_button(
                            ui,
                            self.t(spec.confirm),
                            theme::danger(),
                            theme::danger(),
                        )
                    };
                    if response.clicked() {
                        confirmed = true;
                    }
                    if widgets::text_button(ui, self.t(Key::Cancel), theme::muted(), theme::text())
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });

        if modal.should_close() {
            close = true;
        }

        if confirmed {
            Some(true)
        } else if close {
            Some(false)
        } else {
            None
        }
    }

    fn draw_defaults_confirmation(&mut self, ctx: &egui::Context) {
        if !self.confirm_defaults {
            return;
        }

        match self.confirmation_modal(
            ctx,
            Confirmation {
                id: "restore_defaults",
                title: Key::DefaultsTitle,
                question: Key::DefaultsQuestion,
                text: Key::DefaultsText,
                confirm: Key::DefaultsConfirm,
                solid: false,
            },
        ) {
            Some(true) => {
                self.confirm_defaults = false;
                self.restore_defaults(ctx);
            }
            Some(false) => self.confirm_defaults = false,
            None => {}
        }
    }

    fn target_blocked_reason(&self) -> Option<Key> {
        if crate::backend::target_supported() {
            return None;
        }

        #[cfg(target_os = "linux")]
        {
            if crate::backend::linux::is_wayland() {
                return Some(Key::TargetWayland);
            }
        }

        Some(Key::TargetNoDisplay)
    }

    fn hotkey_hint(&self) -> &'static str {
        #[cfg(target_os = "linux")]
        if crate::backend::hotkey_supported() {
            if crate::backend::linux::is_wayland() {
                return self.t(Key::HotkeyHintWayland);
            }
            return self.t(Key::HotkeyHintX11);
        }
        self.t(Key::HotkeyHint)
    }

    fn hotkey_backend_label(&self) -> String {
        match self.daemon_hotkey_backend.as_str() {
            "portal" => self.t(Key::BackendPortal).to_string(),
            "evdev" => self.t(Key::BackendEvdev).to_string(),
            "compositor" => self.t(Key::BackendCompositor).to_string(),
            "x11" => self.t(Key::BackendX11).to_string(),
            _ => String::new(),
        }
    }

    fn draw_hotkey_status(&self, ui: &mut Ui) {
        let backend = self.hotkey_backend_label();
        if !backend.is_empty() {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.fill(Key::HotkeyBackendLabel, &[backend]))
                        .font(theme::sans(10.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
        }
        if !self.daemon_hotkey_active.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(
                        self.fill(Key::Registered, &[hotkey_label(&self.daemon_hotkey_active)]),
                    )
                    .font(theme::sans(10.0))
                    .color(theme::muted()),
                )
                .wrap(),
            );
        }
        if !self.daemon_hold_hotkey_active.is_empty() {
            ui.add(
                egui::Label::new(
                    RichText::new(self.fill(
                        Key::Registered,
                        &[hotkey_label(&self.daemon_hold_hotkey_active)],
                    ))
                    .font(theme::sans(10.0))
                    .color(theme::muted()),
                )
                .wrap(),
            );
        }
        if !self.daemon_hotkey_fallback.is_empty() {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.fill(
                        Key::HotkeyFallback,
                        std::slice::from_ref(&self.daemon_hotkey_fallback),
                    ))
                    .font(theme::sans(10.0))
                    .color(theme::warning()),
                )
                .wrap(),
            );
        }
    }

    fn draw_hotkeys_tab(&mut self, ui: &mut Ui) {
        #[cfg(not(windows))]
        if !crate::backend::hotkey_supported() {
            self.draw_wayland_hotkeys_tab(ui);
            return;
        }
        self.draw_editable_hotkeys_tab(ui);
    }

    fn draw_editable_hotkeys_tab(&mut self, ui: &mut Ui) {
        self.set_row_label_width(ui, &[Key::RowToggleHotkey, Key::RowHoldHotkey]);
        let mut start = None;
        let hotkey_hint_text = self.hotkey_hint();

        ui.horizontal(|ui| {
            row_surface(ui, ROW_HEIGHT);
            let _ = row_label(
                ui,
                self.t(Key::RowToggleHotkey),
                self.t(Key::HintToggleHotkey),
                ROW_HEIGHT,
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let recording = self.recording == Some(RecordTarget::Toggle);
                let response = hotkey_field(
                    ui,
                    &self.hotkey,
                    recording,
                    self.t(Key::RecordWaiting),
                    self.t(Key::NotSet),
                );
                if response.clicked() {
                    start = Some(RecordTarget::Toggle);
                }
                if self.daemon_hotkey_active.is_empty() {
                    response.on_hover_text(hotkey_hint_text);
                } else {
                    response.on_hover_text(
                        self.fill(Key::Registered, &[hotkey_label(&self.daemon_hotkey_active)]),
                    );
                }
            });
        });

        row_divider(ui);

        ui.horizontal(|ui| {
            row_surface(ui, ROW_HEIGHT);
            let _ = row_label(
                ui,
                self.t(Key::RowHoldHotkey),
                self.t(Key::HintHoldHotkey),
                ROW_HEIGHT,
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let recording = self.recording == Some(RecordTarget::Hold);
                let response = hotkey_field(
                    ui,
                    &self.hold_hotkey,
                    recording,
                    self.t(Key::RecordWaiting),
                    self.t(Key::NotSet),
                );
                if response.clicked() {
                    start = Some(RecordTarget::Hold);
                }
                if !self.hold_hotkey.is_empty()
                    && widgets::text_button(ui, self.t(Key::Clear), theme::dim(), theme::danger())
                        .clicked()
                {
                    self.clear_hold_hotkey();
                }
                if !self.daemon_hold_hotkey_active.is_empty() {
                    let _ = response.on_hover_text(self.fill(
                        Key::Registered,
                        &[hotkey_label(&self.daemon_hold_hotkey_active)],
                    ));
                } else {
                    let _ = response.on_hover_text(hotkey_hint_text);
                }
            });
        });

        let hint = if let Some(target) = self.recording {
            Some((
                theme::accent(),
                self.fill(
                    Key::RecordHint,
                    &[match target {
                        RecordTarget::Toggle => self.t(Key::RecordTargetToggle),
                        RecordTarget::Hold => self.t(Key::RecordTargetHold),
                    }
                    .to_string()],
                ),
            ))
        } else if let Some(error) = &self.daemon_hotkey_error {
            Some((theme::danger(), error.clone()))
        } else if self.daemon_hotkey_paused {
            Some((theme::muted(), self.t(Key::HotkeyPaused).to_string()))
        } else {
            None
        };
        if let Some((color, text)) = hint {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(RichText::new(text).font(theme::sans(10.0)).color(color)).wrap(),
            );
        }
        self.draw_hotkey_status(ui);

        if let Some(target) = start {
            if self.recording == Some(target) {
                self.stop_recording(true);
            } else {
                ui.ctx().memory_mut(|memory| memory.stop_text_input());
                self.start_recording(target);
            }
        }
    }

    #[cfg(not(windows))]
    fn draw_wayland_hotkeys_tab(&mut self, ui: &mut Ui) {
        self.set_row_label_width(ui, &[Key::RowGlobal]);
        let bind = self.toggle_bind();

        let global_hint = format!(
            "{} {} {}",
            self.t(Key::HintGlobal),
            self.t(Key::BindHint),
            self.t(Key::HoldWindowsOnly)
        );
        ui.horizontal(|ui| {
            row_surface(ui, ROW_HEIGHT);
            let _ = row_label(ui, self.t(Key::RowGlobal), &global_hint, ROW_HEIGHT);

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let response = widgets::keycap(ui, "MOD+ALT+C", theme::text());
                let response = response.on_hover_text(format!("{}\n{bind}", self.t(Key::CopyBind)));
                if response.clicked() {
                    ui.ctx().copy_text(bind.clone());
                    self.notice = Some(self.t(Key::BindCopied).to_string());
                }
            });
        });

        // The tab would otherwise be a single row in a tall card on Linux.
        // Reuse the existing explanations so the empty space still tells the
        // user how the compositor shortcut works.
        ui.add_space(8.0);
        ui.add(
            egui::Label::new(
                RichText::new(self.t(Key::BindHint))
                    .font(theme::sans(10.5))
                    .color(theme::muted()),
            )
            .wrap(),
        );
        ui.add_space(4.0);
        ui.add(
            egui::Label::new(
                RichText::new(self.t(Key::HoldWindowsOnly))
                    .font(theme::sans(10.5))
                    .color(theme::dim()),
            )
            .wrap(),
        );
        let backend = if self.daemon_hotkey_backend.is_empty() {
            self.t(Key::BackendCompositor).to_string()
        } else {
            self.hotkey_backend_label()
        };
        if !backend.is_empty() {
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.fill(Key::HotkeyBackendLabel, &[backend]))
                        .font(theme::sans(10.0))
                        .color(theme::muted()),
                )
                .wrap(),
            );
        }
        if !self.daemon_hotkey_fallback.is_empty() {
            ui.add_space(2.0);
            ui.add(
                egui::Label::new(
                    RichText::new(self.fill(
                        Key::HotkeyFallback,
                        std::slice::from_ref(&self.daemon_hotkey_fallback),
                    ))
                    .font(theme::sans(10.0))
                    .color(theme::warning()),
                )
                .wrap(),
            );
        }
    }

    #[cfg(not(windows))]
    fn toggle_bind(&self) -> String {
        let executable = std::env::current_exe()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|_| "v-autoclicker".to_string());
        let executable = executable.replace('"', "\\\"");
        format!("Mod+Alt+C {{ spawn \"{executable}\" \"toggle\"; }}")
    }

    #[cfg(not(windows))]
    fn draw_quit_confirmation(&mut self, ctx: &egui::Context) {
        if !self.confirm_quit {
            return;
        }

        match self.confirmation_modal(
            ctx,
            Confirmation {
                id: "quit_daemon",
                title: Key::QuitTitle,
                question: Key::QuitQuestion,
                text: Key::QuitText,
                confirm: Key::QuitConfirm,
                solid: true,
            },
        ) {
            Some(true) => {
                self.confirm_quit = false;
                self.request_quit();
            }
            Some(false) => self.confirm_quit = false,
            None => {}
        }
    }
}

impl egui_software_backend::App for GuiApp {
    fn ui(&mut self, ui: &mut egui::Ui, _backend: &mut SoftwareBackend) {
        if !self.visible.swap(true, Ordering::Relaxed) {
            // Returning from the tray: refresh the worker soon instead of
            // waiting for a hidden-interval poll, and do not mistake the
            // deliberate quiet period for a stalled worker.
            self.last_status_at = Some(Instant::now());
            let _ = self.commands.send(Command::Wake);
        }
        self.handle_close_requested(ui.ctx());

        self.apply_auto_scale(ui.ctx());
        self.sync_tray(ui.ctx());
        self.poll_tray(ui.ctx());
        if self.start_hidden {
            // If the tray icon could not be created, never leave the app
            // running without any window to interact with.
            self.start_hidden = false;
            if self.tray.is_none() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Visible(true));
            }
        }
        self.poll_pipette(ui.ctx());
        self.handle_quick_paste(ui.ctx());
        self.poll_save_errors();
        self.poll_chat_training(ui.ctx());

        self.capture_hotkey(ui.ctx());
        self.drain_events(ui.ctx());
        self.check_worker_health(ui.ctx());
        self.maybe_apply_settings();
        self.poll_updates(ui.ctx());

        theme::paint_backdrop(ui);

        self.draw_custom_titlebar(ui);

        let unified = !self.simple_mode;

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::backdrop_fill())
                    .inner_margin(if unified {
                        Margin::symmetric(10, 8)
                    } else {
                        Margin::symmetric(12, 10)
                    }),
            )
            .show_inside(ui, |ui| {
                if unified {
                    self.draw_unified_ui(ui);
                } else {
                    ui.vertical_centered(|ui| {
                        ui.set_max_width(ui.available_width().min(SIMPLE_CONTENT_WIDTH));
                        self.draw_header(ui);
                        ui.add_space(8.0);
                        self.draw_simple_body(ui);
                    });
                }
            });

        self.draw_resize_handles(ui.ctx());

        if unified {
            self.draw_unified_settings(ui.ctx());
        }

        #[cfg(not(windows))]
        self.draw_quit_confirmation(ui.ctx());
        self.draw_defaults_confirmation(ui.ctx());
        self.draw_update_confirmation(ui.ctx());
        self.draw_profile_dialog(ui.ctx());
        self.draw_config_dialog(ui.ctx());
        self.draw_profile_delete(ui.ctx());
        self.draw_theme_gallery(ui.ctx());
        self.draw_theme_editor(ui.ctx());
        self.draw_theme_delete(ui.ctx());
        self.draw_theme_dialog(ui.ctx());
        self.draw_file_picker(ui.ctx());
        self.draw_chat(ui.ctx());

        // The debounce needs its own wake-up: the software backend waits for
        // events, so an idle window would otherwise not apply or save the
        // pending draft until the user interacts again.
        if let Some(changed_at) = self.draft_changed_at {
            ui.ctx()
                .request_repaint_after(APPLY_DEBOUNCE.saturating_sub(changed_at.elapsed()));
        }
    }

    /// Hidden windows only service the tray and worker state. No tessellation
    /// or painting runs, so hiding to the tray keeps the process light.
    fn hidden_ui(&mut self, ui: &mut egui::Ui, _backend: &mut SoftwareBackend) {
        self.visible.store(false, Ordering::Relaxed);
        self.handle_close_requested(ui.ctx());
        self.poll_tray(ui.ctx());
        self.drain_events(ui.ctx());
        self.poll_save_errors();
        self.sync_tray(ui.ctx());
    }
}

impl Drop for GuiApp {
    fn drop(&mut self) {
        // The worker owns the daemon cleanup (resume, OFF and, on Windows,
        // QUIT). Join it so the process does not exit before that best-effort
        // IPC completes.
        let _ = self.commands.send(Command::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
        self.save_config();
    }
}

pub fn run(start_hidden: bool) -> Result<(), Box<dyn std::error::Error>> {
    let Some(instance) = super::instance::GuiInstance::acquire(start_hidden)? else {
        return Ok(());
    };
    // A hidden start only makes sense together with a tray icon; the config is
    // read again by the app, but the visibility and the initial layout have to
    // be known before the window is created.
    let loaded = config::load();
    let start_hidden = start_hidden && super::tray::SUPPORTED && loaded.config.minimize_to_tray;
    let window = window_size(loaded.config.simple_mode);
    let min_window = min_window_size(loaded.config.simple_mode);

    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size(window)
        .with_min_inner_size(min_window)
        .with_title("V-AutoClicker")
        .with_decorations(false)
        .with_visible(!start_hidden);
    #[cfg(target_os = "linux")]
    {
        viewport = viewport.with_app_id(crate::linux_desktop::APP_ID);
    }
    #[cfg(not(target_os = "linux"))]
    {
        viewport = viewport.with_app_id("v-autoclicker");
    }

    if let Some(icon) = load_icon() {
        viewport = viewport.with_icon(icon);
    }

    if loaded.config.always_on_top && always_on_top_supported() {
        viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnTop);
    }

    let config = SoftwareBackendAppConfiguration::new()
        .viewport_builder(viewport)
        // The cached tiled canvas costs roughly one extra frame buffer plus a
        // copy of every cached primitive. This UI is mostly static, so render
        // straight into the frame buffer and keep the peak RSS lower.
        .caching(false);

    egui_software_backend::run_app_with_software_backend(config, move |ctx| {
        instance.register_context(&ctx);
        GuiApp::new(ctx, start_hidden)
    })
    .map_err(|error| Box::new(error) as Box<dyn std::error::Error>)
}

fn load_icon() -> Option<egui::IconData> {
    let bytes = include_bytes!("../../assets/icon/v-autoclicker-256.png");
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());

    if info.color_type != png::ColorType::Rgba {
        return None;
    }

    Some(egui::IconData {
        rgba: buffer,
        width: info.width,
        height: info.height,
    })
}

/// Always-on-top is a real window hint on Windows and X11 only. On Wayland
/// (and every other platform) winit ignores `set_window_level`, so the
/// controls stay hidden instead of pretending to work.
/// Sends the paired minimum and inner window size commands so both limits
/// always follow the same scale factor.
fn set_viewport_size(ctx: &egui::Context, size: [f32; 2], min: [f32; 2], scale: f32) {
    ctx.send_viewport_cmd(egui::ViewportCommand::MinInnerSize(Vec2::new(
        min[0] * scale,
        min[1] * scale,
    )));
    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
        size[0] * scale,
        size[1] * scale,
    )));
}

/// What the title bar's minimize button should do in the current session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MinimizeAction {
    Minimize,
    /// Tiling compositors have no taskbar to minimize into. Collapse a
    /// maximized window back to its previous tile size instead.
    Restore,
}

fn minimize_action(tiling: bool, maximized: bool) -> MinimizeAction {
    if tiling && maximized {
        MinimizeAction::Restore
    } else {
        MinimizeAction::Minimize
    }
}

/// Detects common tiling Wayland sessions from their socket/desktop markers.
fn tiling_compositor_active() -> bool {
    tiling_compositor_active_from_env(|key| std::env::var(key).ok())
}

fn tiling_compositor_active_from_env(get: impl Fn(&str) -> Option<String>) -> bool {
    const SOCKETS: [&str; 6] = [
        "NIRI_SOCKET",
        "SWAYSOCK",
        "I3SOCK",
        "HYPRLAND_INSTANCE_SIGNATURE",
        "RIVER_SOCKET",
        "BSPWM_SOCKET",
    ];
    if SOCKETS
        .iter()
        .any(|key| get(key).is_some_and(|value| !value.trim().is_empty()))
    {
        return true;
    }

    const DESKTOP_VARS: [&str; 3] = [
        "XDG_CURRENT_DESKTOP",
        "XDG_SESSION_DESKTOP",
        "DESKTOP_SESSION",
    ];
    const TILING_DESKTOPS: [&str; 7] = ["niri", "sway", "hyprland", "i3", "river", "bspwm", "dwl"];
    DESKTOP_VARS
        .iter()
        .filter_map(|key| get(key))
        .any(|desktop| {
            desktop
                .to_ascii_lowercase()
                .split([':', ';', ' ', ','])
                .any(|part| TILING_DESKTOPS.contains(&part))
        })
}

fn always_on_top_supported() -> bool {
    #[cfg(target_os = "linux")]
    {
        !crate::backend::linux::is_wayland()
    }
    #[cfg(not(target_os = "linux"))]
    {
        cfg!(windows)
    }
}

/// Deletes an imported theme background once no custom theme refers to it.
/// Only files inside the app's `backgrounds` folder are removed, so an image
/// that a hand-edited config points at elsewhere is never touched.
fn remove_unused_background(themes: &[CustomTheme], path: &Path) {
    if let Ok(directory) = config::backgrounds_dir() {
        remove_unused_background_in(themes, path, &directory);
    }
}

/// Testable body of [`remove_unused_background`] with an explicit directory.
fn remove_unused_background_in(themes: &[CustomTheme], path: &Path, directory: &Path) {
    let shared = themes
        .iter()
        .any(|theme| matches!(&theme.background, ThemeBackground::Image(other) if other == path));
    if shared {
        return;
    }
    let (Ok(path), Ok(directory)) = (path.canonicalize(), directory.canonicalize()) else {
        return;
    };
    if path.starts_with(&directory) && path.is_file() {
        let _ = fs::remove_file(path);
    }
}

/// Stable fingerprint of every field in the tray snapshot. The GUI compares it
/// before rebuilding the snapshot so an open menu with unchanged state costs
/// only a few hash operations per frame. Preset ids are hashed too because the
/// localized preset labels change with the language.
fn tray_state_key(
    online: bool,
    running: bool,
    paused: bool,
    lang: Lang,
    active: &ActiveProfile,
    profiles: &[Profile],
) -> u64 {
    let mut hasher = DefaultHasher::new();
    online.hash(&mut hasher);
    running.hash(&mut hasher);
    paused.hash(&mut hasher);
    lang.hash(&mut hasher);
    match active {
        ActiveProfile::Preset(preset) => {
            0u8.hash(&mut hasher);
            preset.id().hash(&mut hasher);
        }
        ActiveProfile::User(name) => {
            1u8.hash(&mut hasher);
            name.hash(&mut hasher);
        }
    }
    for preset in Preset::ALL {
        preset.id().hash(&mut hasher);
    }
    for profile in profiles {
        profile.name.hash(&mut hasher);
    }
    hasher.finish()
}

fn window_size(simple: bool) -> [f32; 2] {
    let mut size = if simple {
        SIMPLE_WINDOW_SIZE
    } else {
        UNIFIED_WINDOW_SIZE
    };
    size[1] += CUSTOM_TITLEBAR_HEIGHT;
    size
}

fn min_window_size(simple: bool) -> [f32; 2] {
    let mut size = if simple {
        SIMPLE_MIN_WINDOW_SIZE
    } else {
        UNIFIED_MIN_WINDOW_SIZE
    };
    size[1] += CUSTOM_TITLEBAR_HEIGHT;
    size
}

fn auto_scale_for(monitor_size: Vec2, zoom_factor: f32, window: [f32; 2]) -> f32 {
    // `monitor_size` is reported in egui points at the current zoom level.
    // Convert it back to the unscaled logical size so the result does not
    // depend on the scale we already applied.
    let logical = monitor_size * zoom_factor;
    if !logical.is_finite() || logical.x <= 0.0 || logical.y <= 0.0 {
        return MAX_AUTO_SCALE;
    }

    let fit = ((logical.x - SCREEN_MARGIN_X) / window[0])
        .min((logical.y - SCREEN_MARGIN_Y) / window[1])
        .min(MAX_AUTO_SCALE);
    fit.clamp(MIN_AUTO_SCALE, MAX_AUTO_SCALE)
}

/// Manual interface scale. Unlike the automatic fit it may enlarge the
/// window, but it still shrinks to fit when the chosen percentage would push
/// the window past the screen margins. When the backend does not report a
/// monitor size (some Wayland sessions) the manual value is used as-is.
fn manual_scale_for(
    monitor_size: Option<Vec2>,
    zoom_factor: f32,
    window: [f32; 2],
    manual: f32,
) -> f32 {
    let manual = manual.clamp(config::MIN_INTERFACE_SCALE, config::MAX_INTERFACE_SCALE);
    let Some(monitor_size) = monitor_size else {
        return manual;
    };
    let logical = monitor_size * zoom_factor;
    if !logical.is_finite() || logical.x <= 0.0 || logical.y <= 0.0 {
        return manual;
    }

    let fit =
        ((logical.x - SCREEN_MARGIN_X) / window[0]).min((logical.y - SCREEN_MARGIN_Y) / window[1]);
    manual.min(fit.max(config::MIN_INTERFACE_SCALE))
}

fn row_label(ui: &mut Ui, title: &str, hint: &str, height: f32) -> egui::Response {
    row_label_bare(ui, title, height).on_hover_text(hint)
}

/// Muted heading that starts a group in the System tab. The divider above it
/// gives every section the same rhythm, so the headings no longer float at
/// different distances from the previous row.
fn section_label(ui: &mut Ui, title: &str) {
    ui.add_space(4.0);
    row_divider(ui);
    ui.add_space(4.0);
    ui.label(
        RichText::new(i18n::title_case(title))
            .font(theme::sans_medium(10.0))
            .color(theme::dim()),
    );
    ui.add_space(3.0);
}

/// Row title without its own tooltip. Rows that own the hover surface use this
/// so the hint is shown once, from the full row, instead of twice.
fn row_label_bare(ui: &mut Ui, title: &str, height: f32) -> egui::Response {
    // The column width is chosen per view from the widest label it can show,
    // so every row starts its control at the same x and all sliders in a view
    // end up exactly the same size. Long translations wrap inside the column
    // instead of colliding with the control on the right.
    let column = ui
        .data(|data| data.get_temp::<f32>(egui::Id::new(ROW_LABEL_WIDTH)))
        .unwrap_or(LABEL_WIDTH);
    let galley = ui.painter().layout(
        title.to_owned(),
        theme::sans_medium(13.0),
        theme::text(),
        column,
    );
    let row_height = height.max(galley.size().y);
    let (rect, response) = ui.allocate_exact_size(Vec2::new(column, row_height), Sense::hover());
    ui.painter().galley(
        egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
        galley,
        theme::text(),
    );
    response
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FieldStyle {
    Standard,
    Compact,
}

fn compact_slider_row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    value: &mut f64,
    spec: SliderSpec,
) -> bool {
    compact_slider_row_style(ui, title, hint, value, spec, FieldStyle::Standard)
}

/// Slider row with the narrower field used by the Simple layout, leaving room
/// for the step buttons without shrinking the track to a few pixels.
fn compact_slider_row_simple(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    value: &mut f64,
    spec: SliderSpec,
) -> bool {
    compact_slider_row_style(ui, title, hint, value, spec, FieldStyle::Compact)
}

/// Hairline between parameter rows in the Clicks tab. It is inset from the
/// card edges so it groups the controls without cutting the card in half.
fn row_divider(ui: &mut Ui) {
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 2.0), Sense::hover());
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 12.0, rect.center().y),
            egui::pos2(rect.right() - 12.0, rect.center().y),
        ],
        egui::Stroke::new(1.0_f32, theme::line()),
    );
}

fn row_surface(ui: &mut Ui, height: f32) {
    let rect = egui::Rect::from_min_size(ui.cursor().min, Vec2::new(ui.available_width(), height));
    if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(widgets::ROW_RADIUS),
            theme::alpha(theme::accent(), if theme::is_dark() { 10 } else { 6 }),
        );
    }
}

fn compact_slider_row_style(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    value: &mut f64,
    spec: SliderSpec,
    style: FieldStyle,
) -> bool {
    let mut changed = false;

    let row = ui.horizontal(|ui| {
        row_surface(ui, ROW_HEIGHT);
        // Zero implicit spacing + explicit gaps keeps the right edge of the
        // input group exactly on the card grid for every suffix width.
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.set_min_height(ROW_HEIGHT);
        let _ = row_label_bare(ui, title, ROW_HEIGHT);
        ui.add_space(8.0);

        let field_width = match style {
            FieldStyle::Standard => widgets::numeric_row_width(),
            FieldStyle::Compact => widgets::compact_numeric_row_width(),
        };
        let available = ui.available_width();
        let slider_width = (available - field_width - 10.0).max(60.0);

        ui.allocate_ui_with_layout(
            Vec2::new(slider_width, ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().slider_width = slider_width;
                changed |=
                    widgets::parameter_slider(ui, value, spec.range.clone(), spec.step).changed();
            },
        );

        ui.add_space(10.0);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed |= match style {
                FieldStyle::Standard => widgets::numeric_field(
                    ui,
                    value,
                    spec.range,
                    spec.step,
                    spec.decimals,
                    spec.step,
                ),
                FieldStyle::Compact => widgets::numeric_field_compact(
                    ui,
                    value,
                    spec.range,
                    spec.step,
                    spec.decimals,
                    spec.step,
                ),
            };
        });
    });
    let _ = row.response.on_hover_text(hint);

    changed
}

/// Slider followed by a compact percent readout. The readout width is
/// reserved before placing the slider so the label cannot push the row past
/// the card or modal inner edge.
fn percent_slider(
    ui: &mut Ui,
    value: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
) -> bool {
    let spacing = ui.spacing().item_spacing.x;
    let gap = if spacing > 0.0 { 0.0 } else { 6.0 };
    let label_width = ui
        .painter()
        .layout_no_wrap(String::from("100%"), theme::mono(9.5), theme::dim())
        .size()
        .x
        .ceil();
    let slider_width = (ui.available_width() - spacing - gap - label_width).max(1.0);

    let changed = ui
        .allocate_ui_with_layout(
            Vec2::new(slider_width, ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| widgets::parameter_slider(ui, value, range, step).changed(),
        )
        .inner;
    if gap > 0.0 {
        ui.add_space(gap);
    }
    ui.allocate_ui_with_layout(
        Vec2::new(label_width, ROW_HEIGHT),
        Layout::right_to_left(Align::Center),
        |ui| {
            ui.label(
                RichText::new(format!("{}%", value.round() as u8))
                    .font(theme::mono(9.5))
                    .color(theme::dim()),
            );
        },
    );
    changed
}

fn compact_integer_row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    value: &mut u64,
    range: std::ops::RangeInclusive<u64>,
) -> bool {
    let mut changed = false;

    let row = ui.horizontal(|ui| {
        row_surface(ui, ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.set_min_height(ROW_HEIGHT);
        let _ = row_label_bare(ui, title, ROW_HEIGHT);
        ui.add_space(8.0);

        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed |= widgets::integer_field(ui, value, range, 1.0, 1);
        });
    });
    let _ = row.response.on_hover_text(hint);

    changed
}

const THEME_CARD_HEIGHT: f32 = 76.0;

fn modal_viewport_height(ctx: &egui::Context) -> f32 {
    // `inner_rect` is not filled in by every backend, so fall back to the
    // context rect instead of assuming a large desktop window: otherwise a
    // modal opened from the 440x580 window is taller than the window and its
    // title and buttons get clipped.
    ctx.input(|input| input.viewport().inner_rect.map(|rect| rect.height()))
        .unwrap_or_else(|| ctx.content_rect().height())
}

/// Keeps a dialog inside a short window: the body scrolls while the header and
/// footer stay visible.
fn modal_max_height(ctx: &egui::Context) -> f32 {
    (modal_viewport_height(ctx) - 160.0).clamp(260.0, 760.0)
}

/// Available height inside the settings dialog frame. Leaves an outer margin
/// so the rounded dialog and its shadow are not clipped by the viewport on
/// floating compositor windows.
fn settings_modal_inner_height(ctx: &egui::Context) -> f32 {
    let height = modal_viewport_height(ctx) - 48.0 - 2.0 * SETTINGS_MODAL_MARGIN;
    height.clamp(240.0, SETTINGS_MODAL_MAX_INNER_HEIGHT)
}

/// Linux talks to a background daemon and shows its status in the settings
/// footer. Windows clicks in-process, so the footer is omitted there.
fn settings_has_daemon_footer() -> bool {
    cfg!(not(windows))
}

/// Vertical space reserved for the footer rows below the settings body.
fn settings_footer_reserve(wide: bool, daemon_footer: bool) -> f32 {
    let daemon = if daemon_footer {
        SETTINGS_DAEMON_FOOTER_HEIGHT
    } else {
        0.0
    };
    let version = if wide {
        0.0
    } else {
        SETTINGS_VERSION_FOOTER_HEIGHT
    };
    daemon + version
}

/// Remaining height for the settings body after the measured header and the
/// reserved footer. The body scrolls, so the whole dialog always fits.
fn settings_body_height(
    inner_height: f32,
    header_height: f32,
    wide: bool,
    daemon_footer: bool,
) -> f32 {
    (inner_height - header_height - settings_footer_reserve(wide, daemon_footer))
        .max(SETTINGS_MIN_BODY_HEIGHT)
}

/// Header shared by the settings modal and the layout tests. The only close
/// control in the modal is the icon button returned here, in the top-right.
fn settings_modal_header(ui: &mut Ui, lang: Lang) -> egui::Response {
    let mut close = None;
    ui.horizontal(|ui| {
        modal_eyebrow(ui, "V-AutoClicker");
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = Some(widgets::icon_button(
                ui,
                widgets::Icon::Close,
                i18n::tr(lang, Key::SettingsClose),
                false,
            ));
        });
    });
    ui.add_space(2.0);
    modal_heading(
        ui,
        &i18n::title_case(i18n::tr(lang, Key::SettingsTitle)),
        22.0,
    );
    ui.add_space(3.0);
    ui.add(
        egui::Label::new(
            RichText::new(i18n::tr(lang, Key::SettingsSubtitle))
                .font(theme::sans(11.5))
                .color(theme::muted()),
        )
        .wrap(),
    );
    ui.add_space(8.0);
    theme::rule(ui);
    ui.add_space(10.0);
    close.expect("settings header should draw its close button")
}

/// Footer below the settings body. Linux adds the daemon status and quit
/// action, while narrow layouts also repeat the app version on the left.
fn settings_modal_footer(
    ui: &mut Ui,
    lang: Lang,
    wide: bool,
    daemon_footer: bool,
    online: bool,
    offline_reason: Option<&str>,
) -> bool {
    let mut quit = false;
    if daemon_footer {
        ui.add_space(8.0);
        row_divider(ui);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui.painter().circle_filled(
                dot.center(),
                3.0,
                if online {
                    theme::accent()
                } else {
                    theme::dim()
                },
            );
            let status = i18n::title_case(i18n::tr(
                lang,
                if online {
                    Key::DaemonRunning
                } else {
                    Key::DaemonStopped
                },
            ));
            let response = ui.label(
                RichText::new(status)
                    .font(theme::sans_medium(10.5))
                    .color(theme::muted()),
            );
            if let Some(reason) = offline_reason {
                let _ = response.on_hover_text(reason);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_enabled_ui(online, |ui| {
                    let label = i18n::title_case(i18n::tr(lang, Key::QuitDaemon));
                    if widgets::text_button(ui, &label, theme::muted(), theme::danger()).clicked() {
                        quit = true;
                    }
                });
            });
        });
    }

    if !wide {
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!("V-AutoClicker · {}", settings_version_text()))
                .font(theme::mono(9.5))
                .color(theme::dim()),
        )
        .on_hover_text(i18n::tr(lang, Key::RowVersion));
    }
    quit
}

/// Draws the complete settings dialog shell around `body` and returns whether
/// the user asked to close settings or quit the daemon. Keeping one shell for
/// the app and tests guarantees that the top-right close control, the body
/// budget and the footer fit are verified in the real layout.
fn show_settings_modal(
    ctx: &egui::Context,
    lang: Lang,
    blocked_by_modal: bool,
    daemon_footer: bool,
    online: bool,
    offline_reason: Option<&str>,
    body: impl FnOnce(&mut Ui, f32, bool),
) -> (bool, bool, egui::Rect, egui::Rect) {
    let inner_width = modal_width(ctx, UNIFIED_SETTINGS_MODAL_WIDTH);
    let wide = inner_width >= SETTINGS_WIDE_BREAKPOINT;
    let mut close = false;
    let mut quit = false;
    let mut close_rect = egui::Rect::NOTHING;

    let modal = show_modal(ctx, egui::Id::new("unified_settings"), |ui| {
        ui.set_width(inner_width);
        let modal_top = ui.cursor().top();
        let close_button = settings_modal_header(ui, lang);
        close_rect = close_button.rect;
        if close_button.clicked() {
            close = true;
        }
        let header_height = ui.cursor().top() - modal_top;
        let inner_height = settings_modal_inner_height(ui.ctx());
        let body_height = settings_body_height(inner_height, header_height, wide, daemon_footer);
        body(ui, body_height, wide);
        quit = settings_modal_footer(ui, lang, wide, daemon_footer, online, offline_reason);
    });

    if !blocked_by_modal && modal.should_close() {
        close = true;
    }
    (close, quit, modal.response.rect, close_rect)
}

/// Maps egui's key enum to the Windows virtual-key codes used by the rest of
/// the app, so key-spam configs are portable between Linux and Windows.
fn vk_for_key(key: egui::Key) -> Option<u32> {
    use egui::Key;
    Some(match key {
        Key::A => 0x41,
        Key::B => 0x42,
        Key::C => 0x43,
        Key::D => 0x44,
        Key::E => 0x45,
        Key::F => 0x46,
        Key::G => 0x47,
        Key::H => 0x48,
        Key::I => 0x49,
        Key::J => 0x4A,
        Key::K => 0x4B,
        Key::L => 0x4C,
        Key::M => 0x4D,
        Key::N => 0x4E,
        Key::O => 0x4F,
        Key::P => 0x50,
        Key::Q => 0x51,
        Key::R => 0x52,
        Key::S => 0x53,
        Key::T => 0x54,
        Key::U => 0x55,
        Key::V => 0x56,
        Key::W => 0x57,
        Key::X => 0x58,
        Key::Y => 0x59,
        Key::Z => 0x5A,
        Key::Num0 => 0x30,
        Key::Num1 => 0x31,
        Key::Num2 => 0x32,
        Key::Num3 => 0x33,
        Key::Num4 => 0x34,
        Key::Num5 => 0x35,
        Key::Num6 => 0x36,
        Key::Num7 => 0x37,
        Key::Num8 => 0x38,
        Key::Num9 => 0x39,
        Key::F1 => 0x70,
        Key::F2 => 0x71,
        Key::F3 => 0x72,
        Key::F4 => 0x73,
        Key::F5 => 0x74,
        Key::F6 => 0x75,
        Key::F7 => 0x76,
        Key::F8 => 0x77,
        Key::F9 => 0x78,
        Key::F10 => 0x79,
        Key::F11 => 0x7A,
        Key::F12 => 0x7B,
        Key::F13 => 0x7C,
        Key::F14 => 0x7D,
        Key::F15 => 0x7E,
        Key::F16 => 0x7F,
        Key::F17 => 0x80,
        Key::F18 => 0x81,
        Key::F19 => 0x82,
        Key::F20 => 0x83,
        Key::Space => 0x20,
        Key::Tab => 0x09,
        Key::Enter => 0x0D,
        Key::Escape => 0x1B,
        Key::Backspace => 0x08,
        Key::Delete => 0x2E,
        Key::Insert => 0x2D,
        Key::Home => 0x24,
        Key::End => 0x23,
        Key::PageUp => 0x21,
        Key::PageDown => 0x22,
        Key::ArrowLeft => 0x25,
        Key::ArrowUp => 0x26,
        Key::ArrowRight => 0x27,
        Key::ArrowDown => 0x28,
        Key::Minus => 0xBD,
        Key::Equals => 0xBB,
        Key::OpenBracket => 0xDB,
        Key::CloseBracket => 0xDD,
        Key::Backslash => 0xDC,
        Key::Semicolon => 0xBA,
        Key::Quote => 0xDE,
        Key::Comma => 0xBC,
        Key::Period => 0xBE,
        Key::Slash => 0xBF,
        Key::Backtick => 0xC0,
        _ => return None,
    })
}

fn quick_button(ui: &mut Ui, label: &str, hint: &str) -> bool {
    widgets::text_button(ui, label, theme::muted(), theme::accent())
        .on_hover_text(hint)
        .clicked()
}

/// Accepts the usual clipboard shapes: `100,200`, `100 200`, `(100, 200)`.
fn parse_point(text: &str) -> Option<Point> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for character in text.chars() {
        if character.is_ascii_digit() || (character == '-' && current.is_empty()) {
            current.push(character);
        } else if !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    if parts.len() != 2 {
        return None;
    }
    Some(Point::new(parts[0].parse().ok()?, parts[1].parse().ok()?))
}

fn format_point(point: Point) -> String {
    format!("{}, {}", point.x, point.y)
}

/// Small reset button used by the theme editor. It stays visible but disabled
/// when the field already matches its default value.
fn reset_field_button(ui: &mut Ui, enabled: bool, tooltip: &str) -> bool {
    ui.add_enabled_ui(enabled, |ui| {
        widgets::icon_button(ui, widgets::Icon::Reset, tooltip, false)
    })
    .inner
    .clicked()
}

/// Shortens a label to a character budget so custom theme names cannot push
/// the row actions out of a narrow gallery.
fn elide(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let mut shortened: String = text.chars().take(max_chars.saturating_sub(1)).collect();
    shortened.push('…');
    shortened
}

/// Small muted overline shared by the app's modal headers.
fn modal_eyebrow(ui: &mut Ui, text: &str) {
    ui.label(
        RichText::new(text)
            .font(theme::mono_medium(9.0))
            .color(theme::dim()),
    );
}

/// Semibold dialog heading; the callers only differ in font size.
fn modal_heading(ui: &mut Ui, text: &str, size: f32) {
    ui.label(
        RichText::new(text)
            .font(theme::sans_semibold(size))
            .color(theme::text()),
    );
}

/// Shows the app-wide modal frame: dimmed backdrop, glass-aware dialog frame
/// and the specular rim on the modal's own layer.
fn show_modal<R>(
    ctx: &egui::Context,
    id: egui::Id,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::ModalResponse<R> {
    let modal = egui::Modal::new(id)
        .backdrop_color(theme::modal_backdrop())
        .frame(theme::dialog())
        .show(ctx, add);
    theme::paint_dialog_edge(ctx, modal.response.layer_id, modal.response.rect);
    modal
}

fn modal_width(ctx: &egui::Context, max: f32) -> f32 {
    // The dialog frame adds 24 px of inner margin on both sides. Subtract it
    // together with a small gap so the modal never overflows a narrow window.
    let width = ctx
        .input(|input| input.viewport().inner_rect.map(|rect| rect.width()))
        .unwrap_or_else(|| ctx.content_rect().width());
    (width - 56.0).clamp(320.0, max)
}

fn paint_cover(
    painter: &egui::Painter,
    rect: egui::Rect,
    texture: &egui::TextureHandle,
    size: Vec2,
) {
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let target = egui::Rect::from_center_size(rect.center(), size * scale);
    let clipped = painter.with_clip_rect(rect);
    clipped.image(
        texture.id(),
        target,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn paint_theme_swatch(
    painter: &egui::Painter,
    rect: egui::Rect,
    preview: theme::Preview,
    thumb: Option<&theme::Thumbnail>,
) {
    let clipped = painter.with_clip_rect(rect);
    clipped.rect_filled(rect, egui::CornerRadius::same(7), preview.bg);
    if let Some(thumb) = thumb {
        paint_cover(&clipped, rect, &thumb.texture, thumb.size);
    } else {
        if preview.glass {
            // A miniature of the glass wallpaper: tinted gradient, soft colour
            // glow and a frosted pane so the Liquid Glass swatch does not
            // read as a flat pale square in the gallery.
            let (top, bottom) = if preview.dark {
                (Color32::from_rgb(30, 34, 44), Color32::from_rgb(16, 18, 25))
            } else {
                (
                    Color32::from_rgb(238, 242, 248),
                    Color32::from_rgb(214, 222, 235),
                )
            };
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(rect.left_top(), top);
            mesh.colored_vertex(rect.right_top(), top);
            mesh.colored_vertex(rect.right_bottom(), bottom);
            mesh.colored_vertex(rect.left_bottom(), bottom);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            clipped.add(egui::Shape::mesh(mesh));
            let glow = (rect.width().min(rect.height()) * 0.55).max(3.0);
            clipped.circle_filled(
                egui::pos2(
                    rect.left() + rect.width() * 0.22,
                    rect.top() + rect.height() * 0.2,
                ),
                glow,
                theme::alpha(preview.accent, if preview.dark { 70 } else { 48 }),
            );
            clipped.circle_filled(
                egui::pos2(
                    rect.right() - rect.width() * 0.16,
                    rect.bottom() - rect.height() * 0.12,
                ),
                glow * 0.8,
                theme::alpha(
                    Color32::from_rgb(243, 166, 192),
                    if preview.dark { 36 } else { 54 },
                ),
            );
        }
        let margin = (rect.width().min(rect.height()) * 0.14).clamp(2.0, 6.0);
        let bar_height = (rect.height() * 0.17).clamp(2.0, 7.0);
        let panel = egui::Rect::from_min_max(
            egui::pos2(rect.left() + margin, rect.top() + margin),
            egui::pos2(rect.right() - margin, rect.top() + margin + bar_height),
        );
        let panel_fill = if preview.glass {
            theme::alpha(preview.panel, if preview.dark { 150 } else { 185 })
        } else {
            preview.panel
        };
        clipped.rect_filled(panel, egui::CornerRadius::same(2), panel_fill);
        let line_top = panel.bottom() + margin.max(2.0);
        let mut line = egui::Rect::from_min_max(
            egui::pos2(rect.left() + margin * 1.5, line_top),
            egui::pos2(rect.right() - margin * 2.0, line_top + 1.5),
        );
        clipped.rect_filled(
            line,
            egui::CornerRadius::same(1),
            theme::alpha(preview.text, 150),
        );
        line = egui::Rect::from_min_max(
            egui::pos2(rect.left() + margin * 1.5, line_top + 3.5),
            egui::pos2(rect.right() - margin * 3.0, line_top + 5.0),
        );
        clipped.rect_filled(
            line,
            egui::CornerRadius::same(1),
            theme::alpha(preview.text, 80),
        );
        let dot = (rect.height() * 0.16).clamp(2.0, 5.0);
        clipped.circle_filled(
            egui::pos2(rect.right() - margin - dot, rect.bottom() - margin - dot),
            dot,
            preview.accent,
        );
    }
    clipped.rect_stroke(
        rect,
        egui::CornerRadius::same(7),
        egui::Stroke::new(1.0_f32, theme::alpha(Color32::BLACK, 40)),
        egui::StrokeKind::Inside,
    );
}

/// One of the All / Light / Dark filter chips above the theme gallery.
fn theme_filter_chip(ui: &mut Ui, label: &str, selected: bool) -> bool {
    let color = if selected {
        theme::on_accent()
    } else {
        theme::muted()
    };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_string(), theme::sans_medium(10.0), color);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(galley.size().x + 20.0, 24.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(
        rect,
        egui::CornerRadius::same(12),
        if selected {
            theme::accent()
        } else if response.hovered() {
            theme::alpha(theme::accent(), 12)
        } else {
            theme::field()
        },
    );
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(12),
        egui::Stroke::new(
            1.0_f32,
            if selected {
                theme::accent()
            } else {
                theme::line_soft()
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        color,
    );
    response.clicked()
}

/// Paints the shared selector pill frame and returns its clipped painter.
fn paint_choice_pill(ui: &Ui, rect: egui::Rect, hovered: bool, open: bool) -> egui::Painter {
    let active = hovered || open;
    let fill = if active {
        theme::alpha(theme::accent(), if theme::is_dark() { 18 } else { 10 })
    } else {
        theme::field()
    };
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(9), fill);
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(9),
        egui::Stroke::new(
            1.0_f32,
            if active {
                theme::alpha(theme::accent(), 150)
            } else {
                theme::line_soft()
            },
        ),
        egui::StrokeKind::Inside,
    );
    painter
}

/// Painted chevron shared by the selector pills so it does not depend on the
/// bundled fonts.
fn paint_choice_chevron(painter: &egui::Painter, rect: egui::Rect) {
    let tip = egui::pos2(rect.right() - 13.0, rect.center().y);
    let stroke = egui::Stroke::new(1.4_f32, theme::dim());
    painter.line_segment([tip + egui::vec2(-3.0, -3.5), tip], stroke);
    painter.line_segment([tip, tip + egui::vec2(-3.0, 3.5)], stroke);
}

/// One-line language selector styled like the theme pill so both rows align.
fn language_choice_pill(ui: &mut Ui, selected: &mut Language) -> egui::Response {
    let width = ui.available_width().min(CHOICE_PILL_WIDTH);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, CHOICE_PILL_HEIGHT), Sense::hover());
    let id = ui.make_persistent_id("language_choice");
    let mut response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let popup_id = id.with("popup");
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let painter = paint_choice_pill(ui, rect, response.hovered(), open);

    let galley = painter.layout_no_wrap(
        selected.native_label().to_string(),
        theme::sans_medium(11.5),
        theme::text(),
    );
    painter.galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
        galley,
        theme::text(),
    );
    paint_choice_chevron(&painter, rect);

    let mut chosen = *selected;
    egui::Popup::menu(&response)
        .id(popup_id)
        .width(rect.width())
        .show(|ui| {
            for language in Language::ALL {
                ui.selectable_value(&mut chosen, language, language.native_label());
            }
        });
    if chosen != *selected {
        *selected = chosen;
        response.mark_changed();
    }
    response
}

const INTERFACE_SCALE_PRESETS: [f32; 7] = [0.0, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5];

fn scale_label(scale: f32, auto: &str) -> String {
    if scale <= 0.0 {
        auto.to_string()
    } else {
        format!("{:.0}%", scale * 100.0)
    }
}

fn interface_scale_pill(ui: &mut Ui, selected: &mut f32, auto: &str) -> egui::Response {
    let width = ui.available_width().min(CHOICE_PILL_WIDTH);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, CHOICE_PILL_HEIGHT), Sense::hover());
    let id = ui.make_persistent_id("interface_scale_choice");
    let mut response = ui
        .interact(rect, id, Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let popup_id = id.with("popup");
    let open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let painter = paint_choice_pill(ui, rect, response.hovered(), open);

    let galley = painter.layout_no_wrap(
        scale_label(*selected, auto),
        theme::sans_medium(11.5),
        theme::text(),
    );
    painter.galley(
        egui::pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5),
        galley,
        theme::text(),
    );
    paint_choice_chevron(&painter, rect);

    let mut chosen = *selected;
    egui::Popup::menu(&response)
        .id(popup_id)
        .width(rect.width())
        .show(|ui| {
            for preset in INTERFACE_SCALE_PRESETS {
                let label = scale_label(preset, auto);
                let active = (chosen - preset).abs() < 0.001;
                if ui.selectable_label(active, label).clicked() {
                    chosen = preset;
                }
            }
        });
    if (chosen - *selected).abs() > 0.001 {
        *selected = chosen;
        response.mark_changed();
    }
    response
}

/// One-line theme selector: a swatch, the name, a light/dark badge and a
/// chevron inside a field sized like the other compact rows. Long custom names
/// are elided instead of widening the row.
fn theme_choice_pill(
    ui: &mut Ui,
    name: &str,
    preview: theme::Preview,
    thumb: Option<&theme::Thumbnail>,
) -> egui::Response {
    const SWATCH: f32 = 18.0;
    let width = ui.available_width().min(CHOICE_PILL_WIDTH);
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, CHOICE_PILL_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = paint_choice_pill(ui, rect, response.hovered(), false);

    let swatch = egui::Rect::from_min_size(
        egui::pos2(rect.left() + 5.0, rect.center().y - SWATCH * 0.5),
        Vec2::splat(SWATCH),
    );
    paint_theme_swatch(&painter, swatch, preview, thumb);
    paint_choice_chevron(&painter, rect);

    let badge = egui::Rect::from_center_size(
        egui::pos2(rect.right() - 35.0, rect.center().y),
        Vec2::new(17.0, 15.0),
    );
    painter.rect_filled(
        badge,
        egui::CornerRadius::same(4),
        theme::alpha(theme::line_soft(), 170),
    );
    painter.text(
        badge.center(),
        egui::Align2::CENTER_CENTER,
        if preview.dark { "D" } else { "L" },
        theme::mono(7.0),
        theme::muted(),
    );

    let text_left = swatch.right() + 8.0;
    let text_width = (badge.left() - 6.0 - text_left).max(0.0);
    let budget = ((text_width / 7.2).round() as usize).max(3);
    let name_galley =
        painter.layout_no_wrap(elide(name, budget), theme::sans_medium(11.5), theme::text());
    painter.galley(
        egui::pos2(text_left, rect.center().y - name_galley.size().y * 0.5),
        name_galley,
        theme::text(),
    );
    response
}

fn theme_card(
    ui: &mut Ui,
    label: &str,
    preview: theme::Preview,
    thumb: Option<&theme::Thumbnail>,
    selected: bool,
    width: f32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(width, THEME_CARD_HEIGHT), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, egui::CornerRadius::same(10), preview.bg);

    let image_rect = egui::Rect::from_min_max(
        egui::pos2(rect.left() + 4.0, rect.top() + 4.0),
        egui::pos2(rect.right() - 4.0, rect.bottom() - 21.0),
    );
    paint_theme_swatch(&painter, image_rect, preview, thumb);

    let text_color = if preview.dark {
        theme::alpha(Color32::WHITE, 228)
    } else {
        Color32::from_rgb(32, 30, 27)
    };
    let galley = painter.layout_no_wrap(label.to_string(), theme::sans_medium(9.5), text_color);
    painter.galley(
        egui::pos2(
            rect.center().x - galley.size().x * 0.5,
            rect.bottom() - 11.0 - galley.size().y * 0.5,
        ),
        galley,
        text_color,
    );

    let stroke = if selected {
        egui::Stroke::new(2.0_f32, preview.accent)
    } else {
        egui::Stroke::new(1.0_f32, theme::alpha(Color32::BLACK, 36))
    };
    painter.rect_stroke(
        rect,
        egui::CornerRadius::same(10),
        stroke,
        egui::StrokeKind::Inside,
    );
    if selected {
        painter.circle_filled(
            egui::pos2(rect.right() - 10.0, rect.top() + 10.0),
            4.5,
            preview.accent,
        );
    }
    response
}

/// Copies a selected image into the config folder so the theme keeps working
/// if the original is moved or deleted. Re-selecting the same image is a no-op.
fn import_theme_background(id: u32, source: &Path) -> Result<PathBuf, String> {
    if !source.is_file() {
        return Err(format!("image not found: {}", source.display()));
    }
    let extension = source
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.to_ascii_lowercase())
        .filter(|ext| matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp"))
        .ok_or_else(|| "unsupported image format".to_string())?;

    let directory = config::backgrounds_dir().map_err(|error| format!("{error:#}"))?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("failed to create {}: {error}", directory.display()))?;
    let destination = directory.join(format!("theme-{id}.{extension}"));

    let source = source
        .canonicalize()
        .unwrap_or_else(|_| source.to_path_buf());
    let same = destination
        .canonicalize()
        .map(|existing| existing == source)
        .unwrap_or(false);
    if !same {
        fs::copy(&source, &destination).map_err(|error| {
            format!(
                "failed to copy {} to {}: {error}",
                source.display(),
                destination.display()
            )
        })?;
    }
    Ok(destination)
}

fn random_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0)
}

fn update_supported() -> bool {
    if option_env!("V_AUTOCLICKER_DISTRO").is_some() {
        return false;
    }
    if std::env::current_exe().is_ok_and(|path| path.starts_with("/usr/")) {
        return false;
    }
    crate::update::asset_name_for(std::env::consts::OS, std::env::consts::ARCH).is_some()
}

fn search_terms_match(terms: &[&str], title: &str, hint: &str, tab: &str) -> bool {
    if terms.is_empty() {
        return false;
    }
    let title = title.to_lowercase();
    let hint = hint.to_lowercase();
    let tab = tab.to_lowercase();
    terms
        .iter()
        .all(|term| title.contains(term) || hint.contains(term) || tab.contains(term))
}

/// Sidebar entry in the settings modal. Each tab shows a title and a short
/// description so the navigation column stays informative and balanced.
fn settings_nav_item(ui: &mut Ui, label: &str, hint: &str, selected: bool) -> bool {
    let (rect, response) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let painter = ui.painter();
    if selected {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(10),
            theme::alpha(theme::accent(), if theme::is_dark() { 30 } else { 18 }),
        );
        painter.rect_stroke(
            rect,
            egui::CornerRadius::same(10),
            egui::Stroke::new(1.0_f32, theme::alpha(theme::accent(), 90)),
            egui::StrokeKind::Inside,
        );
        let bar = egui::Rect::from_min_size(
            egui::pos2(rect.left() + 4.0, rect.center().y - 9.0),
            Vec2::new(3.0, 18.0),
        );
        painter.rect_filled(bar, egui::CornerRadius::same(2), theme::accent());
    } else if response.hovered() {
        painter.rect_filled(
            rect,
            egui::CornerRadius::same(10),
            theme::alpha(theme::field(), 170),
        );
    }
    let color = if selected {
        theme::accent()
    } else {
        theme::text()
    };
    let font = if selected {
        theme::sans_semibold(12.5)
    } else {
        theme::sans_medium(12.5)
    };
    let title = painter.layout_no_wrap(label.to_owned(), font, color);
    let title_height = title.size().y;
    let hint_color = if selected {
        theme::muted()
    } else {
        theme::dim()
    };
    let hint_galley = painter.layout_no_wrap(hint.to_owned(), theme::sans(9.5), hint_color);
    let block_height = title_height + 3.0 + hint_galley.size().y;
    let top = rect.center().y - block_height * 0.5;
    let text_x = rect.left() + 15.0;
    painter.galley(egui::pos2(text_x, top), title, color);
    painter
        .with_clip_rect(egui::Rect::from_min_max(
            egui::pos2(text_x, rect.top()),
            egui::pos2(rect.right() - 8.0, rect.bottom()),
        ))
        .galley(
            egui::pos2(text_x, top + title_height + 3.0),
            hint_galley,
            hint_color,
        );
    response.clicked()
}

fn settings_version_text() -> String {
    format!("v{}", update::CURRENT_VERSION)
}

/// Height of the sidebar footer that pins the app version to the bottom of the
/// navigation pane.
const SETTINGS_SIDEBAR_FOOTER_HEIGHT: f32 = 52.0;

fn settings_sidebar_nav_height(height: f32, used: f32) -> f32 {
    (height - used - SETTINGS_SIDEBAR_FOOTER_HEIGHT).max(80.0)
}

fn draw_settings_sidebar_footer(ui: &mut Ui, top: f32, height: f32, tooltip: &str) {
    let used = ui.cursor().top() - top;
    ui.add_space((height - used - SETTINGS_SIDEBAR_FOOTER_HEIGHT).max(0.0));
    theme::rule(ui);
    ui.add_space(8.0);
    draw_settings_version(ui, tooltip);
}

fn draw_settings_version(ui: &mut Ui, tooltip: &str) {
    ui.with_layout(Layout::top_down(Align::Min), |ui| {
        // These rows contain no interactive controls, so they should hug the
        // text instead of reserving the global 32 px button height. Otherwise
        // the two-line footer grows taller than the sidebar space budget and
        // pushes the settings dialog past the bottom of a floating window.
        ui.spacing_mut().interact_size.y = 0.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 7.0;
            let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
            ui.painter()
                .circle_filled(dot.center(), 3.0, theme::accent());
            ui.label(
                RichText::new("V-AutoClicker")
                    .font(theme::sans_medium(11.0))
                    .color(theme::text()),
            );
        });
        ui.add_space(1.0);
        ui.horizontal(|ui| {
            ui.add_space(15.0);
            ui.label(
                RichText::new(settings_version_text())
                    .font(theme::mono(9.5))
                    .color(theme::dim()),
            )
            .on_hover_text(tooltip);
        });
    });
}

/// Clickable result card in settings search.
fn settings_search_result_row(ui: &mut Ui, title: &str, subtitle: &str) -> bool {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 48.0), Sense::hover());
    let response = ui
        .interact(
            rect,
            ui.id().with(("settings_search_result", title)),
            Sense::click(),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(widgets::ROW_RADIUS),
            theme::alpha(theme::accent(), if theme::is_dark() { 10 } else { 6 }),
        );
    }
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(egui::vec2(10.0, 5.0)))
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing.y = 2.0;
    child.add(
        egui::Label::new(
            RichText::new(title)
                .font(theme::sans_medium(12.5))
                .color(theme::text()),
        )
        .truncate(),
    );
    child.add(
        egui::Label::new(
            RichText::new(subtitle)
                .font(theme::sans(10.0))
                .color(theme::muted()),
        )
        .truncate(),
    );
    response.clicked()
}

/// Choice row whose control needs the full card width, such as the five-way
/// mouse button selector. The label sits above the control so long localized
/// button names never squeeze it into unreadable slivers.
fn compact_stacked_choice_row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let mut changed = false;
    let row = ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        let width = ui.available_width();
        let label =
            ui.painter()
                .layout_no_wrap(title.to_owned(), theme::sans_medium(13.0), theme::text());
        let row_height = label.size().y + 4.0 + 32.0;
        row_surface(ui, row_height);
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, label.size().y), Sense::hover());
        ui.painter().galley(
            egui::pos2(rect.left(), rect.center().y - label.size().y * 0.5),
            label,
            theme::text(),
        );
        changed = add(ui);
    });
    let _ = row.response.on_hover_text(hint);
    changed
}

fn compact_choice_row(
    ui: &mut Ui,
    title: &str,
    hint: &str,
    add: impl FnOnce(&mut Ui) -> bool,
) -> bool {
    let mut changed = false;

    let row = ui.horizontal(|ui| {
        row_surface(ui, ROW_HEIGHT);
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.set_min_height(ROW_HEIGHT);
        let _ = row_label_bare(ui, title, ROW_HEIGHT);
        ui.add_space(8.0);

        ui.allocate_ui_with_layout(
            Vec2::new(ui.available_width(), ROW_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| changed = add(ui),
        );
    });
    let _ = row.response.on_hover_text(hint);

    changed
}

fn hotkey_field(
    ui: &mut Ui,
    combo: &str,
    recording: bool,
    waiting: &str,
    empty: &str,
) -> egui::Response {
    // Keep enough room for the Clear action that shares the hold row.
    let width = ui.available_width().clamp(110.0, 140.0);
    let label = if recording {
        waiting.to_string()
    } else if combo.is_empty() {
        empty.to_string()
    } else {
        hotkey_label(combo)
    };
    let text_color = if recording {
        theme::accent()
    } else if combo.is_empty() {
        theme::dim()
    } else {
        theme::text()
    };
    let button = egui::Button::new(
        RichText::new(label)
            .font(theme::mono_medium(10.5))
            .color(text_color),
    )
    .fill(if recording {
        theme::alpha(theme::accent(), 10)
    } else {
        theme::field()
    })
    .stroke(egui::Stroke::new(
        1.0_f32,
        if recording {
            theme::accent()
        } else {
            theme::line()
        },
    ))
    .corner_radius(egui::CornerRadius::same(8))
    .truncate()
    .min_size(Vec2::new(width, 28.0));

    // `Button` grows past its minimum size when the text is wider, which the
    // long French recording prompt used to do. Constraining the child UI keeps
    // every field exactly the same width and lets the text elide inside it.
    ui.allocate_ui_with_layout(
        Vec2::new(width, 28.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_max_width(width);
            ui.add(button)
        },
    )
    .inner
}

fn hotkey_label(combo: &str) -> String {
    crate::hotkey::Hotkey::parse(combo)
        .map(|hotkey| hotkey.label())
        .unwrap_or_else(|_| combo.to_ascii_uppercase())
}

/// Compact shortcut reminder shown in the unified header once the product
/// name lives only in the custom title bar.
fn format_keybind_hint(toggle: &str, hold: &str, lang: Lang) -> Option<String> {
    let mut parts = Vec::new();
    if !toggle.trim().is_empty() {
        parts.push(format!(
            "{} — {}",
            hotkey_label(toggle),
            i18n::tr(lang, Key::RowToggleHotkey)
        ));
    }
    if !hold.trim().is_empty() {
        parts.push(format!(
            "{} — {}",
            hotkey_label(hold),
            i18n::tr(lang, Key::RowHoldHotkey)
        ));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// One inline metric for the compact unified top bar.
fn compact_metric(
    ui: &mut Ui,
    label: &str,
    value: &str,
    unit: &str,
    accent: bool,
    progress: Option<f32>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(
            RichText::new(value)
                .font(theme::mono_medium(15.5))
                .color(if accent {
                    theme::accent()
                } else {
                    theme::text()
                }),
        );
        if !unit.is_empty() {
            ui.label(
                RichText::new(unit)
                    .font(theme::mono_medium(8.5))
                    .color(theme::dim()),
            );
        }
        ui.add_space(2.0);
        ui.label(
            RichText::new(i18n::title_case(label))
                .font(theme::sans(9.5))
                .color(theme::muted()),
        );
    });
    if let Some(progress) = progress {
        ui.add_space(2.0);
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 2.0), Sense::hover());
        let radius = egui::CornerRadius::same(1);
        ui.painter()
            .rect_filled(rect, radius, theme::alpha(theme::accent(), 28));
        let progress = progress.clamp(0.0, 1.0);
        if progress > 0.0 {
            let fill = egui::Rect::from_min_size(
                rect.min,
                Vec2::new(rect.width() * progress, rect.height()),
            );
            ui.painter().rect_filled(fill, radius, theme::accent());
        }
    }
}

/// Compact text-only cell for values that are names rather than numbers.
fn compact_metric_text(ui: &mut Ui, label: &str, value: &str) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        ui.label(
            RichText::new(value)
                .font(theme::sans_medium(13.0))
                .color(theme::text()),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new(i18n::title_case(label))
                .font(theme::sans(9.5))
                .color(theme::muted()),
        );
    });
}

/// Estimate how long the click limit will take at the active rate. Returns
/// `None` when there is no click limit, it is already reached, or the rate is
/// unusable. Prefers the observed session rate once clicking has started.
fn estimate_eta_ms(clicks: u64, limit: u64, actual_cps: f64, configured_cps: f64) -> Option<u64> {
    if limit == 0 || clicks >= limit {
        return None;
    }
    let rate = if actual_cps.is_finite() && actual_cps > 0.0 {
        actual_cps
    } else {
        configured_cps
    };
    if !rate.is_finite() || rate <= 0.0 {
        return None;
    }
    let remaining = (limit - clicks) as f64;
    let millis = (remaining / rate * 1000.0).ceil();
    if millis.is_finite() && millis >= 0.0 {
        Some(millis.min(u64::MAX as f64) as u64)
    } else {
        None
    }
}

/// Formats milliseconds as a countdown clock. Sub-second remainders round up
/// so a running limit never displays 00:00 before it actually expires.
fn format_clock(ms: u64) -> String {
    let seconds = ms.div_ceil(1000);
    let hours = seconds / 3600;
    let minutes = (seconds % 3600) / 60;
    let seconds = seconds % 60;
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

fn group_digits(value: u64) -> String {
    let text = value.to_string();
    let mut grouped = String::with_capacity(text.len() + text.len() / 3);

    for (index, character) in text.chars().rev().enumerate() {
        if index > 0 && index % 3 == 0 {
            grouped.push('\u{00A0}');
        }
        grouped.push(character);
    }

    grouped.chars().rev().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scale(monitor: Vec2, window: [f32; 2]) -> f32 {
        auto_scale_for(monitor, 1.0, window)
    }

    #[test]
    fn window_sizes_include_the_custom_titlebar() {
        assert_eq!(
            window_size(false),
            [
                UNIFIED_WINDOW_SIZE[0],
                UNIFIED_WINDOW_SIZE[1] + CUSTOM_TITLEBAR_HEIGHT
            ]
        );
        assert_eq!(
            min_window_size(false),
            [
                UNIFIED_MIN_WINDOW_SIZE[0],
                UNIFIED_MIN_WINDOW_SIZE[1] + CUSTOM_TITLEBAR_HEIGHT
            ]
        );
        assert_eq!(
            window_size(true),
            [
                SIMPLE_WINDOW_SIZE[0],
                SIMPLE_WINDOW_SIZE[1] + CUSTOM_TITLEBAR_HEIGHT
            ]
        );
        assert_eq!(
            min_window_size(true),
            [
                SIMPLE_MIN_WINDOW_SIZE[0],
                SIMPLE_MIN_WINDOW_SIZE[1] + CUSTOM_TITLEBAR_HEIGHT
            ]
        );
    }

    #[test]
    fn settings_search_matches_localized_text_and_tabs() {
        let title = i18n::tr(Lang::Ru, Key::RowRandomTheme);
        let hint = i18n::tr(Lang::Ru, Key::HintRandomTheme);
        assert!(search_terms_match(&["случайн"], title, hint, "Интерфейс"));
        assert!(search_terms_match(&["тема"], title, hint, "Интерфейс"));
        assert!(search_terms_match(&["интерфейс"], title, hint, "Интерфейс"));
        assert!(!search_terms_match(&["звук"], title, hint, "Интерфейс"));
        assert!(!search_terms_match(&[], title, hint, "Интерфейс"));
    }

    #[test]
    fn settings_version_label_uses_package_version() {
        assert_eq!(
            settings_version_text(),
            format!("v{}", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn layout_toggle_label_follows_the_active_layout_in_every_language() {
        for (lang, code) in SETTINGS_TEST_LANGS {
            let simple = layout_toggle_label(lang, true);
            let unified = layout_toggle_label(lang, false);
            assert_eq!(
                simple,
                i18n::title_case(i18n::tr(lang, Key::ModeSimple)),
                "{code}: simple label"
            );
            assert_eq!(
                unified,
                i18n::title_case(i18n::tr(lang, Key::ModeUnified)),
                "{code}: unified label"
            );
            assert_ne!(simple, unified, "{code}: labels must differ");
        }
    }

    #[test]
    fn tiling_sessions_restore_from_maximized_on_minimize() {
        assert_eq!(
            minimize_action(true, true),
            MinimizeAction::Restore,
            "tiling maximize restores the initial tile size"
        );
        assert_eq!(minimize_action(true, false), MinimizeAction::Minimize);
        assert_eq!(minimize_action(false, true), MinimizeAction::Minimize);
        assert_eq!(minimize_action(false, false), MinimizeAction::Minimize);
    }

    #[test]
    fn tiling_compositor_detection_uses_socket_and_desktop_markers() {
        fn env_from(pairs: &[(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
            let pairs = pairs.to_vec();
            move |key: &str| {
                pairs
                    .iter()
                    .find(|(name, _)| *name == key)
                    .map(|(_, value)| (*value).to_string())
            }
        }
        assert!(tiling_compositor_active_from_env(env_from(&[(
            "NIRI_SOCKET",
            "/run/user/1000/niri.sock"
        )])));
        assert!(tiling_compositor_active_from_env(env_from(&[(
            "XDG_CURRENT_DESKTOP",
            "Hyprland"
        )])));
        assert!(tiling_compositor_active_from_env(env_from(&[(
            "XDG_CURRENT_DESKTOP",
            "ubuntu:sway"
        )])));
        assert!(!tiling_compositor_active_from_env(env_from(&[(
            "XDG_CURRENT_DESKTOP",
            "GNOME"
        )])));
        assert!(!tiling_compositor_active_from_env(env_from(&[
            ("NIRI_SOCKET", "  "),
            ("DESKTOP_SESSION", "plasma")
        ])));
    }

    #[test]
    fn settings_wide_layout_keeps_controls_inside_the_card() {
        // Narrowest wide-layout modal before the sidebar collapses.
        let narrowest = SETTINGS_WIDE_BREAKPOINT - SETTINGS_SIDEBAR_WIDTH - 11.0 - 30.0;
        let min_row_width = SIMPLE_MIN_WINDOW_SIZE[0] - 24.0 - 30.0;
        assert!(narrowest >= min_row_width);
    }

    #[test]
    fn keybind_hint_lists_configured_shortcuts() {
        assert_eq!(
            format_keybind_hint("f6", "f7", Lang::Ru).unwrap(),
            "F6 — Переключение · F7 — Удержание"
        );
        assert_eq!(
            format_keybind_hint("f6", "", Lang::En).unwrap(),
            "F6 — Toggle"
        );
        assert_eq!(
            format_keybind_hint("", "alt+space", Lang::En).unwrap(),
            "ALT + SPACE — Hold"
        );
        assert_eq!(format_keybind_hint("", "", Lang::En), None);
    }

    #[test]
    fn automatic_scale_fits_the_screen() {
        let advanced = [460.0, 580.0];
        assert!((scale(Vec2::new(1920.0, 1080.0), advanced) - 1.0).abs() < 0.001);
        assert!((scale(Vec2::new(1366.0, 768.0), advanced) - 1.0).abs() < 0.001);
        assert!((scale(Vec2::new(1092.0, 614.0), advanced) - 0.893).abs() < 0.001);
        assert!((scale(Vec2::new(910.0, 512.0), advanced) - 0.75).abs() < 0.001);

        // The shorter Windows layout needs less zoom on the same screen.
        let compact = [460.0, 540.0];
        assert!((scale(Vec2::new(1092.0, 614.0), compact) - 0.959).abs() < 0.001);
        assert!((scale(Vec2::new(910.0, 512.0), compact) - 0.770).abs() < 0.001);
    }

    #[test]
    fn automatic_scale_is_stable_after_zooming() {
        let unscaled = Vec2::new(910.0, 512.0);
        let first = auto_scale_for(unscaled, 1.0, UNIFIED_WINDOW_SIZE);
        assert!((MIN_AUTO_SCALE..=MAX_AUTO_SCALE).contains(&first));

        // At the applied zoom the viewport reports the monitor in smaller points.
        let reported = unscaled / first;
        assert!((auto_scale_for(reported, first, UNIFIED_WINDOW_SIZE) - first).abs() < 0.001);
    }

    #[test]
    fn manual_scale_respects_bounds_and_fits_the_screen() {
        assert_eq!(manual_scale_for(None, 1.0, [440.0, 580.0], 1.25), 1.25);
        assert_eq!(manual_scale_for(None, 1.0, [440.0, 580.0], 0.2), 0.75);
        assert_eq!(manual_scale_for(None, 1.0, [440.0, 580.0], 3.0), 1.5);

        let big = Some(Vec2::new(1920.0, 1080.0));
        assert_eq!(manual_scale_for(big, 1.0, [440.0, 580.0], 1.5), 1.5);

        // A manual scale that would overflow a smaller screen is clamped.
        let small = Some(Vec2::new(1024.0, 600.0));
        let fit = manual_scale_for(small, 1.0, [440.0, 580.0], 1.25);
        assert!((fit - (600.0 - SCREEN_MARGIN_Y) / 580.0).abs() < 0.001);

        // The result is stable after applying the zoom, as the viewport then
        // reports the monitor in zoomed points.
        let reported = small.map(|size| size / fit);
        assert!((manual_scale_for(reported, fit, [440.0, 580.0], 1.25) - fit).abs() < 0.001);
    }

    #[test]
    fn countdown_clock_formats_and_rounds_up() {
        assert_eq!(format_clock(0), "00:00");
        assert_eq!(format_clock(1), "00:01");
        assert_eq!(format_clock(1_000), "00:01");
        assert_eq!(format_clock(1_001), "00:02");
        assert_eq!(format_clock(60_000), "01:00");
        assert_eq!(format_clock(90_000), "01:30");
        assert_eq!(format_clock(3_600_000), "1:00:00");
        assert_eq!(format_clock(86_400_000), "24:00:00");
    }

    #[test]
    fn clipboard_points_accept_common_shapes() {
        assert_eq!(parse_point("100,200"), Some(Point::new(100, 200)));
        assert_eq!(parse_point("100 200"), Some(Point::new(100, 200)));
        assert_eq!(parse_point("(100, 200)"), Some(Point::new(100, 200)));
        assert_eq!(parse_point("-40, -12"), Some(Point::new(-40, -12)));
        assert_eq!(parse_point(" 7 ; 9 "), Some(Point::new(7, 9)));
        assert_eq!(parse_point("100.5, 200"), None);
        assert_eq!(parse_point("100"), None);
        assert_eq!(parse_point("1, 2, 3"), None);
        assert_eq!(parse_point(""), None);
    }

    #[test]
    fn points_round_trip_through_the_clipboard() {
        let point = Point::new(-12, 345);
        assert_eq!(parse_point(&format_point(point)), Some(point));
    }

    #[test]
    fn simple_window_uses_its_own_scale() {
        let monitor = Vec2::new(400.0, 330.0);
        assert!((auto_scale_for(monitor, 1.0, SIMPLE_WINDOW_SIZE) - 0.88).abs() < 0.001);
    }

    #[test]
    fn elide_keeps_short_names_and_shortens_long_ones() {
        assert_eq!(elide("Night", 8), "Night");
        assert_eq!(elide("Long theme name", 6), "Long …");
        assert_eq!(elide("", 4), "");
    }

    #[test]
    fn theme_editor_resets_each_field_to_its_default() {
        let mut editor = ThemeEditor::new(Some(1), None, Theme::Ocean);
        assert_eq!(editor.accent, theme::preview(Theme::Ocean).accent);
        assert!(!editor.can_reset_accent());
        assert!(!editor.can_reset_glass());
        assert_eq!(editor.transparency, 0);
        assert!(!editor.can_reset_transparency());
        assert!(!editor.can_reset_background());
        assert!(!editor.can_reset_color());
        assert!(!editor.can_reset_fit());
        assert!(!editor.can_reset_dim());

        editor.accent = Color32::from_rgb(1, 2, 3);
        editor.glass = true;
        editor.transparency = 25;
        editor.background = ThemeBgKind::Color;
        editor.color = Color32::from_rgb(9, 8, 7);
        editor.fit = BackgroundFit::Contain;
        editor.dim = 35;
        assert!(editor.can_reset_accent());
        assert!(editor.can_reset_glass());
        assert!(editor.can_reset_transparency());
        assert!(editor.can_reset_background());
        assert!(editor.can_reset_color());
        assert!(editor.can_reset_fit());
        assert!(editor.can_reset_dim());

        editor.reset_dim();
        editor.reset_fit();
        editor.reset_color();
        editor.reset_background();
        editor.reset_transparency();
        editor.reset_glass();
        editor.reset_accent();
        assert_eq!(editor.accent, theme::preview(Theme::Ocean).accent);
        assert!(!editor.glass);
        assert_eq!(editor.transparency, 0);
        assert_eq!(editor.background, ThemeBgKind::None);
        assert_eq!(editor.color, ThemeEditor::default_color());
        assert_eq!(editor.fit, BackgroundFit::Cover);
        assert_eq!(editor.dim, 0);
    }

    #[test]
    fn theme_editor_reset_restores_base_accent_after_base_change() {
        let mut editor = ThemeEditor::new(Some(1), None, Theme::Paper);
        editor.base = Theme::Forest;
        editor.accent = Color32::from_rgb(1, 2, 3);
        editor.reset_accent();
        assert_eq!(editor.accent, theme::preview(Theme::Forest).accent);
        assert!(!editor.can_reset_accent());
    }

    #[test]
    fn theme_editor_starts_liquid_glass_with_slight_transparency() {
        let mut editor = ThemeEditor::new(Some(1), None, Theme::LiquidGlass);
        assert_eq!(editor.transparency, 15);
        assert!(!editor.can_reset_transparency());
        editor.transparency = 40;
        assert!(editor.can_reset_transparency());
        editor.reset_transparency();
        assert_eq!(editor.transparency, 15);

        let custom = editor.into_theme();
        assert_eq!(custom.transparency, 15);
    }

    #[test]
    fn shared_background_survives_while_another_theme_uses_it() {
        let directory =
            std::env::temp_dir().join(format!("v-autoclicker-shared-bg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).unwrap();
        let image = directory.join("theme-1.png");
        fs::write(&image, b"image").unwrap();

        let make = |id: u32, path: &Path| CustomTheme {
            id,
            name: format!("Theme {id}"),
            base: Theme::Paper,
            accent: [1, 2, 3],
            glass: false,
            transparency: 0,
            background: ThemeBackground::Image(path.to_path_buf()),
            fit: BackgroundFit::Cover,
            dim: 0,
        };
        let copy = make(2, &image);
        let copy_kept = vec![copy.clone()];
        // Deleting the original leaves the copy pointing at the same file.
        remove_unused_background_in(&copy_kept, &image, &directory);
        assert!(image.is_file(), "a shared background must not be deleted");

        let mut detached = copy;
        detached.background = ThemeBackground::None;
        remove_unused_background_in(&[detached], &image, &directory);
        assert!(!image.exists(), "the last reference should remove it");
        let outside = std::env::temp_dir().join(format!(
            "v-autoclicker-outside-bg-{}.png",
            std::process::id()
        ));
        fs::write(&outside, b"outside").unwrap();
        remove_unused_background_in(&[], &outside, &directory);
        assert!(
            outside.is_file(),
            "files outside backgrounds stay untouched"
        );
        let _ = fs::remove_file(&outside);
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn layout_controls_fit_all_six_languages() {
        let ctx = egui::Context::default();
        theme::install(&ctx, Theme::Paper);
        let langs = [
            (Lang::En, "en"),
            (Lang::Ru, "ru"),
            (Lang::De, "de"),
            (Lang::Fr, "fr"),
            (Lang::Es, "es"),
            (Lang::Pt, "pt"),
        ];
        // Smallest supported Simple window: 380 px wide. The central panel
        // removes 12 px on each side and a card adds 15 px per side.
        let min_row_width = SIMPLE_MIN_WINDOW_SIZE[0] - 24.0 - 30.0;
        let unified_inner = (UNIFIED_MIN_WINDOW_SIZE[0] - 24.0 - UNIFIED_COLUMN_GAP) / 2.0 - 30.0;
        // The wide settings dialog reserves a sidebar plus spacing before the
        // tab content, and the content card adds its own inner margin. Even at
        // the default window size the controls must fit inside that column.
        let modal_inner =
            UNIFIED_SETTINGS_MODAL_WIDTH - 48.0 - SETTINGS_SIDEBAR_WIDTH - 21.0 - 30.0;
        let default_modal_inner =
            (UNIFIED_WINDOW_SIZE[0] - 56.0) - 48.0 - SETTINGS_SIDEBAR_WIDTH - 21.0 - 30.0;
        assert!(unified_inner >= min_row_width);
        assert!(modal_inner >= min_row_width);
        assert!(default_modal_inner >= min_row_width);
        let control_width = min_row_width - LABEL_WIDTH - 8.0;
        let toggle_inner = widgets::LAYOUT_TOGGLE_WIDTH - 12.0 - 17.0;
        let settings_inner = widgets::SETTINGS_BUTTON_WIDTH - 33.0 - 10.0;
        assert!(
            7.0 * widgets::ICON_BUTTON_SIZE + 6.0 * 6.0 + 80.0 + 8.0 <= modal_inner + 0.5,
            "profile actions must leave room for the summary at minimum modal width"
        );

        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                Vec2::new(UNIFIED_WINDOW_SIZE[0], UNIFIED_WINDOW_SIZE[1]),
            )),
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            for (lang, code) in langs {
                for key in [Key::ModeSimple, Key::ModeUnified] {
                    let label = i18n::title_case(i18n::tr(lang, key));
                    let width = ui
                        .painter()
                        .layout_no_wrap(label.clone(), theme::sans_medium(11.0), theme::text())
                        .size()
                        .x;
                    assert!(
                        width <= toggle_inner,
                        "{code} layout toggle {label:?} is {width:.1} px, only {toggle_inner:.1} px fit"
                    );
                }

                let settings_label = i18n::title_case(i18n::tr(lang, Key::SettingsTitle));
                let settings_width = ui
                    .painter()
                    .layout_no_wrap(settings_label.clone(), theme::sans_medium(11.5), theme::text())
                    .size()
                    .x;
                assert!(
                    settings_width <= settings_inner,
                    "{code} settings button {settings_label:?} is {settings_width:.1} px, only {settings_inner:.1} px fit"
                );

                let button_keys = [
                    Key::ButtonLeft,
                    Key::ButtonRight,
                    Key::ButtonMiddle,
                    Key::ButtonBack,
                    Key::ButtonForward,
                ];
                let segment_inner = min_row_width / 5.0 - 6.0;
                for key in button_keys {
                    let label = i18n::title_case(i18n::tr(lang, key));
                    let width = ui
                        .painter()
                        .layout_no_wrap(label.clone(), theme::sans_medium(11.0), theme::text())
                        .size()
                        .x;
                    assert!(
                        width <= segment_inner,
                        "{code} mouse button {label:?} is {width:.1} px, only {segment_inner:.1} px fit"
                    );
                }

                let multi_inner = control_width / 3.0 - 6.0;
                for key in [Key::MultiOne, Key::MultiDouble, Key::MultiTriple] {
                    let label = i18n::title_case(i18n::tr(lang, key));
                    let width = ui
                        .painter()
                        .layout_no_wrap(label.clone(), theme::sans_medium(11.0), theme::text())
                        .size()
                        .x;
                    assert!(
                        width <= multi_inner,
                        "{code} multi-click {label:?} is {width:.1} px, only {multi_inner:.1} px fit"
                    );
                }

                ui.scope(|ui| {
                    ui.set_width(min_row_width);
                    let before = ui.cursor().min.y;
                    let mut selected = Button::Left;
                    let options: Vec<(Button, String)> = [
                        Button::Left,
                        Button::Right,
                        Button::Middle,
                        Button::Back,
                        Button::Forward,
                    ]
                    .into_iter()
                    .zip(button_keys)
                    .map(|(button, key)| (button, i18n::title_case(i18n::tr(lang, key))))
                    .collect();
                    let _ = compact_stacked_choice_row(
                        ui,
                        i18n::tr(lang, Key::RowButton),
                        "",
                        |ui| {
                            widgets::segmented(ui, ("layout_probe", code), &mut selected, &options)
                        },
                    );
                    let stacked_height = ui.cursor().min.y - before;
                    let max_row_height = [Key::RowSpeed, Key::RowRandomInterval]
                        .into_iter()
                        .map(|key| {
                            ui.painter()
                                .layout(
                                    row_title_static(lang, key),
                                    theme::sans_medium(13.0),
                                    theme::text(),
                                    LABEL_WIDTH,
                                )
                                .size()
                                .y
                                .max(ROW_HEIGHT)
                        })
                        .fold(ROW_HEIGHT, f32::max);
                    // Central panel margins + header card + gap + Simple card.
                    let simple_height = 20.0
                        + 22.0
                        + 46.0
                        + 8.0
                        + 22.0
                        + stacked_height
                        + 4.0
                        + max_row_height;
                    assert!(
                        simple_height <= SIMPLE_WINDOW_SIZE[1],
                        "{code} Simple layout needs {simple_height:.1} px, window is {} px",
                        SIMPLE_WINDOW_SIZE[1]
                    );
                });

                ui.scope(|ui| {
                    ui.set_width(min_row_width - 60.0);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let response = hotkey_field(
                            ui,
                            "",
                            true,
                            i18n::tr(lang, Key::RecordWaiting),
                            i18n::tr(lang, Key::NotSet),
                        );
                        assert!(
                            response.rect.width() <= 140.0 + 0.01,
                            "{code} recording hotkey field grew to {:.1} px",
                            response.rect.width()
                        );
                    });
                });
            }
        });
    }

    fn row_title_static(lang: Lang, key: Key) -> String {
        let unit = match key {
            Key::RowSpeed => Some("CPS"),
            Key::RowHold | Key::RowDelay | Key::RowRandomInterval | Key::RowInterval => {
                Some(i18n::tr(lang, Key::UnitMs))
            }
            Key::RowDuration => Some(i18n::tr(lang, Key::UnitSeconds)),
            Key::RowJitter => Some("%"),
            Key::RowLimit => Some(i18n::tr(lang, Key::UnitPieces)),
            _ => None,
        };
        match unit {
            Some(u) => format!("{} ({u})", i18n::tr(lang, key)),
            None => i18n::tr(lang, key).to_string(),
        }
    }

    #[test]
    fn tray_state_key_changes_with_snapshot_inputs() {
        let profiles = vec![Profile::new("Work", Settings::default())];
        let active = ActiveProfile::Preset(Preset::ALL[0]);
        let base = tray_state_key(true, true, false, Lang::En, &active, &profiles);
        assert_eq!(
            base,
            tray_state_key(true, true, false, Lang::En, &active, &profiles)
        );

        assert_ne!(
            base,
            tray_state_key(false, true, false, Lang::En, &active, &profiles)
        );
        assert_ne!(
            base,
            tray_state_key(true, false, false, Lang::En, &active, &profiles)
        );
        assert_ne!(
            base,
            tray_state_key(true, true, true, Lang::En, &active, &profiles)
        );
        assert_ne!(
            base,
            tray_state_key(true, true, false, Lang::Ru, &active, &profiles)
        );
        assert_ne!(
            base,
            tray_state_key(
                true,
                true,
                false,
                Lang::En,
                &ActiveProfile::User("Work".to_string()),
                &profiles
            )
        );
        assert_ne!(
            base,
            tray_state_key(
                true,
                true,
                false,
                Lang::En,
                &active,
                &[Profile::new("Renamed", Settings::default())]
            )
        );
        assert_ne!(
            base,
            tray_state_key(
                true,
                true,
                false,
                Lang::En,
                &active,
                &[
                    Profile::new("Work", Settings::default()),
                    Profile::new("Second", Settings::default())
                ]
            )
        );
    }

    #[test]
    fn eta_uses_real_or_configured_rate_and_skips_reached_limits() {
        assert_eq!(estimate_eta_ms(0, 10, 5.0, 10.0), Some(2_000));
        assert_eq!(estimate_eta_ms(5, 10, 0.0, 10.0), Some(500));
        assert_eq!(estimate_eta_ms(10, 10, 5.0, 10.0), None);
        assert_eq!(estimate_eta_ms(0, 0, 5.0, 10.0), None);
        assert_eq!(estimate_eta_ms(0, 10, 0.0, 0.0), None);
    }

    const SETTINGS_TEST_LANGS: [(Lang, &str); 6] = [
        (Lang::En, "en"),
        (Lang::Ru, "ru"),
        (Lang::De, "de"),
        (Lang::Fr, "fr"),
        (Lang::Es, "es"),
        (Lang::Pt, "pt"),
    ];

    /// Minimal body with the same height and knobs as the real settings tabs,
    /// so the shared modal shell can be exercised without spawning the daemon.
    fn settings_test_body(ui: &mut Ui, body_height: f32, wide: bool, lang: Lang) {
        if wide {
            ui.horizontal(|ui| {
                let sidebar_inner = (body_height - 20.0).max(0.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(SETTINGS_SIDEBAR_WIDTH, body_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(SETTINGS_SIDEBAR_WIDTH);
                        ui.set_min_height(body_height);
                        egui::Frame::new()
                            .fill(theme::inset())
                            .corner_radius(egui::CornerRadius::same(14))
                            .inner_margin(Margin::same(10))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.set_min_height(sidebar_inner);
                                let top = ui.cursor().top();
                                let mut search = String::new();
                                let _ = widgets::text_field(
                                    ui,
                                    &mut search,
                                    i18n::tr(lang, Key::SettingsSearch),
                                );
                                ui.add_space(10.0);
                                let used = ui.cursor().top() - top;
                                let nav_height = settings_sidebar_nav_height(sidebar_inner, used);
                                ui.allocate_space(Vec2::new(ui.available_width(), nav_height));
                                draw_settings_sidebar_footer(
                                    ui,
                                    top,
                                    sidebar_inner,
                                    i18n::tr(lang, Key::RowVersion),
                                );
                            });
                    },
                );
                ui.add_space(11.0);
                let content_width = ui.available_width().max(120.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(content_width, body_height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(content_width);
                        ui.set_min_height(body_height);
                        egui::ScrollArea::vertical()
                            .id_salt("settings_test_scroll")
                            .max_height(body_height)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(i18n::tr(lang, Key::SettingsSubtitle));
                                ui.add_space(10.0);
                            });
                    },
                );
            });
        } else {
            let body_top = ui.cursor().top();
            let mut search = String::new();
            let _ = widgets::text_field(ui, &mut search, i18n::tr(lang, Key::SettingsSearch));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for tab in SettingsTab::ALL {
                    let label = i18n::title_case(i18n::tr(lang, tab.label_key()));
                    let _ = theme_filter_chip(ui, &label, false);
                }
            });
            ui.add_space(6.0);
            theme::rule(ui);
            ui.add_space(8.0);
            let chrome_height = ui.cursor().top() - body_top;
            let content_height = (body_height - chrome_height).max(SETTINGS_MIN_SCROLL_HEIGHT);
            egui::ScrollArea::vertical()
                .id_salt("settings_test_scroll")
                .max_height(content_height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(i18n::tr(lang, Key::SettingsSubtitle));
                    ui.add_space(8.0);
                });
        }
    }

    fn settings_modal_frame_output(
        ctx: &egui::Context,
        viewport: Vec2,
        lang: Lang,
        daemon_footer: bool,
        events: Vec<egui::Event>,
    ) -> ((bool, bool, egui::Rect, egui::Rect), egui::FullOutput) {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, viewport)),
            events,
            ..Default::default()
        };
        let mut outcome = (false, false, egui::Rect::NOTHING, egui::Rect::NOTHING);
        let output = ctx.run_ui(input, |ui| {
            outcome = show_settings_modal(
                ui.ctx(),
                lang,
                false,
                daemon_footer,
                false,
                None,
                |ui, body_height, wide| settings_test_body(ui, body_height, wide, lang),
            );
        });
        (outcome, output)
    }

    fn settings_modal_frame(
        ctx: &egui::Context,
        viewport: Vec2,
        lang: Lang,
        daemon_footer: bool,
        events: Vec<egui::Event>,
    ) -> (bool, bool, egui::Rect, egui::Rect) {
        settings_modal_frame_output(ctx, viewport, lang, daemon_footer, events).0
    }

    fn settle_settings_modal_output(
        ctx: &egui::Context,
        viewport: Vec2,
        lang: Lang,
        daemon_footer: bool,
    ) -> ((bool, bool, egui::Rect, egui::Rect), egui::FullOutput) {
        let mut settled = None;
        for _ in 0..3 {
            settled = Some(settings_modal_frame_output(
                ctx,
                viewport,
                lang,
                daemon_footer,
                Vec::new(),
            ));
        }
        settled.expect("settings modal should render at least one frame")
    }

    fn settle_settings_modal(
        ctx: &egui::Context,
        viewport: Vec2,
        lang: Lang,
        daemon_footer: bool,
    ) -> (bool, bool, egui::Rect, egui::Rect) {
        settle_settings_modal_output(ctx, viewport, lang, daemon_footer).0
    }

    fn collect_text_shapes(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, egui::Rect)> {
        fn walk(shape: &egui::epaint::Shape, out: &mut Vec<(String, egui::Rect)>) {
            match shape {
                egui::epaint::Shape::Text(text) => {
                    out.push((text.galley.text().to_owned(), text.visual_bounding_rect()))
                }
                egui::epaint::Shape::Vec(shapes) => {
                    for shape in shapes {
                        walk(shape, out);
                    }
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        for clipped in shapes {
            walk(&clipped.shape, &mut texts);
        }
        texts
    }

    fn click_settings_modal_at(
        ctx: &egui::Context,
        viewport: Vec2,
        lang: Lang,
        daemon_footer: bool,
        pos: egui::Pos2,
    ) -> (bool, bool) {
        let press = vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            },
        ];
        let _ = settings_modal_frame(ctx, viewport, lang, daemon_footer, press);
        let release = vec![egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        }];
        let (close, quit, _, _) = settings_modal_frame(ctx, viewport, lang, daemon_footer, release);
        (close, quit)
    }

    #[test]
    fn settings_modal_fits_float_windows_and_narrow_viewports() {
        let cases = [
            (
                "floating default",
                Vec2::new(window_size(false)[0], window_size(false)[1]),
            ),
            (
                "floating minimum",
                Vec2::new(min_window_size(false)[0], min_window_size(false)[1]),
            ),
            ("narrow floating", Vec2::new(720.0, 536.0)),
            ("very narrow floating", Vec2::new(600.0, 536.0)),
            ("large tiled", Vec2::new(1600.0, 1000.0)),
        ];
        for (lang, code) in SETTINGS_TEST_LANGS {
            for daemon_footer in [true, false] {
                let platform = if daemon_footer { "linux" } else { "windows" };
                for (case, viewport) in cases {
                    let ctx = egui::Context::default();
                    theme::install(&ctx, Theme::Paper);
                    let (_, _, modal, close) =
                        settle_settings_modal(&ctx, viewport, lang, daemon_footer);
                    assert!(
                        modal.min.x >= -0.5
                            && modal.min.y >= -0.5
                            && modal.max.x <= viewport.x + 0.5
                            && modal.max.y <= viewport.y + 0.5,
                        "{code}/{platform}/{case}: modal {modal:?} overflows viewport {viewport:?}"
                    );
                    assert!(
                        close.min.x >= modal.min.x
                            && close.min.y >= modal.min.y
                            && close.max.x <= modal.max.x
                            && close.max.y <= modal.max.y,
                        "{code}/{platform}/{case}: close button {close:?} is outside modal {modal:?}"
                    );
                    assert!(
                        close.center().x > modal.center().x && close.top() < modal.top() + 64.0,
                        "{code}/{platform}/{case}: close button {close:?} is not in the top-right"
                    );
                }
            }
        }
    }

    #[test]
    fn settings_top_right_close_works_in_float_and_windows_layouts() {
        let viewports = [
            Vec2::new(window_size(false)[0], window_size(false)[1]),
            Vec2::new(min_window_size(false)[0], min_window_size(false)[1]),
            Vec2::new(720.0, 536.0),
        ];
        for daemon_footer in [true, false] {
            let platform = if daemon_footer { "linux" } else { "windows" };
            for viewport in viewports {
                // The top-right X closes the modal.
                let ctx = egui::Context::default();
                theme::install(&ctx, Theme::Paper);
                let (_, _, _, close) =
                    settle_settings_modal(&ctx, viewport, Lang::Ru, daemon_footer);
                let (close, _) = click_settings_modal_at(
                    &ctx,
                    viewport,
                    Lang::Ru,
                    daemon_footer,
                    close.center(),
                );
                assert!(close, "{platform} {viewport:?}: top-right X did not close");

                // The old bottom text button is gone: clicking its former
                // bottom-right corner must not close the modal anymore.
                let ctx = egui::Context::default();
                theme::install(&ctx, Theme::Paper);
                let (_, _, modal, _) =
                    settle_settings_modal(&ctx, viewport, Lang::Ru, daemon_footer);
                let old_button =
                    egui::pos2(modal.right() - 24.0 - 40.0, modal.bottom() - 24.0 - 15.0);
                let (close, quit) =
                    click_settings_modal_at(&ctx, viewport, Lang::Ru, daemon_footer, old_button);
                assert!(
                    !close && !quit,
                    "{platform} {viewport:?}: former bottom close button still reacts"
                );

                // Escape remains a supported way to dismiss the dialog.
                let ctx = egui::Context::default();
                theme::install(&ctx, Theme::Paper);
                let _ = settle_settings_modal(&ctx, viewport, Lang::Ru, daemon_footer);
                let escape = vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: Some(egui::Key::Escape),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }];
                let (close, _, _, _) =
                    settings_modal_frame(&ctx, viewport, Lang::Ru, daemon_footer, escape);
                assert!(
                    close,
                    "{platform} {viewport:?}: Escape did not close settings"
                );

                // Clicking the backdrop still dismisses the dialog.
                let ctx = egui::Context::default();
                theme::install(&ctx, Theme::Paper);
                let (_, _, modal, _) =
                    settle_settings_modal(&ctx, viewport, Lang::Ru, daemon_footer);
                let backdrop = egui::pos2(1.0, 1.0);
                assert!(
                    !modal.contains(backdrop),
                    "{platform} {viewport:?}: test backdrop point lies inside {modal:?}"
                );
                let (close, _) =
                    click_settings_modal_at(&ctx, viewport, Lang::Ru, daemon_footer, backdrop);
                assert!(
                    close,
                    "{platform} {viewport:?}: backdrop click did not close settings"
                );
            }
        }
    }

    #[test]
    fn settings_version_stays_lower_left_with_platform_footer() {
        let viewports = [
            (
                "wide floating",
                Vec2::new(window_size(false)[0], window_size(false)[1]),
            ),
            ("narrow floating", Vec2::new(720.0, 536.0)),
        ];
        let version = settings_version_text();
        for (lang, code) in SETTINGS_TEST_LANGS {
            for daemon_footer in [true, false] {
                let platform = if daemon_footer { "linux" } else { "windows" };
                for (case, viewport) in viewports {
                    let ctx = egui::Context::default();
                    theme::install(&ctx, Theme::Paper);
                    let ((_, _, modal, _), output) =
                        settle_settings_modal_output(&ctx, viewport, lang, daemon_footer);
                    let texts = collect_text_shapes(&output.shapes);
                    let versions: Vec<_> = texts
                        .iter()
                        .filter(|(text, _)| text.contains(version.as_str()))
                        .map(|(_, rect)| *rect)
                        .collect();
                    assert_eq!(
                        versions.len(),
                        1,
                        "{code}/{platform}/{case}: expected one version label, found {versions:?}"
                    );
                    let version_rect = versions[0];
                    assert!(
                        version_rect.left() >= modal.left()
                            && version_rect.right() <= modal.right()
                            && version_rect.top() >= modal.top()
                            && version_rect.bottom() <= modal.bottom(),
                        "{code}/{platform}/{case}: version {version_rect:?} is outside modal {modal:?}"
                    );
                    assert!(
                        version_rect.center().x < modal.center().x
                            && version_rect.center().y > modal.center().y,
                        "{code}/{platform}/{case}: version {version_rect:?} is not in the lower-left of {modal:?}"
                    );

                    let status = i18n::title_case(i18n::tr(lang, Key::DaemonStopped));
                    let quit_label = i18n::title_case(i18n::tr(lang, Key::QuitDaemon));
                    assert_eq!(
                        texts.iter().any(|(text, _)| text == &status),
                        daemon_footer,
                        "{code}/{platform}/{case}: daemon status visibility disagrees with platform"
                    );
                    assert_eq!(
                        texts.iter().any(|(text, _)| text == &quit_label),
                        daemon_footer,
                        "{code}/{platform}/{case}: quit daemon visibility disagrees with platform"
                    );

                    let close_label = i18n::title_case(i18n::tr(lang, Key::SettingsClose));
                    assert!(
                        !texts.iter().any(|(text, _)| text == &close_label),
                        "{code}/{platform}/{case}: settings still draws a bottom Close text button"
                    );
                }
            }
        }
    }

    #[cfg(windows)]
    #[test]
    fn windows_settings_modal_omits_daemon_footer() {
        let ctx = egui::Context::default();
        theme::install(&ctx, Theme::Paper);
        let viewport = Vec2::new(window_size(false)[0], window_size(false)[1]);
        let ((_, _, modal, _), output) =
            settle_settings_modal_output(&ctx, viewport, Lang::En, settings_has_daemon_footer());
        let texts = collect_text_shapes(&output.shapes);
        let status = i18n::title_case(i18n::tr(Lang::En, Key::DaemonStopped));
        assert!(!texts.iter().any(|(text, _)| text == &status));
        let version = settings_version_text();
        let version_rect = texts
            .iter()
            .find(|(text, _)| text.contains(version.as_str()))
            .map(|(_, rect)| *rect)
            .expect("Windows settings modal should still show the version in its sidebar");
        assert!(version_rect.center().x < modal.center().x);
        assert!(version_rect.center().y > modal.center().y);
    }

    #[cfg(not(windows))]
    #[test]
    fn linux_settings_modal_keeps_daemon_footer() {
        let ctx = egui::Context::default();
        theme::install(&ctx, Theme::Paper);
        let viewport = Vec2::new(window_size(false)[0], window_size(false)[1]);
        let ((_, _, modal, _), output) =
            settle_settings_modal_output(&ctx, viewport, Lang::En, settings_has_daemon_footer());
        let texts = collect_text_shapes(&output.shapes);
        let status = i18n::title_case(i18n::tr(Lang::En, Key::DaemonStopped));
        assert!(texts.iter().any(|(text, _)| text == &status));
        let version = settings_version_text();
        let version_rect = texts
            .iter()
            .find(|(text, _)| text.contains(version.as_str()))
            .map(|(_, rect)| *rect)
            .expect("Linux settings modal should still show the version in its sidebar");
        assert!(version_rect.left() >= modal.left());
        assert!(version_rect.bottom() <= modal.bottom());
    }
}
