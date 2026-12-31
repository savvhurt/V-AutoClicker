//! Ultra-light, fully local assistant for the experimental chat.
//!
//! A tiny gated recurrent network is trained at runtime from labels and
//! sentence templates that ship with the app. It classifies each clause into a
//! small intent set; a rule-based slot extractor fills in values such as
//! numbers, themes or keys. A short dialogue context resolves follow-ups and
//! lets one message change several settings at once. Nothing leaves the
//! process and nothing is written to disk.

mod data;
mod intent;
mod model;
mod reply;

pub use intent::{Change, Intent, QueryKind, Slots, confirmation};
pub use reply::{
    DiagnosticItem, DiagnosticKind, DiagnosticLevel, SettingsDetails, answer_clicks,
    answer_diagnostics, answer_explain, answer_profile, answer_settings, answer_speed,
    answer_status, profile_missing, start, starting, stopping,
};

use crate::i18n::Lang;

fn pick(
    lang: Lang,
    en: &'static str,
    ru: &'static str,
    de: &'static str,
    fr: &'static str,
    es: &'static str,
    pt: &'static str,
) -> &'static str {
    match lang {
        Lang::En => en,
        Lang::Ru => ru,
        Lang::De => de,
        Lang::Fr => fr,
        Lang::Es => es,
        Lang::Pt => pt,
    }
}

fn format_number(value: f64) -> String {
    if (value - value.round()).abs() < f64::EPSILON {
        format!("{}", value.round() as i64)
    } else {
        format!("{value}")
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Apply(Change),
    ApplyMany(Vec<Change>),
    /// A change that needs an explicit confirmation before it is applied.
    Plan {
        changes: Vec<Change>,
    },
    /// Restore the settings snapshot kept by the GUI.
    Undo,
    /// Dismiss a pending question or plan.
    Cancel,
    Start,
    Stop,
    Pause,
    Resume,
    /// A read-only question; the GUI fills in the reply from its own state.
    Answer(QueryKind),
    Help,
    Unknown {
        suggestions: Vec<Intent>,
    },
    Ask {
        intent: Intent,
    },
    None,
}

#[derive(Clone, Debug)]
pub struct Response {
    pub intent: Intent,
    pub confidence: f32,
    pub reply: String,
    pub action: Action,
}

/// Short-lived dialogue state. It never touches disk and is reset when the
/// chat is cleared or the window closes.
#[derive(Default)]
pub struct Context {
    pending: Option<Intent>,
    last: Option<Change>,
    last_intent: Option<Intent>,
}

impl Context {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.pending = None;
        self.last = None;
        self.last_intent = None;
    }

    /// Records a change after the GUI confirms and applies a plan.
    pub fn remember(&mut self, changes: &[Change]) {
        self.pending = None;
        if let Some(change) = changes.last() {
            self.last_intent = Some(context_intent(change));
            self.last = Some(change.clone());
        }
    }
}

/// A bare value after “faster” or “slower” edits the speed, so those changes
/// remember the numeric speed intent even though they are relative commands.
fn context_intent(change: &Change) -> Intent {
    match change {
        Change::Faster | Change::Slower => Intent::Speed,
        _ => change.kind(),
    }
}

/// Stores or clears the dialogue context according to the final action. Must
/// run after [`maybe_plan`] so a planned change never updates `last` early.
fn remember_response(context: &mut Context, response: &Response) {
    match &response.action {
        Action::Apply(change) => {
            context.pending = None;
            context.last_intent = Some(context_intent(change));
            context.last = Some(change.clone());
        }
        Action::ApplyMany(changes) => {
            context.pending = None;
            if let Some(change) = changes.last() {
                context.last_intent = Some(context_intent(change));
                context.last = Some(change.clone());
            }
        }
        Action::Ask { intent } => context.pending = Some(*intent),
        Action::Plan { .. }
        | Action::Undo
        | Action::Cancel
        | Action::None
        | Action::Unknown { .. }
        | Action::Help
        | Action::Answer(_)
        | Action::Start
        | Action::Stop
        | Action::Pause
        | Action::Resume => {
            context.pending = None;
        }
    }
}

fn finish(response: Response, context: &mut Context) -> Response {
    remember_response(context, &response);
    response
}

fn bare_response(lang: Lang) -> Response {
    Response {
        intent: Intent::Unknown,
        confidence: 1.0,
        reply: reply::bare(lang),
        action: Action::None,
    }
}

pub struct ChatBot {
    net: model::Net,
}

impl ChatBot {
    /// Trains from the built-in dataset. Called on the first chat open.
    pub fn train() -> Self {
        Self::from_samples(&data::dataset(), 10)
    }

    fn from_samples(samples: &[data::Sample], epochs: usize) -> Self {
        let trained = model::train(samples, epochs, 0x005e_ed0f_a11c_e123);
        Self { net: trained.net }
    }

    pub fn predict(&self, text: &str) -> (Intent, f32) {
        self.net.predict(text)
    }

    pub fn ranked(&self, text: &str, count: usize) -> Vec<(Intent, f32)> {
        self.net.ranked(text, count)
    }

    /// Stateless entry point, kept for tests and one-off callers.
    pub fn respond(&self, text: &str, lang: Lang) -> Response {
        let mut context = Context::new();
        self.respond_with(text, lang, &mut context)
    }

