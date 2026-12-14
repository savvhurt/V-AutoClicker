//! Ultra-light, fully local assistant for the experimental chat.
//!
//! The model is a hashed-feature MLP trained at runtime from labels and
//! sentence templates that ship with the app. It classifies a request into a
//! small intent set; a rule-based slot extractor fills in values such as
//! numbers, themes or keys. Nothing leaves the process and nothing is written
//! to disk.

mod data;
mod intent;
mod model;
mod reply;

pub use intent::{Change, Intent, Slots};
pub use reply::{profile_missing, stopping};

use crate::i18n::Lang;

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Apply(Change),
    Start,
    Stop,
    Help,
    Unknown { suggestions: Vec<Intent> },
    Ask { intent: Intent },
    None,
}

#[derive(Clone, Debug)]
pub struct Response {
    pub intent: Intent,
    pub confidence: f32,
    pub reply: String,
    pub action: Action,
}

pub struct ChatBot {
    net: model::Net,
}

impl ChatBot {
    /// Trains from the built-in dataset. Called on the first chat open.
    pub fn train() -> Self {
        Self::from_samples(&data::dataset(), 12)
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

    pub fn respond(&self, text: &str, lang: Lang) -> Response {
        let slots = intent::extract(text);
        let (predicted, predicted_confidence) = self.predict(text);
        let ruled = intent::rule_intent(text, &slots);
        let (intent, confidence, forced) = match ruled {
            Some(intent) => (intent, predicted_confidence.max(0.5), true),
            None => (predicted, predicted_confidence, false),
        };

        if !forced && predicted == Intent::Unknown {
            return unknown_response(lang, self, text, confidence);
        }
        if !forced && confidence < 0.38 {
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
            Intent::Help => Response {
                intent,
                confidence,
                reply: reply::help(lang),
                action: Action::Help,
            },
            Intent::Unknown => unknown_response(lang, self, text, confidence),
            _ => match intent::change_for(intent, &slots) {
                Ok(change) => Response {
                    intent,
                    confidence,
                    reply: reply::applied(lang, &change),
                    action: Action::Apply(change),
                },
                Err(needed) => Response {
                    intent: needed,
                    confidence,
                    reply: reply::ask(lang, needed),
                    action: Action::Ask { intent: needed },
                },
            },
        }
    }
}

fn unknown_response(lang: Lang, bot: &ChatBot, text: &str, confidence: f32) -> Response {
    let suggestions = bot
        .ranked(text, 4)
        .into_iter()
        .map(|(intent, _)| intent)
        .filter(|intent| !matches!(intent, Intent::Unknown | Intent::Help))
        .take(3)
        .collect::<Vec<_>>();
    Response {
        intent: Intent::Unknown,
        confidence,
        reply: reply::unknown(lang),
        action: Action::Unknown { suggestions },
    }
}

fn clarify_response(lang: Lang, bot: &ChatBot, text: &str, confidence: f32) -> Response {
    let suggestions = bot
        .ranked(text, 4)
        .into_iter()
        .map(|(intent, _)| intent)
        .filter(|intent| !matches!(intent, Intent::Unknown | Intent::Help))
        .take(3)
        .collect::<Vec<_>>();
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

pub fn help(lang: Lang) -> String {
    reply::help(lang)
}

pub fn not_running(lang: Lang) -> String {
    reply::not_running(lang)
}

pub fn applied(lang: Lang, change: &Change) -> String {
    reply::applied(lang, change)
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
        let bot = ChatBot::from_samples(training, 12);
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
        assert!(
            matches!(response.action, Action::Apply(Change::Hotkey(ref key)) if key == "ctrl+alt+c")
        );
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
    fn start_and_stop_are_explicit_actions() {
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
            bot.respond("помощь", Lang::Ru).action,
            Action::Help
        ));
    }

    #[test]
    fn missing_values_ask_instead_of_guessing() {
        let bot = trained();
        let response = bot.respond("speed", Lang::En);
        assert!(matches!(response.action, Action::Ask { .. }));
        assert!(response.reply.contains("12 cps"));
    }
}
