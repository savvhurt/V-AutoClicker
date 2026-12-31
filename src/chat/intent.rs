//! Intent classes, slot extraction and the mapping from a request to a
//! concrete settings change.

use crate::gui::config::{MAX_INTERFACE_SCALE, MIN_INTERFACE_SCALE};
use crate::i18n::{self, Key, Lang};
use crate::state::{
    Button, ClickMode, KeyCombo, MAX_DELAY_MS, MAX_DURATION_SECS, MAX_LIMIT, MAX_MULTI_CLICK,
    MAX_POINT_INTERVAL_MS, MIN_RANDOM_INTERVAL_MS, Point,
};

const LANGS: [Lang; 6] = [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt];
const MAX_HOLD_MS: f64 = 5000.0;
const MAX_RANDOM_INTERVAL_MS_LOCAL: f64 = 60_000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Intent {
    Speed,
    Hold,
    Jitter,
    Delay,
    Limit,
    Duration,
    InterfaceScale,
    PointInterval,
    RandomInterval,
    Button,
    Mode,
    Point,
    Key,
    MultiClick,
    Hotkey,
    Language,
    Theme,
    Profile,
    Simple,
    ClearHistory,
    RandomTheme,
    Faster,
    Slower,
    Pause,
    Resume,
    Start,
    Stop,
    /// A read-only question about the current state.
    Query,
    Help,
    Unknown,
}

impl Intent {
    pub const ALL: [Self; 30] = [
        Self::Speed,
        Self::Hold,
        Self::Jitter,
        Self::Delay,
        Self::Limit,
        Self::Duration,
        Self::InterfaceScale,
        Self::PointInterval,
        Self::RandomInterval,
        Self::Button,
        Self::Mode,
        Self::Point,
        Self::Key,
        Self::MultiClick,
        Self::Hotkey,
        Self::Language,
        Self::Theme,
        Self::Profile,
        Self::Simple,
        Self::ClearHistory,
        Self::RandomTheme,
        Self::Faster,
        Self::Slower,
        Self::Pause,
        Self::Resume,
        Self::Start,
        Self::Stop,
        Self::Query,
        Self::Help,
        Self::Unknown,
    ];

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|intent| *intent == self)
            .unwrap_or(Self::ALL.len() - 1)
    }

    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Translation key used for the short suggestion labels in the chat.
    pub fn label_key(self) -> Option<Key> {
        let key = match self {
            Self::Query => return None,
            Self::Speed => Key::RowSpeed,
            Self::Hold => Key::RowHold,
            Self::Jitter => Key::RowJitter,
            Self::Delay => Key::RowDelay,
            Self::Limit => Key::RowLimit,
            Self::Duration => Key::RowDuration,
            Self::InterfaceScale => Key::RowInterfaceScale,
            Self::PointInterval => Key::RowInterval,
            Self::RandomInterval => Key::RowRandomInterval,
            Self::Button => Key::RowButton,
            Self::Mode => Key::TabMode,
            Self::Point => Key::TargetPoint,
            Self::Key => Key::RowKey,
            Self::MultiClick => Key::RowMulti,
            Self::Hotkey => Key::TabHotkeys,
            Self::Language => Key::RowLanguage,
            Self::Theme => Key::RowTheme,
            Self::Profile => Key::RowProfile,
            Self::Simple => Key::ModeSimple,
            Self::ClearHistory => Key::ChatClearHistory,
            Self::RandomTheme => Key::RowRandomTheme,
            Self::Pause => Key::Pause,
            Self::Resume => Key::Resume,
            Self::Start => Key::NoticeStart,
            Self::Stop => Key::ChatStop,
            Self::Help => Key::ChatHelpTitle,
            Self::Unknown => Key::ChatUnknownTitle,
            Self::Faster => Key::ChatFaster,
            Self::Slower => Key::ChatSlower,
        };
        Some(key)
    }

    pub fn label(self, lang: Lang) -> String {
        self.label_key()
            .map(|key| i18n::title_case(i18n::tr(lang, key)))
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Cps,
    Ms,
    Seconds,
    Percent,
    Count,
}

/// Read-only questions answered from the current GUI state. They never change
/// a setting and never need a confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum QueryKind {
    Speed,
    Settings,
    Status,
    Profile,
    Clicks,
    Explain,
    Diagnostics,
}

#[derive(Default)]
pub struct Slots {
    pub number: Option<f64>,
    pub unit: Option<Unit>,
    pub button: Option<Button>,
    pub mode: Option<ClickMode>,
    pub point: Option<Point>,
    pub key: Option<KeyCombo>,
    pub hotkey: Option<String>,
    pub theme: Option<&'static str>,
    pub language: Option<&'static str>,
    pub profile: Option<String>,
    pub simple: Option<bool>,
    pub random_theme: Option<bool>,
    pub multi: Option<u8>,
    pub auto: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    Cps(f64),
    HoldMs(f64),
    Jitter(f64),
    DelayMs(f64),
    Limit(u64),
    DurationSecs(u64),
    InterfaceScale(f32),
    PointInterval(u32),
    RandomInterval(u32),
    Button(Button),
    Mode(ClickMode),
    Point(Point),
    Key(KeyCombo),
    Hotkey(String),
    MultiClick(u8),
    Language(String),
    Theme(String),
    Profile(String),
    Simple(bool),
    ClearHistory,
    RandomTheme(bool),
    Faster,
    Slower,
}

impl Change {
    pub fn kind(&self) -> Intent {
        match self {
            Self::Cps(_) => Intent::Speed,
            Self::HoldMs(_) => Intent::Hold,
            Self::Jitter(_) => Intent::Jitter,
            Self::DelayMs(_) => Intent::Delay,
            Self::Limit(_) => Intent::Limit,
            Self::DurationSecs(_) => Intent::Duration,
            Self::InterfaceScale(_) => Intent::InterfaceScale,
            Self::PointInterval(_) => Intent::PointInterval,
            Self::RandomInterval(_) => Intent::RandomInterval,
            Self::Button(_) => Intent::Button,
            Self::Mode(_) => Intent::Mode,
            Self::Point(_) => Intent::Point,
            Self::Key(_) => Intent::Key,
            Self::Hotkey(_) => Intent::Hotkey,
            Self::MultiClick(_) => Intent::MultiClick,
            Self::Language(_) => Intent::Language,
            Self::Theme(_) => Intent::Theme,
            Self::Profile(_) => Intent::Profile,
            Self::Simple(_) => Intent::Simple,
            Self::ClearHistory => Intent::ClearHistory,
            Self::RandomTheme(_) => Intent::RandomTheme,
            Self::Faster => Intent::Faster,
            Self::Slower => Intent::Slower,
        }
    }
}

pub fn extract(text: &str) -> Slots {
    let lower = text.to_lowercase();
    let mut slots = Slots {
        number: first_number(&lower),
        unit: detect_unit(&lower),
        button: detect_button(&lower),
        mode: detect_mode(&lower),
        point: detect_point(&lower),
        key: extract_key(&lower).map(|(_, combo)| combo),
        theme: detect_theme(&lower),
        language: detect_language(&lower),
        profile: detect_profile(text),
        simple: detect_simple(&lower),
        random_theme: detect_random_theme(&lower),
        multi: detect_multi(&lower),
        auto: scale_auto_word(&lower),
        ..Slots::default()
    };
    slots.hotkey = if hotkey_word(&lower) || key_word(&lower) {
        extract_key(&lower).map(|(text, _)| text)
    } else {
        None
    };
    slots
}