    /// Dialogue-aware entry point. The context holds the pending question and
    /// the last applied change, so “12”, “right” or “again” work on their own.
    pub fn respond_with(&self, text: &str, lang: Lang, context: &mut Context) -> Response {
        let raw = text.trim();
        if raw.is_empty() {
            return bare_response(lang);
        }

        let normalized = intent::normalize_input(raw);
        let trimmed = normalized.trim();
        if trimmed.is_empty() {
            return unknown_response(lang, self, "", 0.0);
        }

        if intent::is_undo(trimmed) {
            // The previous question or pending value is stale after an undo.
            context.clear();
            return Response {
                intent: Intent::Unknown,
                confidence: 1.0,
                reply: String::new(),
                action: Action::Undo,
            };
        }

        if intent::is_cancel(trimmed) {
            context.pending = None;
            context.last_intent = None;
            return Response {
                intent: Intent::Unknown,
                confidence: 1.0,
                reply: reply::cancelled(lang),
                action: Action::Cancel,
            };
        }

        if intent::is_repeat(trimmed) {
            if let Some(change) = context.last.clone() {
                // Repeating a risky change still needs a fresh confirmation.
                return apply_gated(change, lang, context);
            }
        }

        if let Some(pending) = context.pending {
            if let Some(change) = intent::value_for(pending, trimmed) {
                // Answering a pending question goes through the same
                // confirmation gate as naming the change directly.
                return apply_gated(change, lang, context);
            }
        }

        if intent::is_bare_value(trimmed) {
            if let Some(last) = context
                .last_intent
                .filter(|intent| intent::is_numeric(*intent))
            {
                if let Some(change) = intent::value_for(last, trimmed) {
                    return apply_gated(change, lang, context);
                }
            }
            context.pending = None;
            return bare_response(lang);
        }

        let segments = split_commands(trimmed);
        let response = if segments.len() > 1 {
            self.respond_segments(&segments, lang)
        } else {
            self.resolve(trimmed, lang)
        };
        let response = maybe_plan(response, lang);

        // A single recommendation such as “start” after a question no longer
        // needs to keep the old pending question alive.
        if response.intent == Intent::Unknown && matches!(response.action, Action::Unknown { .. }) {
            let mut response = response;
            response.confidence = response.confidence.min(0.9);
            return finish(response, context);
        }
        finish(response, context)
    }

    fn resolve(&self, text: &str, lang: Lang) -> Response {
        let slots = intent::extract(text);
        let ranked = self.ranked(text, 2);
        let (predicted, predicted_confidence) =
            ranked.first().copied().unwrap_or((Intent::Unknown, 0.0));
        let margin = predicted_confidence - ranked.get(1).map(|(_, other)| *other).unwrap_or(0.0);
        let ruled = intent::rule_intent(text, &slots);
        let (intent, confidence, forced) = match ruled {
            Some(intent) => (intent, predicted_confidence.max(0.5), true),
            None => (predicted, predicted_confidence, false),
        };

        if !forced && predicted == Intent::Unknown {
            return unknown_response(lang, self, text, confidence);
        }
        // A model prediction only counts when the phrase contains at least one
        // known control word. Without this guard a single unknown word can be
        // mapped to a high-confidence action such as “faster”.
        if !forced && !intent::has_control_hint(text) {
            return unknown_response(lang, self, text, confidence);
        }
        if !forced && (confidence < 0.38 || margin < 0.08) {
            return clarify_response(lang, self, text, confidence);
        }

        match intent {
            Intent::Start => Response {
                intent,
                confidence,
                reply: reply::start(lang),
                action: Action::Start,
            },
            Intent::Stop => Response {
                intent,
                confidence,
                reply: reply::stopping(lang),
                action: Action::Stop,
            },
            Intent::Pause => Response {
                intent,
                confidence,
                reply: reply::paused(lang),
                action: Action::Pause,
            },
            Intent::Resume => Response {
                intent,
                confidence,
                reply: reply::resumed(lang),
                action: Action::Resume,
            },
            Intent::Help => Response {
                intent,
                confidence,
                reply: reply::help(lang),
                action: Action::Help,
            },
            Intent::Query => Response {
                intent,
                confidence,
                reply: String::new(),
                action: Action::Answer(intent::query_kind(text).unwrap_or(QueryKind::Settings)),
            },
            Intent::Unknown => unknown_response(lang, self, text, confidence),
            _ => match intent::change_for(intent, &slots) {
                Ok(change) => {
                    let mut reply = reply::applied(lang, &change);
                    if intent::clamped(intent, &slots) {
                        reply.push(' ');
                        reply.push_str(reply::clamped(lang));
                    }
                    Response {
                        intent,
                        confidence,
                        reply,
                        action: Action::Apply(change),
                    }
                }
                Err(needed) => Response {
                    intent: needed,
                    confidence,
                    reply: reply::ask(lang, needed),
                    action: Action::Ask { intent: needed },
                },
            },
        }
    }

