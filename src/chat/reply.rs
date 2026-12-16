//! Template replies. The assistant never invents free-form text: every answer
//! is a fixed sentence in the interface language, with the parsed values
//! substituted into it.

use crate::i18n::Lang;
use crate::state::{Button, ClickMode};

use super::intent::{Change, Intent, button_label, language_label, mode_label, theme_label};

pub fn welcome(lang: Lang) -> String {
    pick(
        lang,
        "Tiny on-device assistant. Describe a setting, for example: “speed 12 cps”, “theme ocean”, “button right” or “help”. You can combine settings with “and”.",
        "Крошечный помощник на устройстве. Опишите настройку, например: «скорость 12 cps», «тема океан», «кнопка правая» или «помощь». Настройки можно объединять через «и».",
        "Winziger Assistent auf dem Gerät. Beschreibe eine Einstellung, zum Beispiel: „Geschwindigkeit 12 cps“, „Thema Ozean“, „rechte Maustaste“ oder „Hilfe“. Du kannst Einstellungen mit „und“ kombinieren.",
        "Petit assistant local. Décrivez un réglage, par exemple : « vitesse 12 cps », « thème océan », « bouton droit » ou « aide ». Vous pouvez combiner des réglages avec « et ».",
        "Pequeño asistente local. Describe un ajuste, por ejemplo: «velocidad 12 cps», «tema océano», «botón derecho» o «ayuda». Puedes combinar ajustes con «y».",
        "Pequeno assistente local. Descreva uma configuração, por exemplo: “velocidade 12 cps”, “tema oceano”, “botão direito” ou “ajuda”. Você pode combinar configurações com “e”.",
    )
    .to_string()
}