/// Rules win over the classifier when a phrase names a concrete control. The
/// classifier handles paraphrases the rules miss.
pub fn rule_intent(text: &str, slots: &Slots) -> Option<Intent> {
    let lower = text.to_lowercase();

    if slots.random_theme.is_some() {
        return Some(Intent::RandomTheme);
    }
    if slots.simple.is_some() {
        return Some(Intent::Simple);
    }
    if clear_history_request(&lower) {
        return Some(Intent::ClearHistory);
    }
    // Read-only questions are recognized before the setting rules, so
    // “what is the current speed” does not become a Speed change.
    if slots.number.is_none() && query_kind(&lower).is_some() {
        return Some(Intent::Query);
    }
    if help_word(&lower) && slots.number.is_none() {
        return Some(Intent::Help);
    }
    if slots.number.is_none() && faster_word(&lower) {
        return Some(Intent::Faster);
    }
    if slots.number.is_none() && slower_word(&lower) {
        return Some(Intent::Slower);
    }
    if slots.number.is_none() && resume_word(&lower) {
        return Some(Intent::Resume);
    }
    if slots.number.is_none() && pause_word(&lower) {
        return Some(Intent::Pause);
    }
    if scale_word(&lower) {
        return Some(Intent::InterfaceScale);
    }
    if time_limit_word(&lower) {
        return Some(Intent::Duration);
    }
    if slots.number.is_some() && limit_word(&lower) && matches!(slots.unit, Some(Unit::Seconds)) {
        return Some(Intent::Duration);
    }
    if slots.number.is_some()
        && stop_word(&lower)
        && after_word(&lower)
        && matches!(slots.unit, Some(Unit::Seconds))
    {
        return Some(Intent::Duration);
    }
    if slots.number.is_some()
        && duration_modal_word(&lower)
        && matches!(slots.unit, Some(Unit::Seconds))
    {
        return Some(Intent::Duration);
    }
    if slots.theme.is_some() || theme_word(&lower) {
        return Some(Intent::Theme);
    }
    if slots.language.is_some() || language_word(&lower) {
        return Some(Intent::Language);
    }
    if slots.profile.is_some() || profile_word(&lower) {
        return Some(Intent::Profile);
    }
    if slots.hotkey.is_some() && hotkey_word(&lower) {
        return Some(Intent::Hotkey);
    }
    if slots.key.is_some() && key_word(&lower) {
        return Some(Intent::Key);
    }
    if slots.point.is_some() {
        return Some(Intent::Point);
    }
    if (slots.button.is_some() && button_word(&lower)) || button_prompt_word(&lower) {
        return Some(Intent::Button);
    }
    if slots.mode.is_some() && mode_word(&lower) {
        return Some(Intent::Mode);
    }
    if multi_word(&lower) {
        return Some(Intent::MultiClick);
    }
    // “stop after 100 clicks” is a click limit, while “stop clicking” is a
    // command; the number distinguishes the two.
    if slots.number.is_some() && stop_word(&lower) && click_word(&lower) {
        return Some(Intent::Limit);
    }
    // “start after 500 ms” sets the start delay instead of starting.
    if slots.number.is_some() && start_word(&lower) && after_word(&lower) {
        return Some(Intent::Delay);
    }
    if random_word(&lower) && interval_word(&lower) {
        return Some(Intent::RandomInterval);
    }
    if point_word(&lower) && interval_word(&lower) {
        return Some(Intent::PointInterval);
    }
    if jitter_word(&lower) || matches!(slots.unit, Some(Unit::Percent)) {
        return Some(Intent::Jitter);
    }
    if delay_word(&lower) {
        return Some(Intent::Delay);
    }
    if hold_word(&lower) || duration_modal_word(&lower) {
        return Some(Intent::Hold);
    }
    if matches!(slots.unit, Some(Unit::Cps)) || speed_word(&lower) {
        return Some(Intent::Speed);
    }
    if limit_word(&lower) {
        return Some(Intent::Limit);
    }
    if start_word(&lower) {
        return Some(Intent::Start);
    }
    if stop_word(&lower) {
        return Some(Intent::Stop);
    }
    None
}

pub fn change_for(intent: Intent, slots: &Slots) -> Result<Change, Intent> {
    match intent {
        Intent::Speed => {
            let value = slots.number.ok_or(Intent::Speed)?;
            Ok(Change::Cps(value.clamp(0.2, 1000.0)))
        }
        Intent::Hold => {
            let value = milliseconds(slots).ok_or(Intent::Hold)?;
            Ok(Change::HoldMs(value.clamp(1.0, MAX_HOLD_MS).round()))
        }
        Intent::Jitter => {
            let value = slots.number.ok_or(Intent::Jitter)?;
            Ok(Change::Jitter(value.clamp(0.0, 100.0).round()))
        }
        Intent::Delay => {
            let value = milliseconds(slots).ok_or(Intent::Delay)?;
            Ok(Change::DelayMs(value.clamp(0.0, MAX_DELAY_MS).round()))
        }
        Intent::Limit => {
            let value = slots.number.ok_or(Intent::Limit)?.max(0.0).round();
            Ok(Change::Limit((value as u64).min(MAX_LIMIT)))
        }
        Intent::Duration => {
            let value = duration_seconds(slots).ok_or(Intent::Duration)?;
            Ok(Change::DurationSecs((value as u64).min(MAX_DURATION_SECS)))
        }
        Intent::InterfaceScale => {
            if slots.auto && slots.number.is_none() {
                return Ok(Change::InterfaceScale(0.0));
            }
            let value = scale_ratio(slots).ok_or(Intent::InterfaceScale)?;
            let scale = if value <= 0.0 {
                0.0
            } else {
                value.clamp(
                    f64::from(MIN_INTERFACE_SCALE),
                    f64::from(MAX_INTERFACE_SCALE),
                )
            };
            Ok(Change::InterfaceScale(
                ((scale * 100.0).round().clamp(75.0, 150.0) / 100.0) as f32,
            ))
        }
        Intent::PointInterval => {
            let value = milliseconds(slots).ok_or(Intent::PointInterval)?;
            Ok(Change::PointInterval(
                value.clamp(1.0, MAX_POINT_INTERVAL_MS as f64).round() as u32,
            ))
        }
        Intent::RandomInterval => {
            let value = milliseconds(slots).ok_or(Intent::RandomInterval)?;
            Ok(Change::RandomInterval(
                value
                    .clamp(MIN_RANDOM_INTERVAL_MS as f64, MAX_RANDOM_INTERVAL_MS_LOCAL)
                    .round() as u32,
            ))
        }
        Intent::Button => Ok(Change::Button(slots.button.ok_or(Intent::Button)?)),
        Intent::Mode => Ok(Change::Mode(slots.mode.ok_or(Intent::Mode)?)),
        Intent::Point => Ok(Change::Point(slots.point.ok_or(Intent::Point)?)),
        Intent::Key => Ok(Change::Key(slots.key.ok_or(Intent::Key)?)),
        Intent::MultiClick => {
            let value = slots
                .multi
                .or_else(|| {
                    slots
                        .number
                        .map(|value| value.round().max(1.0).min(MAX_MULTI_CLICK as f64) as u8)
                })
                .ok_or(Intent::MultiClick)?;
            Ok(Change::MultiClick(value.clamp(1, MAX_MULTI_CLICK)))
        }
        Intent::Hotkey => Ok(Change::Hotkey(slots.hotkey.clone().ok_or(Intent::Hotkey)?)),
        Intent::Language => Ok(Change::Language(
            slots.language.ok_or(Intent::Language)?.to_string(),
        )),
        Intent::Theme => Ok(Change::Theme(slots.theme.ok_or(Intent::Theme)?.to_string())),
        Intent::Profile => Ok(Change::Profile(
            slots.profile.clone().ok_or(Intent::Profile)?,
        )),
        Intent::Simple => Ok(Change::Simple(slots.simple.ok_or(Intent::Simple)?)),
        Intent::ClearHistory => Ok(Change::ClearHistory),
        Intent::RandomTheme => Ok(Change::RandomTheme(
            slots.random_theme.ok_or(Intent::RandomTheme)?,
        )),
        Intent::Faster => Ok(Change::Faster),
        Intent::Slower => Ok(Change::Slower),
        Intent::Start
        | Intent::Stop
        | Intent::Pause
        | Intent::Resume
        | Intent::Query
        | Intent::Help
        | Intent::Unknown => Err(intent),
    }
}

/// True when the requested value lies outside the setting's allowed range and
/// was clamped by [`change_for`].
pub fn clamped(intent: Intent, slots: &Slots) -> bool {
    match intent {
        Intent::Speed => slots
            .number
            .is_some_and(|value| !(0.2..=1000.0).contains(&value)),
        Intent::Hold => {
            milliseconds(slots).is_some_and(|value| !(1.0..=MAX_HOLD_MS).contains(&value))
        }
        Intent::Jitter => slots
            .number
            .is_some_and(|value| !(0.0..=100.0).contains(&value)),
        Intent::Delay => {
            milliseconds(slots).is_some_and(|value| !(0.0..=MAX_DELAY_MS).contains(&value))
        }
        Intent::Limit => slots
            .number
            .is_some_and(|value| value < 0.0 || value.round() > MAX_LIMIT as f64),
        Intent::Duration => duration_seconds_raw(slots)
            .is_some_and(|value| value < 0.0 || value.round() > MAX_DURATION_SECS as f64),
        Intent::InterfaceScale => scale_ratio(slots).is_some_and(|value| {
            value > 0.0
                && !(f64::from(MIN_INTERFACE_SCALE)..=f64::from(MAX_INTERFACE_SCALE))
                    .contains(&value)
        }),
        Intent::PointInterval => milliseconds(slots)
            .is_some_and(|value| !(1.0..=MAX_POINT_INTERVAL_MS as f64).contains(&value)),
        Intent::RandomInterval => milliseconds(slots).is_some_and(|value| {
            !(MIN_RANDOM_INTERVAL_MS as f64..=MAX_RANDOM_INTERVAL_MS_LOCAL).contains(&value)
        }),
        Intent::MultiClick => {
            slots.multi.is_none()
                && slots
                    .number
                    .is_some_and(|value| !(1.0..=MAX_MULTI_CLICK as f64).contains(&value.round()))
        }
        _ => false,
    }
}

fn milliseconds(slots: &Slots) -> Option<f64> {
    let value = slots.number?;
    Some(if matches!(slots.unit, Some(Unit::Seconds)) {
        value * 1000.0
    } else {
        value
    })
}

/// Raw session duration in seconds before clamping; milliseconds are accepted
/// as well so “time limit 5000 ms” means five seconds.
fn duration_seconds_raw(slots: &Slots) -> Option<f64> {
    let value = slots.number?;
    Some(if matches!(slots.unit, Some(Unit::Ms)) {
        value / 1000.0
    } else {
        value
    })
}

fn duration_seconds(slots: &Slots) -> Option<f64> {
    Some(duration_seconds_raw(slots)?.max(0.0).round())
}

/// Interface scale as a ratio. Values above 3 or with a percent sign are read
/// as percentages, so “125%” and “125” both become 1.25 while “1.25” stays 1.25.
fn scale_ratio(slots: &Slots) -> Option<f64> {
    let value = slots.number?;
    Some(
        if matches!(slots.unit, Some(Unit::Percent)) || value > 3.0 {
            value / 100.0
        } else {
            value
        },
    )
}

