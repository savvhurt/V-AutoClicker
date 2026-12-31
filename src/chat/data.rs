//! Deterministic training data generated from the app's own labels.
//!
//! Every phrase comes either from the translation table or from a small set of
//! sentence templates in the six supported languages. There is no network
//! access and no downloaded corpus.

use std::collections::HashSet;

use crate::i18n::{self, Key, Lang};
use crate::state::{Button, ClickMode};

use super::intent::{self, Intent};
use super::{format_number, pick};

const LANGS: [Lang; 6] = [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt];

#[derive(Clone, Debug)]
pub struct Sample {
    pub text: String,
    pub intent: Intent,
}

impl Sample {
    fn new(text: impl Into<String>, intent: Intent) -> Self {
        Self {
            text: text.into(),
            intent,
        }
    }
}

/// Adds polite and conversational wrapper words in the phrase's language.
/// This is what lets a word such as “decrease” still be learned when one of
/// the template sentences is held out: the same word appears inside several
/// other sentences.
fn augment(out: &mut Vec<Sample>, local: Vec<Sample>, lang: Lang) {
    for sample in local {
        for prefix in prefixes(lang).iter().take(2) {
            out.push(Sample::new(
                format!("{prefix}{}", sample.text),
                sample.intent,
            ));
        }
        if let Some(suffix) = suffixes(lang).first() {
            out.push(Sample::new(
                format!("{}{suffix}", sample.text),
                sample.intent,
            ));
        }
        out.push(sample);
    }
}

fn prefixes(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En => &["please ", "can you ", "i want to ", "could you "],
        Lang::Ru => &["пожалуйста ", "можешь ", "я хочу ", "можно "],
        Lang::De => &["bitte ", "kannst du ", "ich möchte ", "könntest du "],
        Lang::Fr => &["s'il te plaît ", "peux-tu ", "je veux ", "pourrais-tu "],
        Lang::Es => &["por favor ", "puedes ", "quiero ", "podrías "],
        Lang::Pt => &["por favor ", "você pode ", "quero ", "poderia "],
    }
}

fn suffixes(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::En => &[" please", " now"],
        Lang::Ru => &[" пожалуйста", " сейчас"],
        Lang::De => &[" bitte", " jetzt"],
        Lang::Fr => &[" s'il te plaît", " maintenant"],
        Lang::Es => &[" por favor", " ahora"],
        Lang::Pt => &[" por favor", " agora"],
    }
}