pub fn applied(lang: Lang, change: &Change) -> String {
    match change {
        Change::Cps(value) => fill(
            pick(
                lang,
                "Speed set to {} CPS.",
                "Скорость: {} CPS.",
                "Geschwindigkeit auf {} CPS gesetzt.",
                "Vitesse réglée à {} CPS.",
                "Velocidad ajustada a {} CPS.",
                "Velocidade definida para {} CPS.",
            ),
            &[number(*value)],
        ),
        Change::HoldMs(value) => fill(
            pick(
                lang,
                "Hold set to {} ms.",
                "Удержание: {} мс.",
                "Haltezeit auf {} ms gesetzt.",
                "Maintien réglé à {} ms.",
                "Mantenimiento ajustado a {} ms.",
                "Duração definida para {} ms.",
            ),
            &[number(*value)],
        ),
        Change::Jitter(value) => fill(
            pick(
                lang,
                "Jitter set to {}%.",
                "Джиттер: {}%.",
                "Jitter auf {} % gesetzt.",
                "Variation réglée à {} %.",
                "Variación ajustada a {} %.",
                "Variação definida para {} %.",
            ),
            &[number(*value)],
        ),
        Change::DelayMs(value) => fill(
            pick(
                lang,
                "Start delay set to {} ms.",
                "Задержка старта: {} мс.",
                "Startverzögerung auf {} ms gesetzt.",
                "Délai de départ réglé à {} ms.",
                "Retraso de inicio ajustado a {} ms.",
                "Atraso inicial definido para {} ms.",
            ),
            &[number(*value)],
        ),
        Change::Limit(0) => pick(
            lang,
            "Click limit removed.",
            "Лимит кликов снят.",
            "Klicklimit entfernt.",
            "Limite de clics supprimée.",
            "Límite de clics eliminado.",
            "Limite de cliques removido.",
        )
        .to_string(),
        Change::Limit(value) => fill(
            pick(
                lang,
                "Click limit set to {} clicks.",
                "Лимит: {} кликов.",
                "Klicklimit auf {} Klicks gesetzt.",
                "Limite réglée à {} clics.",
                "Límite ajustado a {} clics.",
                "Limite definido para {} cliques.",
            ),
            &[value.to_string()],
        ),
        Change::PointInterval(value) => fill(
            pick(
                lang,
                "Point interval set to {} ms.",
                "Интервал точек: {} мс.",
                "Punktintervall auf {} ms gesetzt.",
                "Intervalle des points réglé à {} ms.",
                "Intervalo de puntos ajustado a {} ms.",
                "Intervalo dos pontos definido para {} ms.",
            ),
            &[value.to_string()],
        ),
        Change::RandomInterval(value) => fill(
            pick(
                lang,
                "Random interval set to {} ms.",
                "Случайный интервал: {} мс.",
                "Zufälliges Intervall auf {} ms gesetzt.",
                "Intervalle aléatoire réglé à {} ms.",
                "Intervalo aleatorio ajustado a {} ms.",
                "Intervalo aleatório definido para {} ms.",
            ),
            &[value.to_string()],
        ),
        Change::Button(button) => fill(
            pick(
                lang,
                "Mouse button set to {}.",
                "Кнопка мыши: {}.",
                "Maustaste auf {} gesetzt.",
                "Bouton de souris réglé sur {}.",
                "Botón del ratón ajustado a {}.",
                "Botão do mouse definido como {}.",
            ),
            &[button_label(lang, *button).to_string()],
        ),
        Change::Mode(mode) => fill(
            pick(
                lang,
                "Mode set to {}.",
                "Режим: {}.",
                "Modus auf {} gesetzt.",
                "Mode réglé sur {}.",
                "Modo ajustado a {}.",
                "Modo definido como {}.",
            ),
            &[mode_label(lang, *mode).to_string()],
        ),
        Change::Point(point) => fill(
            pick(
                lang,
                "Point set to X {}, Y {}.",
                "Точка: X {}, Y {}.",
                "Punkt auf X {}, Y {} gesetzt.",
                "Point réglé sur X {}, Y {}.",
                "Punto ajustado a X {}, Y {}.",
                "Ponto definido como X {}, Y {}.",
            ),
            &[point.x.to_string(), point.y.to_string()],
        ),
        Change::Key(key) => fill(
            pick(
                lang,
                "Key set to {} and Keys mode enabled.",
                "Клавиша: {}, режим клавиш включён.",
                "Taste auf {} gesetzt, Tastenmodus aktiviert.",
                "Touche réglée sur {}, mode touches activé.",
                "Tecla ajustada a {}, modo teclas activado.",
                "Tecla definida como {}, modo teclas ativado.",
            ),
            &[key.label()],
        ),
        Change::Hotkey(text) => fill(
            pick(
                lang,
                "Hotkey set to {}.",
                "Горячая клавиша: {}.",
                "Tastenkürzel auf {} gesetzt.",
                "Raccourci réglé sur {}.",
                "Atajo ajustado a {}.",
                "Atalho definido como {}.",
            ),
            std::slice::from_ref(text),
        ),
        Change::MultiClick(value) => fill(
            pick(
                lang,
                "Multi-click set to {}.",
                "Мультиклик: {}.",
                "Mehrfachklick auf {} gesetzt.",
                "Multi-clic réglé à {}.",
                "Multiclic ajustado a {}.",
                "Multiclique definido como {}.",
            ),
            &[value.to_string()],
        ),
        Change::Language(code) => fill(
            pick(
                lang,
                "Language set to {}.",
                "Язык: {}.",
                "Sprache auf {} gesetzt.",
                "Langue réglée sur {}.",
                "Idioma ajustado a {}.",
                "Idioma definido como {}.",
            ),
            &[language_label(code)],
        ),
        Change::Theme(id) => fill(
            pick(
                lang,
                "Theme set to {}.",
                "Тема: {}.",
                "Design auf {} gesetzt.",
                "Thème réglé sur {}.",
                "Tema ajustado a {}.",
                "Tema definido como {}.",
            ),
            &[theme_label(lang, id)],
        ),
        Change::Profile(name) => fill(
            pick(
                lang,
                "Profile switched to {}.",
                "Профиль: {}.",
                "Profil auf {} gewechselt.",
                "Profil changé pour {}.",
                "Perfil cambiado a {}.",
                "Perfil alterado para {}.",
            ),
            std::slice::from_ref(name),
        ),
        Change::Simple(true) => pick(
            lang,
            "Simple layout enabled.",
            "Простой интерфейс включён.",
            "Einfache Oberfläche aktiviert.",
            "Interface simple activée.",
            "Interfaz simple activada.",
            "Interface simples ativada.",
        )
        .to_string(),
        Change::Simple(false) => pick(
            lang,
            "Advanced layout enabled.",
            "Расширенный интерфейс включён.",
            "Erweiterte Oberfläche aktiviert.",
            "Interface avancée activée.",
            "Interfaz avanzada activada.",
            "Interface avançada ativada.",
        )
        .to_string(),
        Change::RandomTheme(true) => pick(
            lang,
            "A random theme will be picked on startup.",
            "При запуске будет выбираться случайная тема.",
            "Beim Start wird ein zufälliges Design gewählt.",
            "Un thème aléatoire sera choisi au démarrage.",
            "Se elegirá un tema aleatorio al iniciar.",
            "Um tema aleatório será escolhido ao iniciar.",
        )
        .to_string(),
        Change::RandomTheme(false) => pick(
            lang,
            "Random theme on startup disabled.",
            "Случайная тема при запуске выключена.",
            "Zufälliges Design beim Start deaktiviert.",
            "Thème aléatoire au démarrage désactivé.",
            "Tema aleatorio al iniciar desactivado.",
            "Tema aleatório ao iniciar desativado.",
        )
        .to_string(),
        Change::Faster => pick(
            lang,
            "Speeding up.",
            "Ускоряю.",
            "Wird schneller.",
            "J'accélère.",
            "Acelerando.",
            "Acelerando.",
        )
        .to_string(),
        Change::Slower => pick(
            lang,
            "Slowing down.",
            "Замедляю.",
            "Wird langsamer.",
            "Je ralentis.",
            "Ralentizando.",
            "Desacelerando.",
        )
        .to_string(),
    }
}