    /// Resolves every clause, then either applies the whole set or explains
    /// what is missing. Nothing is applied when one clause is ambiguous.
    fn respond_segments(&self, segments: &[String], lang: Lang) -> Response {
        let responses: Vec<Response> = segments
            .iter()
            .map(|segment| self.resolve(segment, lang))
            .collect();

        if let Some(ask) = responses
            .iter()
            .find(|response| matches!(response.action, Action::Ask { .. }))
        {
            return ask.clone();
        }

        if let Some(unknown) = responses
            .iter()
            .find(|response| matches!(response.action, Action::Unknown { .. }))
        {
            return unknown.clone();
        }

        let mut changes: Vec<Change> = Vec::new();
        for response in &responses {
            if let Action::Apply(change) = &response.action {
                changes.retain(|existing| existing.kind() != change.kind());
                changes.push(change.clone());
            }
        }

        if changes.len() > 1 {
            let intent = changes[0].kind();
            return Response {
                intent,
                confidence: 1.0,
                reply: reply::applied_many(lang, &changes),
                action: Action::ApplyMany(changes),
            };
        }

        if responses.iter().any(|response| {
            matches!(
                response.action,
                Action::Start | Action::Stop | Action::Pause | Action::Resume | Action::Help
            )
        }) && !changes.is_empty()
        {
            return Response {
                intent: changes[0].kind(),
                confidence: 1.0,
                reply: reply::mixed_start(lang),
                action: Action::None,
            };
        }

        if let Some(change) = changes.pop() {
            return applied_response(change, lang);
        }

        responses
            .into_iter()
            .find(|response| !matches!(response.action, Action::Unknown { .. }))
            .unwrap_or_else(|| unknown_response(lang, self, "", 0.0))
    }
}

/// Applies a change through the confirmation gate and updates the dialogue
/// context according to the final action.
fn apply_gated(change: Change, lang: Lang, context: &mut Context) -> Response {
    finish(maybe_plan(applied_response(change, lang), lang), context)
}

fn applied_response(change: Change, lang: Lang) -> Response {
    Response {
        intent: change.kind(),
        confidence: 1.0,
        reply: reply::applied(lang, &change),
        action: Action::Apply(change),
    }
}

/// Wraps risky or low-confidence changes into a plan that the GUI shows with
/// Apply and Cancel buttons. Ordinary settings still apply immediately.
fn maybe_plan(mut response: Response, lang: Lang) -> Response {
    let changes = match &response.action {
        Action::Apply(change) => vec![change.clone()],
        Action::ApplyMany(changes) => changes.clone(),
        _ => return response,
    };
    if !needs_confirmation(&changes, response.confidence) {
        return response;
    }
    response.reply = reply::plan(lang, &changes);
    response.action = Action::Plan { changes };
    response
}

fn needs_confirmation(changes: &[Change], confidence: f32) -> bool {
    confidence < 0.45
        || changes.iter().any(|change| {
            matches!(
                change,
                Change::Hotkey(_)
                    | Change::Language(_)
                    | Change::Profile(_)
                    | Change::Simple(_)
                    | Change::ClearHistory
                    | Change::RandomTheme(_)
            )
        })
}

/// Splits a message into independent clauses. Commas only split when the next
/// clause starts with a word, so “960, 540” and “12,5” stay intact. Connectors
/// only split when both sides name a control, so “point 100 and 200” stays one
/// command.
fn split_commands(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    for chunk in text.split(';') {
        chunks.extend(split_commas(chunk));
    }
    let mut segments = Vec::new();
    for chunk in chunks {
        segments.extend(split_connectors(&chunk));
    }
    segments
        .into_iter()
        .map(|segment| segment.trim().to_string())
        .filter(|segment| !segment.is_empty())
        .collect()
}

fn split_commas(text: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (index, ch) in text.char_indices() {
        if ch != ',' {
            continue;
        }
        let rest = &text[index + ch.len_utf8()..];
        let next = rest.trim_start().chars().next();
        if next.is_some_and(char::is_alphabetic) {
            parts.push(text[start..index].to_string());
            start = index + ch.len_utf8();
        }
    }
    parts.push(text[start..].to_string());
    parts
}

const CONNECTORS: &[&str] = &[
    " and ",
    " then ",
    " und ",
    " и ",
    " et ",
    " y ",
    " e ",
    " puis ",
    " dann ",
    " luego ",
    " depois ",
    " затем ",
];