pub fn dataset() -> Vec<Sample> {
    let mut samples = Vec::new();
    for lang in LANGS {
        let mut local = Vec::new();
        for intent in Intent::ALL {
            match intent {
                Intent::Speed
                | Intent::Hold
                | Intent::Jitter
                | Intent::Delay
                | Intent::Limit
                | Intent::Duration
                | Intent::InterfaceScale
                | Intent::PointInterval
                | Intent::RandomInterval => {
                    add_numeric(&mut local, lang, intent);
                }
                Intent::Button => add_buttons(&mut local, lang),
                Intent::Mode => add_modes(&mut local, lang),
                Intent::Theme => add_themes(&mut local, lang),
                Intent::Language => add_languages(&mut local, lang),
                Intent::Profile => add_profiles(&mut local, lang),
                Intent::Point => add_points(&mut local, lang),
                Intent::Key => add_keys(&mut local, lang),
                Intent::Hotkey => add_hotkeys(&mut local, lang),
                Intent::MultiClick => add_multi(&mut local, lang),
                Intent::Simple => add_phrases(
                    &mut local,
                    lang,
                    Intent::Simple,
                    "simple mode|switch to simple mode|use the simple layout|full mode|switch to full mode|use the full layout|unified mode|switch to unified mode|use the unified layout",
                    "простой режим|переключи на простой режим|полный режим|переключи на полный режим|полный интерфейс|полный макет|единый режим|переключи на единый режим|единый интерфейс",
                    "einfacher modus|wechsle in den einfachen modus|vollständiger modus|wechsle in den vollständigen modus|vollständige oberfläche|einheitlicher modus|wechsle in den einheitlichen modus|einheitliche oberfläche",
                    "mode simple|passe en mode simple|mode complet|passe en mode complet|interface complète|mode unifié|passe en mode unifié|interface unifiée",
                    "modo simple|cambia al modo simple|modo completo|cambia al modo completo|interfaz completa|modo unificado|cambia al modo unificado|interfaz unificada",
                    "modo simples|mude para o modo simples|modo completo|mude para o modo completo|interface completa|modo unificado|mude para o modo unificado|interface unificada",
                ),
                Intent::ClearHistory => add_phrases(
                    &mut local,
                    lang,
                    Intent::ClearHistory,
                    "clear history|clear session history|clear recent sessions|erase session history|delete session history|wipe session history|reset history",
                    "очисти историю|очистить историю|очисти историю сессий|очисти последние сессии|удали историю|удали историю сессий|сотри историю",
                    "verlauf löschen|sitzungsverlauf löschen|letzte sitzungen löschen|verlauf leeren|verlauf entfernen|verlauf zurücksetzen",
                    "effacer l'historique|efface l'historique|supprimer l'historique|effacer l'historique des sessions|effacer les sessions récentes|vider l'historique",
                    "borrar historial|borra el historial|eliminar historial|borrar el historial de sesiones|borrar las sesiones recientes|limpiar historial",
                    "limpar histórico|limpe o histórico|apagar histórico|limpar o histórico de sessões|limpar as sessões recentes|remover histórico",
                ),
                Intent::RandomTheme => add_phrases(
                    &mut local,
                    lang,
                    Intent::RandomTheme,
                    "random theme on startup|randomize the theme at startup|use a random theme when starting|random theme|shuffle the theme",
                    "случайная тема при запуске|рандомизировать тему при запуске|случайную тему при запуске|случайная тема|перемешай тему",
                    "zufälliges design beim start|design beim start zufällig|zufällige themen beim start|zufälliges design",
                    "thème aléatoire au démarrage|randomiser le thème au démarrage|thème aléatoire|mélange le thème",
                    "tema aleatorio al iniciar|aleatorizar el tema al inicio|tema aleatorio|mezcla el tema",
                    "tema aleatório ao iniciar|aleatorizar o tema na inicialização|tema aleatório|misture o tema",
                ),
                Intent::Faster => add_phrases(
                    &mut local,
                    lang,
                    Intent::Faster,
                    "faster|a bit faster|speed up|increase the speed",
                    "быстрее|немного быстрее|ускорь|увеличь скорость",
                    "schneller|etwas schneller|beschleunigen|erhöhe die geschwindigkeit",
                    "plus vite|un peu plus vite|accélère|augmente la vitesse",
                    "más rápido|un poco más rápido|aumenta la velocidad|acelera",
                    "mais rápido|um pouco mais rápido|aumenta a velocidade|acelera",
                ),
                Intent::Slower => add_phrases(
                    &mut local,
                    lang,
                    Intent::Slower,
                    "slower|a bit slower|slow down|decrease the speed",
                    "медленнее|немного медленнее|замедли|уменьши скорость",
                    "langsamer|etwas langsamer|verlangsamen|verringere die geschwindigkeit",
                    "plus lent|un peu plus lent|ralentis|réduis la vitesse",
                    "más lento|un poco más lento|baja la velocidad|desacelera",
                    "mais lento|um pouco mais lento|reduz a velocidade|desacelera",
                ),
                Intent::Pause => add_phrases(
                    &mut local,
                    lang,
                    Intent::Pause,
                    "pause|pause clicking|suspend clicking|take a break",
                    "пауза|поставь на паузу|приостанови клики|сделай паузу",
                    "pause|klicken pausieren|pausiere das klicken|sitzung pausieren",
                    "pause|mets en pause|pause les clics|suspendre les clics",
                    "pausa|pausa los clics|pausar|pon en pausa",
                    "pausa|pausa os cliques|pausar|coloque em pausa",
                ),
                Intent::Resume => add_phrases(
                    &mut local,
                    lang,
                    Intent::Resume,
                    "resume|resume clicking|continue clicking|unpause",
                    "продолжи|продолжи клики|возобнови|сними с паузы",
                    "fortsetzen|weiter klicken|setze fort|klicken fortsetzen",
                    "reprendre|reprends les clics|continue les clics|reprise",
                    "reanudar|reanuda los clics|continuar|continúa los clics",
                    "continuar|continue os cliques|retomar|retoma os cliques",
                ),
                Intent::Start => add_phrases(
                    &mut local,
                    lang,
                    Intent::Start,
                    "start|start clicking|begin|run|go",
                    "старт|начни|начни кликать|запусти клики",
                    "start|starte|klicken starten|los",
                    "démarre|commence|lance les clics|vas-y",
                    "inicia|empieza|comienza a hacer clic|vamos",
                    "iniciar|começar|comece a clicar|vamos",
                ),
                Intent::Stop => add_phrases(
                    &mut local,
                    lang,
                    Intent::Stop,
                    "stop|stop clicking|halt|end clicking",
                    "стоп|останови|останови клики|прекрати клики",
                    "stopp|stoppe das klicken|anhalten|klicken beenden",
                    "arrête|arrête les clics|stop|terminer les clics",
                    "detener|detén los clics|para|terminar los clics",
                    "parar|pare os cliques|terminar os cliques",
                ),
                Intent::Help => add_phrases(
                    &mut local,
                    lang,
                    Intent::Help,
                    "help|what can you do|show commands|how does this work",
                    "помощь|что ты умеешь|покажи команды|как это работает",
                    "hilfe|was kannst du|zeige befehle|wie funktioniert das",
                    "aide|que peux-tu faire|montre les commandes|comment ça marche",
                    "ayuda|qué puedes hacer|muestra comandos|cómo funciona",
                    "ajuda|o que você pode fazer|mostre comandos|como funciona",
                ),
                Intent::Query => add_phrases(
                    &mut local,
                    lang,
                    Intent::Query,
                    "what is the current speed|show my settings|which profile is active|is it running|how many clicks have you made|explain my settings|run diagnostics|what is wrong",
                    "какая текущая скорость|покажи мои настройки|какой профиль активен|работает ли кликание|сколько кликов сделано|объясни мои настройки|диагностика|что не работает",
                    "wie ist die aktuelle geschwindigkeit|zeige meine einstellungen|welches profil ist aktiv|läuft das klicken|wie viele klicks wurden gemacht|erkläre meine einstellungen|diagnose|was ist falsch",
                    "quelle est la vitesse actuelle|montre mes paramètres|quel profil est actif|est-ce que ça clique|combien de clics ont été faits|explique mes paramètres|diagnostic|qu'est-ce qui ne va pas",
                    "cuál es la velocidad actual|muestra mis ajustes|qué perfil está activo|está funcionando|cuántos clics se hicieron|explica mis ajustes|diagnóstico|qué está mal",
                    "qual é a velocidade atual|mostre minhas configurações|qual perfil está ativo|está a funcionar|quantos cliques foram feitos|explique as configurações|diagnóstico|o que está errado",
                ),
                Intent::Unknown => add_phrases(
                    &mut local,
                    lang,
                    Intent::Unknown,
                    "what is the weather|tell me a joke|make me a sandwich|open the pod bay doors|uh|umm|hmm|asdf|blah blah|hello there|thanks|what|why",
                    "какая погода|расскажи шутку|сделай бутерброд|открой двери|эээ|ммм|ну|ыыы|бла бла|привет|спасибо|что|почему",
                    "wie ist das wetter|erzähl einen witz|mach mir ein sandwich|öffne die tür|äh|ähm|hmm|asdf|blabla|hallo|danke|was|warum",
                    "quel temps fait-il|raconte une blague|fais-moi un sandwich|ouvre la porte|euh|hum|hmm|asdf|blabla|bonjour|merci|quoi|pourquoi",
                    "qué tiempo hace|cuéntame un chiste|hazme un sándwich|abre la puerta|eh|mmm|hmm|asdf|blabla|hola|gracias|qué|por qué",
                    "como está o tempo|conte uma piada|faça um sanduíche|abra a porta|eh|mmm|hmm|asdf|blabla|olá|obrigado|o que|por que",
                ),
            }
        }
        augment(&mut samples, local, lang);
    }

    let mut seen = HashSet::new();
    samples.retain(|sample| seen.insert(sample.text.to_lowercase()));
    samples
}