pub fn ask(lang: Lang, intent: Intent) -> String {
    match intent {
        Intent::Speed => pick(
            lang,
            "What speed in CPS? For example: speed 12 cps.",
            "Какая скорость в CPS? Например: скорость 12 cps.",
            "Welche Geschwindigkeit in CPS? Zum Beispiel: Geschwindigkeit 12 cps.",
            "Quelle vitesse en CPS ? Par exemple : vitesse 12 cps.",
            "¿Qué velocidad en CPS? Por ejemplo: velocidad 12 cps.",
            "Qual velocidade em CPS? Por exemplo: velocidade 12 cps.",
        ),
        Intent::Hold => pick(
            lang,
            "How long should the button be held? For example: hold 80 ms.",
            "Как долго удерживать кнопку? Например: удержание 80 мс.",
            "Wie lange soll die Taste gehalten werden? Zum Beispiel: Haltezeit 80 ms.",
            "Combien de temps maintenir le bouton ? Par exemple : maintien 80 ms.",
            "¿Cuánto tiempo mantener el botón? Por ejemplo: mantener 80 ms.",
            "Por quanto tempo segurar o botão? Por exemplo: segurar 80 ms.",
        ),
        Intent::Jitter => pick(
            lang,
            "What jitter percentage? For example: jitter 10%.",
            "Какой процент джиттера? Например: джиттер 10%.",
            "Welcher Jitter-Prozentsatz? Zum Beispiel: Jitter 10 %.",
            "Quel pourcentage de variation ? Par exemple : variation 10 %.",
            "¿Qué porcentaje de variación? Por ejemplo: variación 10 %.",
            "Qual porcentagem de variação? Por exemplo: variação 10 %.",
        ),
        Intent::Delay => pick(
            lang,
            "How long should the start delay be? For example: delay 500 ms.",
            "Какая задержка старта? Например: задержка 500 мс.",
            "Wie lang soll die Startverzögerung sein? Zum Beispiel: Verzögerung 500 ms.",
            "Quel délai de départ ? Par exemple : délai 500 ms.",
            "¿Cuánto retraso de inicio? Por ejemplo: retraso 500 ms.",
            "Qual atraso inicial? Por exemplo: atraso 500 ms.",
        ),
        Intent::Limit => pick(
            lang,
            "How many clicks before stopping? For example: limit 100.",
            "Сколько кликов до остановки? Например: лимит 100.",
            "Wie viele Klicks bis zum Stopp? Zum Beispiel: Limit 100.",
            "Combien de clics avant l'arrêt ? Par exemple : limite 100.",
            "¿Cuántos clics antes de parar? Por ejemplo: límite 100.",
            "Quantos cliques antes de parar? Por exemplo: limite 100.",
        ),
        Intent::PointInterval => pick(
            lang,
            "What interval between points? For example: point interval 100 ms.",
            "Какой интервал между точками? Например: интервал точек 100 мс.",
            "Welches Intervall zwischen Punkten? Zum Beispiel: Punktintervall 100 ms.",
            "Quel intervalle entre les points ? Par exemple : intervalle des points 100 ms.",
            "¿Qué intervalo entre puntos? Por ejemplo: intervalo de puntos 100 ms.",
            "Qual intervalo entre pontos? Por exemplo: intervalo dos pontos 100 ms.",
        ),
        Intent::RandomInterval => pick(
            lang,
            "What random interval? For example: random interval 500 ms.",
            "Какой случайный интервал? Например: случайный интервал 500 мс.",
            "Welches zufällige Intervall? Zum Beispiel: zufälliges Intervall 500 ms.",
            "Quel intervalle aléatoire ? Par exemple : intervalle aléatoire 500 ms.",
            "¿Qué intervalo aleatorio? Por ejemplo: intervalo aleatorio 500 ms.",
            "Qual intervalo aleatório? Por exemplo: intervalo aleatório 500 ms.",
        ),
        Intent::Button => pick(
            lang,
            "Which mouse button: left, right or middle?",
            "Какая кнопка мыши: левая, правая или средняя?",
            "Welche Maustaste: links, rechts oder Mitte?",
            "Quel bouton de souris : gauche, droit ou milieu ?",
            "¿Qué botón del ratón: izquierdo, derecho o central?",
            "Qual botão do mouse: esquerdo, direito ou meio?",
        ),
        Intent::Mode => pick(
            lang,
            "Which mode: cursor, point, sequence, random, hold or keys?",
            "Какой режим: курсор, точка, серия, случайный, удержание или клавиши?",
            "Welcher Modus: Cursor, Punkt, Sequenz, Zufall, Halten oder Tasten?",
            "Quel mode : curseur, point, séquence, aléatoire, maintien ou touches ?",
            "¿Qué modo: cursor, punto, secuencia, aleatorio, mantener o teclas?",
            "Qual modo: cursor, ponto, sequência, aleatório, segurar ou teclas?",
        ),
        Intent::Point => pick(
            lang,
            "Which coordinates? For example: point 960 540.",
            "Какие координаты? Например: точка 960 540.",
            "Welche Koordinaten? Zum Beispiel: Punkt 960 540.",
            "Quelles coordonnées ? Par exemple : point 960 540.",
            "¿Qué coordenadas? Por ejemplo: punto 960 540.",
            "Quais coordenadas? Por exemplo: ponto 960 540.",
        ),
        Intent::Key => pick(
            lang,
            "Which key? For example: key space.",
            "Какая клавиша? Например: клавиша пробел.",
            "Welche Taste? Zum Beispiel: Taste Leertaste.",
            "Quelle touche ? Par exemple : touche espace.",
            "¿Qué tecla? Por ejemplo: tecla espacio.",
            "Qual tecla? Por exemplo: tecla espaço.",
        ),
        Intent::MultiClick => pick(
            lang,
            "How many clicks per press: 1, 2 or 3?",
            "Сколько кликов за нажатие: 1, 2 или 3?",
            "Wie viele Klicks pro Druck: 1, 2 oder 3?",
            "Combien de clics par appui : 1, 2 ou 3 ?",
            "¿Cuántos clics por pulsación: 1, 2 o 3?",
            "Quantos cliques por pressão: 1, 2 ou 3?",
        ),
        Intent::Hotkey => pick(
            lang,
            "Which hotkey? For example: hotkey ctrl+alt+c.",
            "Какая горячая клавиша? Например: хоткей ctrl+alt+c.",
            "Welches Tastenkürzel? Zum Beispiel: Tastenkürzel ctrl+alt+c.",
            "Quel raccourci ? Par exemple : raccourci ctrl+alt+c.",
            "¿Qué atajo? Por ejemplo: atajo ctrl+alt+c.",
            "Qual atalho? Por exemplo: atalho ctrl+alt+c.",
        ),
        Intent::Language => pick(
            lang,
            "Which language: en, ru, de, fr, es or pt?",
            "Какой язык: en, ru, de, fr, es или pt?",
            "Welche Sprache: en, ru, de, fr, es oder pt?",
            "Quelle langue : en, ru, de, fr, es ou pt ?",
            "¿Qué idioma: en, ru, de, fr, es o pt?",
            "Qual idioma: en, ru, de, fr, es ou pt?",
        ),
        Intent::Theme => pick(
            lang,
            "Which theme? For example: theme ocean.",
            "Какая тема? Например: тема океан.",
            "Welches Design? Zum Beispiel: Thema Ozean.",
            "Quel thème ? Par exemple : thème océan.",
            "¿Qué tema? Por ejemplo: tema océano.",
            "Qual tema? Por exemplo: tema oceano.",
        ),
        Intent::Profile => pick(
            lang,
            "Which profile name?",
            "Какое имя профиля?",
            "Welcher Profilname?",
            "Quel nom de profil ?",
            "¿Qué nombre de perfil?",
            "Qual nome de perfil?",
        ),
        Intent::Simple => pick(
            lang,
            "Simple or advanced layout?",
            "Простой или расширенный интерфейс?",
            "Einfache oder erweiterte Oberfläche?",
            "Interface simple ou avancée ?",
            "¿Interfaz simple o avanzada?",
            "Interface simples ou avançada?",
        ),
        Intent::RandomTheme => pick(
            lang,
            "Should a random theme be picked on startup?",
            "Выбирать случайную тему при запуске?",
            "Soll beim Start ein zufälliges Design gewählt werden?",
            "Faut-il choisir un thème aléatoire au démarrage ?",
            "¿Elegir un tema aleatorio al iniciar?",
            "Escolher um tema aleatório ao iniciar?",
        ),
        Intent::Faster
        | Intent::Slower
        | Intent::Start
        | Intent::Stop
        | Intent::Query
        | Intent::Help
        | Intent::Unknown => pick(
            lang,
            "I need one more detail to do that.",
            "Нужна ещё одна деталь, чтобы это выполнить.",
            "Ich brauche noch eine Angabe dafür.",
            "Il me manque un détail pour cela.",
            "Necesito un dato más para hacerlo.",
            "Preciso de mais um detalhe para isso.",
        ),
    }
    .to_string()
}