fn has_phrase(text: &str, phrase: &str) -> bool {
    if phrase.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(found) = text[start..].find(phrase) {
        let offset = start + found;
        let before = text[..offset].chars().next_back();
        let after = text[offset + phrase.len()..].chars().next();
        let before_ok = before.is_none_or(|ch| !ch.is_alphanumeric());
        let after_ok = after.is_none_or(|ch| !ch.is_alphanumeric());
        if before_ok && after_ok {
            return true;
        }
        start = offset + phrase.len().max(1);
    }
    false
}

fn has_word(text: &str, words: &[&str]) -> bool {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .any(|token| {
            words.iter().any(|word| {
                token == *word
                    // Prefixes are only used for longer stems, so short words
                    // such as `pare` cannot match `parent` by accident.
                    || (word.chars().count() >= 5 && token.starts_with(word))
            })
        })
}

fn any_phrase(text: &str, phrases: &[&str]) -> bool {
    phrases.iter().any(|phrase| {
        if phrase.contains(' ') || phrase.contains('-') {
            has_phrase(text, phrase)
        } else {
            has_word(text, &[*phrase])
        }
    })
}

/// Classifies a read-only question. Returns `None` for ordinary commands, so
/// “speed” stays a prompt while “what is the current speed” is a question.
pub fn query_kind(text: &str) -> Option<QueryKind> {
    let lower = text.to_lowercase();

    if any_phrase(
        &lower,
        &[
            "diagnostics",
            "diagnostic",
            "diagnose",
            "troubleshoot",
            "what is wrong",
            "what's wrong",
            "why is it not working",
            "why doesn't it work",
            "why does not it work",
            "check the system",
            "check system",
            "check setup",
            "system check",
            "диагностика",
            "диагностику",
            "проверь систему",
            "проверка системы",
            "что не работает",
            "почему не работает",
            "в чём проблема",
            "в чем проблема",
            "diagnose ausführen",
            "fehlerbehebung",
            "was ist falsch",
            "warum funktioniert es nicht",
            "system prüfen",
            "prüfe das system",
            "diagnostic",
            "diagnostique",
            "qu'est-ce qui ne va pas",
            "pourquoi ça ne marche pas",
            "pourquoi cela ne fonctionne pas",
            "vérifier le système",
            "vérifie le système",
            "diagnóstico",
            "diagnostico",
            "qué está mal",
            "que esta mal",
            "por qué no funciona",
            "por que no funciona",
            "comprobar el sistema",
            "revisar el sistema",
            "o que está errado",
            "o que esta errado",
            "por que não funciona",
            "por que nao funciona",
            "verificar o sistema",
            "testar o sistema",
        ],
    ) {
        return Some(QueryKind::Diagnostics);
    }

    if any_phrase(
        &lower,
        &[
            "explain settings",
            "explain my settings",
            "explain the settings",
            "explain current settings",
            "what do my settings mean",
            "what do the settings mean",
            "describe my settings",
            "объясни настройки",
            "объясни мои настройки",
            "объясни текущие настройки",
            "что означают настройки",
            "что значат настройки",
            "опиши настройки",
            "поясни настройки",
            "einstellungen erklären",
            "erkläre meine einstellungen",
            "erkläre die einstellungen",
            "was bedeuten meine einstellungen",
            "was bedeuten die einstellungen",
            "expliquer les paramètres",
            "explique mes paramètres",
            "explique les réglages",
            "explique mes réglages",
            "expliquer mes réglages",
            "que signifient mes paramètres",
            "que veulent dire mes réglages",
            "explica los ajustes",
            "explicar mis ajustes",
            "qué significan mis ajustes",
            "que significan mis ajustes",
            "explica la configuración",
            "explica mis ajustes",
            "explique as configurações",
            "explicar as configurações",
            "o que significam minhas configurações",
            "o que significam as configurações",
            "explique os ajustes",
        ],
    ) {
        return Some(QueryKind::Explain);
    }

    if any_phrase(
        &lower,
        &[
            "what speed",
            "current speed",
            "current cps",
            "click speed",
            "what is the speed",
            "какая скорость",
            "текущая скорость",
            "сколько кликов в секунду",
            "welche geschwindigkeit",
            "aktuelle geschwindigkeit",
            "wie schnell",
            "quelle vitesse",
            "vitesse actuelle",
            "qué velocidad",
            "que velocidad",
            "velocidad actual",
            "qual velocidade",
            "velocidade atual",
        ],
    ) {
        return Some(QueryKind::Speed);
    }

    if any_phrase(
        &lower,
        &[
            "how many clicks",
            "click count",
            "clicks made",
            "сколько кликов",
            "счётчик кликов",
            "счетчик кликов",
            "wie viele klicks",
            "klickzähler",
            "klickzaehler",
            "combien de clics",
            "compteur de clics",
            "cuántos clics",
            "cuantos clics",
            "contador de clics",
            "quantos cliques",
            "contador de cliques",
        ],
    ) {
        return Some(QueryKind::Clicks);
    }

    if any_phrase(
        &lower,
        &[
            "which profile",
            "active profile",
            "current profile",
            "какой профиль",
            "активный профиль",
            "текущий профиль",
            "welches profil",
            "aktives profil",
            "quel profil",
            "profil actif",
            "qué perfil",
            "que perfil",
            "perfil activo",
            "qual perfil",
            "perfil ativo",
        ],
    ) {
        return Some(QueryKind::Profile);
    }

    if any_phrase(
        &lower,
        &[
            "is it running",
            "is clicking running",
            "are you clicking",
            "does it work",
            "current status",
            "clicking status",
            "status",
            "работает ли",
            "идёт кликание",
            "идет кликание",
            "кликает ли",
            "текущий статус",
            "статус",
            "läuft es",
            "laeuft es",
            "läuft das",
            "klickt es",
            "aktueller status",
            "est-ce en marche",
            "ça marche",
            "ca marche",
            "est-ce que ça clique",
            "statut",
            "está funcionando",
            "esta funcionando",
            "sigue haciendo clic",
            "estado actual",
            "estado",
            "está a funcionar",
            "esta a funcionar",
            "continua a clicar",
            "estado atual",
        ],
    ) {
        return Some(QueryKind::Status);
    }

    if any_phrase(
        &lower,
        &[
            "current settings",
            "show my settings",
            "show settings",
            "my settings",
            "settings summary",
            "какие настройки",
            "покажи настройки",
            "мои настройки",
            "текущие настройки",
            "meine einstellungen",
            "aktuelle einstellungen",
            "zeige einstellungen",
            "mes paramètres",
            "paramètres actuels",
            "montre les paramètres",
            "mis ajustes",
            "ajustes actuales",
            "muestra los ajustes",
            "minhas configurações",
            "configurações atuais",
            "mostre as configurações",
        ],
    ) {
        return Some(QueryKind::Settings);
    }

    None
}

/// Recognizes a short whole-message confirmation such as “yes” or “cancel”.
/// The GUI only consults this while a plan or the start prompt is waiting.
pub fn confirmation(text: &str) -> Option<bool> {
    let lower = text.trim().to_lowercase();
    if lower.is_empty() || tokens(&lower).len() > 4 {
        return None;
    }
    if any_phrase(
        &lower,
        &[
            "yes",
            "yeah",
            "yep",
            "ok",
            "okay",
            "sure",
            "apply",
            "confirm",
            "accept",
            "proceed",
            "go ahead",
            "do it",
            "да",
            "ок",
            "окей",
            "применить",
            "подтвердить",
            "подтверждаю",
            "давай",
            "продолжай",
            "ja",
            "anwenden",
            "bestätigen",
            "übernehmen",
            "oui",
            "appliquer",
            "confirmer",
            "valider",
            "sí",
            "si",
            "aplicar",
            "confirmar",
            "aceptar",
            "sim",
            "aceitar",
        ],
    ) {
        return Some(true);
    }
    if any_phrase(
        &lower,
        &[
            "no",
            "nope",
            "cancel",
            "abort",
            "reject",
            "discard",
            "нет",
            "отмена",
            "отменить",
            "не надо",
            "nein",
            "abbrechen",
            "verwerfen",
            "non",
            "annuler",
            "rejeter",
            "cancelar",
            "anular",
            "não",
            "nao",
            "descartar",
        ],
    ) {
        return Some(false);
    }
    None
}

fn tokens(text: &str) -> Vec<&str> {
    text.split(|ch: char| !ch.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect()
}

fn first_number(text: &str) -> Option<f64> {
    let chars: Vec<char> = text.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index].is_ascii_digit() {
            let negative = index > 0 && chars[index - 1] == '-';
            let start = index;
            let mut seen_separator = false;
            while index < chars.len() {
                let ch = chars[index];
                if ch.is_ascii_digit() {
                    index += 1;
                } else if !seen_separator
                    && (ch == '.' || ch == ',')
                    && chars
                        .get(index + 1)
                        .is_some_and(|next| next.is_ascii_digit())
                {
                    seen_separator = true;
                    index += 1;
                } else {
                    break;
                }
            }
            let slice: String = chars[start..index].iter().collect();
            if let Ok(value) = slice.replace(',', ".").parse::<f64>() {
                return Some(if negative { -value } else { value });
            }
        }
        index += 1;
    }
    None
}

fn point_numbers(text: &str) -> Vec<f64> {
    let mut values = Vec::new();
    let mut token = String::new();
    let flush = |token: &mut String, values: &mut Vec<f64>| {
        if let Ok(value) = token.parse::<f64>() {
            values.push(value);
        }
        token.clear();
    };
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || (ch == '-' && token.is_empty()) {
            token.push(ch);
        } else {
            flush(&mut token, &mut values);
        }
    }
    flush(&mut token, &mut values);
    values
}