fn add_numeric(samples: &mut Vec<Sample>, lang: Lang, intent: Intent) {
    let raw = match intent {
        Intent::Speed => pick(
            lang,
            "set speed to {v}|speed {v}|{v} clicks per second|make it {v} cps",
            "скорость {v}|установи скорость {v}|{v} кликов в секунду|сделай {v} кликов в секунду",
            "geschwindigkeit auf {v}|geschwindigkeit {v}|{v} klicks pro sekunde|stelle {v} cps ein",
            "vitesse {v}|règle la vitesse à {v}|{v} clics par seconde|mets {v} cps",
            "velocidad {v}|ajusta la velocidad a {v}|{v} clics por segundo|pon {v} cps",
            "velocidade {v}|define a velocidade para {v}|{v} cliques por segundo|coloque {v} cps",
        ),
        Intent::Hold => pick(
            lang,
            "hold for {v} ms|hold {v} milliseconds|set hold to {v} ms",
            "удержание {v} мс|зажми на {v} мс|удерживай {v} миллисекунд",
            "haltezeit {v} ms|halte {v} ms|{v} millisekunden halten",
            "maintien {v} ms|maintiens {v} ms|maintenir pendant {v} ms",
            "mantener {v} ms|mantén {v} ms|mantener durante {v} ms",
            "segurar {v} ms|mantenha {v} ms|segurar durante {v} ms",
        ),
        Intent::Jitter => pick(
            lang,
            "jitter {v}|set jitter to {v} percent|jitter {v}%",
            "джиттер {v}|джиттер {v} процентов|разброс {v}%",
            "jitter {v}|jitter {v} prozent|streuung {v}%",
            "variation {v}|variation de {v} pour cent|variation {v}%",
            "variación {v}|variación del {v} por ciento|variación {v}%",
            "variação {v}|variação de {v} por cento|variação {v}%",
        ),
        Intent::Delay => pick(
            lang,
            "delay {v} ms|start after {v} milliseconds|set delay to {v} ms",
            "задержка {v} мс|начать через {v} мс|установи задержку {v} мс",
            "verzögerung {v} ms|starte nach {v} ms|verzögerung auf {v} ms",
            "délai {v} ms|commence après {v} ms|règle le délai à {v} ms",
            "retraso {v} ms|empezar después de {v} ms|ajusta el retraso a {v} ms",
            "atraso {v} ms|começar após {v} ms|defina o atraso para {v} ms",
        ),
        Intent::Limit => pick(
            lang,
            "limit {v} clicks|stop after {v} clicks|set limit to {v}",
            "лимит {v} кликов|останови после {v} кликов|установи лимит {v}",
            "limit {v} klicks|stoppe nach {v} klicks|limit auf {v} setzen",
            "limite {v} clics|arrête après {v} clics|règle la limite à {v}",
            "límite {v} clics|detener después de {v} clics|ajusta el límite a {v}",
            "limite {v} cliques|parar após {v} cliques|defina o limite para {v}",
        ),
        Intent::Duration => pick(
            lang,
            "time limit {v} seconds|set the time limit to {v}|session duration {v} seconds|stop after {v} seconds",
            "лимит времени {v} секунд|установи лимит времени {v}|длительность сессии {v} секунд|останови через {v} секунд",
            "zeitlimit {v} sekunden|stelle das zeitlimit auf {v}|sitzungsdauer {v} sekunden|stoppe nach {v} sekunden",
            "limite de temps {v} secondes|règle la limite de temps à {v}|durée de session {v} secondes|arrête après {v} secondes",
            "límite de tiempo {v} segundos|ajusta el límite de tiempo a {v}|duración de la sesión {v} segundos|detén después de {v} segundos",
            "limite de tempo {v} segundos|defina o limite de tempo para {v}|duração da sessão {v} segundos|para após {v} segundos",
        ),
        Intent::InterfaceScale => pick(
            lang,
            "interface scale {v}%|set interface scale to {v} percent|scale {v}%|ui scale {v}%",
            "масштаб интерфейса {v}%|установи масштаб интерфейса {v}%|масштаб {v}%",
            "oberflächenskalierung {v}%|stelle die oberflächenskalierung auf {v}%|skalierung {v}%",
            "échelle de l'interface {v}%|règle l'échelle de l'interface à {v}%|échelle {v}%",
            "escala de la interfaz {v}%|ajusta la escala de la interfaz a {v}%|escala {v}%",
            "escala da interface {v}%|defina a escala da interface para {v}%|escala {v}%",
        ),
        Intent::PointInterval => pick(
            lang,
            "point interval {v} ms|interval between points {v} ms",
            "интервал точек {v} мс|интервал между точками {v} мс",
            "punktintervall {v} ms|intervall zwischen punkten {v} ms",
            "intervalle des points {v} ms|intervalle entre les points {v} ms",
            "intervalo de puntos {v} ms|intervalo entre puntos {v} ms",
            "intervalo dos pontos {v} ms|intervalo entre pontos {v} ms",
        ),
        Intent::RandomInterval => pick(
            lang,
            "random interval {v} ms|randomize every {v} milliseconds",
            "случайный интервал {v} мс|случайно каждые {v} миллисекунд",
            "zufälliges intervall {v} ms|zufällig alle {v} millisekunden",
            "intervalle aléatoire {v} ms|aléatoire toutes les {v} ms",
            "intervalo aleatorio {v} ms|aleatorio cada {v} ms",
            "intervalo aleatório {v} ms|aleatório a cada {v} ms",
        ),
        _ => unreachable!("only numeric intents are generated here"),
    };

    let label = match intent {
        Intent::Speed => Key::RowSpeed,
        Intent::Hold => Key::RowHold,
        Intent::Jitter => Key::RowJitter,
        Intent::Delay => Key::RowDelay,
        Intent::Limit => Key::RowLimit,
        Intent::Duration => Key::RowDuration,
        Intent::InterfaceScale => Key::RowInterfaceScale,
        Intent::PointInterval => Key::RowInterval,
        Intent::RandomInterval => Key::RowRandomInterval,
        _ => unreachable!(),
    };
    let label = i18n::tr(lang, label).to_lowercase();

    let values: &[f64] = match intent {
        Intent::Speed => &[5.0, 12.0, 30.0, 60.0, 250.0],
        Intent::Hold => &[20.0, 80.0, 250.0, 1000.0],
        Intent::Jitter => &[5.0, 10.0, 50.0],
        Intent::Delay => &[0.0, 250.0, 1000.0, 5000.0],
        Intent::Limit => &[0.0, 10.0, 100.0, 1000.0],
        Intent::Duration => &[0.0, 10.0, 30.0, 60.0, 300.0],
        Intent::InterfaceScale => &[75.0, 90.0, 100.0, 110.0, 125.0, 150.0],
        Intent::PointInterval => &[50.0, 100.0, 500.0],
        Intent::RandomInterval => &[200.0, 750.0, 3000.0],
        _ => unreachable!(),
    };

    let mut templates = split(raw);
    // The app's own label is part of the training text, so renaming or
    // retranslating a row teaches the assistant the new word as well.
    templates.push(format!("{label} {{v}}"));
    templates.push(format!("set {label} to {{v}}"));

    for template in templates {
        for value in values {
            let text = template.replace("{v}", &format_number(*value));
            samples.push(Sample::new(text, intent));
        }
    }
}