pub fn help(lang: Lang) -> String {
    pick(
        lang,
        "I can change settings, for example:\n• speed 12 cps\n• hold 80 ms\n• delay 500 ms\n• limit 100 clicks\n• button right\n• mode sequence\n• point 960 540\n• key space\n• hotkey ctrl+alt+c\n• language de\n• theme ocean\n• simple mode\n• start / stop\n• combine: speed 20 and theme ocean",
        "Я могу менять настройки, например:\n• скорость 12 cps\n• удержание 80 мс\n• задержка 500 мс\n• лимит 100 кликов\n• кнопка правая\n• режим серия\n• точка 960 540\n• клавиша пробел\n• хоткей ctrl+alt+c\n• язык de\n• тема океан\n• простой режим\n• старт / стоп\n• вместе: скорость 20 и тема океан",
        "Ich kann Einstellungen ändern, zum Beispiel:\n• Geschwindigkeit 12 cps\n• Haltezeit 80 ms\n• Verzögerung 500 ms\n• Limit 100 Klicks\n• rechte Maustaste\n• Sequenzmodus\n• Punkt 960 540\n• Taste Leertaste\n• Tastenkürzel ctrl+alt+c\n• Sprache de\n• Thema Ozean\n• einfacher Modus\n• Start / Stopp\n• kombinieren: geschwindigkeit 20 und thema ozean",
        "Je peux modifier des réglages, par exemple :\n• vitesse 12 cps\n• maintien 80 ms\n• délai 500 ms\n• limite 100 clics\n• bouton droit\n• mode séquence\n• point 960 540\n• touche espace\n• raccourci ctrl+alt+c\n• langue de\n• thème océan\n• mode simple\n• démarrer / arrêter\n• combiner : vitesse 20 et thème océan",
        "Puedo cambiar ajustes, por ejemplo:\n• velocidad 12 cps\n• mantener 80 ms\n• retraso 500 ms\n• límite 100 clics\n• botón derecho\n• modo secuencia\n• punto 960 540\n• tecla espacio\n• atajo ctrl+alt+c\n• idioma de\n• tema océano\n• modo simple\n• iniciar / detener\n• combinar: velocidad 20 y tema océano",
        "Posso alterar configurações, por exemplo:\n• velocidade 12 cps\n• segurar 80 ms\n• atraso 500 ms\n• limite 100 cliques\n• botão direito\n• modo sequência\n• ponto 960 540\n• tecla espaço\n• atalho ctrl+alt+c\n• idioma de\n• tema oceano\n• modo simples\n• iniciar / parar\n• combinar: velocidade 20 e tema oceano",
    )
    .to_string()
}