const CLICK_WORDS: &[&str] = &[
    "click",
    "clicks",
    "клик",
    "кликов",
    "klick",
    "klicks",
    "clic",
    "clics",
    "clique",
    "cliques",
];

fn detect_unit(lower: &str) -> Option<Unit> {
    if any_phrase(
        lower,
        &[
            "clicks per second",
            "click per second",
            "clicks/second",
            "clicks/sec",
            "click/s",
            "кликов в секунду",
            "клики в секунду",
            "klicks pro sekunde",
            "clics par seconde",
            "clics por segundo",
            "cliques por segundo",
            "cps",
            "гц",
        ],
    ) {
        return Some(Unit::Cps);
    }
    if has_word(
        lower,
        &[
            "ms",
            "мс",
            "millisecond",
            "milliseconds",
            "millisekunde",
            "millisekunden",
            "milliseconde",
            "milisegundo",
            "milissegundo",
        ],
    ) {
        return Some(Unit::Ms);
    }
    if lower.contains('%')
        || any_phrase(
            lower,
            &[
                "percent",
                "prozent",
                "pour cent",
                "por ciento",
                "por cento",
                "процент",
            ],
        )
    {
        return Some(Unit::Percent);
    }
    if has_word(
        lower,
        &[
            "second",
            "seconds",
            "sec",
            "sekunde",
            "sekunden",
            "seconde",
            "secondes",
            "segundo",
            "segundos",
            "секунд",
            "сек",
            "s",
        ],
    ) {
        return Some(Unit::Seconds);
    }
    if any_phrase(lower, CLICK_WORDS)
        || any_phrase(lower, &["times", "раз", "fois", "veces", "vezes"])
    {
        return Some(Unit::Count);
    }
    None
}

fn detect_button(lower: &str) -> Option<Button> {
    if has_word(
        lower,
        &[
            "left",
            "lmb",
            "primary",
            "links",
            "лев",
            "левая",
            "gauche",
            "izq",
            "izquierdo",
            "izquierda",
            "esq",
            "esquerdo",
            "esquerda",
        ],
    ) {
        Some(Button::Left)
    } else if has_word(
        lower,
        &[
            "right",
            "rmb",
            "secondary",
            "recht",
            "прав",
            "правая",
            "droite",
            "derech",
            "derecho",
            "derecha",
            "direito",
            "direita",
        ],
    ) {
        Some(Button::Right)
    } else if has_word(
        lower,
        &[
            "middle",
            "mmb",
            "mitte",
            "mittel",
            "milieu",
            "medio",
            "meio",
            "средн",
            "central",
            "center",
        ],
    ) {
        Some(Button::Middle)
    } else if has_word(
        lower,
        &[
            "back",
            "side",
            "xbutton1",
            "назад",
            "zurück",
            "zuruck",
            "retour",
            "précédent",
            "precedent",
            "atrás",
            "atras",
            "voltar",
        ],
    ) {
        Some(Button::Back)
    } else if has_word(
        lower,
        &[
            "forward",
            "extra",
            "xbutton2",
            "вперёд",
            "вперед",
            "vor",
            "vorwärts",
            "vorwarts",
            "suivant",
            "adelante",
            "avançar",
            "avancar",
        ],
    ) {
        Some(Button::Forward)
    } else {
        None
    }
}

fn detect_mode(lower: &str) -> Option<ClickMode> {
    if has_word(
        lower,
        &[
            "sequence",
            "sequenz",
            "secuencia",
            "sequencia",
            "sequência",
            "серия",
            "series",
            "multi",
        ],
    ) {
        Some(ClickMode::Sequence)
    } else if has_word(
        lower,
        &[
            "random",
            "случайн",
            "zufall",
            "aléatoire",
            "aleatoire",
            "aleatori",
        ],
    ) {
        Some(ClickMode::Random)
    } else if has_word(lower, &["cursor", "курсор", "curseur"]) {
        Some(ClickMode::Cursor)
    } else if has_word(
        lower,
        &[
            "hold",
            "удерж",
            "зажат",
            "halten",
            "maintien",
            "mantener",
            "segurar",
        ],
    ) {
        Some(ClickMode::Hold)
    } else if has_word(
        lower,
        &[
            "keyboard",
            "keys",
            "key",
            "клавиш",
            "tasten",
            "touches",
            "teclas",
            "spam",
        ],
    ) {
        Some(ClickMode::Keys)
    } else if has_word(lower, &["point", "punkt", "точк", "punto", "ponto"]) {
        Some(ClickMode::Point)
    } else {
        None
    }
}

fn detect_multi(lower: &str) -> Option<u8> {
    if has_word(
        lower,
        &["double", "двойн", "doppel", "doble", "duplo", "twice"],
    ) {
        Some(2)
    } else if has_word(lower, &["triple", "тройн", "dreifach", "triplo"])
        || has_phrase(lower, "three times")
    {
        Some(3)
    } else {
        None
    }
}

fn detect_point(lower: &str) -> Option<Point> {
    let pointish = any_phrase(
        lower,
        &[
            "point",
            "points",
            "coordinate",
            "coordinates",
            "position",
            "click",
            "клик",
            "точк",
            "координат",
            "позици",
            "punkt",
            "koordinaten",
            "klick",
            "coordonnees",
            "coordonnées",
            "clique",
            "posicion",
            "posición",
            "clic",
            "coordenadas",
            "posicao",
            "posição",
        ],
    );
    let has_x = has_word(lower, &["x"]);
    let has_y = has_word(lower, &["y"]);
    if !pointish && !(has_x && has_y) {
        return None;
    }
    let values = point_numbers(lower);
    if values.len() < 2 {
        return None;
    }
    Some(Point::new(
        values[0].round() as i32,
        values[1].round() as i32,
    ))
}

fn detect_theme(lower: &str) -> Option<&'static str> {
    for (id, key) in THEMES {
        for lang in LANGS {
            let name = i18n::tr(lang, key).to_lowercase();
            if has_phrase(lower, &name) {
                return Some(id);
            }
        }
    }
    None
}

pub const THEMES: [(&str, Key); 15] = [
    ("paper", Key::ThemePaper),
    ("graphite", Key::ThemeGraphite),
    ("sand", Key::ThemeSand),
    ("ocean", Key::ThemeOcean),
    ("forest", Key::ThemeForest),
    ("contrast", Key::ThemeContrast),
    ("rose", Key::ThemeRose),
    ("lavender", Key::ThemeLavender),
    ("nord", Key::ThemeNord),
    ("glacier", Key::ThemeGlacier),
    ("mint", Key::ThemeMint),
    ("ember", Key::ThemeEmber),
    ("plum", Key::ThemePlum),
    ("wine", Key::ThemeWine),
    ("liquidglass", Key::ThemeLiquidGlass),
];

pub fn theme_label(lang: Lang, id: &str) -> String {
    THEMES
        .iter()
        .find(|(theme, _)| *theme == id)
        .map(|(_, key)| i18n::tr(lang, *key).to_string())
        .unwrap_or_else(|| id.to_string())
}

pub fn button_label(lang: Lang, button: Button) -> &'static str {
    match (lang, button) {
        (Lang::En, Button::Left) => "left",
        (Lang::En, Button::Right) => "right",
        (Lang::En, Button::Middle) => "middle",
        (Lang::En, Button::Back) => "back",
        (Lang::En, Button::Forward) => "forward",
        (Lang::Ru, Button::Left) => "левая",
        (Lang::Ru, Button::Right) => "правая",
        (Lang::Ru, Button::Middle) => "средняя",
        (Lang::Ru, Button::Back) => "назад",
        (Lang::Ru, Button::Forward) => "вперёд",
        (Lang::De, Button::Left) => "linke",
        (Lang::De, Button::Right) => "rechte",
        (Lang::De, Button::Middle) => "mittlere",
        (Lang::De, Button::Back) => "zurück",
        (Lang::De, Button::Forward) => "vor",
        (Lang::Fr, Button::Left) => "gauche",
        (Lang::Fr, Button::Right) => "droit",
        (Lang::Fr, Button::Middle) => "milieu",
        (Lang::Fr, Button::Back) => "précédent",
        (Lang::Fr, Button::Forward) => "suivant",
        (Lang::Es, Button::Left) => "izquierdo",
        (Lang::Es, Button::Right) => "derecho",
        (Lang::Es, Button::Middle) => "central",
        (Lang::Es, Button::Back) => "atrás",
        (Lang::Es, Button::Forward) => "adelante",
        (Lang::Pt, Button::Left) => "esquerdo",
        (Lang::Pt, Button::Right) => "direito",
        (Lang::Pt, Button::Middle) => "meio",
        (Lang::Pt, Button::Back) => "voltar",
        (Lang::Pt, Button::Forward) => "avançar",
    }
}