fn add_buttons(samples: &mut Vec<Sample>, lang: Lang) {
    for button in [
        Button::Left,
        Button::Right,
        Button::Middle,
        Button::Back,
        Button::Forward,
    ] {
        let word = intent::button_label(lang, button);
        let raw = pick(
            lang,
            "use the {b} button|{b} mouse button|switch to {b} click",
            "используй {b} кнопку|{b} кнопка мыши|переключи на {b} кнопку",
            "benutze die {b} maustaste|{b} maustaste|wechsle zur {b} taste",
            "utilise le bouton {b}|bouton {b} de la souris|passe au clic {b}",
            "usa el botón {b}|botón {b} del ratón|cambia al clic {b}",
            "use o botão {b}|botão {b} do mouse|mude para clique {b}",
        );
        for template in split(raw) {
            samples.push(Sample::new(template.replace("{b}", word), Intent::Button));
        }
    }
    let label = match lang {
        Lang::En => "button",
        Lang::Ru => "кнопка",
        Lang::De => "maustaste",
        Lang::Fr => "bouton",
        Lang::Es => "botón",
        Lang::Pt => "botão",
    };
    for button in [
        Button::Left,
        Button::Right,
        Button::Middle,
        Button::Back,
        Button::Forward,
    ] {
        samples.push(Sample::new(
            format!("{label} {}", intent::button_label(lang, button)),
            Intent::Button,
        ));
    }
}