pub fn applied_many(lang: Lang, changes: &[Change]) -> String {
    let details = changes
        .iter()
        .map(|change| applied(lang, change))
        .collect::<Vec<_>>()
        .join(" ");
    fill(
        pick(
            lang,
            "Applied {} changes. {}",
            "Применено изменений: {}. {}",
            "{} Änderungen übernommen. {}",
            "{} modifications appliquées. {}",
            "{} cambios aplicados. {}",
            "{} alterações aplicadas. {}",
        ),
        &[changes.len().to_string(), details],
    )
}

pub fn plan(lang: Lang, changes: &[Change]) -> String {
    let details = changes
        .iter()
        .map(|change| format!("• {}", applied(lang, change)))
        .collect::<Vec<_>>()
        .join("\n");
    fill(
        pick(
            lang,
            "Ready to apply:\n{}",
            "Готово к применению:\n{}",
            "Bereit zum Anwenden:\n{}",
            "Prêt à appliquer :\n{}",
            "Listo para aplicar:\n{}",
            "Pronto para aplicar:\n{}",
        ),
        &[details],
    )
}

pub fn undo_done(lang: Lang) -> String {
    pick(
        lang,
        "Undone. Restored the previous settings.",
        "Отменено. Предыдущие настройки восстановлены.",
        "Rückgängig gemacht. Die vorherigen Einstellungen wurden wiederhergestellt.",
        "Annulé. Les réglages précédents ont été rétablis.",
        "Deshecho. Se restauraron los ajustes anteriores.",
        "Desfeito. As configurações anteriores foram restauradas.",
    )
    .to_string()
}