fn split_connectors(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    // Lowercasing can change byte lengths for a few rare characters. If that
    // happened, keep the message whole rather than slicing at a stale index.
    if lower.len() != text.len() {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut start = 0;
    let mut search = 0;
    loop {
        let mut found = None;
        for connector in CONNECTORS {
            if search >= lower.len() {
                break;
            }
            if let Some(position) = lower[search..].find(connector) {
                let index = search + position;
                let after = index + connector.len();
                let left = &text[start..index];
                let right = &text[after..];
                if intent::has_control_hint(left)
                    && (intent::has_control_hint(right) || !intent::is_bare_value(right))
                {
                    found = Some((index, after));
                    break;
                }
            }
        }
        match found {
            Some((index, after)) => {
                parts.push(text[start..index].to_string());
                start = after;
                search = after;
            }
            None => break,
        }
    }
    parts.push(text[start..].to_string());
    parts
}

fn ranked_suggestions(bot: &ChatBot, text: &str) -> Vec<Intent> {
    bot.ranked(text, 4)
        .into_iter()
        .map(|(intent, _)| intent)
        .filter(|intent| !matches!(intent, Intent::Unknown | Intent::Help | Intent::Query))
        .take(3)
        .collect()
}

fn unknown_response(lang: Lang, bot: &ChatBot, text: &str, confidence: f32) -> Response {
    let suggestions = ranked_suggestions(bot, text);
    Response {
        intent: Intent::Unknown,
        confidence,
        reply: reply::unknown(lang),
        action: Action::Unknown { suggestions },
    }
}

fn clarify_response(lang: Lang, bot: &ChatBot, text: &str, confidence: f32) -> Response {
    let suggestions = ranked_suggestions(bot, text);
    Response {
        intent: Intent::Unknown,
        confidence,
        reply: reply::clarify(lang, &suggestions),
        action: Action::Unknown { suggestions },
    }
}

pub fn welcome(lang: Lang) -> String {
    reply::welcome(lang)
}

/// Example commands offered as clickable chips in an empty conversation.
pub fn quick_commands(lang: Lang) -> [&'static str; 4] {
    reply::quick_commands(lang)
}

pub fn help(lang: Lang) -> String {
    reply::help(lang)
}

pub fn not_running(lang: Lang) -> String {
    reply::not_running(lang)
}

pub fn paused(lang: Lang) -> String {
    reply::paused(lang)
}

pub fn resumed(lang: Lang) -> String {
    reply::resumed(lang)
}

pub fn not_paused(lang: Lang) -> String {
    reply::not_paused(lang)
}

pub fn applied_many(lang: Lang, changes: &[Change]) -> String {
    reply::applied_many(lang, changes)
}

pub fn applied(lang: Lang, change: &Change) -> String {
    reply::applied(lang, change)
}

pub fn cancelled(lang: Lang) -> String {
    reply::cancelled(lang)
}

pub fn undo_done(lang: Lang) -> String {
    reply::undo_done(lang)
}

pub fn nothing_to_undo(lang: Lang) -> String {
    reply::nothing_to_undo(lang)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chat::data;
    use std::sync::OnceLock;

    fn trained() -> &'static ChatBot {
        static BOT: OnceLock<ChatBot> = OnceLock::new();
        BOT.get_or_init(ChatBot::train)
    }

    #[test]
    fn held_out_accuracy_is_at_least_95_percent() {
        let mut samples = data::dataset();
        let mut rng = model::Rng::new(0x00a1_1ce5_1234_5678);
        rng.shuffle(&mut samples);
        let split = samples.len() * 85 / 100;
        let (training, held_out) = samples.split_at(split);
        let bot = ChatBot::from_samples(training, 10);
        let correct = held_out
            .iter()
            .filter(|sample| bot.predict(&sample.text).0 == sample.intent)
            .count();
        let accuracy = correct as f32 / held_out.len() as f32;
        assert!(
            accuracy >= 0.95,
            "held-out accuracy was {:.3} ({} of {})",
            accuracy,
            correct,
            held_out.len()
        );
    }

    #[test]
    fn settings_requests_produce_actions() {
        let bot = trained();
        let response = bot.respond("speed 12 cps", Lang::En);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Cps(value)) if (value - 12.0).abs() < f64::EPSILON
        ));

        let response = bot.respond("тема океан", Lang::Ru);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Theme(ref theme)) if theme == "ocean"
        ));

        let response = bot.respond("hotkey ctrl+alt+c", Lang::En);
        assert!(matches!(
            response.action,
            Action::Plan { ref changes }
                if changes == &[Change::Hotkey("ctrl+alt+c".to_string())]
        ));
    }

    #[test]
    fn risky_changes_are_planned_for_confirmation() {
        let bot = trained();
        for text in [
            "hotkey ctrl+alt+c",
            "language german",
            "simple mode",
            "random theme on startup",
        ] {
            let response = bot.respond(text, Lang::En);
            assert!(
                matches!(response.action, Action::Plan { .. }),
                "{text} produced {:?}",
                response.action
            );
            assert!(response.reply.contains(':'), "{text}: {}", response.reply);
        }

        // An ordinary numeric setting still applies without a prompt.
        let response = bot.respond("speed 12 cps", Lang::En);
        assert!(matches!(response.action, Action::Apply(Change::Cps(_))));
    }

    #[test]
    fn fillers_and_small_typos_do_not_block_commands() {
        let bot = trained();
        let cases = [
            (Lang::En, "uh speed 12 cps", 12.0),
            (Lang::En, "um, speeed 18 cps", 18.0),
            (Lang::Ru, "эээ скорость 20 cps", 20.0),
            (Lang::De, "äh geschwindigkeit 14 cps", 14.0),
        ];
        for (lang, text, expected) in cases {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Cps(value)) if (value - expected).abs() < f64::EPSILON
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }

        let response = bot.respond("themee ocean", Lang::En);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Theme(ref theme)) if theme == "ocean"
        ));
    }

    #[test]
    fn undo_is_explicit_and_cancel_dismisses_a_plan() {
        let bot = trained();
        assert!(matches!(bot.respond("undo", Lang::En).action, Action::Undo));
        assert!(matches!(
            bot.respond("отмени последнее", Lang::Ru).action,
            Action::Undo
        ));

        let mut context = Context::new();
        let response = bot.respond_with("hotkey ctrl+alt+c", Lang::En, &mut context);
        assert!(matches!(response.action, Action::Plan { .. }));
        let response = bot.respond_with("cancel", Lang::En, &mut context);
        assert!(matches!(response.action, Action::Cancel));

        // Undo also drops a pending dialogue so a following bare number cannot
        // apply a value from before the undo.
        let response = bot.respond_with("speed", Lang::En, &mut context);
        assert!(matches!(response.action, Action::Ask { .. }));
        assert!(context.pending.is_some());
        let response = bot.respond_with("undo", Lang::En, &mut context);
        assert!(matches!(response.action, Action::Undo));
        assert!(context.pending.is_none());
    }

    #[test]
    fn unrelated_text_never_changes_a_setting() {
        let bot = trained();
        for text in [
            "what is the weather",
            "tell me a joke",
            "какая погода",
            "wie ist das wetter",
        ] {
            let response = bot.respond(text, Lang::En);
            assert!(
                !matches!(response.action, Action::Apply(_)),
                "{text} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn start_pause_resume_and_stop_are_explicit_actions() {
        let bot = trained();
        assert!(matches!(
            bot.respond("start clicking", Lang::En).action,
            Action::Start
        ));
        assert!(matches!(
            bot.respond("останови клики", Lang::Ru).action,
            Action::Stop
        ));
        assert!(matches!(
            bot.respond("pause clicking", Lang::En).action,
            Action::Pause
        ));
        assert!(matches!(
            bot.respond("продолжи клики", Lang::Ru).action,
            Action::Resume
        ));
        assert!(matches!(
            bot.respond("помощь", Lang::Ru).action,
            Action::Help
        ));
    }

    #[test]
    fn assistant_switches_between_simple_and_unified_layouts() {
        let bot = trained();
        let simple = [
            (Lang::En, "simple mode"),
            (Lang::Ru, "простой режим"),
            (Lang::De, "einfacher modus"),
            (Lang::Fr, "mode simple"),
            (Lang::Es, "modo simple"),
            (Lang::Pt, "modo simples"),
        ];
        for (lang, text) in simple {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Plan { ref changes } if changes == &[Change::Simple(true)]
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
        let unified = [
            (Lang::En, "full layout"),
            (Lang::Ru, "полный интерфейс"),
            (Lang::Ru, "полный режим"),
            (Lang::De, "vollständige oberfläche"),
            (Lang::Fr, "mode complet"),
            (Lang::Es, "modo completo"),
            (Lang::Pt, "modo completo"),
        ];
        for (lang, text) in unified {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Plan { ref changes } if changes == &[Change::Simple(false)]
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn assistant_clears_session_history_in_all_languages() {
        let bot = trained();
        let cases = [
            (Lang::En, "clear session history"),
            (Lang::Ru, "очисти историю сессий"),
            (Lang::De, "sitzungsverlauf löschen"),
            (Lang::Fr, "effacer l'historique des sessions"),
            (Lang::Es, "borrar el historial de sesiones"),
            (Lang::Pt, "limpar o histórico de sessões"),
        ];
        for (lang, text) in cases {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Plan { ref changes } if changes == &[Change::ClearHistory]
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
            assert_eq!(response.intent, Intent::ClearHistory);
            assert!(
                !response.reply.is_empty() && response.reply.contains(':'),
                "{lang:?} {text:?} reply {:?}",
                response.reply
            );
        }
    }

    #[test]
    fn assistant_mentions_clear_history_in_every_language() {
        for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
            let text = help(lang);
            let word = Intent::ClearHistory.label(lang);
            assert!(
                text.to_lowercase().contains(&word.to_lowercase()),
                "{lang:?} help missing {word:?}: {text}"
            );
        }
    }

    #[test]
    fn assistant_sets_duration_and_interface_scale_in_all_languages() {
        let bot = trained();
        let durations = [
            (Lang::En, "time limit 90 s", 90),
            (Lang::Ru, "лимит времени 90 секунд", 90),
            (Lang::De, "zeitlimit 90 s", 90),
            (Lang::Fr, "limite de temps 90 secondes", 90),
            (Lang::Es, "límite de tiempo 90 s", 90),
            (Lang::Pt, "limite de tempo 90 s", 90),
        ];
        for (lang, text, expected) in durations {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::DurationSecs(value)) if value == expected
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
        let scales = [
            (Lang::En, "interface scale 125%", 1.25),
            (Lang::Ru, "масштаб интерфейса 125%", 1.25),
            (Lang::De, "oberflächenskalierung 125%", 1.25),
            (Lang::Fr, "échelle de l'interface 125%", 1.25),
            (Lang::Es, "escala de la interfaz 125%", 1.25),
            (Lang::Pt, "escala da interface 125%", 1.25),
        ];
        for (lang, text, expected) in scales {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::InterfaceScale(value))
                        if (value - expected).abs() < 1e-6
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn missing_values_ask_instead_of_guessing() {
        let bot = trained();
        let response = bot.respond("speed", Lang::En);
        assert!(matches!(response.action, Action::Ask { .. }));
        assert!(response.reply.contains("12 cps"));
    }

    #[test]
    fn pending_value_and_context_follow_ups() {
        let bot = trained();
        let mut context = Context::new();

        let response = bot.respond_with("speed", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Ask {
                intent: Intent::Speed
            }
        ));

        let response = bot.respond_with("12 cps", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Cps(value)) if (value - 12.0).abs() < f64::EPSILON
        ));

        // A bare value now edits the last setting.
        let response = bot.respond_with("30", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Cps(value)) if (value - 30.0).abs() < f64::EPSILON
        ));

        // “Again” repeats it.
        let response = bot.respond_with("again", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Cps(value)) if (value - 30.0).abs() < f64::EPSILON
        ));
    }

    #[test]
    fn pending_answers_fill_buttons_and_themes() {
        let bot = trained();
        let mut context = Context::new();
        let _ = bot.respond_with("button", Lang::En, &mut context);
        let response = bot.respond_with("right", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Button(crate::state::Button::Right))
        ));

        let _ = bot.respond_with("theme", Lang::En, &mut context);
        let response = bot.respond_with("ocean", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Theme(ref theme)) if theme == "ocean"
        ));
    }

    #[test]
    fn one_message_can_change_several_settings() {
        let bot = trained();
        let response = bot.respond("speed 20 and theme ocean", Lang::En);
        let Action::ApplyMany(changes) = &response.action else {
            panic!("expected several changes, got {:?}", response.action);
        };
        assert!(changes.contains(&Change::Cps(20.0)));
        assert!(changes.contains(&Change::Theme("ocean".into())));
        assert!(response.reply.contains("20 CPS"));
        assert!(response.reply.contains("Ocean"));
    }

    #[test]
    fn composite_messages_are_transactional() {
        let bot = trained();
        let response = bot.respond("speed 20 and nonsense", Lang::En);
        assert!(
            !matches!(response.action, Action::Apply(_) | Action::ApplyMany(_)),
            "an ambiguous clause must not apply anything: {:?}",
            response.action
        );

        let response = bot.respond("speed 20 and stop clicking", Lang::En);
        assert!(
            !matches!(
                response.action,
                Action::Apply(_) | Action::ApplyMany(_) | Action::Stop
            ),
            "settings and stop must not be mixed: {:?}",
            response.action
        );
    }

    #[test]
    fn paraphrases_work_in_all_six_languages() {
        let bot = trained();
        let speeds = [
            (Lang::En, "could you set the speed to 12 cps?", 12.0),
            (Lang::Ru, "можешь установить скорость 15 cps", 15.0),
            (
                Lang::De,
                "kannst du die geschwindigkeit auf 10 cps stellen",
                10.0,
            ),
            (Lang::Fr, "peux-tu régler la vitesse à 8 cps", 8.0),
            (Lang::Es, "puedes ajustar la velocidad a 6 cps", 6.0),
            (Lang::Pt, "você pode definir a velocidade para 4 cps", 4.0),
        ];
        for (lang, text, expected) in speeds {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Cps(value)) if (value - expected).abs() < f64::EPSILON
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }

        let themes = [
            (Lang::En, "please switch to the ocean theme"),
            (Lang::Ru, "переключи на тему океан"),
            (Lang::De, "wechsle zum thema ozean"),
            (Lang::Fr, "passe au thème océan"),
            (Lang::Es, "cambia al tema océano"),
            (Lang::Pt, "mude para o tema oceano"),
        ];
        for (lang, text) in themes {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Theme(ref theme)) if theme == "ocean"
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn compound_commands_work_in_all_six_languages() {
        let bot = trained();
        let cases = [
            (Lang::En, "speed 20 and theme ocean"),
            (Lang::Ru, "скорость 20 и тема океан"),
            (Lang::De, "geschwindigkeit 20 und thema ozean"),
            (Lang::Fr, "vitesse 20 et thème océan"),
            (Lang::Es, "velocidad 20 y tema océano"),
            (Lang::Pt, "velocidade 20 e tema oceano"),
        ];
        for (lang, text) in cases {
            let response = bot.respond(text, lang);
            let Action::ApplyMany(changes) = &response.action else {
                panic!("{lang:?} {text:?} produced {:?}", response.action);
            };
            assert!(changes.contains(&Change::Cps(20.0)), "{lang:?} {text:?}");
            assert!(
                changes.contains(&Change::Theme("ocean".into())),
                "{lang:?} {text:?}"
            );
        }
    }

    #[test]
    fn dialogue_follow_ups_work_in_all_six_languages() {
        let bot = trained();
        let prompts = [
            (Lang::En, "speed"),
            (Lang::Ru, "скорость"),
            (Lang::De, "geschwindigkeit"),
            (Lang::Fr, "vitesse"),
            (Lang::Es, "velocidad"),
            (Lang::Pt, "velocidade"),
        ];
        for (lang, prompt) in prompts {
            let mut context = Context::new();
            let response = bot.respond_with(prompt, lang, &mut context);
            assert!(
                matches!(
                    response.action,
                    Action::Ask {
                        intent: Intent::Speed
                    }
                ),
                "{lang:?} {prompt:?} produced {:?}",
                response.action
            );

            let response = bot.respond_with("25", lang, &mut context);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Cps(value)) if (value - 25.0).abs() < f64::EPSILON
                ),
                "{lang:?} bare 25 produced {:?}",
                response.action
            );

            // A number on its own edits the setting used last.
            let response = bot.respond_with("40", lang, &mut context);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Cps(value)) if (value - 40.0).abs() < f64::EPSILON
                ),
                "{lang:?} bare 40 produced {:?}",
                response.action
            );

            let response = bot.respond_with("cancel", lang, &mut context);
            assert!(matches!(response.action, Action::Cancel));
            let response = bot.respond_with("50", lang, &mut context);
            assert!(
                !matches!(response.action, Action::Apply(Change::Cps(_))),
                "{lang:?} applied after cancel: {:?}",
                response.action
            );
        }
    }

    #[test]
    fn prompts_ask_for_missing_details() {
        let bot = trained();
        for (lang, prompt) in [
            (Lang::En, "theme"),
            (Lang::Ru, "тема"),
            (Lang::De, "thema"),
            (Lang::Fr, "thème"),
            (Lang::Es, "tema"),
            (Lang::Pt, "tema"),
        ] {
            let response = bot.respond(prompt, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Ask {
                        intent: Intent::Theme
                    }
                ),
                "{lang:?} {prompt:?} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn bare_values_without_context_do_not_change_settings() {
        let bot = trained();
        for text in ["12", "12 cps", "50%"] {
            let response = bot.respond(text, Lang::En);
            assert!(
                !matches!(response.action, Action::Apply(_) | Action::ApplyMany(_)),
                "{text} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn fractional_speeds_keep_the_low_range() {
        let bot = trained();
        for (lang, text, expected) in [
            (Lang::En, "speed 0.2 cps", 0.2),
            (Lang::En, "speed 0,5 cps", 0.5),
            (Lang::Ru, "скорость 0,4", 0.4),
            (Lang::De, "geschwindigkeit 0,3", 0.3),
            (Lang::Fr, "vitesse 0,6", 0.6),
            (Lang::Es, "velocidad 0,8", 0.8),
            (Lang::Pt, "velocidade 0,25", 0.25),
        ] {
            let response = bot.respond(text, lang);
            assert!(
                matches!(
                    response.action,
                    Action::Apply(Change::Cps(value)) if (value - expected).abs() < 1e-9
                ),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
    }

    #[test]
    fn pending_answers_and_repeats_keep_the_confirmation_gate() {
        let bot = trained();
        let mut context = Context::new();
        let response = bot.respond_with("language", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Ask {
                intent: Intent::Language
            }
        ));
        let response = bot.respond_with("german", Lang::En, &mut context);
        assert!(
            matches!(response.action, Action::Plan { ref changes } if changes == &[Change::Language("de".into())]),
            "answering a pending language must ask first: {:?}",
            response.action
        );
        assert!(context.last.is_none());

        // Confirming the plan stores the change; repeating it asks again.
        context.remember(&[Change::Hotkey("ctrl+alt+c".into())]);
        let response = bot.respond_with("again", Lang::En, &mut context);
        assert!(
            matches!(response.action, Action::Plan { ref changes } if changes == &[Change::Hotkey("ctrl+alt+c".into())]),
            "repeating a risky change must ask first: {:?}",
            response.action
        );
    }

    #[test]
    fn relative_changes_keep_numeric_context_and_clamping_is_explained() {
        let bot = trained();
        let mut context = Context::new();
        let response = bot.respond_with("faster", Lang::En, &mut context);
        assert!(matches!(response.action, Action::Apply(Change::Faster)));
        let response = bot.respond_with("30", Lang::En, &mut context);
        assert!(
            matches!(response.action, Action::Apply(Change::Cps(value)) if (value - 30.0).abs() < f64::EPSILON),
            "a bare value after faster must edit speed: {:?}",
            response.action
        );

        let response = bot.respond_with("speed 5000", Lang::En, &mut context);
        assert!(matches!(
            response.action,
            Action::Apply(Change::Cps(value)) if (value - 1000.0).abs() < f64::EPSILON
        ));
        assert!(
            response.reply.contains("allowed range"),
            "clamping should be mentioned: {}",
            response.reply
        );
        let response = bot.respond("скорость 5000", Lang::Ru);
        assert!(
            response.reply.contains("диапазона"),
            "localized clamping note missing: {}",
            response.reply
        );
    }

    #[test]
    fn polite_long_phrases_keep_the_command() {
        let bot = trained();
        let response = bot.respond(
            "Please could you set the speed to 25 clicks per second for me",
            Lang::En,
        );
        assert!(
            matches!(
                response.action,
                Action::Apply(Change::Cps(value)) if (value - 25.0).abs() < f64::EPSILON
            ),
            "long polite phrase failed: {:?}",
            response.action
        );
        let response = bot.respond("Ich möchte bitte das Thema auf Ozean umstellen", Lang::De);
        assert!(
            matches!(response.action, Action::Apply(Change::Theme(_))),
            "long German phrase failed: {:?}",
            response.action
        );
    }

    #[test]
    fn quick_commands_are_understood_in_every_language() {
        let bot = trained();
        for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
            for command in quick_commands(lang) {
                let response = bot.respond(command, lang);
                assert!(
                    !matches!(response.action, Action::Unknown { .. } | Action::None),
                    "{lang:?} {command:?} produced {:?}",
                    response.action
                );
            }
        }
    }

    #[test]
    fn confirmations_are_short_and_explicit() {
        for text in [
            "yes",
            "ok",
            "apply",
            "go ahead",
            "да",
            "применить",
            "ja",
            "anwenden",
            "oui",
            "confirmer",
            "sí",
            "aplicar",
            "sim",
            "confirmar",
        ] {
            assert_eq!(confirmation(text), Some(true), "{text:?}");
        }
        for text in [
            "no",
            "cancel",
            "abort",
            "нет",
            "отмена",
            "nein",
            "abbrechen",
            "non",
            "annuler",
            "não",
            "cancelar",
        ] {
            assert_eq!(confirmation(text), Some(false), "{text:?}");
        }

        assert_eq!(confirmation(""), None);
        assert_eq!(confirmation("speed"), None);
        assert_eq!(confirmation("yes but make it faster too"), None);
        assert_eq!(
            confirmation("this is a much longer sentence that is not a confirmation"),
            None
        );
    }

    #[test]
    fn read_only_questions_return_answers() {
        let bot = trained();
        for (lang, text, kind) in [
            (Lang::En, "what is the current speed", QueryKind::Speed),
            (Lang::En, "show my settings", QueryKind::Settings),
            (Lang::En, "is it running", QueryKind::Status),
            (Lang::En, "how many clicks have you made", QueryKind::Clicks),
            (Lang::Ru, "какой профиль активен", QueryKind::Profile),
            (Lang::Ru, "работает ли кликание", QueryKind::Status),
            (Lang::De, "läuft das klicken", QueryKind::Status),
            (
                Lang::Fr,
                "combien de clics ont été faits",
                QueryKind::Clicks,
            ),
            (Lang::Es, "muestra mis ajustes", QueryKind::Settings),
            (Lang::Pt, "qual é a velocidade atual", QueryKind::Speed),
        ] {
            let response = bot.respond(text, lang);
            assert!(
                matches!(response.action, Action::Answer(answer) if answer == kind),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
            assert!(!response.reply.contains("Apply"), "{text:?}");
        }

        // A bare setting word is still a change request, not a question.
        assert!(matches!(
            bot.respond("speed 12", Lang::En).action,
            Action::Apply(Change::Cps(_))
        ));
    }

    #[test]
    fn answers_cover_all_six_languages() {
        for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
            assert!(answer_speed(lang, 12.5).contains("12.5"), "{lang:?}");
            assert!(!answer_clicks(lang, 0, 0).is_empty(), "{lang:?}");
            assert!(!answer_clicks(lang, 5, 10).is_empty(), "{lang:?}");
            assert!(
                !answer_status(lang, true, false, false, 12.5, 7).is_empty(),
                "{lang:?}"
            );
            assert!(
                !answer_status(lang, false, false, false, 12.5, 7).is_empty(),
                "{lang:?}"
            );
            assert!(
                !answer_status(lang, false, true, false, 12.5, 7).is_empty(),
                "{lang:?}"
            );
            assert!(
                !answer_status(lang, false, false, true, 12.5, 7).is_empty(),
                "{lang:?}"
            );
            assert!(!answer_profile(lang, "Gaming").is_empty(), "{lang:?}");
            let details = SettingsDetails {
                cps: 12.5,
                hold_ms: 7.0,
                jitter_pct: 10.0,
                delay_ms: 250.0,
                limit: 10,
                duration_secs: 30,
                multi_click: 2,
                mode: crate::state::ClickMode::Cursor,
                button: crate::state::Button::Left,
                target: Some((100, 200)),
                point_count: 3,
                point_interval_ms: 100,
                random_interval_ms: 500,
                key: "space".to_string(),
                hotkey: "f8".to_string(),
                hold_hotkey: String::new(),
                profile: "Default".to_string(),
                theme: "Paper".to_string(),
                language: "English".to_string(),
                simple: false,
                high_contrast: true,
                interface_scale: 1.25,
                running: false,
                starting: false,
                paused: false,
                session_clicks: 12,
            };
            let settings = answer_settings(lang, &details);
            assert!(settings.contains("12.5"), "{lang:?}: {settings}");
            assert!(settings.contains("125"), "{lang:?}: {settings}");
            let explain = answer_explain(lang, &details);
            assert!(!explain.is_empty(), "{lang:?}");
            assert!(explain.contains("125"), "{lang:?}: {explain}");
            let diagnostics = answer_diagnostics(
                lang,
                &[DiagnosticItem {
                    level: DiagnosticLevel::Ok,
                    kind: DiagnosticKind::Version("0.15.1".to_string()),
                }],
            );
            assert!(diagnostics.contains("0.15.1"), "{lang:?}: {diagnostics}");
        }
    }

    #[test]
    fn explain_and_diagnostics_are_recognised_in_all_languages() {
        let bot = trained();
        let explains = [
            (Lang::En, "explain my settings", QueryKind::Explain),
            (Lang::Ru, "объясни мои настройки", QueryKind::Explain),
            (Lang::De, "erkläre meine einstellungen", QueryKind::Explain),
            (Lang::Fr, "explique mes paramètres", QueryKind::Explain),
            (Lang::Es, "explica mis ajustes", QueryKind::Explain),
            (Lang::Pt, "explique as configurações", QueryKind::Explain),
        ];
        for (lang, text, kind) in explains {
            let response = bot.respond(text, lang);
            assert!(
                matches!(response.action, Action::Answer(answer) if answer == kind),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
        let diagnostics = [
            (Lang::En, "run diagnostics", QueryKind::Diagnostics),
            (Lang::Ru, "диагностика", QueryKind::Diagnostics),
            (Lang::De, "diagnose", QueryKind::Diagnostics),
            (Lang::Fr, "diagnostic", QueryKind::Diagnostics),
            (Lang::Es, "diagnóstico", QueryKind::Diagnostics),
            (Lang::Pt, "diagnóstico", QueryKind::Diagnostics),
        ];
        for (lang, text, kind) in diagnostics {
            let response = bot.respond(text, lang);
            assert!(
                matches!(response.action, Action::Answer(answer) if answer == kind),
                "{lang:?} {text:?} produced {:?}",
                response.action
            );
        }
    }
}