fn add_modes(samples: &mut Vec<Sample>, lang: Lang) {
    for mode in [
        ClickMode::Cursor,
        ClickMode::Point,
        ClickMode::Sequence,
        ClickMode::Random,
        ClickMode::Hold,
        ClickMode::Keys,
    ] {
        let word = intent::mode_label(lang, mode);
        let raw = pick(
            lang,
            "switch to {m} mode|use {m} mode|{m} mode",
            "переключи на режим {m}|используй режим {m}|режим {m}",
            "wechsle in den {m}modus|benutze den {m}modus|{m}modus",
            "passe en mode {m}|utilise le mode {m}|mode {m}",
            "cambia al modo {m}|usa el modo {m}|modo {m}",
            "mude para o modo {m}|use o modo {m}|modo {m}",
        );
        for template in split(raw) {
            samples.push(Sample::new(template.replace("{m}", word), Intent::Mode));
        }
    }
}

fn add_themes(samples: &mut Vec<Sample>, lang: Lang) {
    for (_, key) in intent::THEMES {
        let name = i18n::tr(lang, key);
        let raw = pick(
            lang,
            "theme {t}|switch to the {t} theme|use {t} theme",
            "тема {t}|переключи на тему {t}|используй тему {t}",
            "thema {t}|wechsle zum thema {t}|benutze thema {t}",
            "thème {t}|passe au thème {t}|utilise le thème {t}",
            "tema {t}|cambia al tema {t}|usa el tema {t}",
            "tema {t}|mude para o tema {t}|use o tema {t}",
        );
        for template in split(raw) {
            samples.push(Sample::new(template.replace("{t}", name), Intent::Theme));
        }
    }
}