pub fn nothing_to_undo(lang: Lang) -> String {
    pick(
        lang,
        "Nothing to undo.",
        "Нечего отменять.",
        "Nichts zum Rückgängigmachen.",
        "Rien à annuler.",
        "Nada que deshacer.",
        "Nada para desfazer.",
    )
    .to_string()
}

pub fn bare(lang: Lang) -> String {
    pick(
        lang,
        "I need a setting name for that value, for example “speed 12 cps”. You can also answer my previous question.",
        "Нужно название настройки для этого значения, например «скорость 12 cps». Или ответьте на мой прошлый вопрос.",
        "Ich brauche den Namen der Einstellung, zum Beispiel „Geschwindigkeit 12 cps“. Du kannst auch meine letzte Frage beantworten.",
        "Il me faut le nom du réglage, par exemple « vitesse 12 cps ». Vous pouvez aussi répondre à ma question précédente.",
        "Necesito el nombre del ajuste, por ejemplo «velocidad 12 cps». También puedes responder a mi pregunta anterior.",
        "Preciso do nome da configuração, por exemplo “velocidade 12 cps”. Você também pode responder à minha pergunta anterior.",
    )
    .to_string()
}

pub fn cancelled(lang: Lang) -> String {
    pick(
        lang,
        "Cancelled.",
        "Отменено.",
        "Abgebrochen.",
        "Annulé.",
        "Cancelado.",
        "Cancelado.",
    )
    .to_string()
}

/// Appended when a requested value was outside a setting's allowed range.
pub fn clamped(lang: Lang) -> &'static str {
    pick(
        lang,
        "Adjusted to the allowed range.",
        "Скорректировано до допустимого диапазона.",
        "Auf den erlaubten Bereich angepasst.",
        "Ajusté à la plage autorisée.",
        "Ajustado al rango permitido.",
        "Ajustado ao intervalo permitido.",
    )
}

/// Clickable example commands for an empty chat, in the interface language.
pub fn quick_commands(lang: Lang) -> [&'static str; 4] {
    match lang {
        Lang::En => ["speed 20 cps", "theme ocean", "limit 100", "help"],
        Lang::Ru => ["скорость 20 cps", "тема океан", "лимит 100", "помощь"],
        Lang::De => [
            "geschwindigkeit 20 cps",
            "thema ozean",
            "limit 100",
            "hilfe",
        ],
        Lang::Fr => ["vitesse 20 cps", "thème océan", "limite 100", "aide"],
        Lang::Es => ["velocidad 20 cps", "tema océano", "límite 100", "ayuda"],
        Lang::Pt => ["velocidade 20 cps", "tema oceano", "limite 100", "ajuda"],
    }
}

// Read-only answers. They describe the current state and never mutate it.

pub fn answer_speed(lang: Lang, cps: f64) -> String {
    fill(
        pick(
            lang,
            "Current speed: {} CPS.",
            "Текущая скорость: {} CPS.",
            "Aktuelle Geschwindigkeit: {} CPS.",
            "Vitesse actuelle : {} CPS.",
            "Velocidad actual: {} CPS.",
            "Velocidade atual: {} CPS.",
        ),
        &[number(cps)],
    )
}

pub fn answer_clicks(lang: Lang, session: u64, limit: u64) -> String {
    let session = number(session as f64);
    if limit == 0 {
        fill(
            pick(
                lang,
                "This session: {} clicks.",
                "В этой сессии: {} кликов.",
                "In dieser Sitzung: {} Klicks.",
                "Cette session : {} clics.",
                "Esta sesión: {} clics.",
                "Nesta sessão: {} cliques.",
            ),
            &[session],
        )
    } else {
        fill(
            pick(
                lang,
                "This session: {} of {} clicks.",
                "В этой сессии: {} из {} кликов.",
                "In dieser Sitzung: {} von {} Klicks.",
                "Cette session : {} sur {} clics.",
                "Esta sesión: {} de {} clics.",
                "Nesta sessão: {} de {} cliques.",
            ),
            &[session, number(limit as f64)],
        )
    }
}

