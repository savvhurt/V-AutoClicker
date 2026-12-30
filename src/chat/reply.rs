//! Template replies. The assistant never invents free-form text: every answer
//! is a fixed sentence in the interface language, with the parsed values
//! substituted into it.

use crate::i18n::{self, Key, Lang};
use crate::state::{Button, ClickMode};

use super::intent::{Change, Intent, button_label, language_label, mode_label, theme_label};
use super::{format_number as number, pick};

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
        Change::DurationSecs(0) => pick(
            lang,
            "Session time limit removed.",
            "Лимит времени сессии снят.",
            "Zeitlimit der Sitzung entfernt.",
            "Limite de temps de la session supprimée.",
            "Límite de tiempo de la sesión eliminado.",
            "Limite de tempo da sessão removido.",
        )
        .to_string(),
        Change::DurationSecs(value) => fill(
            pick(
                lang,
                "Session time limit set to {} seconds.",
                "Лимит времени сессии: {} секунд.",
                "Zeitlimit der Sitzung auf {} Sekunden gesetzt.",
                "Limite de temps de la session réglée à {} secondes.",
                "Límite de tiempo de la sesión ajustado a {} segundos.",
                "Limite de tempo da sessão definido para {} segundos.",
            ),
            &[value.to_string()],
        ),
        Change::InterfaceScale(scale) => fill(
            pick(
                lang,
                "Interface scale set to {}.",
                "Масштаб интерфейса: {}.",
                "Oberflächenskalierung auf {} gesetzt.",
                "Échelle de l'interface réglée sur {}.",
                "Escala de la interfaz ajustada a {}.",
                "Escala da interface definida como {}.",
            ),
            &[scale_text(lang, *scale)],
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
            "Unified layout enabled.",
            "Единый интерфейс включён.",
            "Einheitliche Oberfläche aktiviert.",
            "Interface unifiée activée.",
            "Interfaz unificada activada.",
            "Interface unificada ativada.",
        )
        .to_string(),
        Change::ClearHistory => i18n::tr(lang, Key::SessionCleared).to_string(),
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
        Intent::Duration => pick(
            lang,
            "How many seconds should the session run? Use 0 for no limit. For example: time limit 60 s.",
            "Сколько секунд должна длиться сессия? 0 — без лимита. Например: лимит времени 60 с.",
            "Wie viele Sekunden soll die Sitzung laufen? 0 bedeutet kein Limit. Zum Beispiel: Zeitlimit 60 s.",
            "Combien de secondes doit durer la session ? 0 pour aucune limite. Par exemple : limite de temps 60 s.",
            "¿Cuántos segundos debe durar la sesión? 0 para sin límite. Por ejemplo: límite de tiempo 60 s.",
            "Quantos segundos a sessão deve durar? 0 para sem limite. Por exemplo: limite de tempo 60 s.",
        ),
        Intent::InterfaceScale => pick(
            lang,
            "What interface scale percentage? For example: interface scale 125%. Use 0 for Auto.",
            "Какой масштаб интерфейса в процентах? Например: масштаб интерфейса 125%. 0 — Авто.",
            "Welche Oberflächenskalierung in Prozent? Zum Beispiel: Oberflächenskalierung 125 %. 0 bedeutet Auto.",
            "Quelle échelle d'interface en pourcentage ? Par exemple : échelle de l'interface 125 %. 0 pour Auto.",
            "¿Qué escala de interfaz en porcentaje? Por ejemplo: escala de la interfaz 125 %. 0 para Auto.",
            "Qual escala da interface em porcentagem? Por exemplo: escala da interface 125%. 0 para Auto.",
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
            "Simple or unified layout?",
            "Простой или единый интерфейс?",
            "Einfache oder einheitliche Oberfläche?",
            "Interface simple ou unifiée ?",
            "¿Interfaz simple o unificada?",
            "Interface simples ou unificada?",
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
        | Intent::Pause
        | Intent::Resume
        | Intent::Start
        | Intent::Stop
        | Intent::ClearHistory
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
        "I work fully offline. I can change settings, for example:\n• speed 12 cps\n• hold 80 ms\n• delay 500 ms\n• limit 100 clicks\n• time limit 60 s\n• interface scale 125%\n• button right\n• mode sequence\n• point 960 540\n• key space\n• hotkey ctrl+alt+c\n• language de\n• theme ocean\n• simple mode / unified mode\n• clear history\n• start / pause / resume / stop\n• combine: speed 20 and theme ocean\n\nI can also answer questions:\n• show my settings\n• explain my settings\n• diagnostics / what is wrong\n• what is the current speed\n• is it running / how many clicks\n\nUse undo to restore the previous settings or cancel to drop a pending question. The buttons below run common actions in one click.",
        "Я работаю полностью офлайн. Могу менять настройки, например:\n• скорость 12 cps\n• удержание 80 мс\n• задержка 500 мс\n• лимит 100 кликов\n• лимит времени 60 с\n• масштаб интерфейса 125%\n• кнопка правая\n• режим серия\n• точка 960 540\n• клавиша пробел\n• хоткей ctrl+alt+c\n• язык de\n• тема океан\n• простой режим / единый режим\n• очистить историю\n• старт / пауза / продолжить / стоп\n• вместе: скорость 20 и тема океан\n\nЕщё я отвечаю на вопросы:\n• покажи мои настройки\n• объясни мои настройки\n• диагностика / что не работает\n• какая текущая скорость\n• работает ли кликание / сколько кликов\n\nКоманда «отмена» возвращает прошлые настройки, а «отмени» убирает незавершённый вопрос. Кнопки ниже запускают частые действия в один клик.",
        "Ich arbeite vollständig offline. Ich kann Einstellungen ändern, zum Beispiel:\n• Geschwindigkeit 12 cps\n• Haltezeit 80 ms\n• Verzögerung 500 ms\n• Limit 100 Klicks\n• Zeitlimit 60 s\n• Oberflächenskalierung 125 %\n• rechte Maustaste\n• Sequenzmodus\n• Punkt 960 540\n• Taste Leertaste\n• Tastenkürzel ctrl+alt+c\n• Sprache de\n• Thema Ozean\n• einfacher / einheitlicher Modus\n• Verlauf löschen\n• Start / Pause / Fortsetzen / Stopp\n• kombinieren: geschwindigkeit 20 und thema ozean\n\nIch beantworte auch Fragen:\n• zeige meine Einstellungen\n• erkläre meine Einstellungen\n• Diagnose / was ist falsch\n• wie ist die aktuelle Geschwindigkeit\n• läuft das Klicken / wie viele Klicks\n\nMit „Undo“ stellst du die vorherigen Einstellungen wieder her, mit „Abbrechen“ verwirfst du eine offene Frage. Die Schaltflächen unten führen häufige Aktionen mit einem Klick aus.",
        "Je fonctionne entièrement hors ligne. Je peux modifier des réglages, par exemple :\n• vitesse 12 cps\n• maintien 80 ms\n• délai 500 ms\n• limite 100 clics\n• limite de temps 60 s\n• échelle de l'interface 125 %\n• bouton droit\n• mode séquence\n• point 960 540\n• touche espace\n• raccourci ctrl+alt+c\n• langue de\n• thème océan\n• mode simple / mode unifié\n• effacer l'historique\n• démarrer / pause / reprendre / arrêter\n• combiner : vitesse 20 et thème océan\n\nJe réponds aussi aux questions :\n• montre mes paramètres\n• explique mes paramètres\n• diagnostic / qu'est-ce qui ne va pas\n• quelle est la vitesse actuelle\n• est-ce que ça clique / combien de clics\n\n« Annuler » restaure les réglages précédents et « abandonner » écarte une question en attente. Les boutons ci-dessous lancent les actions courantes en un clic.",
        "Funciono completamente sin conexión. Puedo cambiar ajustes, por ejemplo:\n• velocidad 12 cps\n• mantener 80 ms\n• retraso 500 ms\n• límite 100 clics\n• límite de tiempo 60 s\n• escala de la interfaz 125 %\n• botón derecho\n• modo secuencia\n• punto 960 540\n• tecla espacio\n• atajo ctrl+alt+c\n• idioma de\n• tema océano\n• modo simple / modo unificado\n• borrar historial\n• iniciar / pausa / reanudar / detener\n• combinar: velocidad 20 y tema océano\n\nTambién respondo preguntas:\n• muestra mis ajustes\n• explica mis ajustes\n• diagnóstico / qué está mal\n• cuál es la velocidad actual\n• está funcionando / cuántos clics\n\n«Deshacer» restaura los ajustes anteriores y «cancelar» descarta una pregunta pendiente. Los botones de abajo ejecutan acciones frecuentes con un clic.",
        "Funciono totalmente offline. Posso alterar configurações, por exemplo:\n• velocidade 12 cps\n• duração 80 ms\n• atraso 500 ms\n• limite 100 cliques\n• limite de tempo 60 s\n• escala da interface 125%\n• botão direito\n• modo sequência\n• ponto 960 540\n• tecla espaço\n• atalho ctrl+alt+c\n• idioma de\n• tema oceano\n• modo simples / modo unificado\n• limpar histórico\n• iniciar / pausar / continuar / parar\n• combinar: velocidade 20 e tema oceano\n\nTambém respondo a perguntas:\n• mostre minhas configurações\n• explique minhas configurações\n• diagnóstico / o que está errado\n• qual é a velocidade atual\n• está a funcionar / quantos cliques\n\n«Desfazer» restaura as configurações anteriores e «cancelar» descarta uma pergunta pendente. Os botões abaixo executam ações comuns com um clique.",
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

pub fn answer_status(
    lang: Lang,
    running: bool,
    starting: bool,
    paused: bool,
    cps: f64,
    session: u64,
) -> String {
    if paused {
        pick(
            lang,
            "Clicking is paused.",
            "Клики на паузе.",
            "Das Klicken ist pausiert.",
            "Les clics sont en pause.",
            "Los clics están en pausa.",
            "Os cliques estão em pausa.",
        )
        .to_string()
    } else if starting {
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

pub fn answer_settings(lang: Lang, info: &SettingsDetails) -> String {
    let layout = if info.simple {
        i18n::tr(lang, Key::ModeSimple)
    } else {
        i18n::tr(lang, Key::ModeUnified)
    };
    let mut parts = vec![
        format!("{} {} CPS", i18n::tr(lang, Key::RowSpeed), number(info.cps)),
        format!(
            "{} {} ms",
            i18n::tr(lang, Key::RowHold),
            number(info.hold_ms)
        ),
        format!(
            "{} {}%",
            i18n::tr(lang, Key::RowJitter),
            number(info.jitter_pct)
        ),
        format!(
            "{} {} ms",
            i18n::tr(lang, Key::RowDelay),
            number(info.delay_ms)
        ),
        format!(
            "{} {}",
            i18n::tr(lang, Key::RowLimit),
            limit_text(lang, info.limit)
        ),
        format!(
            "{} {}",
            i18n::tr(lang, Key::RowDuration),
            duration_text(lang, info.duration_secs)
        ),
        format!("{} {}", i18n::tr(lang, Key::RowMulti), info.multi_click),
        format!(
            "{} {}",
            i18n::tr(lang, Key::TabMode),
            mode_label(lang, info.mode)
        ),
        format!(
            "{} {}",
            i18n::tr(lang, Key::RowButton),
            button_label(lang, info.button)
        ),
        format!("{} {}", i18n::tr(lang, Key::RowProfile), info.profile),
        format!("{} {}", i18n::tr(lang, Key::RowTheme), info.theme),
        format!("{} {}", i18n::tr(lang, Key::RowLanguage), info.language),
        format!("{} {}", i18n::tr(lang, Key::TabHotkeys), info.hotkey),
        format!(
            "{} {}",
            pick(
                lang,
                "layout",
                "интерфейс",
                "Oberfläche",
                "interface",
                "interfaz",
                "interface"
            ),
            layout
        ),
        format!(
            "{} {}",
            i18n::tr(lang, Key::RowInterfaceScale),
            scale_text(lang, info.interface_scale)
        ),
    ];
    if info.high_contrast {
        parts.push(format!(
            "{} {}",
            i18n::tr(lang, Key::RowHighContrast),
            pick(lang, "on", "вкл", "ein", "activé", "activado", "ativado")
        ));
    }
    parts.join(" · ")
}

fn duration_text(lang: Lang, duration_secs: u64) -> String {
    if duration_secs == 0 {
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
        format!(
            "{} {}",
            number(duration_secs as f64),
            i18n::tr(lang, Key::UnitSeconds)
        )
    }
}

fn scale_text(lang: Lang, scale: f32) -> String {
    if scale <= 0.0 {
        i18n::tr(lang, Key::ScaleAuto).to_string()
    } else {
        format!("{}%", number(f64::from(scale) * 100.0))
    }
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

pub struct SettingsDetails {
    pub cps: f64,
    pub hold_ms: f64,
    pub jitter_pct: f64,
    pub delay_ms: f64,
    pub limit: u64,
    pub duration_secs: u64,
    pub multi_click: u8,
    pub mode: ClickMode,
    pub button: Button,
    pub target: Option<(i32, i32)>,
    pub point_count: usize,
    pub point_interval_ms: u32,
    pub random_interval_ms: u32,
    pub key: String,
    pub hotkey: String,
    pub hold_hotkey: String,
    pub profile: String,
    pub theme: String,
    pub language: String,
    pub simple: bool,
    pub high_contrast: bool,
    pub interface_scale: f32,
    pub running: bool,
    pub starting: bool,
    pub paused: bool,
    pub session_clicks: u64,
}

fn mode_explanation(lang: Lang, info: &SettingsDetails) -> String {
    let button = button_label(lang, info.button);
    match info.mode {
        ClickMode::Cursor => fill(
            pick(
                lang,
                "clicks at the cursor position with the {} button",
                "кликает в позиции курсора кнопкой «{}»",
                "klickt an der Cursorposition mit der Taste „{}“",
                "clique à la position du curseur avec le bouton « {} »",
                "hace clic en la posición del cursor con el botón «{}»",
                "clica na posição do cursor com o botão «{}»",
            ),
            &[button.to_string()],
        ),
        ClickMode::Point => match info.target {
            Some((x, y)) => fill(
                pick(
                    lang,
                    "clicks at point {}, {} with the {} button",
                    "кликает в точке {}, {} кнопкой «{}»",
                    "klickt am Punkt {}, {} mit der Taste „{}“",
                    "clique au point {}, {} avec le bouton « {} »",
                    "hace clic en el punto {}, {} con el botón «{}»",
                    "clica no ponto {}, {} com o botão «{}»",
                ),
                &[x.to_string(), y.to_string(), button.to_string()],
            ),
            None => pick(
                lang,
                "clicks at a fixed target point",
                "кликает в заданной точке",
                "klickt an einem festen Zielpunkt",
                "clique à un point cible fixe",
                "hace clic en un punto fijo",
                "clica num ponto fixo",
            )
            .to_string(),
        },
        ClickMode::Sequence => fill(
            pick(
                lang,
                "cycles through {} points every {} ms with the {} button",
                "обходит {} точек с шагом {} мс кнопкой «{}»",
                "durchläuft {} Punkte alle {} ms mit der Taste „{}“",
                "parcourt {} points toutes les {} ms avec le bouton « {} »",
                "recorre {} puntos cada {} ms con el botón «{}»",
                "percorre {} pontos a cada {} ms com o botão «{}»",
            ),
            &[
                info.point_count.to_string(),
                info.point_interval_ms.to_string(),
                button.to_string(),
            ],
        ),
        ClickMode::Random => fill(
            pick(
                lang,
                "clicks at random points in the area every {} ms with the {} button",
                "кликает в случайных точках области каждые {} мс кнопкой «{}»",
                "klickt alle {} ms an zufälligen Punkten im Bereich mit der Taste „{}“",
                "clique à des points aléatoires de la zone toutes les {} ms avec le bouton « {} »",
                "hace clic en puntos aleatorios del área cada {} ms con el botón «{}»",
                "clica em pontos aleatórios da área a cada {} ms com o botão «{}»",
            ),
            &[info.random_interval_ms.to_string(), button.to_string()],
        ),
        ClickMode::Hold => fill(
            pick(
                lang,
                "holds the {} button down until stopped",
                "удерживает кнопку «{}» до остановки",
                "hält die Taste „{}“ bis zum Stopp gedrückt",
                "maintient le bouton « {} » enfoncé jusqu'à l'arrêt",
                "mantiene pulsado el botón «{}» hasta detenerlo",
                "mantém o botão «{}» pressionado até parar",
            ),
            &[button.to_string()],
        ),
        ClickMode::Keys => fill(
            pick(
                lang,
                "repeats the key {}",
                "повторяет клавишу {}",
                "wiederholt die Taste {}",
                "répète la touche {}",
                "repite la tecla {}",
                "repete a tecla {}",
            ),
            std::slice::from_ref(&info.key),
        ),
    }
}

/// Explains the current setup in plain language without changing anything.
pub fn answer_explain(lang: Lang, info: &SettingsDetails) -> String {
    let status = if info.paused {
        pick(
            lang,
            "paused",
            "на паузе",
            "pausiert",
            "en pause",
            "en pausa",
            "em pausa",
        )
    } else if info.starting {
        pick(
            lang,
            "starting",
            "запускается",
            "startet",
            "démarre",
            "iniciando",
            "iniciando",
        )
    } else if info.running {
        pick(
            lang,
            "clicking",
            "кликает",
            "klickt",
            "clique",
            "haciendo clic",
            "a clicar",
        )
    } else {
        pick(
            lang,
            "stopped",
            "остановлено",
            "gestoppt",
            "arrêté",
            "detenido",
            "parado",
        )
    };
    let header = fill(
        pick(
            lang,
            "Current setup ({}): profile “{}”, theme “{}”.",
            "Текущие настройки ({}): профиль «{}», тема «{}».",
            "Aktuelle Einstellungen ({}): Profil „{}“, Design „{}“.",
            "Réglages actuels ({}) : profil « {} », thème « {} ».",
            "Ajustes actuales ({}): perfil «{}», tema «{}».",
            "Configurações atuais ({}): perfil “{}”, tema “{}”.",
        ),
        &[status.to_string(), info.profile.clone(), info.theme.clone()],
    );
    let limit_value = limit_text(lang, info.limit);
    let duration_value = duration_text(lang, info.duration_secs);
    let mode = mode_label(lang, info.mode);
    let mode_line = fill(
        pick(
            lang,
            "• {}: {} — {}",
            "• {}: {} — {}",
            "• {}: {} — {}",
            "• {} : {} — {}",
            "• {}: {} — {}",
            "• {}: {} — {}",
        ),
        &[
            i18n::tr(lang, Key::TabMode).to_string(),
            mode.to_string(),
            mode_explanation(lang, info),
        ],
    );
    let hotkey_line = if info.hold_hotkey.trim().is_empty() {
        fill(
            pick(
                lang,
                "• {}: {} (hold key: none)",
                "• {}: {} (клавиша удержания: нет)",
                "• {}: {} (Halte-Taste: keine)",
                "• {} : {} (touche de maintien : aucune)",
                "• {}: {} (tecla de mantener: ninguna)",
                "• {}: {} (tecla de segurar: nenhuma)",
            ),
            &[
                i18n::tr(lang, Key::TabHotkeys).to_string(),
                info.hotkey.clone(),
            ],
        )
    } else {
        fill(
            pick(
                lang,
                "• {}: {} · hold: {}",
                "• {}: {} · удержание: {}",
                "• {}: {} · Halten: {}",
                "• {} : {} · maintien : {}",
                "• {}: {} · mantener: {}",
                "• {}: {} · segurar: {}",
            ),
            &[
                i18n::tr(lang, Key::TabHotkeys).to_string(),
                info.hotkey.clone(),
                info.hold_hotkey.clone(),
            ],
        )
    };
    let layout = if info.simple {
        i18n::tr(lang, Key::ModeSimple)
    } else {
        i18n::tr(lang, Key::ModeUnified)
    };
    let mut footer = fill(
        pick(
            lang,
            "• {}: {} · {}: {}",
            "• {}: {} · {}: {}",
            "• {}: {} · {}: {}",
            "• {} : {} · {} : {}",
            "• {}: {} · {}: {}",
            "• {}: {} · {}: {}",
        ),
        &[
            i18n::tr(lang, Key::RowLanguage).to_string(),
            info.language.clone(),
            pick(
                lang,
                "layout",
                "интерфейс",
                "Oberfläche",
                "interface",
                "interfaz",
                "interface",
            )
            .to_string(),
            layout.to_string(),
        ],
    );
    if info.high_contrast {
        footer.push_str(&format!(
            " · {}: {}",
            i18n::tr(lang, Key::RowHighContrast),
            pick(lang, "on", "вкл", "ein", "activé", "activado", "ativado")
        ));
    }
    footer.push_str(&format!(
        " · {}: {}",
        i18n::tr(lang, Key::RowInterfaceScale),
        scale_text(lang, info.interface_scale)
    ));
    footer.push_str(&format!(
        " · {}: {}",
        i18n::tr(lang, Key::MetricSession),
        number(info.session_clicks as f64)
    ));
    let lines = [
        header,
        format!(
            "• {}: {} CPS — {}",
            i18n::tr(lang, Key::RowSpeed),
            number(info.cps),
            pick(
                lang,
                "clicks per second; higher is faster",
                "кликов в секунду; чем больше, тем быстрее",
                "Klicks pro Sekunde; höher ist schneller",
                "clics par seconde ; plus haut est plus rapide",
                "clics por segundo; más alto es más rápido",
                "cliques por segundo; quanto maior, mais rápido",
            )
        ),
        format!(
            "• {}: {} ms — {}",
            i18n::tr(lang, Key::RowHold),
            number(info.hold_ms),
            pick(
                lang,
                "how long the button stays pressed",
                "сколько кнопка остаётся нажатой",
                "wie lange die Taste gedrückt bleibt",
                "durée pendant laquelle le bouton reste enfoncé",
                "cuánto tiempo permanece pulsado el botón",
                "quanto tempo o botão fica pressionado",
            )
        ),
        format!(
            "• {}: {}% — {}",
            i18n::tr(lang, Key::RowJitter),
            number(info.jitter_pct),
            pick(
                lang,
                "random variation of each interval",
                "случайный разброс каждого интервала",
                "zufällige Streuung jedes Intervalls",
                "variation aléatoire de chaque intervalle",
                "variación aleatoria de cada intervalo",
                "variação aleatória de cada intervalo",
            )
        ),
        format!(
            "• {}: {} ms — {}",
            i18n::tr(lang, Key::RowDelay),
            number(info.delay_ms),
            pick(
                lang,
                "wait before the first click",
                "пауза перед первым кликом",
                "Wartezeit vor dem ersten Klick",
                "attente avant le premier clic",
                "espera antes del primer clic",
                "espera antes do primeiro clique",
            )
        ),
        format!(
            "• {}: {} — {}",
            i18n::tr(lang, Key::RowLimit),
            limit_value,
            pick(
                lang,
                "session click limit",
                "лимит кликов за сессию",
                "Klicklimit pro Sitzung",
                "limite de clics par session",
                "límite de clics por sesión",
                "limite de cliques por sessão",
            )
        ),
        format!(
            "• {}: {} — {}",
            i18n::tr(lang, Key::RowDuration),
            duration_value,
            pick(
                lang,
                "session time limit",
                "лимит времени сессии",
                "Zeitlimit pro Sitzung",
                "limite de temps par session",
                "límite de tiempo por sesión",
                "limite de tempo por sessão",
            )
        ),
        format!(
            "• {}: {} — {}",
            i18n::tr(lang, Key::RowMulti),
            info.multi_click,
            pick(
                lang,
                "clicks per pulse",
                "кликов за импульс",
                "Klicks pro Impuls",
                "clics par impulsion",
                "clics por pulso",
                "cliques por pulso",
            )
        ),
        format!(
            "• {}: {} — {}",
            i18n::tr(lang, Key::RowButton),
            button_label(lang, info.button),
            pick(
                lang,
                "mouse button used for clicking",
                "кнопка мыши для кликов",
                "Maustaste für das Klicken",
                "bouton de souris utilisé",
                "botón del ratón usado",
                "botão do rato usado",
            )
        ),
        mode_line,
        hotkey_line,
        footer,
        pick(
            lang,
            "Ask “diagnostics” if clicking does not start.",
            "Спросите «диагностика», если клики не запускаются.",
            "Frage „Diagnose“, wenn das Klicken nicht startet.",
            "Demandez « diagnostic » si les clics ne démarrent pas.",
            "Pregunta «diagnóstico» si los clics no empiezan.",
            "Pergunte “diagnóstico” se os cliques não iniciarem.",
        )
        .to_string(),
    ];
    lines.join("\n")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiagnosticLevel {
    Ok,
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DiagnosticKind {
    Version(String),
    Platform(String),
    Display {
        session: String,
        available: bool,
    },
    Daemon {
        online: bool,
        error: Option<String>,
    },
    Protocol {
        current: u32,
        expected: u32,
    },
    Clicking {
        enabled: bool,
        starting: bool,
    },
    UinputAccess {
        accessible: bool,
    },
    UinputModule {
        loaded: bool,
    },
    UdevRule {
        present: bool,
    },
    InputRule {
        present: bool,
    },
    Config {
        path: String,
        writable: bool,
    },
    Hotkey {
        backend: String,
        fallback: Option<String>,
        error: Option<String>,
    },
    Session {
        profile: String,
        cps: f64,
        clicks: u64,
        limit: u64,
    },
    Elevation {
        elevated: bool,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct DiagnosticItem {
    pub level: DiagnosticLevel,
    pub kind: DiagnosticKind,
}

fn diagnostic_label(lang: Lang, level: DiagnosticLevel) -> &'static str {
    match level {
        DiagnosticLevel::Ok => "OK",
        DiagnosticLevel::Warn => pick(
            lang,
            "WARN",
            "ВНИМАНИЕ",
            "WARNUNG",
            "ATTENTION",
            "AVISO",
            "AVISO",
        ),
        DiagnosticLevel::Fail => pick(lang, "FAIL", "ОШИБКА", "FEHLER", "ERREUR", "ERROR", "ERRO"),
    }
}

pub fn answer_diagnostics(lang: Lang, items: &[DiagnosticItem]) -> String {
    let mut lines = vec![format!(
        "{}:",
        pick(
            lang,
            "Diagnostics",
            "Диагностика",
            "Diagnose",
            "Diagnostic",
            "Diagnóstico",
            "Diagnóstico",
        )
    )];
    for item in items {
        let text = match &item.kind {
            DiagnosticKind::Version(version) => fill(
                pick(
                    lang,
                    "version {}",
                    "версия {}",
                    "Version {}",
                    "version {}",
                    "versión {}",
                    "versão {}",
                ),
                std::slice::from_ref(version),
            ),
            DiagnosticKind::Platform(platform) => fill(
                pick(
                    lang,
                    "platform: {}",
                    "платформа: {}",
                    "Plattform: {}",
                    "plateforme : {}",
                    "plataforma: {}",
                    "plataforma: {}",
                ),
                std::slice::from_ref(platform),
            ),
            DiagnosticKind::Display { session, available } => {
                if *available {
                    fill(
                        pick(
                            lang,
                            "display session: {}",
                            "графическая сессия: {}",
                            "Grafiksitzung: {}",
                            "session graphique : {}",
                            "sesión gráfica: {}",
                            "sessão gráfica: {}",
                        ),
                        std::slice::from_ref(session),
                    )
                } else {
                    fill(
                        pick(
                            lang,
                            "no DISPLAY or WAYLAND_DISPLAY (session type: {}); start the app from a desktop session",
                            "нет DISPLAY или WAYLAND_DISPLAY (тип сессии: {}); запускайте приложение из графической сессии",
                            "kein DISPLAY oder WAYLAND_DISPLAY (Sitzungstyp: {}); starte die App aus einer Desktop-Sitzung",
                            "ni DISPLAY ni WAYLAND_DISPLAY (type de session : {}) ; lancez l'application depuis une session graphique",
                            "no hay DISPLAY ni WAYLAND_DISPLAY (tipo de sesión: {}); inicia la aplicación desde una sesión gráfica",
                            "sem DISPLAY nem WAYLAND_DISPLAY (tipo de sessão: {}); inicie o aplicativo numa sessão gráfica",
                        ),
                        std::slice::from_ref(session),
                    )
                }
            }
            DiagnosticKind::Daemon { online, error } => {
                if *online {
                    pick(
                        lang,
                        "control daemon is running",
                        "демон управления запущен",
                        "Steuerungsdaemon läuft",
                        "le démon de contrôle fonctionne",
                        "el daemon de control está activo",
                        "o daemon de controlo está ativo",
                    )
                    .to_string()
                } else if let Some(error) = error {
                    fill(
                        pick(
                            lang,
                            "control daemon is not reachable: {}",
                            "демон управления недоступен: {}",
                            "Steuerungsdaemon nicht erreichbar: {}",
                            "démon de contrôle injoignable : {}",
                            "daemon de control inaccesible: {}",
                            "daemon de controlo inacessível: {}",
                        ),
                        std::slice::from_ref(error),
                    )
                } else {
                    pick(
                        lang,
                        "control daemon is not running; start clicking once or run “v-autoclicker status”",
                        "демон управления не запущен; начните кликать или выполните «v-autoclicker status»",
                        "Steuerungsdaemon läuft nicht; starte das Klicken einmal oder führe „v-autoclicker status“ aus",
                        "le démon de contrôle ne fonctionne pas ; démarrez les clics ou exécutez « v-autoclicker status »",
                        "el daemon de control no está activo; inicia los clics o ejecuta «v-autoclicker status»",
                        "o daemon de controlo não está ativo; inicie os cliques ou execute “v-autoclicker status”",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::Protocol { current, expected } => {
                if current >= expected {
                    fill(
                        pick(
                            lang,
                            "daemon protocol {} (expected {})",
                            "протокол демона {} (ожидается {})",
                            "Daemon-Protokoll {} (erwartet {})",
                            "protocole du démon {} (attendu {})",
                            "protocolo del daemon {} (esperado {})",
                            "protocolo do daemon {} (esperado {})",
                        ),
                        &[current.to_string(), expected.to_string()],
                    )
                } else {
                    fill(
                        pick(
                            lang,
                            "daemon protocol {} is older than {}; restart the app or run “v-autoclicker quit”",
                            "протокол демона {} старее {}; перезапустите приложение или выполните «v-autoclicker quit»",
                            "Daemon-Protokoll {} ist älter als {}; starte die App neu oder führe „v-autoclicker quit“ aus",
                            "le protocole du démon {} est plus ancien que {} ; redémarrez l'application ou exécutez « v-autoclicker quit »",
                            "el protocolo del daemon {} es anterior a {}; reinicia la aplicación o ejecuta «v-autoclicker quit»",
                            "o protocolo do daemon {} é anterior a {}; reinicie o aplicativo ou execute “v-autoclicker quit”",
                        ),
                        &[current.to_string(), expected.to_string()],
                    )
                }
            }
            DiagnosticKind::Clicking { enabled, starting } => {
                if *starting {
                    pick(
                        lang,
                        "clicking is waiting for the start delay",
                        "клики ждут задержки старта",
                        "Klicken wartet auf die Startverzögerung",
                        "les clics attendent le délai de démarrage",
                        "los clics esperan el retraso de inicio",
                        "os cliques aguardam o atraso inicial",
                    )
                    .to_string()
                } else if *enabled {
                    pick(
                        lang,
                        "clicking is running",
                        "клики идут",
                        "Klicken läuft",
                        "les clics sont en cours",
                        "los clics están activos",
                        "os cliques estão ativos",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "clicking is stopped",
                        "клики остановлены",
                        "Klicken ist gestoppt",
                        "les clics sont arrêtés",
                        "los clics están detenidos",
                        "os cliques estão parados",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::UinputAccess { accessible } => {
                if *accessible {
                    pick(
                        lang,
                        "/dev/uinput is readable and writable",
                        "/dev/uinput доступен для чтения и записи",
                        "/dev/uinput ist les- und schreibbar",
                        "/dev/uinput est lisible et modifiable",
                        "/dev/uinput se puede leer y escribir",
                        "/dev/uinput pode ser lido e escrito",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "cannot write to /dev/uinput; add a udev rule granting your user access (for example 99-uinput.rules with GROUP=\"input\", MODE=\"0660\"), join the input group, or run as root, then log in again",
                        "нет доступа на запись в /dev/uinput; добавьте udev-правило для вашего пользователя (например 99-uinput.rules с GROUP=\"input\", MODE=\"0660\"), добавьте себя в группу input или запустите от root и войдите заново",
                        "kein Schreibzugriff auf /dev/uinput; füge eine udev-Regel hinzu (z. B. 99-uinput.rules mit GROUP=\"input\", MODE=\"0660\"), tritt der Gruppe input bei oder starte als root und melde dich neu an",
                        "impossible d'écrire dans /dev/uinput ; ajoutez une règle udev (par exemple 99-uinput.rules avec GROUP=\"input\", MODE=\"0660\"), rejoignez le groupe input ou lancez en root, puis reconnectez-vous",
                        "no se puede escribir en /dev/uinput; añade una regla udev (por ejemplo 99-uinput.rules con GROUP=\"input\", MODE=\"0660\"), únete al grupo input o ejecuta como root y vuelve a iniciar sesión",
                        "não é possível escrever em /dev/uinput; adicione uma regra udev (por exemplo 99-uinput.rules com GROUP=\"input\", MODE=\"0660\"), entre no grupo input ou execute como root e faça login novamente",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::UinputModule { loaded } => {
                if *loaded {
                    pick(
                        lang,
                        "uinput kernel module is loaded",
                        "модуль ядра uinput загружен",
                        "Kernelmodul uinput ist geladen",
                        "le module noyau uinput est chargé",
                        "el módulo del núcleo uinput está cargado",
                        "o módulo do kernel uinput está carregado",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "uinput kernel module does not appear loaded; run “sudo modprobe uinput” or add uinput to /etc/modules-load.d/",
                        "модуль ядра uinput не загружен; выполните «sudo modprobe uinput» или добавьте uinput в /etc/modules-load.d/",
                        "Kernelmodul uinput scheint nicht geladen; führe „sudo modprobe uinput“ aus oder trage uinput in /etc/modules-load.d/ ein",
                        "le module noyau uinput ne semble pas chargé ; exécutez « sudo modprobe uinput » ou ajoutez uinput à /etc/modules-load.d/",
                        "el módulo del núcleo uinput no parece cargado; ejecuta «sudo modprobe uinput» o añade uinput a /etc/modules-load.d/",
                        "o módulo do kernel uinput não parece carregado; execute “sudo modprobe uinput” ou adicione uinput a /etc/modules-load.d/",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::UdevRule { present } => {
                if *present {
                    pick(
                        lang,
                        "uinput udev rule found",
                        "udev-правило для uinput найдено",
                        "udev-Regel für uinput gefunden",
                        "règle udev pour uinput trouvée",
                        "regla udev de uinput encontrada",
                        "regra udev do uinput encontrada",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "no 99-v-autoclicker-uinput.rules found in /etc/udev/rules.d or /usr/lib/udev/rules.d; install the package rule or allow the input group",
                        "не найдено 99-v-autoclicker-uinput.rules в /etc/udev/rules.d или /usr/lib/udev/rules.d; установите правило из пакета или разрешите группу input",
                        "keine 99-v-autoclicker-uinput.rules in /etc/udev/rules.d oder /usr/lib/udev/rules.d gefunden; installiere die Regel aus dem Paket oder erlaube die Gruppe input",
                        "aucune règle 99-v-autoclicker-uinput.rules dans /etc/udev/rules.d ou /usr/lib/udev/rules.d ; installez la règle du paquet ou autorisez le groupe input",
                        "no se encontró 99-v-autoclicker-uinput.rules en /etc/udev/rules.d o /usr/lib/udev/rules.d; instala la regla del paquete o permite el grupo input",
                        "nenhuma 99-v-autoclicker-uinput.rules em /etc/udev/rules.d ou /usr/lib/udev/rules.d; instale a regra do pacote ou permita o grupo input",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::InputRule { present } => {
                if *present {
                    pick(
                        lang,
                        "keyboard input-device udev rule found",
                        "udev-правило для клавиатур найдено",
                        "udev-Regel für Tastatur-Eingabegeräte gefunden",
                        "règle udev pour les claviers trouvée",
                        "regla udev para teclados encontrada",
                        "regra udev para teclados encontrada",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "no input-device udev rule found; Wayland fallback needs read access to /dev/input/event* (install the package rule or join the input group)",
                        "не найдено udev-правило для устройств ввода; резервному режиму Wayland нужен доступ на чтение к /dev/input/event* (установите правило из пакета или добавьте пользователя в группу input)",
                        "keine udev-Regel für Eingabegeräte gefunden; der Wayland-Ausweichmodus braucht Leserecht auf /dev/input/event* (installiere die Paketregel oder füge den Benutzer zur Gruppe input hinzu)",
                        "aucune règle udev pour les périphériques d'entrée ; le repli Wayland a besoin d'un accès en lecture à /dev/input/event* (installez la règle du paquet ou ajoutez l'utilisateur au groupe input)",
                        "no se encontró una regla udev para dispositivos de entrada; el respaldo de Wayland necesita acceso de lectura a /dev/input/event* (instala la regla del paquete o añade el usuario al grupo input)",
                        "nenhuma regra udev para dispositivos de entrada encontrada; a alternativa do Wayland precisa de acesso de leitura a /dev/input/event* (instale a regra do pacote ou adicione o usuário ao grupo input)",
                    )
                    .to_string()
                }
            }
            DiagnosticKind::Config { path, writable } => {
                if *writable {
                    fill(
                        pick(
                            lang,
                            "config {} is writable",
                            "конфиг {} доступен для записи",
                            "Konfiguration {} ist schreibbar",
                            "la configuration {} est modifiable",
                            "la configuración {} se puede escribir",
                            "a configuração {} pode ser escrita",
                        ),
                        std::slice::from_ref(path),
                    )
                } else {
                    fill(
                        pick(
                            lang,
                            "config {} is not writable; check the folder owner and permissions",
                            "конфиг {} недоступен для записи; проверьте владельца папки и права",
                            "Konfiguration {} ist nicht schreibbar; prüfe Eigentümer und Rechte des Ordners",
                            "la configuration {} n'est pas modifiable ; vérifiez le propriétaire et les droits du dossier",
                            "no se puede escribir en la configuración {}; revisa el propietario y los permisos de la carpeta",
                            "a configuração {} não pode ser escrita; verifique o proprietário e as permissões da pasta",
                        ),
                        std::slice::from_ref(path),
                    )
                }
            }
            DiagnosticKind::Hotkey {
                backend,
                fallback,
                error,
            } => {
                let mut message = match error {
                    Some(error) => fill(
                        pick(
                            lang,
                            "global hotkey error: {}",
                            "ошибка глобальной горячей клавиши: {}",
                            "Fehler bei der globalen Tastenkombination: {}",
                            "erreur du raccourci global : {}",
                            "error del atajo global: {}",
                            "erro do atalho global: {}",
                        ),
                        std::slice::from_ref(error),
                    ),
                    None => pick(
                        lang,
                        "global hotkey has no reported errors",
                        "глобальная горячая клавиша работает без ошибок",
                        "globale Tastenkombination meldet keine Fehler",
                        "le raccourci global ne signale aucune erreur",
                        "el atajo global no informa errores",
                        "o atalho global não reporta erros",
                    )
                    .to_string(),
                };
                if !backend.is_empty() {
                    let backend = match backend.as_str() {
                        "portal" => i18n::tr(lang, Key::BackendPortal).to_string(),
                        "evdev" => i18n::tr(lang, Key::BackendEvdev).to_string(),
                        "compositor" => i18n::tr(lang, Key::BackendCompositor).to_string(),
                        "x11" => i18n::tr(lang, Key::BackendX11).to_string(),
                        other => other.to_string(),
                    };
                    message.push_str(&fill(
                        pick(
                            lang,
                            " (backend: {})",
                            " (бэкенд: {})",
                            " (Backend: {})",
                            " (moteur : {})",
                            " (motor: {})",
                            " (mecanismo: {})",
                        ),
                        std::slice::from_ref(&backend),
                    ));
                }
                if let Some(fallback) = fallback {
                    message.push_str(&fill(
                        pick(
                            lang,
                            "; fallback: {}",
                            "; резервный режим: {}",
                            "; Ausweichmodus: {}",
                            "; repli : {}",
                            "; respaldo: {}",
                            "; alternativa: {}",
                        ),
                        std::slice::from_ref(fallback),
                    ));
                }
                message
            }
            DiagnosticKind::Session {
                profile,
                cps,
                clicks,
                limit,
            } => fill(
                pick(
                    lang,
                    "session: profile “{}”, {} CPS, {} clicks (limit {})",
                    "сессия: профиль «{}», {} CPS, {} кликов (лимит {})",
                    "Sitzung: Profil „{}“, {} CPS, {} Klicks (Limit {})",
                    "session : profil « {} », {} CPS, {} clics (limite {})",
                    "sesión: perfil «{}», {} CPS, {} clics (límite {})",
                    "sessão: perfil “{}”, {} CPS, {} cliques (limite {})",
                ),
                &[
                    profile.clone(),
                    number(*cps),
                    clicks.to_string(),
                    limit_text(lang, *limit),
                ],
            ),
            DiagnosticKind::Elevation { elevated } => {
                if *elevated {
                    pick(
                        lang,
                        "running with administrator rights",
                        "запущено с правами администратора",
                        "läuft mit Administratorrechten",
                        "exécuté avec les droits d'administrateur",
                        "ejecutándose con permisos de administrador",
                        "em execução com direitos de administrador",
                    )
                    .to_string()
                } else {
                    pick(
                        lang,
                        "not running as administrator; hotkeys and clicks may not reach elevated windows",
                        "запущено без прав администратора; горячие клавиши и клики могут не доходить до окон с повышенными правами",
                        "läuft nicht als Administrator; Tastenkürzel und Klicks erreichen erhöhte Fenster möglicherweise nicht",
                        "exécuté sans droits d'administrateur ; les raccourcis et clics peuvent ne pas atteindre les fenêtres élevées",
                        "ejecutándose sin permisos de administrador; los atajos y clics pueden no llegar a ventanas elevadas",
                        "em execução sem direitos de administrador; atalhos e cliques podem não chegar a janelas elevadas",
                    )
                    .to_string()
                }
            }
        };
        lines.push(format!("[{}] {}", diagnostic_label(lang, item.level), text));
    }
    lines.join("\n")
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

pub fn paused(lang: Lang) -> String {
    pick(
        lang,
        "Paused. Resume to continue from the same timer and count.",
        "Пауза. Продолжите, чтобы вернуться к тому же таймеру и счётчику.",
        "Pausiert. Setze fort, um mit demselben Timer und Zähler weiterzumachen.",
        "En pause. Reprenez pour continuer avec le même minuteur et compteur.",
        "En pausa. Reanude para continuar con el mismo temporizador y contador.",
        "Pausado. Continue para retomar o mesmo temporizador e contagem.",
    )
    .to_string()
}

pub fn resumed(lang: Lang) -> String {
    pick(
        lang,
        "Resumed.",
        "Продолжаю.",
        "Fortgesetzt.",
        "Repris.",
        "Reanudado.",
        "Retomado.",
    )
    .to_string()
}

pub fn not_paused(lang: Lang) -> String {
    pick(
        lang,
        "Nothing is paused right now.",
        "Сейчас ничего не стоит на паузе.",
        "Im Moment ist nichts pausiert.",
        "Rien n'est en pause pour le moment.",
        "Ahora mismo no hay nada en pausa.",
        "Nada está em pausa agora.",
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

fn fill(template: &str, args: &[String]) -> String {
    crate::i18n::fill_placeholders(template, args)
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
                Change::ClearHistory,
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