fn add_languages(samples: &mut Vec<Sample>, lang: Lang) {
    for code in ["en", "ru", "de", "fr", "es", "pt"] {
        let name = intent::language_label(code);
        let raw = pick(
            lang,
            "switch language to {l}|use {l}|language {l}",
            "смени язык на {l}|используй {l}|язык {l}",
            "sprache auf {l}|benutze {l}|sprache {l}",
            "langue {l}|passe en {l}|utiliser {l}",
            "idioma {l}|cambia a {l}|usar {l}",
            "idioma {l}|mude para {l}|usar {l}",
        );
        for template in split(raw) {
            samples.push(Sample::new(
                template.replace("{l}", &name),
                Intent::Language,
            ));
        }
    }
}

fn add_profiles(samples: &mut Vec<Sample>, lang: Lang) {
    for name in ["gaming", "work", "home", "default"] {
        let raw = pick(
            lang,
            "switch to profile {p}|profile {p}|load profile {p}",
            "переключи на профиль {p}|профиль {p}|загрузи профиль {p}",
            "wechsle zu profil {p}|profil {p}|lade profil {p}",
            "passe au profil {p}|profil {p}|charger le profil {p}",
            "cambia al perfil {p}|perfil {p}|cargar perfil {p}",
            "mude para o perfil {p}|perfil {p}|carregar perfil {p}",
        );
        for template in split(raw) {
            samples.push(Sample::new(template.replace("{p}", name), Intent::Profile));
        }
    }
}

fn add_points(samples: &mut Vec<Sample>, lang: Lang) {
    let raw = pick(
        lang,
        "click at x {x} y {y}|point {x} {y}|coordinates {x}, {y}|move to {x} {y}",
        "клик в точку x {x} y {y}|точка {x} {y}|координаты {x}, {y}",
        "klicke bei x {x} y {y}|punkt {x} {y}|koordinaten {x}, {y}",
        "clique à x {x} y {y}|point {x} {y}|coordonnées {x}, {y}",
        "clic en x {x} y {y}|punto {x} {y}|coordenadas {x}, {y}",
        "clique em x {x} y {y}|ponto {x} {y}|coordenadas {x}, {y}",
    );
    for template in split(raw) {
        for (x, y) in [(100, 200), (960, 540), (0, 0)] {
            let text = template
                .replace("{x}", &x.to_string())
                .replace("{y}", &y.to_string());
            samples.push(Sample::new(text, Intent::Point));
        }
    }
}