pub fn mode_label(lang: Lang, mode: ClickMode) -> &'static str {
    match (lang, mode) {
        (Lang::En, ClickMode::Cursor) => "cursor",
        (Lang::En, ClickMode::Point) => "point",
        (Lang::En, ClickMode::Sequence) => "sequence",
        (Lang::En, ClickMode::Random) => "random",
        (Lang::En, ClickMode::Hold) => "hold",
        (Lang::En, ClickMode::Keys) => "keys",
        (Lang::Ru, ClickMode::Cursor) => "курсор",
        (Lang::Ru, ClickMode::Point) => "точка",
        (Lang::Ru, ClickMode::Sequence) => "серия",
        (Lang::Ru, ClickMode::Random) => "случайный",
        (Lang::Ru, ClickMode::Hold) => "удержание",
        (Lang::Ru, ClickMode::Keys) => "клавиши",
        (Lang::De, ClickMode::Cursor) => "Cursor",
        (Lang::De, ClickMode::Point) => "Punkt",
        (Lang::De, ClickMode::Sequence) => "Sequenz",
        (Lang::De, ClickMode::Random) => "Zufall",
        (Lang::De, ClickMode::Hold) => "Halten",
        (Lang::De, ClickMode::Keys) => "Tasten",
        (Lang::Fr, ClickMode::Cursor) => "curseur",
        (Lang::Fr, ClickMode::Point) => "point",
        (Lang::Fr, ClickMode::Sequence) => "séquence",
        (Lang::Fr, ClickMode::Random) => "aléatoire",
        (Lang::Fr, ClickMode::Hold) => "maintien",
        (Lang::Fr, ClickMode::Keys) => "touches",
        (Lang::Es, ClickMode::Cursor) => "cursor",
        (Lang::Es, ClickMode::Point) => "punto",
        (Lang::Es, ClickMode::Sequence) => "secuencia",
        (Lang::Es, ClickMode::Random) => "aleatorio",
        (Lang::Es, ClickMode::Hold) => "mantener",
        (Lang::Es, ClickMode::Keys) => "teclas",
        (Lang::Pt, ClickMode::Cursor) => "cursor",
        (Lang::Pt, ClickMode::Point) => "ponto",
        (Lang::Pt, ClickMode::Sequence) => "sequência",
        (Lang::Pt, ClickMode::Random) => "aleatório",
        (Lang::Pt, ClickMode::Hold) => "segurar",
        (Lang::Pt, ClickMode::Keys) => "teclas",
    }
}

pub fn language_label(code: &str) -> String {
    crate::i18n::Language::parse(code)
        .map(|language| language.native_label().to_string())
        .unwrap_or_else(|| code.to_string())
}

fn detect_language(lower: &str) -> Option<&'static str> {
    let names: [(&str, &[&str]); 6] = [
        (
            "en",
            &[
                "english",
                "английский",
                "englisch",
                "anglais",
                "inglés",
                "ingles",
            ],
        ),
        (
            "ru",
            &["russian", "русский", "russisch", "russe", "ruso", "russo"],
        ),
        (
            "de",
            &[
                "german",
                "deutsch",
                "немецкий",
                "allemand",
                "alemán",
                "aleman",
                "alemão",
            ],
        ),
        (
            "fr",
            &[
                "french",
                "français",
                "francais",
                "французский",
                "französisch",
                "frances",
                "francés",
            ],
        ),
        (
            "es",
            &[
                "spanish",
                "español",
                "espanol",
                "испанский",
                "spanisch",
                "espagnol",
                "espanhol",
            ],
        ),
        (
            "pt",
            &[
                "portuguese",
                "português",
                "portugues",
                "португальский",
                "portugiesisch",
                "portugais",
            ],
        ),
    ];

    for (code, words) in names {
        if has_word(lower, words) {
            return Some(code);
        }
    }

    if any_phrase(
        lower,
        &[
            "language", "lang", "язык", "sprache", "langue", "idioma", "lingua",
        ],
    ) {
        for code in ["en", "ru", "de", "fr", "es", "pt"] {
            if has_word(lower, &[code]) {
                return Some(code);
            }
        }
    }
    None
}

fn detect_profile(text: &str) -> Option<String> {
    let lower = text.to_lowercase();
    let has_marker = any_phrase(
        &lower,
        &["profile", "profiles", "профиль", "profil", "perfil"],
    );
    if !has_marker {
        return None;
    }

    if let Some(value) = quoted(text) {
        return Some(value);
    }

    let words: Vec<&str> = text.split_whitespace().collect();
    let marker = words.iter().position(|word| {
        let clean: String = word
            .chars()
            .filter(|ch| ch.is_alphanumeric())
            .collect::<String>()
            .to_lowercase();
        matches!(
            clean.as_str(),
            "profile" | "profiles" | "профиль" | "profil" | "perfil"
        )
    })?;

    let fillers = [
        "to", "the", "a", "an", "on", "in", "named", "called", "в", "на", "для", "с", "zu", "dem",
        "der", "au", "le", "la", "les", "el", "los", "las", "o", "os", "as", "para",
    ];
    let name = words[marker + 1..]
        .iter()
        .map(|word| word.trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '-' && ch != '_'))
        .filter(|word| !word.is_empty())
        .filter(|word| !fillers.contains(&word.to_lowercase().as_str()))
        .collect::<Vec<_>>()
        .join(" ");

    if name.is_empty() {
        None
    } else {
        Some(name.chars().take(40).collect())
    }
}

fn quoted(text: &str) -> Option<String> {
    for (open, close) in [('"', '"'), ('\'', '\''), ('«', '»'), ('“', '”')] {
        let Some(start) = text.find(open) else {
            continue;
        };
        let rest = &text[start + open.len_utf8()..];
        let Some(end) = rest.find(close) else {
            continue;
        };
        let value = rest[..end].trim();
        if !value.is_empty() {
            return Some(value.to_string());
        }
    }
    None
}

fn detect_simple(lower: &str) -> Option<bool> {
    if has_word(
        lower,
        &[
            "full",
            "unified",
            "unifi",
            "unificad",
            "complet",
            "complète",
            "complètes",
            "complets",
            "einheitlich",
            "vereinheitlicht",
            "voll",
            "vollständig",
            "vollstaendig",
            "полный",
            "полного",
            "полному",
            "полном",
            "полная",
            "полной",
            "полную",
            "полное",
            "полные",
            "полных",
            "единый",
            "едином",
            "объедин",
            "advanced",
            "erweitert",
            "расширенн",
            "avanc",
            "avanz",
            "avanç",
        ],
    ) {
        Some(false)
    } else if has_word(lower, &["simple", "прост", "einfach", "sencill", "simples"]) {
        Some(true)
    } else {
        None
    }
}

fn detect_random_theme(lower: &str) -> Option<bool> {
    let random = any_phrase(
        lower,
        &[
            "random",
            "randomize",
            "randomise",
            "shuffle",
            "случайн",
            "рандом",
            "перемешай",
            "zufällig",
            "zufall",
            "aléatoire",
            "aleatoire",
            "aleatorio",
            "aleatória",
            "aleatoria",
        ],
    );
    let theme = any_phrase(
        lower,
        &[
            "theme", "themes", "design", "тема", "тему", "темы", "thema", "thème", "theme", "tema",
            "temas",
        ],
    );
    if !(random && theme) {
        return None;
    }
    let negative = any_phrase(
        lower,
        &[
            "stop",
            "don't",
            "dont",
            "not",
            "no",
            "disable",
            "off",
            "nicht",
            "kein",
            "ne",
            "pas",
            "não",
            "nao",
            "desativar",
            "выключи",
            "не",
        ],
    );
    Some(!negative)
}

fn extract_key(lower: &str) -> Option<(String, KeyCombo)> {
    let words = tokens(lower);
    let mut modifiers: Vec<&str> = Vec::new();
    let mut key: Option<String> = None;

    for word in words {
        let modifier = match word {
            "ctrl" | "control" | "strg" | "steuerung" | "controle" | "contrôle" => Some("ctrl"),
            "alt" => Some("alt"),
            "shift" | "umschalt" | "maj" | "mayus" | "maiúscula" => Some("shift"),
            "win" | "windows" | "meta" | "super" | "cmd" => Some("win"),
            _ => None,
        };
        if let Some(modifier) = modifier {
            if !modifiers.contains(&modifier) {
                modifiers.push(modifier);
            }
            continue;
        }

        if let Some(named) = named_key(word) {
            key = Some(named.to_string());
        }
    }

    let key = key?;
    let raw = if modifiers.is_empty() {
        key
    } else {
        format!("{}+{}", modifiers.join("+"), key)
    };
    let hotkey = crate::hotkey::Hotkey::parse(&raw).ok()?;
    Some((hotkey.to_string(), hotkey.combo()))
}

fn named_key(word: &str) -> Option<&str> {
    const NAMES: &[(&str, &str)] = &[
        ("space", "space"),
        ("пробел", "space"),
        ("leertaste", "space"),
        ("espace", "space"),
        ("espacio", "space"),
        ("espaço", "space"),
        ("espaco", "space"),
        ("enter", "enter"),
        ("return", "enter"),
        ("ввод", "enter"),
        ("eingabe", "enter"),
        ("entrée", "enter"),
        ("entree", "enter"),
        ("tab", "tab"),
        ("tabulation", "tab"),
        ("escape", "escape"),
        ("esc", "escape"),
        ("эскейп", "escape"),
        ("échap", "escape"),
        ("echap", "escape"),
        ("backspace", "backspace"),
        ("delete", "delete"),
        ("del", "delete"),
        ("insert", "insert"),
        ("home", "home"),
        ("end", "end"),
        ("pageup", "pageup"),
        ("pgup", "pageup"),
        ("pagedown", "pagedown"),
        ("pgdn", "pagedown"),
        ("left", "left"),
        ("влево", "left"),
        ("links", "left"),
        ("gauche", "left"),
        ("izquierda", "left"),
        ("esquerda", "left"),
        ("right", "right"),
        ("вправо", "right"),
        ("rechts", "right"),
        ("droite", "right"),
        ("derecha", "right"),
        ("direita", "right"),
        ("up", "up"),
        ("вверх", "up"),
        ("hoch", "up"),
        ("haut", "up"),
        ("arriba", "up"),
        ("cima", "up"),
        ("down", "down"),
        ("вниз", "down"),
        ("runter", "down"),
        ("bas", "down"),
        ("abajo", "down"),
        ("baixo", "down"),
    ];

    if let Some((_, canonical)) = NAMES.iter().find(|(name, _)| *name == word) {
        return Some(canonical);
    }
    if word.len() == 1 && word.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(word);
    }
    if let Some(number) = word.strip_prefix('f') {
        if let Ok(number) = number.parse::<u32>() {
            if (1..=24).contains(&number) {
                return Some(word);
            }
        }
    }
    None
}