pub fn answer_status(lang: Lang, running: bool, starting: bool, cps: f64, session: u64) -> String {
    if starting {
        fill(
            pick(
                lang,
                "Starting at {} CPS after the delay.",
                "Запускаюсь на {} CPS после задержки.",
                "Startet nach der Verzögerung mit {} CPS.",
                "Démarrage à {} CPS après le délai.",
                "Iniciando a {} CPS después del retraso.",
                "Iniciando a {} CPS após o atraso.",
            ),
            &[number(cps)],
        )
    } else if running {
        fill(
            pick(
                lang,
                "Clicking is running at {} CPS ({} clicks this session).",
                "Клики идут на {} CPS ({} кликов в этой сессии).",
                "Das Klicken läuft mit {} CPS ({} Klicks in dieser Sitzung).",
                "Les clics sont en cours à {} CPS ({} clics cette session).",
                "Los clics están activos a {} CPS ({} clics esta sesión).",
                "Os cliques estão ativos a {} CPS ({} cliques nesta sessão).",
            ),
            &[number(cps), number(session as f64)],
        )
    } else {
        pick(
            lang,
            "Clicking is stopped.",
            "Клики остановлены.",
            "Das Klicken ist gestoppt.",
            "Les clics sont arrêtés.",
            "Los clics están detenidos.",
            "Os cliques estão parados.",
        )
        .to_string()
    }
}

pub fn answer_profile(lang: Lang, name: &str) -> String {
    fill(
        pick(
            lang,
            "Active profile: {}.",
            "Активный профиль: {}.",
            "Aktives Profil: {}.",
            "Profil actif : {}.",
            "Perfil activo: {}.",
            "Perfil ativo: {}.",
        ),
        &[name.to_string()],
    )
}

pub fn answer_settings(
    lang: Lang,
    cps: f64,
    hold_ms: f64,
    limit: u64,
    mode: ClickMode,
    button: Button,
) -> String {
    fill(
        pick(
            lang,
            "Speed {} CPS, hold {} ms, limit {}, mode {}, button {}.",
            "Скорость {} CPS, удержание {} мс, лимит {}, режим {}, кнопка {}.",
            "Geschwindigkeit {} CPS, Haltezeit {} ms, Limit {}, Modus {}, Taste {}.",
            "Vitesse {} CPS, maintien {} ms, limite {}, mode {}, bouton {}.",
            "Velocidad {} CPS, mantenimiento {} ms, límite {}, modo {}, botón {}.",
            "Velocidade {} CPS, duração {} ms, limite {}, modo {}, botão {}.",
        ),
        &[
            number(cps),
            number(hold_ms),
            limit_text(lang, limit),
            mode_label(lang, mode).to_string(),
            button_label(lang, button).to_string(),
        ],
    )
}

fn limit_text(lang: Lang, limit: u64) -> String {
    if limit == 0 {
        pick(
            lang,
            "no limit",
            "без лимита",
            "kein Limit",
            "sans limite",
            "sin límite",
            "sem limite",
        )
        .to_string()
    } else {
        number(limit as f64)
    }
}

pub fn mixed_start(lang: Lang) -> String {
    pick(
        lang,
        "I can change settings or start and stop, but not both in one message. Please send the settings first.",
        "Я могу менять настройки или запускать и останавливать, но не всё сразу в одном сообщении. Сначала отправьте настройки.",
        "Ich kann Einstellungen ändern oder starten und stoppen, aber nicht beides in einer Nachricht. Sende zuerst die Einstellungen.",
        "Je peux modifier des réglages ou démarrer et arrêter, mais pas les deux dans un seul message. Envoyez d'abord les réglages.",
        "Puedo cambiar ajustes o iniciar y detener, pero no ambas cosas en un solo mensaje. Envía primero los ajustes.",
        "Posso alterar configurações ou iniciar e parar, mas não as duas coisas numa só mensagem. Envie primeiro as configurações.",
    )
    .to_string()
}

pub fn unknown(lang: Lang) -> String {
    pick(
        lang,
        "I could not map that to a setting. Try “speed 12 cps”, “theme ocean” or “help”.",
        "Не удалось связать это с настройкой. Попробуйте «скорость 12 cps», «тема океан» или «помощь».",
        "Das passt zu keiner Einstellung. Versuche „Geschwindigkeit 12 cps“, „Thema Ozean“ oder „Hilfe“.",
        "Je n'ai pas trouvé le réglage correspondant. Essayez « vitesse 12 cps », « thème océan » ou « aide ».",
        "No encontré el ajuste correspondiente. Prueba «velocidad 12 cps», «tema océano» o «ayuda».",
        "Não encontrei a configuração correspondente. Tente “velocidade 12 cps”, “tema oceano” ou “ajuda”.",
    )
    .to_string()
}