fn add_keys(samples: &mut Vec<Sample>, lang: Lang) {
    let raw = pick(
        lang,
        "press {k} key|key {k}|spam the {k} key|keyboard key {k}",
        "нажми клавишу {k}|клавиша {k}|спамь клавишу {k}|клавиатура {k}",
        "drücke taste {k}|taste {k}|spamme die taste {k}|tastatur taste {k}",
        "appuie sur la touche {k}|touche {k}|spam la touche {k}",
        "pulsa la tecla {k}|tecla {k}|spamea la tecla {k}",
        "pressione a tecla {k}|tecla {k}|spam a tecla {k}",
    );
    for template in split(raw) {
        for key in ["space", "enter", "f8", "a"] {
            samples.push(Sample::new(template.replace("{k}", key), Intent::Key));
        }
    }
}

fn add_hotkeys(samples: &mut Vec<Sample>, lang: Lang) {
    let raw = pick(
        lang,
        "set hotkey to {h}|change shortcut to {h}|hotkey {h}",
        "измени горячую клавишу на {h}|хоткей {h}|горячая клавиша {h}",
        "tastenkürzel auf {h}|hotkey {h}|kurzbefehl {h}",
        "raccourci {h}|change le raccourci en {h}|raccourci clavier {h}",
        "atajo {h}|cambia el atajo a {h}|tecla rápida {h}",
        "atalho {h}|mude o atalho para {h}|tecla de atalho {h}",
    );
    for template in split(raw) {
        for hotkey in ["ctrl alt c", "f8", "ctrl shift a"] {
            samples.push(Sample::new(template.replace("{h}", hotkey), Intent::Hotkey));
        }
    }
}

fn add_multi(samples: &mut Vec<Sample>, lang: Lang) {
    let raw = pick(
        lang,
        "double click|triple click|multi click 2 times|click 2 times|click 3 times",
        "двойной клик|тройной клик|мультиклик 2|мультиклик 3|нажимай 3 раза",
        "doppelklick|dreifachklick|mehrfachklick 2|klicke 2 mal|klicke 3 mal",
        "double clic|triple clic|multi-clic 2|clique 2 fois|clique 3 fois",
        "doble clic|triple clic|multiclic 2|haz clic 2 veces|haz clic 3 veces",
        "clique duplo|clique triplo|multiclique 2|clique 2 vezes|clique 3 vezes",
    );
    for phrase in split(raw) {
        samples.push(Sample::new(phrase, Intent::MultiClick));
    }
}

#[allow(clippy::too_many_arguments)]
fn add_phrases(
    samples: &mut Vec<Sample>,
    lang: Lang,
    intent: Intent,
    en: &'static str,
    ru: &'static str,
    de: &'static str,
    fr: &'static str,
    es: &'static str,
    pt: &'static str,
) {
    for phrase in split(pick(lang, en, ru, de, fr, es, pt)) {
        samples.push(Sample::new(phrase, intent));
    }
}

fn split(raw: &'static str) -> Vec<String> {
    raw.split('|').map(|phrase| phrase.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dataset_covers_every_intent_and_language() {
        let samples = dataset();
        assert!(samples.len() > 500, "only {} samples", samples.len());
        for intent in Intent::ALL {
            assert!(
                samples.iter().any(|sample| sample.intent == intent),
                "no sample for {intent:?}"
            );
        }
        assert!(samples.iter().any(|sample| {
            sample
                .text
                .chars()
                .any(|ch| ('\u{0400}'..='\u{04ff}').contains(&ch))
        }));
        assert!(samples.iter().any(|sample| sample.text.contains('é')));
    }

    #[test]
    fn dataset_has_no_duplicate_texts() {
        let samples = dataset();
        let mut seen = HashSet::new();
        for sample in &samples {
            assert!(
                seen.insert(sample.text.to_lowercase()),
                "duplicate {}",
                sample.text
            );
        }
    }
}