fn help_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "help",
            "commands",
            "command",
            "what can you do",
            "помощ",
            "команд",
            "что ты умеешь",
            "hilfe",
            "befehle",
            "was kannst du",
            "aide",
            "commande",
            "que peux-tu",
            "ayuda",
            "comando",
            "qué puedes",
            "ajuda",
            "o que você pode",
        ],
    )
}

fn faster_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "faster",
            "speed up",
            "increase the speed",
            "быстрее",
            "ускор",
            "увеличь скорость",
            "schneller",
            "beschleunig",
            "erhöhe die geschwindigkeit",
            "plus vite",
            "accélère",
            "accelere",
            "más rápido",
            "mas rapido",
            "mais rápido",
            "mais rapido",
            "aumenta la velocidad",
            "acelera",
        ],
    )
}

fn slower_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "slower",
            "slow down",
            "decrease the speed",
            "медленнее",
            "замедл",
            "уменьши скорость",
            "langsamer",
            "verlangsam",
            "plus lent",
            "ralentis",
            "más lento",
            "mas lento",
            "mais lento",
            "baja la velocidad",
            "desacelera",
        ],
    )
}

fn hotkey_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "hotkey",
            "shortcut",
            "keybind",
            "tastenkürzel",
            "tastenkurzel",
            "raccourci",
            "atajo",
            "atalho",
            "горяч",
            "хоткей",
            "сочетан",
        ],
    )
}

fn key_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "key",
            "keys",
            "keyboard",
            "keypress",
            "taste",
            "tasten",
            "touche",
            "touches",
            "tecla",
            "teclas",
            "клавиш",
            "нажми",
            "нажимай",
            "press",
        ],
    )
}

fn button_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "button",
            "mouse",
            "maustaste",
            "bouton",
            "botón",
            "boton",
            "botão",
            "botao",
            "кнопк",
            "мышк",
            "мыши",
            "мышь",
        ],
    )
}

/// A bare “button” should ask which button instead of letting the classifier
/// guess. “Mouse” is intentionally excluded: it also appears in phrases such
/// as “mouse speed”.
fn button_prompt_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "button",
            "maustaste",
            "bouton",
            "botón",
            "boton",
            "botão",
            "botao",
            "кнопк",
        ],
    )
}

fn mode_word(text: &str) -> bool {
    any_phrase(text, &["mode", "modes", "modus", "режим", "modo"])
}

fn multi_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "multi",
            "double",
            "triple",
            "двойн",
            "тройн",
            "doppel",
            "dreifach",
            "doble",
            "triplo",
            "duplo",
            "mehrfach",
        ],
    )
}

fn random_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "random",
            "rand",
            "случайн",
            "zufall",
            "aléatoire",
            "aleatoire",
            "aleatori",
        ],
    )
}

fn interval_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "interval",
            "интервал",
            "intervall",
            "intervalle",
            "intervalo",
        ],
    )
}

fn point_word(text: &str) -> bool {
    any_phrase(text, &["point", "punkt", "точк", "punto", "ponto"])
}

fn jitter_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "jitter",
            "джиттер",
            "разброс",
            "streuung",
            "variation",
            "variación",
            "variacao",
            "variação",
        ],
    )
}

fn delay_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "delay",
            "задержк",
            "verzöger",
            "verzoger",
            "délai",
            "delai",
            "retraso",
            "atraso",
        ],
    )
}

fn hold_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "hold",
            "holding",
            "holds",
            "удерж",
            "зажат",
            "halten",
            "maintien",
            "maintenir",
            "mantener",
            "segurar",
        ],
    )
}

/// A bare “duration” word is ambiguous: Spanish “duración” and Portuguese
/// “duração” also name the hold setting. With a seconds unit it means the
/// session time limit; otherwise it keeps the existing hold behaviour.
fn duration_modal_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "duración",
            "duracion",
            "duração",
            "duracao",
            "duration",
            "durée",
            "duree",
            "dauer",
            "длительность",
        ],
    )
}

/// Explicit session time-limit phrases, including the row label in every
/// language, always mean the session duration.
fn time_limit_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "time limit",
            "time-limit",
            "session time",
            "session duration",
            "session length",
            "duration limit",
            "лимит времени",
            "ограничение времени",
            "время сессии",
            "длительность сессии",
            "zeitlimit",
            "zeit-limit",
            "sitzungsdauer",
            "dauer der sitzung",
            "limite de temps",
            "durée de session",
            "durée de la session",
            "límite de tiempo",
            "limite de tiempo",
            "duración de sesión",
            "duración de la sesión",
            "limite de tempo",
            "duração da sessão",
            "duracao da sessao",
            "duração da sessao",
        ],
    )
}

fn scale_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "interface scale",
            "ui scale",
            "scale",
            "масштаб",
            "skalierung",
            "oberflächenskalierung",
            "oberflaechenskalierung",
            "échelle",
            "echelle",
            "escala",
        ],
    )
}

fn scale_auto_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "auto",
            "automatic",
            "automatically",
            "авто",
            "автоматически",
            "automatisch",
            "automatique",
            "automático",
            "automatico",
            "automática",
        ],
    )
}

fn pause_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "pause",
            "pausing",
            "paused",
            "pause clicking",
            "пауза",
            "паузу",
            "приостанов",
            "на паузу",
            "pausier",
            "pausa",
            "pausar",
            "pon en pausa",
            "en pause",
            "mets en pause",
            "mettre en pause",
        ],
    )
}

fn resume_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "resume",
            "unpause",
            "continue",
            "continue clicking",
            "продолж",
            "возобнов",
            "сними с паузы",
            "fortsetz",
            "fortfahren",
            "weiter klicken",
            "reprend",
            "reprendre",
            "continuer",
            "reanud",
            "continuar",
            "continúa",
            "continua",
            "retomar",
            "retoma",
            "seguir",
        ],
    )
}

fn theme_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "theme",
            "themes",
            "design",
            "тема",
            "тему",
            "темы",
            "thema",
            "thème",
            "theme",
            "tema",
            "color scheme",
            "цветовая схема",
            "farbschema",
        ],
    )
}

fn language_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "language",
            "languages",
            "lang",
            "язык",
            "языки",
            "sprache",
            "sprachen",
            "langue",
            "langues",
            "idioma",
            "idiomas",
            "lingua",
            "língua",
            "línguas",
        ],
    )
}

fn profile_word(text: &str) -> bool {
    any_phrase(
        text,
        &["profile", "profiles", "профиль", "profil", "perfil"],
    )
}

fn speed_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "speed",
            "rate",
            "скорост",
            "темп",
            "geschwindigkeit",
            "vitesse",
            "velocidad",
            "velocidade",
        ],
    )
}

fn limit_word(text: &str) -> bool {
    any_phrase(text, &["limit", "лимит", "limite", "límite"])
}

fn click_word(text: &str) -> bool {
    any_phrase(text, CLICK_WORDS)
}

fn after_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "after",
            "через",
            "nach",
            "après",
            "apres",
            "después",
            "despues",
            "após",
            "apos",
        ],
    )
}

fn start_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "start",
            "starting",
            "started",
            "begin",
            "run",
            "runs",
            "running",
            "go",
            "старт",
            "начни",
            "начинай",
            "запусти",
            "starte",
            "los",
            "démarre",
            "demarre",
            "commence",
            "lance",
            "inicia",
            "empieza",
            "comienza",
            "comece",
            "começar",
            "comecar",
        ],
    )
}

fn stop_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "stop",
            "stops",
            "stopped",
            "stopping",
            "halt",
            "стоп",
            "останов",
            "stopp",
            "anhalten",
            "arrête",
            "arrete",
            "arrêter",
            "detener",
            "parar",
            "pare",
        ],
    )
}

fn clear_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "clear",
            "erase",
            "delete",
            "remove",
            "wipe",
            "reset",
            "очист",
            "удали",
            "удаля",
            "сотри",
            "стереть",
            "убери",
            "lösch",
            "loesch",
            "entfern",
            "leeren",
            "bereinig",
            "effac",
            "supprim",
            "vider",
            "nettoy",
            "borra",
            "limpi",
            "elimin",
            "vaciar",
            "quitar",
            "limpa",
            "apaga",
            "remov",
            "exclu",
            "esvazi",
        ],
    )
}

fn history_word(text: &str) -> bool {
    any_phrase(text, &["history", "histor", "histór", "verlauf", "истори"])
}

fn session_word(text: &str) -> bool {
    any_phrase(
        text,
        &[
            "session",
            "sessions",
            "сесси",
            "sitzung",
            "sitzungen",
            "sesión",
            "sesion",
            "sessão",
            "sessao",
            "sessões",
            "sessoes",
        ],
    )
}