pub fn clarify(lang: Lang, intents: &[Intent]) -> String {
    let labels = intents
        .iter()
        .map(|intent| intent.label(lang))
        .collect::<Vec<_>>()
        .join(", ");
    fill(
        pick(
            lang,
            "I am not sure. Did you mean: {}?",
            "Не уверен. Вы имели в виду: {}?",
            "Ich bin nicht sicher. Meintest du: {}?",
            "Je ne suis pas sûr. Vouliez-vous dire : {} ?",
            "No estoy seguro. ¿Querías decir: {}?",
            "Não tenho certeza. Você quis dizer: {}?",
        ),
        &[labels],
    )
}

pub fn start(lang: Lang) -> String {
    pick(
        lang,
        "Ready to start. Press Start below or reply “yes”; the pointer guard still applies.",
        "Готов начать. Нажмите «Старт» ниже или ответьте «да»; защита курсора всё ещё действует.",
        "Bereit zum Start. Drücke unten auf Start oder antworte „ja“; der Cursor-Schutz gilt weiterhin.",
        "Prêt à démarrer. Cliquez sur Démarrer ci-dessous ou répondez « oui » ; la protection du curseur reste active.",
        "Listo para iniciar. Pulsa Iniciar abajo o responde «sí»; la protección del cursor sigue activa.",
        "Pronto para iniciar. Clique em Iniciar abaixo ou responda “sim”; a proteção do cursor continua válida.",
    )
    .to_string()
}

pub fn starting(lang: Lang) -> String {
    pick(
        lang,
        "Starting.",
        "Запускаю.",
        "Startet.",
        "Démarrage.",
        "Iniciando.",
        "Iniciando.",
    )
    .to_string()
}

pub fn stopping(lang: Lang) -> String {
    pick(
        lang,
        "Stopping.",
        "Останавливаю.",
        "Wird gestoppt.",
        "Arrêt en cours.",
        "Deteniendo.",
        "Parando.",
    )
    .to_string()
}

pub fn not_running(lang: Lang) -> String {
    pick(
        lang,
        "Nothing is running right now.",
        "Сейчас ничего не запущено.",
        "Im Moment läuft nichts.",
        "Rien ne s'exécute pour le moment.",
        "Ahora mismo no hay nada en ejecución.",
        "Nada está em execução agora.",
    )
    .to_string()
}

pub fn profile_missing(lang: Lang, name: &str) -> String {
    fill(
        pick(
            lang,
            "Profile “{}” was not found.",
            "Профиль «{}» не найден.",
            "Profil „{}“ wurde nicht gefunden.",
            "Profil « {} » introuvable.",
            "No se encontró el perfil «{}».",
            "Perfil “{}” não encontrado.",
        ),
        &[name.to_string()],
    )
}

fn number(value: f64) -> String {
    if (value - value.round()).abs() < f64::EPSILON {
        format!("{}", value.round() as i64)
    } else {
        format!("{value}")
    }
}

fn fill(template: &str, args: &[String]) -> String {
    crate::i18n::fill_placeholders(template, args)
}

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::KeyCombo;

    #[test]
    fn every_language_has_text_for_every_intent() {
        for intent in Intent::ALL {
            for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
                let text = ask(lang, intent);
                assert!(!text.is_empty(), "{intent:?} {lang:?}");
                assert!(!text.contains("{}"), "{intent:?} {lang:?}: {text}");
            }
        }
    }

    #[test]
    fn applied_texts_substitute_values() {
        for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
            for change in [
                Change::Cps(12.0),
                Change::HoldMs(80.0),
                Change::Limit(100),
                Change::Point(crate::state::Point::new(960, 540)),
                Change::Key(KeyCombo::SPACE),
                Change::Theme("ocean".into()),
                Change::Profile("gaming".into()),
            ] {
                let text = applied(lang, &change);
                assert!(!text.contains("{}"), "{change:?} {lang:?}: {text}");
                assert!(!text.is_empty());
            }
        }
    }

    #[test]
    fn clarify_lists_localised_labels() {
        let text = clarify(Lang::De, &[Intent::Speed, Intent::Theme]);
        assert!(text.contains("Geschwindigkeit"));
        assert!(text.contains("Design"));
    }
}