fn clear_history_request(text: &str) -> bool {
    clear_word(text) && (history_word(text) || session_word(text))
}

/// True when a phrase names a control, even if it carries no value yet. Used
/// to decide whether two clauses joined with “and” are separate commands.
pub fn has_control_hint(text: &str) -> bool {
    let lower = text.to_lowercase();
    let slots = extract(text);
    rule_intent(text, &slots).is_some()
        || slots.button.is_some()
        || slots.mode.is_some()
        || slots.theme.is_some()
        || slots.language.is_some()
        || slots.profile.is_some()
        || slots.point.is_some()
        || slots.multi.is_some()
        || slots.simple.is_some()
        || slots.random_theme.is_some()
        || theme_word(&lower)
        || language_word(&lower)
        || profile_word(&lower)
        || speed_word(&lower)
        || hold_word(&lower)
        || jitter_word(&lower)
        || delay_word(&lower)
        || limit_word(&lower)
        || point_word(&lower)
        || interval_word(&lower)
        || random_word(&lower)
        || scale_word(&lower)
        || time_limit_word(&lower)
        || duration_modal_word(&lower)
        || pause_word(&lower)
        || resume_word(&lower)
        || start_word(&lower)
        || stop_word(&lower)
        || help_word(&lower)
        || faster_word(&lower)
        || slower_word(&lower)
}

/// True when the message is only a value: a number, a unit or both. Such a
/// message is applied to the previous setting instead of being classified.
pub fn is_bare_value(text: &str) -> bool {
    let lower = text.to_lowercase();
    let mut any = false;
    for token in tokens(&lower) {
        any = true;
        if !value_token(token) {
            return false;
        }
    }
    any
}

fn value_token(token: &str) -> bool {
    let digits = token
        .find(|ch: char| !ch.is_ascii_digit() && ch != '.')
        .unwrap_or(token.len());
    if digits == 0 {
        return unit_token(token);
    }
    token[..digits].parse::<f64>().is_ok() && unit_token(&token[digits..])
}

fn unit_token(token: &str) -> bool {
    token.is_empty()
        || matches!(
            token,
            "cps"
                | "ms"
                | "msec"
                | "millisecond"
                | "milliseconds"
                | "мс"
                | "миллисекунд"
                | "миллисекунды"
                | "second"
                | "seconds"
                | "sec"
                | "секунд"
                | "секунды"
                | "сек"
                | "sekunde"
                | "sekunden"
                | "seconde"
                | "secondes"
                | "segundo"
                | "segundos"
                | "percent"
                | "prozent"
                | "pour"
                | "cent"
                | "por"
                | "ciento"
                | "cento"
                | "pcs"
                | "clicks"
                | "кликов"
                | "klicks"
                | "clics"
                | "cliques"
                | "шт"
                | "stk"
        )
}

pub fn is_numeric(intent: Intent) -> bool {
    matches!(
        intent,
        Intent::Speed
            | Intent::Hold
            | Intent::Jitter
            | Intent::Delay
            | Intent::Limit
            | Intent::Duration
            | Intent::InterfaceScale
            | Intent::PointInterval
            | Intent::RandomInterval
            | Intent::MultiClick
    )
}

/// Fills a value into an intent that was already asked about. This is what
/// makes short answers such as “12” or “right” work after a question.
pub fn value_for(intent: Intent, text: &str) -> Option<Change> {
    let lower = text.to_lowercase();
    let slots = extract(text);
    match intent {
        Intent::Hotkey => extract_key(&lower).map(|(text, _)| Change::Hotkey(text)),
        Intent::Profile => {
            let name = text
                .trim()
                .trim_matches(|ch: char| !ch.is_alphanumeric() && ch != '-' && ch != '_');
            if name.is_empty() {
                None
            } else {
                Some(Change::Profile(name.chars().take(40).collect()))
            }
        }
        Intent::Simple => yes_no(text).map(Change::Simple),
        Intent::RandomTheme => yes_no(text).map(Change::RandomTheme),
        Intent::Point => {
            let values = point_numbers(&lower);
            if values.len() >= 2 {
                Some(Change::Point(Point::new(
                    values[0].round() as i32,
                    values[1].round() as i32,
                )))
            } else {
                None
            }
        }
        Intent::Language => slots
            .language
            .map(|code| Change::Language(code.to_string()))
            .or_else(|| {
                let code = text.trim().to_lowercase();
                ["en", "ru", "de", "fr", "es", "pt"]
                    .contains(&code.as_str())
                    .then_some(Change::Language(code))
            }),
        _ => change_for(intent, &slots).ok(),
    }
}

pub fn yes_no(text: &str) -> Option<bool> {
    let lower = text.to_lowercase();
    if has_word(
        &lower,
        &[
            "yes",
            "yeah",
            "sure",
            "on",
            "enable",
            "enabled",
            "true",
            "да",
            "включи",
            "включить",
            "ja",
            "einschalten",
            "oui",
            "activer",
            "sí",
            "si",
            "activar",
            "sim",
            "ativar",
        ],
    ) {
        Some(true)
    } else if has_word(
        &lower,
        &[
            "no",
            "nope",
            "off",
            "disable",
            "disabled",
            "false",
            "нет",
            "выключи",
            "выключить",
            "nein",
            "aus",
            "deaktivieren",
            "non",
            "désactiver",
            "desactivar",
            "não",
            "nao",
            "desativar",
        ],
    ) {
        Some(false)
    } else {
        None
    }
}

/// Removes interjections and keyboard mash before classification. The tokens
/// are kept in order so a command such as “эээ speed 20” still works.
pub fn normalize_input(text: &str) -> String {
    normalize_typos(&strip_fillers(text))
}

pub fn strip_fillers(text: &str) -> String {
    let mut kept = Vec::new();
    for raw in text.split_whitespace() {
        let token = token_text(raw).to_lowercase();
        if !is_filler(&token) {
            kept.push(raw);
        }
    }
    kept.join(" ")
}

fn is_filler(token: &str) -> bool {
    if matches!(
        token,
        "эээ"
            | "ээ"
            | "ммм"
            | "мм"
            | "ыыы"
            | "ну"
            | "uh"
            | "um"
            | "umm"
            | "hmm"
            | "hm"
            | "erm"
            | "er"
            | "ah"
            | "oh"
            | "эм"
            | "хм"
            | "blah"
            | "bla"
            | "asdf"
            | "qwerty"
            | "lol"
            | "haha"
            | "хаха"
            | "хех"
            | "ага"
            | "угу"
    ) {
        return true;
    }
    let mut chars = token.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_alphabetic() && chars.clone().count() >= 2 && chars.all(|character| character == first)
}

fn normalize_typos(text: &str) -> String {
    let mut kept = Vec::new();
    for raw in text.split_whitespace() {
        let token = token_text(raw).to_lowercase();
        let replacement = match token.as_str() {
            "themee" | "theem" | "thme" => Some("theme"),
            "speeed" | "sped" => Some("speed"),
            "скрост" | "скорост" | "скоростьь" => Some("скорость"),
            "языкк" | "языки" => Some("язык"),
            "профил" | "профильь" => Some("профиль"),
            _ => None,
        };
        match replacement {
            Some(canonical) => kept.push(replace_token(raw, canonical)),
            None => kept.push(raw.to_string()),
        }
    }
    kept.join(" ")
}

fn token_text(raw: &str) -> &str {
    raw.trim_matches(|character: char| character.is_ascii_punctuation())
}

fn replace_token(raw: &str, canonical: &str) -> String {
    let trimmed = raw.trim_matches(|character: char| character.is_ascii_punctuation());
    let start = raw.find(trimmed).unwrap_or(0);
    let prefix = &raw[..start];
    let suffix = &raw[start + trimmed.len()..];
    format!("{prefix}{canonical}{suffix}")
}

pub fn is_undo(text: &str) -> bool {
    let lower = text.to_lowercase();
    any_phrase(
        &lower,
        &[
            "undo",
            "revert",
            "undo last",
            "undo the last change",
            "restore the previous",
            "отмени последнее",
            "отменить последнее",
            "верни обратно",
            "верни",
            "откати",
            "откатить",
            "rückgängig",
            "rueckgaengig",
            "letzte änderung rückgängig",
            "wiederherstellen",
            "annule la dernière",
            "annuler la dernière",
            "rétablis",
            "retablis",
            "deshacer",
            "revierte",
            "restaura",
            "desfazer",
            "desfaça",
            "desfaca",
            "reverter",
        ],
    )
}

pub fn is_cancel(text: &str) -> bool {
    let lower = text.to_lowercase();
    any_phrase(
        &lower,
        &[
            "cancel",
            "never mind",
            "forget it",
            "stop that",
            "отмена",
            "отмени",
            "забудь",
            "abbrechen",
            "vergiss es",
            "annuler",
            "oublie",
            "cancelar",
            "olvida",
            "cancela",
            "esquece",
        ],
    )
}

pub fn is_repeat(text: &str) -> bool {
    let lower = text.to_lowercase();
    any_phrase(
        &lower,
        &[
            "again",
            "repeat",
            "same again",
            "do it again",
            "ещё раз",
            "еще раз",
            "повтори",
            "nochmal",
            "wiederholen",
            "encore",
            "répète",
            "repete",
            "otra vez",
            "repite",
            "de novo",
            "repita",
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> (Slots, Option<Intent>) {
        let slots = extract(text);
        let intent = rule_intent(text, &slots);
        (slots, intent)
    }

    #[test]
    fn detects_back_and_forward_buttons_in_every_language() {
        let cases = [
            ("use the back button", Button::Back),
            ("forward mouse button", Button::Forward),
            ("назад", Button::Back),
            ("вперёд", Button::Forward),
            ("zurück", Button::Back),
            ("vorwärts", Button::Forward),
            ("précédent", Button::Back),
            ("suivant", Button::Forward),
            ("atrás", Button::Back),
            ("adelante", Button::Forward),
            ("voltar", Button::Back),
            ("avançar", Button::Forward),
        ];
        for (text, expected) in cases {
            let (slots, _) = parsed(text);
            assert_eq!(slots.button, Some(expected), "{text}");
        }
        for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
            for button in [Button::Back, Button::Forward] {
                assert!(!button_label(lang, button).is_empty());
            }
        }
    }

    #[test]
    fn parses_speed_and_rate_units() {
        let (slots, intent) = parsed("set speed to 12 cps");
        assert_eq!(intent, Some(Intent::Speed));
        assert_eq!(slots.number, Some(12.0));
        assert_eq!(change_for(intent.unwrap(), &slots), Ok(Change::Cps(12.0)));

        let (slots, intent) = parsed("make it 30 clicks per second");
        assert_eq!(intent, Some(Intent::Speed));
        assert_eq!(slots.number, Some(30.0));
    }

    #[test]
    fn milliseconds_and_seconds_both_work() {
        let (slots, intent) = parsed("hold for 80 ms");
        assert_eq!(intent, Some(Intent::Hold));
        assert_eq!(change_for(Intent::Hold, &slots), Ok(Change::HoldMs(80.0)));

        let (slots, intent) = parsed("delay 0,5 s");
        assert_eq!(intent, Some(Intent::Delay));
        assert_eq!(
            change_for(Intent::Delay, &slots),
            Ok(Change::DelayMs(500.0))
        );
    }

    #[test]
    fn recognises_the_other_numeric_controls() {
        let (slots, _) = parsed("jitter 10%");
        assert_eq!(change_for(Intent::Jitter, &slots), Ok(Change::Jitter(10.0)));

        let (slots, _) = parsed("limit 250 clicks");
        assert_eq!(change_for(Intent::Limit, &slots), Ok(Change::Limit(250)));

        let (slots, _) = parsed("point interval 100 ms");
        assert_eq!(
            change_for(Intent::PointInterval, &slots),
            Ok(Change::PointInterval(100))
        );

        let (slots, _) = parsed("random interval 700 ms");
        assert_eq!(
            change_for(Intent::RandomInterval, &slots),
            Ok(Change::RandomInterval(700))
        );
    }

    #[test]
    fn session_duration_and_scale_are_distinct_from_hold_and_jitter() {
        let (slots, intent) = parsed("time limit 60 seconds");
        assert_eq!(intent, Some(Intent::Duration));
        assert_eq!(
            change_for(Intent::Duration, &slots),
            Ok(Change::DurationSecs(60))
        );

        let (slots, intent) = parsed("duración 30 s");
        assert_eq!(intent, Some(Intent::Duration));
        assert_eq!(
            change_for(Intent::Duration, &slots),
            Ok(Change::DurationSecs(30))
        );

        // The existing Spanish/Portuguese hold behaviour is preserved.
        let (slots, intent) = parsed("duración 80 ms");
        assert_eq!(intent, Some(Intent::Hold));
        assert_eq!(change_for(Intent::Hold, &slots), Ok(Change::HoldMs(80.0)));
        let (slots, intent) = parsed("duração 80");
        assert_eq!(intent, Some(Intent::Hold));
        assert_eq!(change_for(Intent::Hold, &slots), Ok(Change::HoldMs(80.0)));

        let (slots, intent) = parsed("interface scale 125%");
        assert_eq!(intent, Some(Intent::InterfaceScale));
        assert_eq!(
            change_for(Intent::InterfaceScale, &slots),
            Ok(Change::InterfaceScale(1.25))
        );
        let (slots, _) = parsed("scale 90");
        assert_eq!(
            change_for(Intent::InterfaceScale, &slots),
            Ok(Change::InterfaceScale(0.9))
        );
        let (slots, _) = parsed("interface scale auto");
        assert_eq!(
            change_for(Intent::InterfaceScale, &slots),
            Ok(Change::InterfaceScale(0.0))
        );
        // A plain percentage is still jitter.
        let (_, intent) = parsed("jitter 10%");
        assert_eq!(intent, Some(Intent::Jitter));
    }

    #[test]
    fn pause_and_resume_are_separate_from_stop() {
        for (text, expected) in [
            ("pause", Intent::Pause),
            ("pause clicking", Intent::Pause),
            ("пауза", Intent::Pause),
            ("klicken pausieren", Intent::Pause),
            ("mets en pause", Intent::Pause),
            ("pausa los clics", Intent::Pause),
            ("pausa os cliques", Intent::Pause),
            ("resume", Intent::Resume),
            ("continue clicking", Intent::Resume),
            ("продолжи клики", Intent::Resume),
            ("fortsetzen", Intent::Resume),
            ("reprends les clics", Intent::Resume),
            ("reanuda los clics", Intent::Resume),
            ("retoma os cliques", Intent::Resume),
            ("stop clicking", Intent::Stop),
            ("останови клики", Intent::Stop),
            ("halt", Intent::Stop),
        ] {
            let (_, intent) = parsed(text);
            assert_eq!(intent, Some(expected), "{text}");
        }
    }

    #[test]
    fn clear_history_is_recognised_in_every_language() {
        for text in [
            "clear history",
            "clear session history",
            "clear recent sessions",
            "очисти историю",
            "очисти историю сессий",
            "verlauf löschen",
            "sitzungsverlauf löschen",
            "effacer l'historique",
            "supprimer l'historique des sessions",
            "borrar historial",
            "borrar el historial de sesiones",
            "limpar histórico",
            "limpar o histórico de sessões",
        ] {
            let (_, intent) = parsed(text);
            assert_eq!(intent, Some(Intent::ClearHistory), "{text}");
        }
        // Clearing an ordinary setting must not be mistaken for clearing history.
        let (_, intent) = parsed("reset speed");
        assert_ne!(intent, Some(Intent::ClearHistory));
        let (_, intent) = parsed("clear");
        assert_ne!(intent, Some(Intent::ClearHistory));
    }

    #[test]
    fn understands_buttons_modes_and_points() {
        let (slots, intent) = parsed("use the right button");
        assert_eq!(intent, Some(Intent::Button));
        assert_eq!(
            change_for(Intent::Button, &slots),
            Ok(Change::Button(Button::Right))
        );

        let (slots, intent) = parsed("switch to sequence mode");
        assert_eq!(intent, Some(Intent::Mode));
        assert_eq!(
            change_for(Intent::Mode, &slots),
            Ok(Change::Mode(ClickMode::Sequence))
        );

        let (slots, intent) = parsed("click at 100, 200");
        assert_eq!(intent, Some(Intent::Point));
        assert_eq!(
            change_for(Intent::Point, &slots),
            Ok(Change::Point(Point::new(100, 200)))
        );
    }

    #[test]
    fn understands_keys_hotkeys_themes_and_languages() {
        let (slots, intent) = parsed("press space");
        assert_eq!(intent, Some(Intent::Key));
        assert_eq!(
            change_for(Intent::Key, &slots),
            Ok(Change::Key(KeyCombo::SPACE))
        );

        let (slots, intent) = parsed("hotkey ctrl+alt+c");
        assert_eq!(intent, Some(Intent::Hotkey));
        assert_eq!(
            change_for(Intent::Hotkey, &slots),
            Ok(Change::Hotkey("ctrl+alt+c".to_string()))
        );

        let (slots, intent) = parsed("theme ocean");
        assert_eq!(intent, Some(Intent::Theme));
        assert_eq!(
            change_for(Intent::Theme, &slots),
            Ok(Change::Theme("ocean".into()))
        );

        let (slots, intent) = parsed("switch language to english");
        assert_eq!(intent, Some(Intent::Language));
        assert_eq!(
            change_for(Intent::Language, &slots),
            Ok(Change::Language("en".into()))
        );
    }

    #[test]
    fn short_answers_fill_yes_no_questions() {
        assert_eq!(value_for(Intent::Simple, "yes"), Some(Change::Simple(true)));
        assert_eq!(
            value_for(Intent::Simple, "нет"),
            Some(Change::Simple(false))
        );
        assert_eq!(
            value_for(Intent::RandomTheme, "sí"),
            Some(Change::RandomTheme(true))
        );
        assert_eq!(
            value_for(Intent::RandomTheme, "off"),
            Some(Change::RandomTheme(false))
        );
    }

    #[test]
    fn out_of_range_values_are_reported_for_clamping() {
        let slots = extract("speed 5000");
        assert!(clamped(Intent::Speed, &slots));
        let slots = extract("speed 500");
        assert!(!clamped(Intent::Speed, &slots));
        let slots = extract("limit -3");
        assert!(clamped(Intent::Limit, &slots));
        let slots = extract("delay 2 s");
        assert!(!clamped(Intent::Delay, &slots));
        let slots = extract("time limit 90000 s");
        assert!(clamped(Intent::Duration, &slots));
        let slots = extract("interface scale 200%");
        assert!(clamped(Intent::InterfaceScale, &slots));
    }

    #[test]
    fn falls_back_to_suggestions_for_unrelated_text() {
        let (_, intent) = parsed("what is the weather");
        assert_eq!(intent, None);
    }
}
