//! Interface languages and a tiny compile-time translation table.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Ru,
    De,
    Fr,
    Es,
    Pt,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Language {
    #[default]
    Auto,
    En,
    Ru,
    De,
    Fr,
    Es,
    Pt,
}

impl Language {
    pub const ALL: [Self; 7] = [
        Self::Auto,
        Self::En,
        Self::Ru,
        Self::De,
        Self::Fr,
        Self::Es,
        Self::Pt,
    ];

    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_lowercase().as_str() {
            "" | "auto" | "automatic" | "системный" => Some(Self::Auto),
            "en" | "eng" | "english" | "английский" => Some(Self::En),
            "ru" | "rus" | "russian" | "русский" => Some(Self::Ru),
            "de" | "deu" | "german" | "deutsch" => Some(Self::De),
            "fr" | "fra" | "french" | "français" | "francais" => Some(Self::Fr),
            "es" | "spa" | "spanish" | "español" | "espanol" => Some(Self::Es),
            "pt" | "por" | "portuguese" | "português" | "portugues" => Some(Self::Pt),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::En => "en",
            Self::Ru => "ru",
            Self::De => "de",
            Self::Fr => "fr",
            Self::Es => "es",
            Self::Pt => "pt",
        }
    }

    pub fn native_label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::En => "English",
            Self::Ru => "Русский",
            Self::De => "Deutsch",
            Self::Fr => "Français",
            Self::Es => "Español",
            Self::Pt => "Português",
        }
    }

    pub fn resolve(self) -> Lang {
        match self {
            Self::Auto => detect(),
            Self::En => Lang::En,
            Self::Ru => Lang::Ru,
            Self::De => Lang::De,
            Self::Fr => Lang::Fr,
            Self::Es => Lang::Es,
            Self::Pt => Lang::Pt,
        }
    }
}

fn detect() -> Lang {
    sys_locale::get_locale()
        .as_deref()
        .and_then(lang_from_locale)
        .unwrap_or(Lang::En)
}

fn lang_from_locale(locale: &str) -> Option<Lang> {
    let prefix = locale
        .split(['_', '-', '.', '@'])
        .next()?
        .to_ascii_lowercase();
    match prefix.as_str() {
        "en" => Some(Lang::En),
        "ru" => Some(Lang::Ru),
        "de" => Some(Lang::De),
        "fr" => Some(Lang::Fr),
        "es" => Some(Lang::Es),
        "pt" => Some(Lang::Pt),
        _ => None,
    }
}

/// Turns the all-caps labels used by small badges into sentence case for the
/// larger interface text. Keeps every non-Latin script working through the
/// standard Unicode case mapping.
///
/// Mixed-case text is returned unchanged: German nouns and proper names such
/// as „Neues Design“ or „Als Administrator neu starten“ must keep their inner
/// capitals when a badge label is reused on a button or a tab.
pub fn title_case(text: &str) -> String {
    if text.chars().any(char::is_lowercase) {
        return text.to_string();
    }

    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return String::new();
    };

    let mut result = String::with_capacity(text.len());
    result.extend(first.to_uppercase());
    result.extend(chars.flat_map(char::to_lowercase));
    result
}

/// Fills `{}`/`{:.1}` placeholders in a translated template in order.
/// Extra arguments are ignored and missing ones leave the placeholder intact.
pub fn fill_placeholders(template: &str, args: &[String]) -> String {
    let mut result = String::with_capacity(template.len());
    let mut rest = template;
    for argument in args {
        let Some(start) = rest.find('{') else {
            break;
        };
        let Some(end) = rest[start..].find('}') else {
            break;
        };
        result.push_str(&rest[..start]);
        result.push_str(argument);
        rest = &rest[start + end + 1..];
    }
    result.push_str(rest);
    result
}

macro_rules! define_strings {
    ($( $variant:ident : [$en:literal, $ru:literal, $de:literal, $fr:literal, $es:literal, $pt:literal] ),* $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Key {
            $($variant),*
        }

        impl Key {
            pub const ALL: &'static [Self] = &[$(Self::$variant),*];
        }

        pub fn tr(lang: Lang, key: Key) -> &'static str {
            match key {
                $(
                    Key::$variant => match lang {
                        Lang::En => $en,
                        Lang::Ru => $ru,
                        Lang::De => $de,
                        Lang::Fr => $fr,
                        Lang::Es => $es,
                        Lang::Pt => $pt,
                    }
                ),*
            }
        }
    };
}

define_strings! {
    ThemePaper: ["Paper", "Бумага", "Papier", "Papier", "Papel", "Papel"],
    ThemeGraphite: ["Graphite", "Графит", "Graphit", "Graphite", "Grafito", "Grafite"],
    ThemeSand: ["Sand", "Песок", "Sand", "Sable", "Arena", "Areia"],
    ThemeOcean: ["Ocean", "Океан", "Ozean", "Océan", "Océano", "Oceano"],
    ThemeForest: ["Forest", "Лес", "Wald", "Forêt", "Bosque", "Floresta"],
    ThemeContrast: ["Contrast", "Контраст", "Kontrast", "Contraste", "Contraste", "Contraste"],
    ThemeRose: ["Rose", "Роза", "Rose", "Rose", "Rosa", "Rosa"],
    ThemeLavender: ["Lavender", "Лаванда", "Lavendel", "Lavande", "Lavanda", "Lavanda"],
    ThemeNord: ["Nord", "Норд", "Nord", "Nord", "Nord", "Nord"],
    ThemeGlacier: ["Glacier", "Ледник", "Gletscher", "Glacier", "Glaciar", "Glaciar"],
    ThemeMint: ["Mint", "Мята", "Minze", "Menthe", "Menta", "Menta"],
    ThemeEmber: ["Ember", "Угли", "Glut", "Braise", "Brasa", "Brasa"],
    ThemePlum: ["Plum", "Слива", "Pflaume", "Prune", "Ciruela", "Ameixa"],
    ThemeWine: ["Wine", "Вино", "Wein", "Vin", "Vino", "Vinho"],
    ThemeLiquidGlass: [
        "Liquid Glass",
        "Жидкое стекло",
        "Flüssiges Glas",
        "Verre liquide",
        "Vidrio líquido",
        "Vidro líquido"
    ],
    ThemeNotice: ["Theme: {}.", "Тема: {}.", "Design: {}.", "Thème : {}.", "Tema: {}.", "Tema: {}."],
    ThemeMissing: [
        "The selected custom theme no longer exists.",
        "Выбранная своя тема больше не существует.",
        "Das gewählte eigene Design existiert nicht mehr.",
        "Le thème personnalisé sélectionné n'existe plus.",
        "El tema personalizado seleccionado ya no existe.",
        "O tema personalizado selecionado não existe mais."
    ],
    RowRandomTheme: ["Random theme", "Случайная тема", "Zufälliges Design", "Thème aléatoire", "Tema aleatorio", "Tema aleatório"],
    HintRandomTheme: [
        "Pick a different theme each time the app starts.",
        "Выбирать другую тему при каждом запуске приложения.",
        "Bei jedem Start ein anderes Design wählen.",
        "Choisir un thème différent à chaque démarrage.",
        "Elegir un tema distinto cada vez que se inicia.",
        "Escolher um tema diferente a cada início."
    ],
    ThemeFilterAll: ["All", "Все", "Alle", "Tous", "Todos", "Todos"],
    ThemeFilterLight: ["Light", "Светлые", "Hell", "Clairs", "Claros", "Claros"],
    ThemeFilterDark: ["Dark", "Тёмные", "Dunkel", "Sombres", "Oscuros", "Escuros"],
    ThemeFilterEmpty: [
        "No themes match this filter.",
        "Под этот фильтр нет тем.",
        "Keine Designs passen zu diesem Filter.",
        "Aucun thème ne correspond à ce filtre.",
        "Ningún tema coincide con este filtro.",
        "Nenhum tema corresponde a este filtro."
    ],
    RowReduceMotion: ["Reduce motion", "Меньше анимации", "Weniger Bewegung", "Réduire les animations", "Reducir movimiento", "Reduzir movimento"],
    HintReduceMotion: [
        "Turn off hover and transition animations.",
        "Отключить анимации наведения и переходов.",
        "Hover- und Übergangsanimationen ausschalten.",
        "Désactiver les animations de survol et de transition.",
        "Desactivar animaciones al pasar el cursor y de transición.",
        "Desativar animações de foco e transição."
    ],
    RowGlassOpacity: ["Glass opacity", "Плотность стекла", "Glasdeckkraft", "Opacité du verre", "Opacidad del cristal", "Opacidade do vidro"],
    HintGlassOpacity: [
        "How solid translucent panels look.",
        "Насколько плотными выглядят полупрозрачные панели.",
        "Wie deckend durchscheinende Flächen wirken.",
        "À quel point les panneaux translucides sont opaques.",
        "Cuán opacos se ven los paneles translúcidos.",
        "Quão opacos ficam os painéis translúcidos."
    ],
    ThemeGalleryTitle: ["Appearance", "Оформление", "Darstellung", "Apparence", "Apariencia", "Aparência"],
    ThemeGalleryHint: [
        "Pick a built-in theme or create your own.",
        "Выберите готовую тему или создайте свою.",
        "Wähle ein fertiges Design oder erstelle dein eigenes.",
        "Choisissez un thème intégré ou créez le vôtre.",
        "Elige un tema integrado o crea el tuyo.",
        "Escolha um tema integrado ou crie o seu."
    ],
    ThemeMine: ["My themes", "Мои темы", "Meine Designs", "Mes thèmes", "Mis temas", "Meus temas"],
    ThemeImageMissing: [
        "Image not found: {}",
        "Картинка не найдена: {}",
        "Bild nicht gefunden: {}",
        "Image introuvable : {}",
        "Imagen no encontrada: {}",
        "Imagem não encontrada: {}"
    ],
    ThemeCreate: ["New theme", "Создать тему", "Neues Design", "Nouveau thème", "Nuevo tema", "Novo tema"],
    ThemeRandom: ["Random", "Случайная", "Zufällig", "Aléatoire", "Aleatorio", "Aleatório"],
    ThemeEdit: ["Edit", "Изменить", "Ändern", "Modifier", "Editar", "Editar"],
    ThemeDuplicate: ["Duplicate", "Дублировать", "Duplizieren", "Dupliquer", "Duplicar", "Duplicar"],
    ThemeDelete: ["Delete", "Удалить", "Löschen", "Supprimer", "Eliminar", "Excluir"],
    ThemeNewTitle: ["Create a theme", "Новая тема", "Design erstellen", "Créer un thème", "Crear un tema", "Criar um tema"],
    ThemeEditTitle: ["Edit theme", "Изменить тему", "Design ändern", "Modifier le thème", "Editar tema", "Editar tema"],
    ThemeNameLabel: ["NAME", "НАЗВАНИЕ", "NAME", "NOM", "NOMBRE", "NOME"],
    ThemeNameHint: [
        "For example Work, Gaming or Night.",
        "Например: Работа, Игры или Ночь.",
        "Zum Beispiel Arbeit, Gaming oder Nacht.",
        "Par exemple Travail, Jeux ou Nuit.",
        "Por ejemplo Trabajo, Juegos o Noche.",
        "Por exemplo Trabalho, Jogos ou Noite."
    ],
    ThemeBaseLabel: ["Base", "Основа", "Basis", "Base", "Base", "Base"],
    ThemeAccentLabel: ["Accent", "Акцент", "Akzent", "Accent", "Acento", "Destaque"],
    ThemeAccentHint: [
        "Used for sliders, buttons and highlights.",
        "Для ползунков, кнопок и выделения.",
        "Für Regler, Schaltflächen und Hervorhebungen.",
        "Pour les curseurs, boutons et surbrillances.",
        "Para controles, botones y resaltados.",
        "Para controles, botões e destaques."
    ],
    ThemeGlassLabel: ["Glass surface", "Стеклянные панели", "Glasarbeitsfläche", "Surface en verre", "Superficie de cristal", "Superfície de vidro"],
    ThemeGlassHint: [
        "Translucent cards over the background.",
        "Полупрозрачные карточки поверх фона.",
        "Durchscheinende Karten über dem Hintergrund.",
        "Cartes translucides sur l'arrière-plan.",
        "Tarjetas translúcidas sobre el fondo.",
        "Cartões translúcidos sobre o fundo."
    ],
    ThemeTransparencyLabel: ["Transparency", "Прозрачность", "Transparenz", "Transparence", "Transparencia", "Transparência"],
    ThemeTransparencyHint: [
        "Makes glass panels and controls more see-through; 0 keeps the global glass density.",
        "Делает стеклянные панели и элементы прозрачнее; 0 сохраняет общую плотность стекла.",
        "Macht Glasflächen und Bedienelemente durchscheinender; 0 behält die globale Glasdeckkraft bei.",
        "Rend les panneaux et contrôles en verre plus transparents ; 0 conserve la densité globale du verre.",
        "Hace que los paneles y controles de cristal sean más transparentes; 0 conserva la densidad global del cristal.",
        "Deixa os painéis e controles de vidro mais transparentes; 0 mantém a densidade global do vidro."
    ],
    ThemeBgNone: ["Plain", "Обычный", "Einfach", "Simple", "Normal", "Simples"],
    ThemeBgColor: ["Color", "Цвет", "Farbe", "Couleur", "Color", "Cor"],
    ThemeBgImage: ["Image", "Картинка", "Bild", "Image", "Imagen", "Imagem"],
    ThemeBgColorLabel: ["Colour", "Цвет фона", "Farbe", "Couleur", "Color", "Cor"],
    ThemeBgImageLabel: ["Image file", "Файл картинки", "Bilddatei", "Fichier image", "Archivo de imagen", "Arquivo de imagem"],
    ThemePickImage: ["Choose file…", "Выбрать файл…", "Datei wählen…", "Choisir un fichier…", "Elegir archivo…", "Escolher arquivo…"],
    ThemeImagePathHint: [
        "PNG, JPEG or WebP.",
        "PNG, JPEG или WebP.",
        "PNG, JPEG oder WebP.",
        "PNG, JPEG ou WebP.",
        "PNG, JPEG o WebP.",
        "PNG, JPEG ou WebP."
    ],
    ThemeFitCover: ["Fill", "Заполнить", "Füllen", "Remplir", "Rellenar", "Preencher"],
    ThemeFitContain: ["Fit in", "Вписать", "Einpassen", "Ajuster", "Ajustar", "Ajustar"],
    ThemeFitCenter: ["Centre", "По центру", "Zentrieren", "Centrer", "Centrar", "Centralizar"],
    ThemeDimLabel: ["Dim", "Затемнение", "Abdunkeln", "Assombrir", "Oscurecer", "Escurecer"],
    ThemeDimHint: [
        "Darkens a busy image so text stays readable.",
        "Затемняет пёструю картинку, чтобы текст читался.",
        "Dunkelt ein unruhiges Bild ab, damit Text lesbar bleibt.",
        "Assombrit une image chargée pour garder le texte lisible.",
        "Oscurece una imagen recargada para que el texto se lea.",
        "Escurece uma imagem carregada para manter o texto legível."
    ],
    ThemeSave: ["Save", "Сохранить", "Speichern", "Enregistrer", "Guardar", "Salvar"],
    ThemeNameRequired: [
        "Enter a theme name.",
        "Введите название темы.",
        "Gib einen Designnamen ein.",
        "Saisissez un nom de thème.",
        "Introduce un nombre de tema.",
        "Digite um nome para o tema."
    ],
    ThemeNameTaken: [
        "That name is already used.",
        "Это название уже занято.",
        "Dieser Name ist bereits vergeben.",
        "Ce nom est déjà utilisé.",
        "Ese nombre ya está en uso.",
        "Esse nome já está em uso."
    ],
    ThemeSaved: ["Theme “{}” saved.", "Тема «{}» сохранена.", "Design „{}“ gespeichert.", "Thème « {} » enregistré.", "Tema «{}» guardado.", "Tema “{}” salvo."],
    ThemeDeleted: ["Theme “{}” deleted.", "Тема «{}» удалена.", "Design „{}“ gelöscht.", "Thème « {} » supprimé.", "Tema «{}» eliminado.", "Tema “{}” excluído."],
    ThemeDeleteTitle: ["THEME", "ТЕМА", "DESIGN", "THÈME", "TEMA", "TEMA"],
    ThemeDeleteQuestion: ["Delete “{}”?", "Удалить «{}»?", "„{}“ löschen?", "Supprimer « {} » ?", "¿Eliminar «{}»?", "Excluir “{}”?"],
    ThemeDeleteText: [
        "The theme is removed from the list. Your other themes are unaffected.",
        "Тема будет удалена из списка. Остальные темы не изменятся.",
        "Das Design wird aus der Liste entfernt. Andere Designs bleiben erhalten.",
        "Le thème est retiré de la liste. Vos autres thèmes sont conservés.",
        "El tema se elimina de la lista. Los demás temas no cambian.",
        "O tema é removido da lista. Os outros temas não mudam."
    ],
    ThemePickTitle: ["Choose an image", "Выбор картинки", "Bild wählen", "Choisir une image", "Elegir una imagen", "Escolher uma imagem"],
    ThemePickHint: [
        "Pick a background image file.",
        "Выберите файл фона.",
        "Wähle eine Hintergrunddatei.",
        "Choisissez un fichier d'arrière-plan.",
        "Elige un archivo de fondo.",
        "Escolha um arquivo de fundo."
    ],
    ThemeUp: ["Up", "Вверх", "Aufwärts", "Monter", "Subir", "Acima"],
    ThemeNoImages: [
        "No images in this folder.",
        "В этой папке нет картинок.",
        "Keine Bilder in diesem Ordner.",
        "Aucune image dans ce dossier.",
        "No hay imágenes en esta carpeta.",
        "Não há imagens nesta pasta."
    ],
    ThemeOpen: ["Open", "Открыть", "Öffnen", "Ouvrir", "Abrir", "Abrir"],
    HeroStarting: ["Starting…", "Запуск…", "Startet…", "Démarrage…", "Iniciando…", "Iniciando…"],
    HeroStopping: ["Stopping…", "Остановка…", "Wird gestoppt…", "Arrêt…", "Deteniendo…", "Parando…"],
    HeroWaitDaemon: [
        "Waiting for the daemon to confirm.",
        "Ждём подтверждения от демона.",
        "Warte auf die Bestätigung des Daemons.",
        "En attente de la confirmation du démon.",
        "Esperando confirmación del daemon.",
        "Aguardando confirmação do daemon."
    ],
    HeroDelayTitle: [
        "Starting in {:.1} s",
        "Старт через {:.1} с",
        "Start in {:.1} s",
        "Démarrage dans {:.1} s",
        "Inicio en {:.1} s",
        "Início em {:.1} s"
    ],
    HeroDelayText: [
        "Clicks begin after the delay. Stopping cancels the start.",
        "Клики начнутся после задержки. Выключение отменит запуск.",
        "Die Klicks beginnen nach der Verzögerung. Stoppen bricht den Start ab.",
        "Les clics commencent après le délai. Arrêter annule le démarrage.",
        "Los clics comienzan tras el retraso. Detener cancela el inicio.",
        "Os cliques começam após o atraso. Parar cancela o início."
    ],
    HeroHoldTitle: ["Holding", "Удержание", "Halten", "Maintien", "Manteniendo", "Segurando"],
    HeroHoldText: [
        "Clicks run while the hotkey is held.",
        "Клики идут, пока горячая клавиша зажата.",
        "Klicks laufen, solange die Tastenkombination gehalten wird.",
        "Les clics continuent tant que la touche est maintenue.",
        "Los clics siguen mientras se mantiene la tecla.",
        "Os cliques continuam enquanto a tecla é mantida."
    ],
    HeroButtonHeldTitle: [
        "Button held",
        "Кнопка зажата",
        "Taste gehalten",
        "Bouton maintenu",
        "Botón mantenido",
        "Botão pressionado"
    ],
    HeroButtonHeldText: [
        "The button stays down until you press the hotkey or stop.",
        "Кнопка остаётся зажатой, пока вы не нажмёте хоткей или не остановите.",
        "Die Taste bleibt gedrückt, bis du die Tastenkombination drückst oder stoppst.",
        "Le bouton reste enfoncé jusqu'à ce que vous appuyiez sur le raccourci ou arrêtiez.",
        "El botón sigue pulsado hasta que uses la tecla de acceso rápido o detengas.",
        "O botão permanece pressionado até você usar o atalho ou parar."
    ],
    HeroSessionProgress: [
        "{} of {} session clicks.",
        "{} из {} кликов сессии.",
        "{} von {} Klicks dieser Sitzung.",
        "{} clics sur {} pour cette session.",
        "{} de {} clics de la sesión.",
        "{} de {} cliques da sessão."
    ],
    HeroTargetClicks: [
        "Pulses go to the fixed point.",
        "Импульсы уходят в заданную точку.",
        "Impulse gehen an den festen Punkt.",
        "Les impulsions vont au point fixe.",
        "Los pulsos van al punto fijo.",
        "Os pulsos vão para o ponto fixo."
    ],
    HeroCursorClicks: [
        "Pulses go to the current cursor position.",
        "Импульсы уходят в текущую позицию курсора.",
        "Impulse gehen an die aktuelle Cursorposition.",
        "Les impulsions vont à la position actuelle du curseur.",
        "Los pulsos van a la posición actual del cursor.",
        "Os pulsos vão para a posição atual do cursor."
    ],
    HeroClicking: ["Clicking", "Клики идут", "Klicks laufen", "Clics en cours", "Clics en curso", "Cliques em andamento"],
    HeroKeysActive: [
        "Sending keys",
        "Клавиши нажимаются",
        "Tasten werden gesendet",
        "Envoi des touches",
        "Enviando teclas",
        "A enviar teclas"
    ],
    HeroKeysStopped: [
        "Keys stopped",
        "Клавиши остановлены",
        "Tasten gestoppt",
        "Touches arrêtées",
        "Teclas detenidas",
        "Teclas paradas"
    ],
    HeroKeysDescription: [
        "The configured key is pressed repeatedly.",
        "Выбранная клавиша нажимается повторно.",
        "Die eingestellte Taste wird wiederholt gedrückt.",
        "La touche configurée est enfoncée à répétition.",
        "La tecla configurada se pulsa repetidamente.",
        "A tecla configurada é premida repetidamente."
    ],
    HeroKeyProgress: [
        "{} of {} key presses.",
        "{} из {} нажатий.",
        "{} von {} Tastendrücken.",
        "{} frappes sur {}.",
        "{} de {} pulsaciones.",
        "{} de {} pressões."
    ],
    HeroLimitDone: ["Limit reached", "Лимит выполнен", "Limit erreicht", "Limite atteinte", "Límite alcanzado", "Limite atingido"],
    HeroLimitText: [
        "{} session clicks. Start again or change the limit.",
        "{} кликов сессии. Запустите снова или измените лимит.",
        "{} Klicks in dieser Sitzung. Erneut starten oder das Limit ändern.",
        "{} clics pour cette session. Relancez ou modifiez la limite.",
        "{} clics de la sesión. Inicia de nuevo o cambia el límite.",
        "{} cliques da sessão. Inicie novamente ou altere o limite."
    ],
    HeroKeyLimitText: [
        "{} key presses. Start again or change the limit.",
        "{} нажатий. Запустите снова или измените лимит.",
        "{} Tastendrücke. Erneut starten oder das Limit ändern.",
        "{} frappes. Relancez ou modifiez la limite.",
        "{} pulsaciones. Inicia de nuevo o cambia el límite.",
        "{} pressões. Inicie novamente ou altere o limite."
    ],
    HeroTimeDone: [
        "Time is up",
        "Время вышло",
        "Zeit abgelaufen",
        "Temps écoulé",
        "Tiempo agotado",
        "Tempo esgotado"
    ],
    HeroTimeLeft: [
        "{} left",
        "Осталось {}",
        "Noch {}",
        "Reste {}",
        "Quedan {}",
        "Restam {}"
    ],
    HeroTimeText: [
        "{} session clicks. Start again or change the time limit.",
        "{} кликов сессии. Запустите снова или измените лимит времени.",
        "{} Klicks in dieser Sitzung. Erneut starten oder das Zeitlimit ändern.",
        "{} clics pour cette session. Relancez ou modifiez la limite de temps.",
        "{} clics de la sesión. Inicia de nuevo o cambia el límite de tiempo.",
        "{} cliques da sessão. Inicie novamente ou altere o limite de tempo."
    ],
    HeroKeyTimeText: [
        "{} key presses. Start again or change the time limit.",
        "{} нажатий. Запустите снова или измените лимит времени.",
        "{} Tastendrücke. Erneut starten oder das Zeitlimit ändern.",
        "{} frappes. Relancez ou modifiez la limite de temps.",
        "{} pulsaciones. Inicia de nuevo o cambia el límite de tiempo.",
        "{} pressões. Inicie novamente ou altere o limite de tempo."
    ],
    HeroStopped: ["Clicks stopped", "Клики остановлены", "Klicks gestoppt", "Clics arrêtés", "Clics detenidos", "Cliques parados"],
    HeroMovePointer: [
        "Move the pointer",
        "Уведите курсор",
        "Cursor bewegen",
        "Déplacez le curseur",
        "Mueve el cursor",
        "Mova o cursor"
    ],
    StartGuardText: [
        "Cursor mode starts in 1.5 s. Move the pointer outside the window so the clicks do not hit the interface.",
        "Режим курсора запустится через 1,5 с. Уведите курсор за пределы окна, чтобы клики не попадали в интерфейс.",
        "Der Cursormodus startet in 1,5 s. Bewege den Cursor aus dem Fenster, damit die Klicks nicht die Oberfläche treffen.",
        "Le mode curseur démarre dans 1,5 s. Déplacez le curseur hors de la fenêtre pour que les clics ne touchent pas l'interface.",
        "El modo cursor empieza en 1,5 s. Mueve el cursor fuera de la ventana para que los clics no afecten a la interfaz.",
        "O modo cursor começa em 1,5 s. Mova o cursor para fora da janela para que os cliques não atinjam a interface."
    ],
    StartGuardNotice: [
        "Cursor mode: move the pointer away from the window, clicking starts in 1.5 s.",
        "Режим курсора: уведите курсор из окна, клики начнутся через 1,5 с.",
        "Cursormodus: Bewege den Cursor aus dem Fenster, die Klicks starten in 1,5 s.",
        "Mode curseur : éloignez le curseur de la fenêtre, les clics commencent dans 1,5 s.",
        "Modo cursor: aleja el cursor de la ventana, los clics empiezan en 1,5 s.",
        "Modo cursor: afaste o cursor da janela, os cliques começam em 1,5 s."
    ],
    HeroDaemonAuto: [
        "The daemon will start automatically.",
        "Демон запустится автоматически.",
        "Der Daemon startet automatisch.",
        "Le démon démarrera automatiquement.",
        "El daemon se iniciará automáticamente.",
        "O daemon iniciará automaticamente."
    ],
    MetricCps: ["ACTUAL RATE", "ФАКТ. СКОРОСТЬ", "ECHTE RATE", "DÉBIT RÉEL", "TASA REAL", "TAXA REAL"],
    MetricSession: [
        "SESSION CLICKS",
        "КЛИКОВ ЗА СЕССИЮ",
        "SITZUNGSKLICKS",
        "CLICS DE LA SESSION",
        "CLICS DE LA SESIÓN",
        "CLIQUES DA SESSÃO"
    ],
    MetricKeyPresses: [
        "SESSION PRESSES",
        "НАЖАТИЙ ЗА СЕССИЮ",
        "TASTENDRÜCKE",
        "FRAPPES DE LA SESSION",
        "PULSACIONES DE LA SESIÓN",
        "PRESSÕES DA SESSÃO"
    ],
    MetricTimeLeft: [
        "Time left",
        "Осталось",
        "Restzeit",
        "Temps restant",
        "Tiempo restante",
        "Tempo restante"
    ],
    MetricElapsed: [
        "Elapsed",
        "Прошло",
        "Verstrichen",
        "Écoulé",
        "Transcurrido",
        "Decorrido"
    ],
    MetricRemaining: [
        "Remaining",
        "Остаток",
        "Verbleibend",
        "Restant",
        "Restantes",
        "Restantes"
    ],
    MetricProfile: [
        "Profile",
        "Профиль",
        "Profil",
        "Profil",
        "Perfil",
        "Perfil"
    ],
    UnitPieces: ["PCS", "ШТ", "STK", "PCS", "UDS", "UN"],
    UnitMs: ["MS", "МС", "MS", "MS", "MS", "MS"],
    UnitSeconds: ["S", "С", "S", "S", "S", "S"],
    Enabled: ["ON", "ВКЛ", "EIN", "ACTIF", "ACTIVADO", "ATIVADO"],
    NoticeError: ["ERROR", "ОШИБКА", "FEHLER", "ERREUR", "ERROR", "ERRO"],
    NoticeSystem: ["SYSTEM", "СИСТЕМА", "SYSTEM", "SYSTÈME", "SISTEMA", "SISTEMA"],
    NoticeHotkey: ["HOTKEY", "ХОТКЕЙ", "TASTE", "RACCOURCI", "ATAJO", "ATALHO"],
    NoticeStart: ["START", "СТАРТ", "START", "DÉMARRAGE", "INICIO", "INÍCIO"],
    NoticeLimit: ["LIMIT", "ЛИМИТ", "LIMIT", "LIMITE", "LÍMITE", "LIMITE"],
    NoticeTime: ["TIME", "ВРЕМЯ", "ZEIT", "TEMPS", "TIEMPO", "TEMPO"],
    NoticeDaemon: ["DAEMON", "ДЕМОН", "DAEMON", "DÉMON", "DAEMON", "DAEMON"],
    NoticeReady: ["READY", "ГОТОВО", "BEREIT", "PRÊT", "LISTO", "PRONTO"],
    NoticeStartsIn: [
        "Clicks start in {:.1} s.",
        "Клики начнутся через {:.1} с.",
        "Klicks starten in {:.1} s.",
        "Les clics commencent dans {:.1} s.",
        "Los clics empiezan en {:.1} s.",
        "Os cliques começam em {:.1} s."
    ],
    NoticeLimitDone: [
        "{} session clicks completed.",
        "Выполнено {} кликов сессии.",
        "{} Klicks dieser Sitzung abgeschlossen.",
        "{} clics de la session effectués.",
        "{} clics de la sesión completados.",
        "{} cliques da sessão concluídos."
    ],
    NoticeTimeDone: [
        "Time limit reached after {} session clicks.",
        "Лимит времени достигнут: {} кликов сессии.",
        "Zeitlimit nach {} Klicks dieser Sitzung erreicht.",
        "Limite de temps atteinte après {} clics de la session.",
        "Límite de tiempo alcanzado tras {} clics de la sesión.",
        "Limite de tempo atingido após {} cliques da sessão."
    ],
    NoticeDaemonDown: [
        "Not running — starts together with clicking.",
        "Не запущен — стартует вместе с кликами.",
        "Nicht aktiv — startet zusammen mit den Klicks.",
        "Inactif — démarre avec les clics.",
        "No está activo — se inicia con los clics.",
        "Inativo — inicia junto com os cliques."
    ],
    NoticeAutoApply: [
        "Changes are applied automatically.",
        "Изменения применяются автоматически.",
        "Änderungen werden automatisch übernommen.",
        "Les modifications sont appliquées automatiquement.",
        "Los cambios se aplican automáticamente.",
        "As alterações são aplicadas automaticamente."
    ],
    TabMode: ["MODE", "РЕЖИМ", "MODUS", "MODE", "MODO", "MODO"],
    TabHotkeys: ["HOTKEYS", "КЛАВИШИ", "TASTEN", "TOUCHES", "TECLAS", "ATALHOS"],
    TabSystem: ["SYSTEM", "СИСТЕМА", "SYSTEM", "SYSTÈME", "SISTEMA", "SISTEMA"],
    ModeSimple: ["SIMPLE", "ПРОСТОЙ", "EINFACH", "SIMPLE", "SIMPLE", "SIMPLES"],
    ModeUnified: [
        "UNIFIED",
        "ЕДИНЫЙ",
        "EINHEITLICH",
        "UNIFIÉ",
        "UNIFICADO",
        "UNIFICADO"
    ],
    HintLayout: [
        "Switch between the compact and full interface",
        "Переключить компактный и полный интерфейс",
        "Zwischen kompakter und vollständiger Oberfläche wechseln",
        "Basculer entre l'interface compacte et complète",
        "Cambiar entre la interfaz compacta y completa",
        "Alternar entre a interface compacta e completa"
    ],
    SettingsTitle: [
        "Settings",
        "Настройки",
        "Einstellungen",
        "Paramètres",
        "Ajustes",
        "Configurações"
    ],
    SettingsSubtitle: [
        "Customize hotkeys, appearance, behavior, updates and system options.",
        "Настройте горячие клавиши, оформление, поведение, обновления и систему.",
        "Tastenkürzel, Darstellung, Verhalten, Updates und Systemoptionen anpassen.",
        "Personnalisez les raccourcis, l'apparence, le comportement, les mises à jour et le système.",
        "Personaliza atajos, apariencia, comportamiento, actualizaciones y sistema.",
        "Personalize atalhos, aparência, comportamento, atualizações e sistema."
    ],
    TabHotkeysDesc: [
        "Global toggle and hold-to-click shortcuts.",
        "Глобальный хоткей переключения и удержания.",
        "Globale Umschalt- und Halte-Kürzel.",
        "Raccourcis globaux de bascule et de maintien.",
        "Atajos globales de alternar y mantener.",
        "Atalhos globais de alternância e manutenção."
    ],
    TabInterfaceDesc: [
        "Language, scale, themes and visual accessibility.",
        "Язык, масштаб, темы и визуальная доступность.",
        "Sprache, Skalierung, Designs und visuelle Barrierefreiheit.",
        "Langue, échelle, thèmes et accessibilité visuelle.",
        "Idioma, escala, temas y accesibilidad visual.",
        "Idioma, escala, temas e acessibilidade visual."
    ],
    TabBehaviorDesc: [
        "Tray, autostart and window behavior.",
        "Трей, автозапуск и поведение окна.",
        "Tray, Autostart und Fensterverhalten.",
        "Zone de notification, démarrage et comportement de la fenêtre.",
        "Bandeja, inicio automático y comportamiento de la ventana.",
        "Bandeja, início automático e comportamento da janela."
    ],
    TabUpdatesDesc: [
        "Installed version, update checks and automatic updates.",
        "Установленная версия, проверка и автоматические обновления.",
        "Installierte Version, Update-Prüfung und automatische Updates.",
        "Version installée, vérification et mises à jour automatiques.",
        "Versión instalada, comprobación y actualizaciones automáticas.",
        "Versão instalada, verificação e atualizações automáticas."
    ],
    TabSystemDesc: [
        "Profiles, local assistant, backups and reset.",
        "Профили, локальный помощник, резервные копии и сброс.",
        "Profile, lokaler Assistent, Sicherungen und Zurücksetzen.",
        "Profils, assistant local, sauvegardes et réinitialisation.",
        "Perfiles, asistente local, copias de seguridad y restablecimiento.",
        "Perfis, assistente local, backups e redefinição."
    ],
    SettingsClose: [
        "Close settings",
        "Закрыть настройки",
        "Einstellungen schließen",
        "Fermer les paramètres",
        "Cerrar ajustes",
        "Fechar configurações"
    ],
    SettingsSearch: [
        "Search settings",
        "Поиск по настройкам",
        "Einstellungen durchsuchen",
        "Rechercher des paramètres",
        "Buscar ajustes",
        "Pesquisar configurações"
    ],
    SettingsSearchResults: [
        "Search results",
        "Результаты поиска",
        "Suchergebnisse",
        "Résultats de recherche",
        "Resultados de la búsqueda",
        "Resultados da pesquisa"
    ],
    SettingsSearchEmpty: [
        "No settings match your search.",
        "Настройки не найдены.",
        "Keine passenden Einstellungen gefunden.",
        "Aucun paramètre ne correspond à la recherche.",
        "Ningún ajuste coincide con la búsqueda.",
        "Nenhuma configuração corresponde à pesquisa."
    ],
    RowSpeed: ["Speed", "Скорость", "Geschwindigkeit", "Vitesse", "Velocidad", "Velocidade"],
    HintSpeed: [
        "Clicks per second",
        "Частота кликов в секунду",
        "Klicks pro Sekunde",
        "Clics par seconde",
        "Clics por segundo",
        "Cliques por segundo"
    ],
    HintKeyRate: [
        "Key presses per second",
        "Нажатий клавиши в секунду",
        "Tastendrücke pro Sekunde",
        "Frappes de touche par seconde",
        "Pulsaciones de tecla por segundo",
        "Pulsações de tecla por segundo"
    ],
    RowButton: ["Button", "Кнопка", "Maustaste", "Bouton", "Botón", "Botão"],
    HintButton: [
        "Which mouse button to press",
        "Какую кнопку мыши нажимать",
        "Welche Maustaste gedrückt wird",
        "Quel bouton de souris presser",
        "Qué botón del ratón pulsar",
        "Qual botão do mouse pressionar"
    ],
    ButtonLeft: ["LEFT", "ЛЕВАЯ", "LINKS", "GAUCHE", "IZQ.", "ESQ."],
    ButtonRight: ["RIGHT", "ПРАВАЯ", "RECHTS", "DROITE", "DER.", "DIR."],
    ButtonMiddle: ["MIDDLE", "СРЕДНЯЯ", "MITTE", "MILIEU", "MEDIO", "MEIO"],
    ButtonBack: ["BACK", "НАЗАД", "ZURÜCK", "PRÉC.", "ATRÁS", "VOLTAR"],
    ButtonForward: ["FORWARD", "ВПЕРЁД", "VOR", "SUIV.", "ADELANTE", "AVANÇAR"],
    RowSpread: ["Spread", "Разброс", "Streuung", "Dispersion", "Dispersión", "Dispersão"],
    HintSpread: [
        "Random pixel offset around each target (Point, Sequence and Random modes)",
        "Случайное смещение в пикселях вокруг каждой цели (режимы точки, последовательности и случайный)",
        "Zufälliger Pixelversatz um jedes Ziel (Punkt-, Sequenz- und Zufallsmodus)",
        "Décalage aléatoire en pixels autour de chaque cible (modes point, séquence et aléatoire)",
        "Desplazamiento aleatorio en píxeles alrededor de cada objetivo (modos punto, secuencia y aleatorio)",
        "Deslocamento aleatório em pixels ao redor de cada alvo (modos ponto, sequência e aleatório)"
    ],
    RowHold: ["Hold", "Удержание", "Haltezeit", "Maintien", "Mantener", "Duração"],
    HintHold: [
        "Press duration; limited by the interval",
        "Длительность нажатия; ограничивается периодом",
        "Druckdauer; durch das Intervall begrenzt",
        "Durée d'appui ; limitée par l'intervalle",
        "Duración de pulsación; limitada por el intervalo",
        "Duração do pressionamento; limitada pelo intervalo"
    ],
    RowJitter: ["Jitter", "Джиттер", "Jitter", "Variation", "Variación", "Variação"],
    HintJitter: [
        "Random interval spread",
        "Случайный разброс интервала",
        "Zufällige Streuung des Intervalls",
        "Variation aléatoire de l'intervalle",
        "Variación aleatoria del intervalo",
        "Variação aleatória do intervalo"
    ],
    RowLimit: ["Limit", "Лимит", "Limit", "Limite", "Límite", "Limite"],
    RowDuration: [
        "Time limit",
        "Лимит времени",
        "Zeitlimit",
        "Limite de temps",
        "Límite de tiempo",
        "Limite de tempo"
    ],
    HintDuration: [
        "Stop the session after this many seconds. 0 disables the limit",
        "Остановить сессию через столько секунд. 0 отключает лимит",
        "Sitzung nach so vielen Sekunden stoppen. 0 hebt das Limit auf",
        "Arrêter la session après ce nombre de secondes. 0 désactive la limite",
        "Detener la sesión después de estos segundos. 0 desactiva el límite",
        "Parar a sessão após estes segundos. 0 desativa o limite"
    ],
    HintDurationOn: [
        "Session stops automatically after {}.",
        "Сессия автоматически остановится через {}.",
        "Die Sitzung stoppt automatisch nach {}.",
        "La session s'arrête automatiquement après {}.",
        "La sesión se detiene automáticamente después de {}.",
        "A sessão para automaticamente após {}."
    ],
    HintLimit: [
        "Clicks per session. 0 means unlimited",
        "Сколько кликов сделать за сессию. 0 — без ограничения",
        "Klicks pro Sitzung. 0 bedeutet unbegrenzt",
        "Clics par session. 0 signifie illimité",
        "Clics por sesión. 0 significa ilimitado",
        "Cliques por sessão. 0 significa ilimitado"
    ],
    RowDelay: ["Delay", "Задержка", "Verzögerung", "Délai", "Retraso", "Atraso"],
    HintDelay: [
        "Pause before a new session, 0 - 10000 ms",
        "Пауза перед началом новой сессии, 0 - 10000 мс",
        "Pause vor einer neuen Sitzung, 0 - 10000 ms",
        "Pause avant une nouvelle session, 0 - 10000 ms",
        "Pausa antes de una nueva sesión, 0 - 10000 ms",
        "Pausa antes de uma nova sessão, 0 - 10000 ms"
    ],
    HintHoldClamped: [
        "Effective hold {} ms: the rate does not allow a longer press.",
        "Фактическое удержание {} мс: частота не даёт удержать дольше.",
        "Tatsächliche Haltezeit {} ms: die Rate erlaubt keinen längeren Druck.",
        "Maintien effectif {} ms : la fréquence ne permet pas plus long.",
        "Mantenimiento efectivo {} ms: la tasa no permite pulsar más tiempo.",
        "Duração efetiva {} ms: a taxa não permite pressionar por mais tempo."
    ],
    HintLimitOn: [
        "Limit of {} clicks per session; 0 disables the limit.",
        "Лимит {} кликов за сессию; 0 отключает лимит.",
        "Limit von {} Klicks pro Sitzung; 0 hebt das Limit auf.",
        "Limite de {} clics par session ; 0 désactive la limite.",
        "Límite de {} clics por sesión; 0 desactiva el límite.",
        "Limite de {} cliques por sessão; 0 desativa o limite."
    ],
    HintTarget: [
        "How and where clicks are sent",
        "Как и куда отправляются клики",
        "Wie und wohin die Klicks gehen",
        "Comment et où les clics sont envoyés",
        "Cómo y adónde van los clics",
        "Como e para onde vão os cliques"
    ],
    TargetCursor: ["CURSOR", "КУРСОР", "CURSOR", "CURSEUR", "CURSOR", "CURSOR"],
    TargetPoint: ["POINT", "ТОЧКА", "PUNKT", "POINT", "PUNTO", "PONTO"],
    RowCoords: ["Coordinates", "Координаты", "Koordinaten", "Coordonnées", "Coordenadas", "Coordenadas"],
    HintCoords: [
        "X/Y pixels from the top-left corner",
        "X/Y в пикселях от левого верхнего угла",
        "X/Y-Pixel ab der linken oberen Ecke",
        "Pixels X/Y depuis le coin supérieur gauche",
        "Píxeles X/Y desde la esquina superior izquierda",
        "Pixels X/Y a partir do canto superior esquerdo"
    ],
    CurrentPicked: [
        "Current position: {}, {}.",
        "Текущая позиция: {}, {}.",
        "Aktuelle Position: {}, {}.",
        "Position actuelle : {}, {}.",
        "Posición actual: {}, {}.",
        "Posição atual: {}, {}."
    ],
    TargetWayland: [
        "Fixed-point clicking is not available on Wayland. Use X11 or Windows.",
        "Клик в точку недоступен в Wayland. Используйте X11 или Windows.",
        "Klicken an einem festen Punkt ist unter Wayland nicht verfügbar. X11 oder Windows verwenden.",
        "Le clic à un point fixe n'est pas disponible sous Wayland. Utilisez X11 ou Windows.",
        "El clic en un punto fijo no está disponible en Wayland. Usa X11 o Windows.",
        "O clique em ponto fixo não está disponível no Wayland. Use X11 ou Windows."
    ],
    TargetNoDisplay: [
        "Fixed-point clicking requires an X11 display.",
        "Для клика в точку нужен X11-дисплей.",
        "Klicken an einem festen Punkt benötigt ein X11-Display.",
        "Le clic à un point fixe nécessite un affichage X11.",
        "El clic en un punto fijo requiere una pantalla X11.",
        "O clique em ponto fixo requer um display X11."
    ],
    PickFailed: [
        "Could not read the cursor position: {}",
        "Не удалось получить позицию курсора: {}",
        "Cursorposition konnte nicht gelesen werden: {}",
        "Impossible de lire la position du curseur : {}",
        "No se pudo leer la posición del cursor: {}",
        "Não foi possível ler a posição do cursor: {}"
    ],
    RowMulti: ["Multi-click", "Мультиклик", "Mehrfachklick", "Multi-clic", "Multiclic", "Multiclique"],
    HintMulti: [
        "Clicks sent in one pulse",
        "Сколько кликов за один импульс",
        "Klicks pro Impuls",
        "Clics par impulsion",
        "Clics por impulso",
        "Cliques por impulso"
    ],
    MultiOne: ["SINGLE", "ОДИН", "EINZEL", "SIMPLE", "UNO", "ÚNICO"],
    MultiDouble: ["DOUBLE", "ДВОЙНОЙ", "DOPPEL", "DOUBLE", "DOBLE", "DUPLO"],
    MultiTriple: ["TRIPLE", "ТРОЙНОЙ", "DREIFACH", "TRIPLE", "TRIPLE", "TRIPLO"],
    MultiHint: [
        "A 40 ms pause separates clicks inside a pulse. The limit counts every click.",
        "Между кликами внутри импульса пауза 40 мс. Лимит считает каждый клик.",
        "Zwischen den Klicks eines Impulses liegen 40 ms. Das Limit zählt jeden Klick.",
        "Une pause de 40 ms sépare les clics d'une impulsion. La limite compte chaque clic.",
        "Una pausa de 40 ms separa los clics de un impulso. El límite cuenta cada clic.",
        "Uma pausa de 40 ms separa os cliques de um impulso. O limite conta cada clique."
    ],
    RowToggleHotkey: ["Toggle", "Переключение", "Umschalten", "Basculer", "Alternar", "Alternar"],
    HintToggleHotkey: [
        "Global on/off for clicking",
        "Глобальное включение и выключение кликов",
        "Globales Ein-/Ausschalten der Klicks",
        "Activation/désactivation globale des clics",
        "Activación/desactivación global de los clics",
        "Ativação/desativação global dos cliques"
    ],
    RowHoldHotkey: ["Hold", "Удержание", "Halten", "Maintien", "Mantener", "Segurar"],
    HintHoldHotkey: [
        "Clicks run while the key is held",
        "Клики идут, пока клавиша зажата",
        "Klicks laufen, solange die Taste gehalten wird",
        "Les clics continuent tant que la touche est maintenue",
        "Los clics siguen mientras se mantiene la tecla",
        "Os cliques continuam enquanto a tecla é mantida"
    ],
    Clear: ["CLEAR", "ОЧИСТИТЬ", "LÖSCHEN", "EFFACER", "BORRAR", "LIMPAR"],
    Registered: [
        "Currently registered: {}",
        "Сейчас зарегистрирована: {}",
        "Derzeit registriert: {}",
        "Actuellement enregistré : {}",
        "Registrado actualmente: {}",
        "Registrado atualmente: {}"
    ],
    RecordWaiting: [
        "WAITING FOR KEY",
        "ЖДЁМ КЛАВИШУ",
        "WARTE AUF TASTE",
        "EN ATTENTE D'UNE TOUCHE",
        "ESPERANDO TECLA",
        "AGUARDANDO TECLA"
    ],
    NotSet: ["NOT SET", "НЕ ЗАДАНА", "NICHT GESETZT", "NON DÉFINI", "NO DEFINIDA", "NÃO DEFINIDA"],
    RecordHint: [
        "Press any key for “{}”. Click the field again to cancel.",
        "Нажмите любую клавишу для «{}». Повторный клик по полю — отмена.",
        "Drücke eine beliebige Taste für „{}“. Erneuter Klick auf das Feld bricht ab.",
        "Appuyez sur une touche pour « {} ». Cliquez à nouveau sur le champ pour annuler.",
        "Pulsa cualquier tecla para «{}». Haz clic de nuevo en el campo para cancelar.",
        "Pressione qualquer tecla para “{}”. Clique novamente no campo para cancelar."
    ],
    RecordTargetToggle: ["toggle", "переключения", "Umschalten", "basculer", "alternar", "alternar"],
    RecordTargetHold: ["hold", "удержания", "Halten", "maintien", "mantener", "segurar"],
    HotkeyPaused: [
        "Hotkey registration is paused.",
        "Регистрация горячих клавиш приостановлена.",
        "Die Tastenregistrierung ist pausiert.",
        "L'enregistrement des raccourcis est en pause.",
        "El registro de atajos está en pausa.",
        "O registro de atalhos está pausado."
    ],
    HotkeyHint: [
        "A key without modifiers also works; F12 may be reserved by Windows.",
        "Клавиша без модификаторов тоже работает; F12 может быть занята Windows.",
        "Eine Taste ohne Modifikatoren funktioniert auch; F12 kann von Windows belegt sein.",
        "Une touche sans modificateur fonctionne aussi ; F12 peut être réservée par Windows.",
        "Una tecla sin modificadores también funciona; F12 puede estar reservada por Windows.",
        "Uma tecla sem modificadores também funciona; F12 pode estar reservada pelo Windows."
    ],
    HotkeyHintX11: [
        "A key without modifiers also works; X11 resolves keys from the current keyboard layout.",
        "Клавиша без модификаторов тоже работает; X11 определяет клавиши по текущей раскладке.",
        "Eine Taste ohne Modifikatoren funktioniert auch; X11 löst Tasten über das aktuelle Tastaturlayout auf.",
        "Une touche sans modificateur fonctionne aussi ; X11 résout les touches selon la disposition actuelle du clavier.",
        "Una tecla sin modificadores también funciona; X11 resuelve las teclas según la distribución actual del teclado.",
        "Uma tecla sem modificadores também funciona; o X11 resolve as teclas pelo layout atual do teclado."
    ],
    RowGlobal: ["Global", "Глобальная", "Global", "Global", "Global", "Global"],
    HintGlobal: [
        "The compositor defines the shortcut",
        "Комбинацию задаёт композитор",
        "Der Compositor legt das Kürzel fest",
        "Le compositeur définit le raccourci",
        "El compositor define el atajo",
        "O compositor define o atalho"
    ],
    CopyBind: [
        "Click to copy the bind",
        "Нажмите, чтобы скопировать bind",
        "Klicken, um den Bind zu kopieren",
        "Cliquez pour copier le bind",
        "Haz clic para copiar el bind",
        "Clique para copiar o bind"
    ],
    BindCopied: [
        "Bind copied to the clipboard.",
        "Bind скопирован в буфер обмена.",
        "Bind in die Zwischenablage kopiert.",
        "Bind copié dans le presse-papiers.",
        "Bind copiado al portapapeles.",
        "Bind copiado para a área de transferência."
    ],
    BindHint: [
        "The compositor owns the global shortcut. Click MOD+ALT+C to copy a ready-to-use niri bind.",
        "Глобальную комбинацию задаёт композитор. Нажмите MOD+ALT+C, чтобы скопировать готовый bind для niri.",
        "Der Compositor verwaltet das globale Tastenkürzel. Klicke auf MOD+ALT+C, um einen fertigen niri-Bind zu kopieren.",
        "Le compositeur gère le raccourci global. Cliquez sur MOD+ALT+C pour copier un bind niri prêt à l'emploi.",
        "El compositor gestiona el atajo global. Haz clic en MOD+ALT+C para copiar un bind de niri listo.",
        "O compositor gerencia o atalho global. Clique em MOD+ALT+C para copiar um bind do niri pronto."
    ],
    HoldWindowsOnly: [
        "Hold-to-click and native global hotkeys are unavailable in this Wayland session. Use the compositor binding, X11 or Windows.",
        "Клик по удержанию и нативные горячие клавиши недоступны в этом сеансе Wayland. Используйте привязку композитора, X11 или Windows.",
        "Halten und native Tastenkürzel sind in dieser Wayland-Sitzung nicht verfügbar. Verwenden Sie die Compositor-Bindung, X11 oder Windows.",
        "Le maintien et les raccourcis globaux natifs ne sont pas disponibles dans cette session Wayland. Utilisez la liaison du compositeur, X11 ou Windows.",
        "El mantenimiento y los atajos globales nativos no están disponibles en esta sesión de Wayland. Usa la vinculación del compositor, X11 o Windows.",
        "O modo segurar e atalhos globais nativos não estão disponíveis nesta sessão Wayland. Use a associação do compositor, X11 ou Windows."
    ],
    HotkeyBackendLabel: [
        "Hotkey backend: {}",
        "Источник горячих клавиш: {}",
        "Hotkey-Backend: {}",
        "Moteur des raccourcis : {}",
        "Motor de atajos: {}",
        "Mecanismo de atalhos: {}"
    ],
    BackendPortal: [
        "Desktop portal",
        "Портал рабочего стола",
        "Desktop-Portal",
        "Portail du bureau",
        "Portal del escritorio",
        "Portal da área de trabalho"
    ],
    BackendEvdev: [
        "Input devices",
        "Устройства ввода",
        "Eingabegeräte",
        "Périphériques d'entrée",
        "Dispositivos de entrada",
        "Dispositivos de entrada"
    ],
    BackendCompositor: [
        "Compositor shortcut",
        "Комбинация композитора",
        "Compositor-Kürzel",
        "Raccourci du compositeur",
        "Atajo del compositor",
        "Atalho do compositor"
    ],
    BackendX11: ["X11", "X11", "X11", "X11", "X11", "X11"],
    HotkeyFallback: [
        "Fallback: {}",
        "Резервный режим: {}",
        "Ausweichmodus: {}",
        "Repli : {}",
        "Respaldo: {}",
        "Alternativa: {}"
    ],
    HotkeyHintWayland: [
        "The desktop portal or input devices register the key; your desktop layout applies.",
        "Клавишу регистрирует портал рабочего стола или устройства ввода; учитывается раскладка рабочего стола.",
        "Das Desktop-Portal oder Eingabegeräte registrieren die Taste; es gilt das Desktop-Layout.",
        "Le portail du bureau ou les périphériques d'entrée enregistrent la touche ; la disposition du bureau s'applique.",
        "El portal del escritorio o los dispositivos de entrada registran la tecla; se usa la distribución del escritorio.",
        "O portal da área de trabalho ou os dispositivos de entrada registram a tecla; vale o layout da área de trabalho."
    ],
    BindingFailed: [
        "Could not assign the key: {}. Supported keys: A-Z, 0-9, F1-F24, Space, Tab, Enter, Esc, arrows and punctuation.",
        "Не удалось назначить клавишу: {}. Поддерживаются A-Z, 0-9, F1-F24, Space, Tab, Enter, Esc, стрелки и знаки.",
        "Taste konnte nicht zugewiesen werden: {}. Unterstützt: A-Z, 0-9, F1-F24, Leertaste, Tab, Enter, Esc, Pfeile und Satzzeichen.",
        "Impossible d'assigner la touche : {}. Touches prises en charge : A-Z, 0-9, F1-F24, Espace, Tab, Entrée, Échap, flèches et ponctuation.",
        "No se pudo asignar la tecla: {}. Teclas compatibles: A-Z, 0-9, F1-F24, Espacio, Tab, Intro, Esc, flechas y signos.",
        "Não foi possível atribuir a tecla: {}. Teclas suportadas: A-Z, 0-9, F1-F24, Espaço, Tab, Enter, Esc, setas e pontuação."
    ],
    KeyAlreadyHold: [
        "This key is already assigned to hold.",
        "Эта клавиша уже назначена для удержания.",
        "Diese Taste ist bereits für Halten belegt.",
        "Cette touche est déjà assignée au maintien.",
        "Esta tecla ya está asignada a mantener.",
        "Esta tecla já está atribuída a segurar."
    ],
    KeyAlreadyToggle: [
        "This key is already assigned to toggle.",
        "Эта клавиша уже назначена для переключения.",
        "Diese Taste ist bereits für Umschalten belegt.",
        "Cette touche est déjà assignée au basculement.",
        "Esta tecla ya está asignada a alternar.",
        "Esta tecla já está atribuída a alternar."
    ],
    BoundNotice: ["{}: {}.", "{}: {}.", "{}: {}.", "{} : {}.", "{}: {}.", "{}: {}."],
    HoldDisabled: [
        "Hold key disabled.",
        "Клавиша удержания отключена.",
        "Haltetaste deaktiviert.",
        "Touche de maintien désactivée.",
        "Tecla de mantener desactivada.",
        "Tecla de segurar desativada."
    ],
    TargetSequence: ["SEQUENCE", "СЕРИЯ", "SEQUENZ", "SÉQUENCE", "SECUENCIA", "SEQUÊNCIA"],
    TargetRandom: ["RANDOM", "СЛУЧАЙНО", "ZUFALL", "ALÉATOIRE", "ALEATORIO", "ALEATÓRIO"],
    TargetKeys: ["KEYS", "КЛАВИШИ", "TASTEN", "TOUCHES", "TECLAS", "TECLAS"],
    ModeKeysHint: [
        "The chosen key is pressed repeatedly at the configured speed.",
        "Выбранная клавиша нажимается повторно с заданной скоростью.",
        "Die gewählte Taste wird mit der eingestellten Geschwindigkeit wiederholt.",
        "La touche choisie est répétée à la vitesse définie.",
        "La tecla elegida se pulsa repetidamente a la velocidad configurada.",
        "A tecla escolhida é pressionada repetidamente na velocidade definida."
    ],
    RowKey: ["Key", "Клавиша", "Taste", "Touche", "Tecla", "Tecla"],
    HintKey: [
        "Click the key, then press the key to repeat",
        "Нажмите на поле и введите клавишу для повтора",
        "Auf die Taste klicken und dann die gewünschte Taste drücken",
        "Cliquez sur la touche, puis appuyez sur la touche à répéter",
        "Haz clic en la tecla y luego pulsa la tecla que quieres repetir",
        "Clique na tecla e depois pressione a tecla que deseja repetir"
    ],
    KeyRecord: ["Press a key…", "Нажмите клавишу…", "Taste drücken…", "Appuyez sur une touche…", "Pulsa una tecla…", "Pressione uma tecla…"],
    HintKeyReadOnly: [
        "Change the key in Advanced → Mode.",
        "Изменить клавишу можно в расширенном режиме → «Режим».",
        "Die Taste lässt sich im erweiterten Modus unter „Modus“ ändern.",
        "Changez la touche en mode Avancé → Mode.",
        "Cambia la tecla en el modo Avanzado → Modo.",
        "Altere a tecla no modo Avançado → Modo."
    ],
    RowModifiers: ["Modifiers", "Модификаторы", "Modifikatoren", "Modificateurs", "Modificadores", "Modificadores"],
    HintModifiers: [
        "Add Ctrl, Alt, Shift or Win to the repeated key",
        "Добавить Ctrl, Alt, Shift или Win к нажимаемой клавише",
        "Ctrl, Alt, Shift oder Win zur Taste hinzufügen",
        "Ajouter Ctrl, Alt, Shift ou Win à la touche répétée",
        "Añadir Ctrl, Alt, Shift o Win a la tecla repetida",
        "Adicionar Ctrl, Alt, Shift ou Win à tecla repetida"
    ],
    TargetHold: ["HOLD", "ЗАЖАТИЕ", "HALTEN", "MAINTIEN", "MANTENER", "SEGURAR"],
    PickWaiting: [
        "Click anywhere to pick a point. Esc cancels.",
        "Кликните в любом месте, чтобы выбрать точку. Esc — отмена.",
        "Klicke irgendwo, um einen Punkt zu wählen. Esc bricht ab.",
        "Cliquez n'importe où pour choisir un point. Échap annule.",
        "Haz clic en cualquier lugar para elegir un punto. Esc cancela.",
        "Clique em qualquer lugar para escolher um ponto. Esc cancela."
    ],
    PickCancelled: [
        "Point picking cancelled.",
        "Выбор точки отменён.",
        "Punktwahl abgebrochen.",
        "Sélection du point annulée.",
        "Selección de punto cancelada.",
        "Seleção de ponto cancelada."
    ],
    PickHint: [
        "Pick a point (Esc cancels)",
        "Выбрать точку (Esc — отмена)",
        "Punkt wählen (Esc bricht ab)",
        "Choisir un point (Échap annule)",
        "Elegir un punto (Esc cancela)",
        "Escolher um ponto (Esc cancela)"
    ],
    QuickScreen: ["Screen", "Экран", "Bildschirm", "Écran", "Pantalla", "Tela"],
    QuickScreenHint: [
        "Move the target to the centre of the screen.",
        "Поставить цель в центр экрана.",
        "Setzt das Ziel in die Bildschirmmitte.",
        "Placer la cible au centre de l'écran.",
        "Mover el objetivo al centro de la pantalla.",
        "Mover o alvo para o centro da tela."
    ],
    QuickWindow: ["Window", "Окно", "Fenster", "Fenêtre", "Ventana", "Janela"],
    QuickWindowHint: [
        "Centre of the last window you used.",
        "Центр последнего использованного окна.",
        "Mitte des zuletzt verwendeten Fensters.",
        "Centre de la dernière fenêtre utilisée.",
        "Centro de la última ventana usada.",
        "Centro da última janela usada."
    ],
    QuickWindowFocus: [
        "Focus the target window first, then press Window.",
        "Сначала переключитесь в нужное окно, затем нажмите «Окно».",
        "Zuerst das Zielfenster fokussieren, dann Fenster drücken.",
        "Activez d'abord la fenêtre cible, puis appuyez sur Fenêtre.",
        "Primero enfoca la ventana objetivo y luego pulsa Ventana.",
        "Foque primeiro a janela de destino e depois pressione Janela."
    ],
    QuickPaste: ["Paste", "Вставить", "Einfügen", "Coller", "Pegar", "Colar"],
    QuickPasteHint: [
        "Read X and Y from the clipboard.",
        "Взять X и Y из буфера обмена.",
        "X und Y aus der Zwischenablage übernehmen.",
        "Lire X et Y depuis le presse-papiers.",
        "Leer X e Y del portapapeles.",
        "Ler X e Y da área de transferência."
    ],
    QuickCopy: ["Copy", "Копировать", "Kopieren", "Copier", "Copiar", "Copiar"],
    QuickCopyHint: [
        "Copy these coordinates to the clipboard.",
        "Скопировать эти координаты в буфер обмена.",
        "Diese Koordinaten in die Zwischenablage kopieren.",
        "Copier ces coordonnées dans le presse-papiers.",
        "Copiar estas coordenadas al portapapeles.",
        "Copiar estas coordenadas para a área de transferência."
    ],
    QuickCopied: ["Coordinates copied.", "Координаты скопированы.", "Koordinaten kopiert.", "Coordonnées copiées.", "Coordenadas copiadas.", "Coordenadas copiadas."],
    QuickPasteInvalid: [
        "The clipboard does not contain X, Y coordinates.",
        "В буфере обмена нет координат X, Y.",
        "Die Zwischenablage enthält keine X,Y-Koordinaten.",
        "Le presse-papiers ne contient pas de coordonnées X, Y.",
        "El portapapeles no contiene coordenadas X, Y.",
        "A área de transferência não contém coordenadas X, Y."
    ],
    QuickUnavailable: [
        "That target is not available on this display.",
        "Эта цель недоступна на этом дисплее.",
        "Dieses Ziel ist auf diesem Display nicht verfügbar.",
        "Cette cible n'est pas disponible sur cet écran.",
        "Ese objetivo no está disponible en esta pantalla.",
        "Esse alvo não está disponível nesta tela."
    ],
    RowInterval: ["Point interval", "Интервал точек", "Punktintervall", "Intervalle des points", "Intervalo de puntos", "Intervalo dos pontos"],
    HintInterval: [
        "Delay between sequence points, 1 - 60000 ms",
        "Пауза между точками последовательности, 1 - 60000 мс",
        "Pause zwischen den Punkten der Sequenz, 1 - 60000 ms",
        "Délai entre les points de la séquence, 1 - 60000 ms",
        "Pausa entre los puntos de la secuencia, 1 - 60000 ms",
        "Pausa entre os pontos da sequência, 1 - 60000 ms"
    ],
    RowRandomInterval: [
        "Random interval",
        "Случайный интервал",
        "Zufallsintervall",
        "Intervalle aléatoire",
        "Intervalo aleatorio",
        "Intervalo aleatório"
    ],
    HintRandomInterval: [
        "Delay between clicks at random points, 10 - 60000 ms",
        "Пауза между кликами в случайных точках, 10 - 60000 мс",
        "Pause zwischen Klicks an zufälligen Punkten, 10 - 60000 ms",
        "Délai entre les clics à des points aléatoires, 10 - 60000 ms",
        "Pausa entre clics en puntos aleatorios, 10 - 60000 ms",
        "Pausa entre cliques em pontos aleatórios, 10 - 60000 ms"
    ],
    HintRandomMode: [
        "Clicks land on random spots across the whole desktop. Speed, hold and jitter are ignored.",
        "Клики попадают в случайные точки по всему рабочему столу. Скорость, удержание и джиттер не используются.",
        "Klicks landen an zufälligen Stellen auf dem gesamten Desktop. Geschwindigkeit, Haltezeit und Jitter werden ignoriert.",
        "Les clics tombent à des endroits aléatoires sur tout le bureau. Vitesse, maintien et variation sont ignorés.",
        "Los clics caen en puntos aleatorios por todo el escritorio. La velocidad, el mantenimiento y la variación se ignoran.",
        "Os cliques caem em pontos aleatórios por toda a área de trabalho. Velocidade, duração e variação são ignorados."
    ],
    HintHoldMode: [
        "Press Start or the hotkey to hold the selected button; press again to release.",
        "Нажмите «Старт» или хоткей, чтобы зажать выбранную кнопку; нажмите ещё раз, чтобы отпустить.",
        "Start oder die Tastenkombination drücken, um die gewählte Taste zu halten; erneut drücken zum Loslassen.",
        "Appuyez sur Démarrer ou le raccourci pour maintenir le bouton choisi ; appuyez à nouveau pour relâcher.",
        "Pulsa Iniciar o el atajo para mantener pulsado el botón elegido; pulsa otra vez para soltarlo.",
        "Pressione Iniciar ou o atalho para manter o botão escolhido pressionado; pressione de novo para soltar."
    ],
    ModeHoldHint: [
        "The selected button stays pressed until you stop.",
        "Выбранная кнопка остаётся зажатой до остановки.",
        "Die gewählte Maustaste bleibt bis zum Stopp gedrückt.",
        "Le bouton choisi reste enfoncé jusqu'à l'arrêt.",
        "El botón elegido sigue pulsado hasta detener.",
        "O botão escolhido permanece pressionado até parar."
    ],
    HintRandomClicks: [
        "Random mode clicks once per interval. The limit 0 means unlimited.",
        "Случайный режим кликает раз в интервал. Лимит 0 — без ограничения.",
        "Der Zufallsmodus klickt einmal pro Intervall. Limit 0 bedeutet unbegrenzt.",
        "Le mode aléatoire clique une fois par intervalle. Limite 0 signifie illimité.",
        "El modo aleatorio hace clic una vez por intervalo. Límite 0 significa ilimitado.",
        "O modo aleatório clica uma vez por intervalo. Limite 0 significa ilimitado."
    ],
    RowPoints: ["Points", "Точки", "Punkte", "Points", "Puntos", "Pontos"],
    HintPoints: [
        "Clicks move through these points in order; at least two are required",
        "Клики по очереди проходят по этим точкам; нужно минимум две",
        "Klicks laufen der Reihe nach durch diese Punkte; mindestens zwei nötig",
        "Les clics parcourent ces points dans l'ordre ; il en faut au moins deux",
        "Los clics recorren estos puntos en orden; se necesitan al menos dos",
        "Os cliques percorrem estes pontos em ordem; são necessários pelo menos dois"
    ],
    AddPoint: ["ADD POINT", "ДОБАВИТЬ ТОЧКУ", "PUNKT HINZUFÜGEN", "AJOUTER UN POINT", "AÑADIR PUNTO", "ADICIONAR PONTO"],
    RemovePoint: ["Remove point", "Удалить точку", "Punkt entfernen", "Supprimer le point", "Eliminar punto", "Remover ponto"],
    PointsEmpty: [
        "No points yet. Press Add point, then click the target location.",
        "Точек пока нет. Нажмите «Добавить точку», затем кликните по нужному месту.",
        "Noch keine Punkte. Klicke auf „Punkt hinzufügen“ und dann auf die Zielstelle.",
        "Aucun point. Cliquez sur « Ajouter un point », puis sur la cible.",
        "Aún no hay puntos. Pulsa «Añadir punto» y luego haz clic en el destino.",
        "Ainda não há pontos. Pressione «Adicionar ponto» e clique no destino."
    ],
    PointsFull: [
        "The maximum of 16 points is reached.",
        "Достигнут максимум из 16 точек.",
        "Das Maximum von 16 Punkten ist erreicht.",
        "Le maximum de 16 points est atteint.",
        "Se ha alcanzado el máximo de 16 puntos.",
        "O máximo de 16 pontos foi atingido."
    ],
    CursorModeHint: [
        "Clicks follow the current cursor position.",
        "Клики идут в текущую позицию курсора.",
        "Klicks folgen der aktuellen Cursorposition.",
        "Les clics suivent la position actuelle du curseur.",
        "Los clics siguen la posición actual del cursor.",
        "Os cliques seguem a posição atual do cursor."
    ],
    SequenceSpeedHint: [
        "The point interval controls the speed in sequence mode.",
        "В режиме последовательности скорость задаёт интервал точек.",
        "Im Sequenzmodus bestimmt das Punktintervall die Geschwindigkeit.",
        "En mode séquence, l'intervalle des points définit la vitesse.",
        "En modo secuencia, el intervalo de puntos define la velocidad.",
        "No modo sequência, o intervalo dos pontos define a velocidade."
    ],
    HeroSequenceClicks: [
        "Sequence of {} points.",
        "Последовательность из {} точек.",
        "Sequenz aus {} Punkten.",
        "Séquence de {} points.",
        "Secuencia de {} puntos.",
        "Sequência de {} pontos."
    ],
    HeroRandomClicks: [
        "Clicks at random desktop points.",
        "Клики в случайных точках рабочего стола.",
        "Klicks an zufälligen Desktop-Punkten.",
        "Clics à des points aléatoires du bureau.",
        "Clics en puntos aleatorios del escritorio.",
        "Cliques em pontos aleatórios da área de trabalho."
    ],
    RowMinimizeTray: ["Minimize to tray", "Свернуть в трей", "In den Infobereich minimieren", "Réduire dans la zone de notification", "Minimizar a la bandeja", "Minimizar para a bandeja"],
    HintMinimizeTray: [
        "Hide the window in the notification area when it is closed. Minimizing still uses the taskbar.",
        "Скрывать окно в области уведомлений при закрытии. Сворачивание по-прежнему уходит на панель задач.",
        "Das Fenster beim Schließen im Infobereich verbergen. Minimieren nutzt weiterhin die Taskleiste.",
        "Masquer la fenêtre dans la zone de notification à la fermeture. Réduire utilise toujours la barre des tâches.",
        "Ocultar la ventana en el área de notificación al cerrarla. Minimizar sigue usando la barra de tareas.",
        "Ocultar a janela na área de notificação ao fechar. Minimizar continua usando a barra de tarefas."
    ],
    TrayStart: ["Start", "Старт", "Starten", "Démarrer", "Iniciar", "Iniciar"],
    TrayStop: ["Stop", "Стоп", "Stoppen", "Arrêter", "Detener", "Parar"],
    TrayPause: ["Pause", "Пауза", "Pausieren", "Pause", "Pausar", "Pausar"],
    TrayResume: ["Resume", "Продолжить", "Fortsetzen", "Reprendre", "Reanudar", "Retomar"],
    TrayStatusRunning: ["Running", "Работает", "Läuft", "En cours", "En ejecución", "Em execução"],
    TrayStatusPaused: ["Paused", "Пауза", "Pausiert", "En pause", "En pausa", "Pausado"],
    TrayStatusStopped: ["Stopped", "Остановлено", "Gestoppt", "Arrêté", "Detenido", "Parado"],
    TrayProfiles: ["Profiles", "Профили", "Profile", "Profils", "Perfiles", "Perfis"],
    TrayShow: ["Show", "Показать", "Anzeigen", "Afficher", "Mostrar", "Mostrar"],
    TrayExit: ["Exit", "Выход", "Beenden", "Quitter", "Salir", "Sair"],
    TrayFailed: [
        "Could not create the tray icon: {}",
        "Не удалось создать значок в трее: {}",
        "Das Infobereichssymbol konnte nicht erstellt werden: {}",
        "Impossible de créer l'icône de la zone de notification : {}",
        "No se pudo crear el icono de la bandeja: {}",
        "Não foi possível criar o ícone da bandeja: {}"
    ],
    TrayEnabled: [
        "Minimize to tray enabled.",
        "Сворачивание в трей включено.",
        "Minimieren in den Infobereich aktiviert.",
        "Réduction dans la zone de notification activée.",
        "Minimizar a la bandeja activado.",
        "Minimizar para a bandeja ativado."
    ],
    ElevationWarn: [
        "Not running as administrator: clicks are ignored by elevated apps and games.",
        "Приложение запущено без прав администратора: повышенные приложения и игры игнорируют клики.",
        "Läuft nicht als Administrator: Erhöhte Apps und Spiele ignorieren die Klicks.",
        "Ne s'exécute pas en administrateur : les applications et jeux élevés ignorent les clics.",
        "No se ejecuta como administrador: las aplicaciones y juegos elevados ignoran los clics.",
        "Não está em execução como administrador: aplicações e jogos elevados ignoram os cliques."
    ],
    ElevationRestart: [
        "RESTART AS ADMINISTRATOR",
        "ПЕРЕЗАПУСТИТЬ ОТ АДМИНИСТРАТОРА",
        "Als Administrator neu starten",
        "REDÉMARRER EN ADMINISTRATEUR",
        "REINICIAR COMO ADMINISTRADOR",
        "REINICIAR COMO ADMINISTRADOR"
    ],
    ElevationRestarting: [
        "Restarting with administrator privileges…",
        "Перезапуск с правами администратора…",
        "Neustart mit Administratorrechten…",
        "Redémarrage en tant qu'administrateur…",
        "Reiniciando como administrador…",
        "Reiniciando como administrador…"
    ],
    ElevationFailed: [
        "Could not restart as administrator: {}",
        "Не удалось перезапустить от администратора: {}",
        "Neustart als Administrator fehlgeschlagen: {}",
        "Impossible de redémarrer en administrateur : {}",
        "No se pudo reiniciar como administrador: {}",
        "Não foi possível reiniciar como administrador: {}"
    ],
    RowProfile: ["PROFILE", "ПРОФИЛЬ", "PROFIL", "PROFIL", "PERFIL", "PERFIL"],
    HintProfile: [
        "Switch the click settings between saved profiles.",
        "Переключение параметров кликов между сохранёнными профилями.",
        "Wechselt die Klick-Einstellungen zwischen gespeicherten Profilen.",
        "Changer les réglages de clic entre les profils enregistrés.",
        "Cambia los ajustes de clic entre perfiles guardados.",
        "Alterna as configurações de clique entre perfis salvos."
    ],
    ProfileModified: [
        "modified",
        "изменён",
        "geändert",
        "modifié",
        "modificado",
        "modificado"
    ],
    ProfileSave: ["SAVE", "СОХРАНИТЬ", "SPEICHERN", "ENREGISTRER", "GUARDAR", "SALVAR"],
    ProfileSaveAs: [
        "SAVE AS…",
        "СОХРАНИТЬ КАК…",
        "SPEICHERN UNTER…",
        "ENREGISTRER SOUS…",
        "GUARDAR COMO…",
        "SALVAR COMO…"
    ],
    ProfileExport: [
        "EXPORT…",
        "ЭКСПОРТ…",
        "EXPORTIEREN…",
        "EXPORTER…",
        "EXPORTAR…",
        "EXPORTAR…"
    ],
    ProfileImport: [
        "IMPORT…",
        "ИМПОРТ…",
        "IMPORTIEREN…",
        "IMPORTER…",
        "IMPORTAR…",
        "IMPORTAR…"
    ],
    ProfileDelete: ["DELETE", "УДАЛИТЬ", "LÖSCHEN", "SUPPRIMER", "ELIMINAR", "EXCLUIR"],
    ProfileRename: [
        "RENAME",
        "ПЕРЕИМЕНОВАТЬ",
        "UMBENENNEN",
        "RENOMMER",
        "RENOMBRAR",
        "RENOMEAR"
    ],
    ProfileDuplicate: [
        "DUPLICATE",
        "ДУБЛИРОВАТЬ",
        "DUPLIZIEREN",
        "DUPLIQUER",
        "DUPLICAR",
        "DUPLICAR"
    ],
    ProfileNameTaken: [
        "A profile with this name already exists.",
        "Профиль с таким именем уже существует.",
        "Ein Profil mit diesem Namen existiert bereits.",
        "Un profil portant ce nom existe déjà.",
        "Ya existe un perfil con este nombre.",
        "Já existe um perfil com este nome."
    ],
    ProfileRenamed: [
        "Profile renamed to “{}”.",
        "Профиль переименован в «{}».",
        "Profil in „{}“ umbenannt.",
        "Profil renommé en « {} ».",
        "Perfil renombrado a «{}».",
        "Perfil renomeado para “{}”."
    ],
    ProfileDuplicated: [
        "Profile “{}” duplicated.",
        "Профиль «{}» дублирован.",
        "Profil „{}“ dupliziert.",
        "Profil « {} » dupliqué.",
        "Perfil «{}» duplicado.",
        "Perfil “{}” duplicado."
    ],
    ProfileRenameTitle: [
        "RENAME PROFILE",
        "ПЕРЕИМЕНОВАТЬ ПРОФИЛЬ",
        "PROFIL UMBENENNEN",
        "RENOMMER LE PROFIL",
        "RENOMBRAR PERFIL",
        "RENOMEAR PERFIL"
    ],
    ProfileRenameQuestion: [
        "Rename the saved profile",
        "Переименовать сохранённый профиль",
        "Gespeichertes Profil umbenennen",
        "Renommer le profil enregistré",
        "Renombrar el perfil guardado",
        "Renomear o perfil salvo"
    ],
    ProfileRenameText: [
        "Only the profile name changes. Stored settings and unsaved edits stay as they are.",
        "Меняется только имя профиля. Сохранённые настройки и несохранённые правки остаются как есть.",
        "Nur der Profilname ändert sich. Gespeicherte Einstellungen und ungespeicherte Änderungen bleiben unverändert.",
        "Seul le nom du profil change. Les réglages enregistrés et les modifications non enregistrées restent tels quels.",
        "Solo cambia el nombre del perfil. Los ajustes guardados y los cambios sin guardar permanecen igual.",
        "Apenas o nome do perfil muda. As configurações salvas e as alterações não salvas permanecem como estão."
    ],
    ProfileDuplicateTitle: [
        "DUPLICATE PROFILE",
        "ДУБЛИРОВАТЬ ПРОФИЛЬ",
        "PROFIL DUPLIZIEREN",
        "DUPLIQUER LE PROFIL",
        "DUPLICAR PERFIL",
        "DUPLICAR PERFIL"
    ],
    ProfileDuplicateQuestion: [
        "Save a copy of the current settings as a new profile",
        "Сохранить копию текущих настроек как новый профиль",
        "Kopie der aktuellen Einstellungen als neues Profil speichern",
        "Enregistrer une copie des réglages actuels comme nouveau profil",
        "Guardar una copia de los ajustes actuales como nuevo perfil",
        "Salvar uma cópia das configurações atuais como novo perfil"
    ],
    ProfilePresetDefault: ["Default", "Обычный", "Standard", "Standard", "Estándar", "Padrão"],
    ProfileSaved: [
        "Profile saved.",
        "Профиль сохранён.",
        "Profil gespeichert.",
        "Profil enregistré.",
        "Perfil guardado.",
        "Perfil salvo."
    ],
    ProfileSavedAs: [
        "Profile “{}” saved.",
        "Профиль «{}» сохранён.",
        "Profil „{}“ gespeichert.",
        "Profil « {} » enregistré.",
        "Perfil «{}» guardado.",
        "Perfil “{}” salvo."
    ],
    ProfileApplied: [
        "Profile “{}” applied.",
        "Профиль «{}» применён.",
        "Profil „{}“ angewendet.",
        "Profil « {} » appliqué.",
        "Perfil «{}» aplicado.",
        "Perfil “{}” aplicado."
    ],
    ProfileExported: [
        "Profile saved to {}",
        "Профиль сохранён в {}",
        "Profil gespeichert unter {}",
        "Profil enregistré dans {}",
        "Perfil guardado en {}",
        "Perfil salvo em {}"
    ],
    ProfileImported: [
        "Profile “{}” imported.",
        "Профиль «{}» импортирован.",
        "Profil „{}“ importiert.",
        "Profil « {} » importé.",
        "Perfil «{}» importado.",
        "Perfil “{}” importado."
    ],
    ProfileDeleted: [
        "Profile “{}” deleted.",
        "Профиль «{}» удалён.",
        "Profil „{}“ gelöscht.",
        "Profil « {} » supprimé.",
        "Perfil «{}» eliminado.",
        "Perfil “{}” excluído."
    ],
    ProfileDeleteTitle: ["PROFILE", "ПРОФИЛЬ", "PROFIL", "PROFIL", "PERFIL", "PERFIL"],
    ProfileDeleteQuestion: [
        "Delete “{}”?",
        "Удалить «{}»?",
        "„{}“ löschen?",
        "Supprimer « {} » ?",
        "¿Eliminar «{}»?",
        "Excluir “{}”?"
    ],
    ProfileDeleteText: [
        "The current click settings stay active, but the saved profile is removed.",
        "Текущие параметры кликов останутся активными, но сохранённый профиль будет удалён.",
        "Die aktuellen Klick-Einstellungen bleiben aktiv, das gespeicherte Profil wird entfernt.",
        "Les réglages de clic actuels restent actifs, mais le profil enregistré est supprimé.",
        "Los ajustes de clic actuales siguen activos, pero el perfil guardado se elimina.",
        "As configurações de clique atuais continuam ativas, mas o perfil salvo é removido."
    ],
    ProfileSaveAsTitle: [
        "SAVE PROFILE",
        "СОХРАНИТЬ ПРОФИЛЬ",
        "PROFIL SPEICHERN",
        "ENREGISTRER LE PROFIL",
        "GUARDAR PERFIL",
        "SALVAR PERFIL"
    ],
    ProfileSaveAsQuestion: [
        "Save the current settings as a profile",
        "Сохранить текущие настройки как профиль",
        "Aktuelle Einstellungen als Profil speichern",
        "Enregistrer les réglages actuels comme profil",
        "Guardar los ajustes actuales como perfil",
        "Salvar as configurações atuais como perfil"
    ],
    ProfileSaveAsText: [
        "A profile stores click settings only. Theme, language and hotkeys stay global.",
        "Профиль хранит только параметры кликов. Тема, язык и горячие клавиши остаются общими.",
        "Ein Profil speichert nur Klick-Einstellungen. Design, Sprache und Tasten bleiben global.",
        "Un profil ne contient que les réglages de clic. Le thème, la langue et les raccourcis restent globaux.",
        "Un perfil solo guarda los ajustes de clic. El tema, el idioma y los atajos son globales.",
        "Um perfil guarda apenas as configurações de clique. Tema, idioma e atalhos são globais."
    ],
    ProfileNameLabel: [
        "PROFILE NAME",
        "ИМЯ ПРОФИЛЯ",
        "PROFILNAME",
        "NOM DU PROFIL",
        "NOMBRE DEL PERFIL",
        "NOME DO PERFIL"
    ],
    ProfileNameHint: [
        "Profile name",
        "Имя профиля",
        "Profilname",
        "Nom du profil",
        "Nombre del perfil",
        "Nome do perfil"
    ],
    ProfileExportTitle: [
        "EXPORT PROFILE",
        "ЭКСПОРТ ПРОФИЛЯ",
        "PROFIL EXPORTIEREN",
        "EXPORTER LE PROFIL",
        "EXPORTAR PERFIL",
        "EXPORTAR PERFIL"
    ],
    ProfileExportQuestion: [
        "Save the profile to a file",
        "Сохранить профиль в файл",
        "Profil in einer Datei speichern",
        "Enregistrer le profil dans un fichier",
        "Guardar el perfil en un archivo",
        "Salvar o perfil em um arquivo"
    ],
    ProfileExportText: [
        "Enter any file path. A .toml extension is added automatically.",
        "Укажите любой путь к файлу. Расширение .toml добавится автоматически.",
        "Beliebigen Dateipfad eingeben. Die Endung .toml wird automatisch ergänzt.",
        "Indiquez n'importe quel chemin. L'extension .toml est ajoutée automatiquement.",
        "Indica cualquier ruta de archivo. La extensión .toml se añade automáticamente.",
        "Informe qualquer caminho de arquivo. A extensão .toml é adicionada automaticamente."
    ],
    ProfileOverwriteWarning: [
        "A file with this name already exists and will be replaced.",
        "Файл с таким именем уже существует и будет заменён.",
        "Eine Datei mit diesem Namen existiert bereits und wird ersetzt.",
        "Un fichier portant ce nom existe déjà et sera remplacé.",
        "Ya existe un archivo con este nombre y se reemplazará.",
        "Já existe um arquivo com este nome e ele será substituído."
    ],
    ProfileImportTitle: [
        "IMPORT PROFILE",
        "ИМПОРТ ПРОФИЛЯ",
        "PROFIL IMPORTIEREN",
        "IMPORTER LE PROFIL",
        "IMPORTAR PERFIL",
        "IMPORTAR PERFIL"
    ],
    ProfileImportQuestion: [
        "Open a profile file",
        "Открыть файл профиля",
        "Eine Profildatei öffnen",
        "Ouvrir un fichier de profil",
        "Abrir un archivo de perfil",
        "Abrir um arquivo de perfil"
    ],
    ProfileImportText: [
        "Enter the path to a profile .toml file.",
        "Укажите путь к .toml файлу профиля.",
        "Pfad zu einer Profildatei im .toml-Format eingeben.",
        "Indiquez le chemin d'un fichier de profil .toml.",
        "Indica la ruta de un archivo de perfil .toml.",
        "Informe o caminho de um arquivo de perfil .toml."
    ],
    ProfilePathLabel: [
        "FILE PATH",
        "ПУТЬ К ФАЙЛУ",
        "DATEIPFAD",
        "CHEMIN DU FICHIER",
        "RUTA DEL ARCHIVO",
        "CAMINHO DO ARQUIVO"
    ],
    ProfilePathHint: [
        "~/Documents/profile.toml",
        "~/Документы/профиль.toml",
        "~/Dokumente/profil.toml",
        "~/Documents/profil.toml",
        "~/Documentos/perfil.toml",
        "~/Documentos/perfil.toml"
    ],
    ProfileDialogSave: ["SAVE", "СОХРАНИТЬ", "SPEICHERN", "ENREGISTRER", "GUARDAR", "SALVAR"],
    ProfileDialogOpen: ["OPEN", "ОТКРЫТЬ", "ÖFFNEN", "OUVRIR", "ABRIR", "ABRIR"],
    ProfileNameEmpty: [
        "Enter a profile name.",
        "Введите имя профиля.",
        "Profilnamen eingeben.",
        "Saisissez un nom de profil.",
        "Introduce un nombre de perfil.",
        "Informe um nome de perfil."
    ],
    ProfileNameTooLong: [
        "The profile name is longer than 40 characters.",
        "Имя профиля длиннее 40 символов.",
        "Der Profilname ist länger als 40 Zeichen.",
        "Le nom du profil dépasse 40 caractères.",
        "El nombre del perfil supera los 40 caracteres.",
        "O nome do perfil tem mais de 40 caracteres."
    ],
    ProfileExportFailed: [
        "Could not save the profile: {:#}",
        "Не удалось сохранить профиль: {:#}",
        "Profil konnte nicht gespeichert werden: {:#}",
        "Impossible d'enregistrer le profil : {:#}",
        "No se pudo guardar el perfil: {:#}",
        "Não foi possível salvar o perfil: {:#}"
    ],
    ProfileImportFailed: [
        "Could not import the profile: {:#}",
        "Не удалось импортировать профиль: {:#}",
        "Profil konnte nicht importiert werden: {:#}",
        "Impossible d'importer le profil : {:#}",
        "No se pudo importar el perfil: {:#}",
        "Não foi possível importar o perfil: {:#}"
    ],
    ConfigBackup: [
        "BACK UP CONFIG…",
        "КОПИЯ НАСТРОЕК…",
        "KONFIG SICHERN…",
        "SAUVER CONFIG…",
        "COPIAR CONFIGURACIÓN…",
        "BACKUP DA CONFIG…"
    ],
    ConfigRestore: [
        "RESTORE CONFIG…",
        "ВОССТАНОВИТЬ КОПИЮ…",
        "KONFIG WIEDERHERSTELLEN…",
        "RESTAURER CONFIG…",
        "RESTAURAR CONFIGURACIÓN…",
        "RESTAURAR CONFIG…"
    ],
    ConfigBackupTitle: [
        "BACK UP CONFIGURATION",
        "КОПИЯ КОНФИГУРАЦИИ",
        "KONFIGURATION SICHERN",
        "SAUVEGARDER LA CONFIGURATION",
        "COPIAR LA CONFIGURACIÓN",
        "FAZER BACKUP DA CONFIGURAÇÃO"
    ],
    ConfigBackupQuestion: [
        "Save gui.toml and backgrounds",
        "Сохранить gui.toml и фоны",
        "gui.toml und Hintergründe speichern",
        "Enregistrer gui.toml et les arrière-plans",
        "Guardar gui.toml y los fondos",
        "Salvar gui.toml e os fundos"
    ],
    ConfigBackupText: [
        "Enter a folder. gui.toml and the backgrounds folder are copied there; nothing is deleted.",
        "Укажите папку. В неё будут скопированы gui.toml и папка backgrounds; ничего не удаляется.",
        "Ordner angeben. gui.toml und der Ordner backgrounds werden dorthin kopiert; nichts wird gelöscht.",
        "Indiquez un dossier. gui.toml et le dossier backgrounds y seront copiés ; rien n'est supprimé.",
        "Indica una carpeta. gui.toml y la carpeta backgrounds se copian allí; no se borra nada.",
        "Informe uma pasta. gui.toml e a pasta backgrounds são copiados para ela; nada é apagado."
    ],
    ConfigRestoreTitle: [
        "RESTORE CONFIGURATION",
        "ВОССТАНОВЛЕНИЕ КОНФИГУРАЦИИ",
        "KONFIGURATION WIEDERHERSTELLEN",
        "RESTAURER LA CONFIGURATION",
        "RESTAURAR LA CONFIGURACIÓN",
        "RESTAURAR A CONFIGURAÇÃO"
    ],
    ConfigRestoreQuestion: [
        "Replace the current configuration from a backup folder",
        "Заменить текущую конфигурацию копией из папки",
        "Aktuelle Konfiguration aus einem Sicherungsordner ersetzen",
        "Remplacer la configuration actuelle par une sauvegarde",
        "Reemplazar la configuración actual desde una copia",
        "Substituir a configuração atual por um backup"
    ],
    ConfigRestoreText: [
        "Enter a folder made by Back up config. Current gui.toml is replaced and same-named background files are overwritten.",
        "Укажите папку, созданную копированием. Текущий gui.toml будет заменён, а одноимённые фоны перезаписаны.",
        "Ordner einer Sicherung angeben. Die aktuelle gui.toml wird ersetzt und gleichnamige Hintergrunddateien überschrieben.",
        "Indiquez un dossier créé par la sauvegarde. Le gui.toml actuel est remplacé et les arrière-plans de même nom écrasés.",
        "Indica una carpeta creada al copiar. Se reemplaza gui.toml y se sobrescriben los fondos con el mismo nombre.",
        "Informe uma pasta criada pelo backup. O gui.toml atual é substituído e fundos com o mesmo nome são sobrescritos."
    ],
    ConfigBackupLabel: [
        "BACKUP FOLDER",
        "ПАПКА ДЛЯ КОПИИ",
        "SICHERUNGSORDNER",
        "DOSSIER DE SAUVEGARDE",
        "CARPETA DE COPIA",
        "PASTA DE BACKUP"
    ],
    ConfigBackupHint: [
        "~/Documents/v-autoclicker-backup",
        "~/Документы/v-autoclicker-backup",
        "~/Dokumente/v-autoclicker-backup",
        "~/Documents/v-autoclicker-backup",
        "~/Documentos/v-autoclicker-backup",
        "~/Documentos/v-autoclicker-backup"
    ],
    ConfigBackupAction: ["BACK UP", "СОХРАНИТЬ", "SICHERN", "SAUVEGARDER", "COPIAR", "BACKUP"],
    ConfigRestoreAction: [
        "RESTORE",
        "ВОССТАНОВИТЬ",
        "WIEDERHERSTELLEN",
        "RESTAURER",
        "RESTAURAR",
        "RESTAURAR"
    ],
    ConfigBackedUp: [
        "Configuration backed up to {} ({} background files).",
        "Копия конфигурации сохранена в {} (файлов фона: {}).",
        "Konfiguration gesichert nach {} ({} Hintergrunddateien).",
        "Configuration sauvegardée dans {} ({} arrière-plans).",
        "Configuración copiada en {} ({} fondos).",
        "Configuração salva em {} ({} fundos)."
    ],
    ConfigRestored: [
        "Configuration restored from {} ({} background files).",
        "Конфигурация восстановлена из {} (файлов фона: {}).",
        "Konfiguration wiederhergestellt aus {} ({} Hintergrunddateien).",
        "Configuration restaurée depuis {} ({} arrière-plans).",
        "Configuración restaurada desde {} ({} fondos).",
        "Configuração restaurada de {} ({} fundos)."
    ],
    ConfigBackupFailed: [
        "Could not back up configuration: {:#}",
        "Не удалось сохранить копию: {:#}",
        "Konfiguration konnte nicht gesichert werden: {:#}",
        "Impossible de sauvegarder la configuration : {:#}",
        "No se pudo copiar la configuración: {:#}",
        "Não foi possível fazer backup da configuração: {:#}"
    ],
    ConfigRestoreFailed: [
        "Could not restore configuration: {:#}",
        "Не удалось восстановить конфигурацию: {:#}",
        "Konfiguration konnte nicht wiederhergestellt werden: {:#}",
        "Impossible de restaurer la configuration : {:#}",
        "No se pudo restaurar la configuración: {:#}",
        "Não foi possível restaurar a configuração: {:#}"
    ],
    DefaultsButton: [
        "RESTORE DEFAULTS",
        "СБРОСИТЬ НАСТРОЙКИ",
        "STANDARD WIEDERHERSTELLEN",
        "RÉTABLIR LES DÉFAUTS",
        "RESTABLECER VALORES",
        "RESTAURAR PADRÕES"
    ],
    DefaultsTitle: ["RESET", "СБРОС", "ZURÜCKSETZEN", "RÉINITIALISER", "RESTABLECER", "REDEFINIR"],
    DefaultsQuestion: [
        "Restore default settings?",
        "Восстановить настройки по умолчанию?",
        "Standardeinstellungen wiederherstellen?",
        "Rétablir les réglages par défaut ?",
        "¿Restablecer la configuración predeterminada?",
        "Restaurar as configurações padrão?"
    ],
    DefaultsText: [
        "Click settings, mode, points, hotkeys, theme, language and interface scale return to defaults. Autostart and tray preferences are kept.",
        "Настройки кликов, режим, точки, горячие клавиши, тема, язык и масштаб интерфейса вернутся к значениям по умолчанию. Автозапуск и трей сохранятся.",
        "Klick-Einstellungen, Modus, Punkte, Tasten, Design, Sprache und Oberflächenskalierung werden zurückgesetzt. Autostart und Infobereich bleiben erhalten.",
        "Les réglages de clic, le mode, les points, les raccourcis, le thème, la langue et l'échelle de l'interface reviennent aux valeurs par défaut. Le démarrage automatique et la zone de notification sont conservés.",
        "La configuración de clics, el modo, los puntos, los atajos, el tema, el idioma y la escala de la interfaz vuelven a los valores predeterminados. El inicio automático y la bandeja se mantienen.",
        "As configurações de clique, o modo, os pontos, os atalhos, o tema, o idioma e a escala da interface voltam aos padrões. A inicialização automática e a bandeja são mantidas."
    ],
    DefaultsConfirm: ["RESTORE", "СБРОСИТЬ", "ZURÜCKSETZEN", "RÉTABLIR", "RESTABLECER", "RESTAURAR"],
    DefaultsDone: [
        "Default settings restored.",
        "Настройки по умолчанию восстановлены.",
        "Standardeinstellungen wiederhergestellt.",
        "Réglages par défaut rétablis.",
        "Configuración predeterminada restablecida.",
        "Configurações padrão restauradas."
    ],
    RowLanguage: ["Language", "Язык", "Sprache", "Langue", "Idioma", "Idioma"],
    RowInterfaceScale: [
        "Interface scale",
        "Масштаб интерфейса",
        "Oberflächenskalierung",
        "Échelle de l'interface",
        "Escala de la interfaz",
        "Escala da interface"
    ],
    HintInterfaceScale: [
        "Auto fits small screens; a manual scale stays within the screen",
        "Авто подгоняет под небольшой экран; ручной масштаб не выходит за пределы экрана",
        "Automatisch passt sich an kleine Bildschirme an; manuelle Skalierung bleibt im Bildschirm",
        "Auto s'adapte aux petits écrans ; l'échelle manuelle reste dans l'écran",
        "Automático se ajusta a pantallas pequeñas; la escala manual no sale de la pantalla",
        "Automático ajusta a ecrãs pequenos; a escala manual mantém-se dentro do ecrã"
    ],
    ScaleAuto: ["Auto", "Авто", "Auto", "Auto", "Auto", "Auto"],
    HintLanguage: [
        "Interface language; Auto follows the system",
        "Язык интерфейса; «Авто» берёт системный",
        "Sprache der Oberfläche; Automatisch folgt dem System",
        "Langue de l'interface ; Auto suit le système",
        "Idioma de la interfaz; Auto sigue al sistema",
        "Idioma da interface; Auto segue o sistema"
    ],
    RowTheme: ["Theme", "Тема", "Design", "Thème", "Tema", "Tema"],
    HintTheme: [
        "Appearance; changes apply immediately",
        "Оформление; применяется сразу",
        "Erscheinungsbild; Änderungen gelten sofort",
        "Apparence ; appliquée immédiatement",
        "Apariencia; se aplica al instante",
        "Aparência; aplica-se imediatamente"
    ],
    WindowMinimize: ["Minimize", "Свернуть", "Minimieren", "Réduire", "Minimizar", "Minimizar"],
    WindowMaximize: ["Maximize", "Развернуть", "Maximieren", "Agrandir", "Maximizar", "Maximizar"],
    WindowRestore: ["Restore", "Восстановить", "Wiederherstellen", "Restaurer", "Restaurar", "Restaurar"],
    WindowClose: ["Close", "Закрыть", "Schließen", "Fermer", "Cerrar", "Fechar"],
    SectionInterface: [
        "Interface",
        "Интерфейс",
        "Oberfläche",
        "Interface",
        "Interfaz",
        "Interface"
    ],
    SectionBehavior: [
        "Behavior",
        "Поведение",
        "Verhalten",
        "Comportement",
        "Comportamiento",
        "Comportamento"
    ],
    RowAutostart: ["Start at login", "Запускать при входе", "Beim Anmelden starten", "Lancer à la connexion", "Iniciar al entrar", "Iniciar no login"],
    HintAutostart: [
        "Start the app automatically when you log in",
        "Автоматически запускать приложение при входе в систему",
        "Die App beim Anmelden automatisch starten",
        "Lancer automatiquement l'application à la connexion",
        "Iniciar la aplicación automáticamente al entrar",
        "Iniciar a aplicação automaticamente ao entrar"
    ],
    AutostartUnavailable: [
        "Autostart is available on Linux and Windows only.",
        "Автозапуск доступен только в Linux и Windows.",
        "Autostart ist nur unter Linux und Windows verfügbar.",
        "Le démarrage automatique n'est disponible que sous Linux et Windows.",
        "El inicio automático solo está disponible en Linux y Windows.",
        "A inicialização automática está disponível apenas no Linux e Windows."
    ],
    RowAlwaysOnTop: [
        "Always on top",
        "Поверх всех окон",
        "Immer im Vordergrund",
        "Toujours au premier plan",
        "Siempre visible",
        "Sempre visível"
    ],
    HintAlwaysOnTop: [
        "Keep the window above other windows",
        "Держать окно поверх остальных",
        "Das Fenster über anderen Fenstern halten",
        "Garder la fenêtre au-dessus des autres",
        "Mantener la ventana sobre las demás",
        "Manter a janela sobre as outras"
    ],
    AutostartOn: [
        "Autostart enabled.",
        "Автозапуск включён.",
        "Autostart aktiviert.",
        "Démarrage automatique activé.",
        "Inicio automático activado.",
        "Inicialização automática ativada."
    ],
    AutostartOff: [
        "Autostart disabled.",
        "Автозапуск выключен.",
        "Autostart deaktiviert.",
        "Démarrage automatique désactivé.",
        "Inicio automático desactivado.",
        "Inicialização automática desativada."
    ],
    AutostartFailed: [
        "Could not change autostart: {}",
        "Не удалось изменить автозапуск: {}",
        "Autostart konnte nicht geändert werden: {}",
        "Impossible de modifier le démarrage automatique : {}",
        "No se pudo cambiar el inicio automático: {}",
        "Não foi possível alterar a inicialização automática: {}"
    ],
    AutostartHint: [
        "Starts the app for the current executable. Re-enable it after moving the binary.",
        "Запускает приложение из текущего файла. После переноса бинарника включите заново.",
        "Startet die App aus der aktuellen Datei. Nach dem Verschieben erneut aktivieren.",
        "Démarre l'application depuis l'exécutable actuel. Réactivez après avoir déplacé le binaire.",
        "Inicia la aplicación desde el ejecutable actual. Vuelve a activarlo si mueves el binario.",
        "Inicia a aplicação a partir do executável atual. Reative após mover o binário."
    ],
    RowUpdates: ["Updates", "Обновления", "Updates", "Mises à jour", "Actualizaciones", "Atualizações"],
    RowVersion: ["Version", "Версия", "Version", "Version", "Versión", "Versão"],
    HintUpdates: [
        "Check GitHub for a newer release",
        "Проверить на GitHub новую версию",
        "Auf GitHub nach einer neueren Version suchen",
        "Rechercher une version plus récente sur GitHub",
        "Buscar una versión más reciente en GitHub",
        "Procurar uma versão mais recente no GitHub"
    ],
    UpdateCheck: [
        "Check",
        "Проверить",
        "Prüfen",
        "Vérifier",
        "Buscar",
        "Verificar"
    ],
    UpdateChecking: [
        "Checking…",
        "Проверка…",
        "Wird geprüft…",
        "Vérification…",
        "Comprobando…",
        "Verificando…"
    ],
    UpdateCurrent: [
        "Up to date",
        "Актуально",
        "Aktuell",
        "À jour",
        "Al día",
        "Atualizado"
    ],
    UpdateAvailable: [
        "Version {} is available",
        "Доступна версия {}",
        "Version {} ist verfügbar",
        "La version {} est disponible",
        "La versión {} está disponible",
        "A versão {} está disponível"
    ],
    UpdateNotes: [
        "Release notes",
        "Что нового",
        "Versionshinweise",
        "Notes de version",
        "Notas de la versión",
        "Notas da versão"
    ],
    UpdateInstall: [
        "Install update",
        "Установить обновление",
        "Update installieren",
        "Installer la mise à jour",
        "Instalar actualización",
        "Instalar atualização"
    ],
    UpdateReady: [
        "The update is ready to install",
        "Обновление готово к установке",
        "Das Update ist bereit zur Installation",
        "La mise à jour est prête à être installée",
        "La actualización está lista para instalarse",
        "A atualização está pronta para instalar"
    ],
    UpdateDownloading: [
        "Downloading… {}%",
        "Загрузка… {}%",
        "Wird heruntergeladen… {}%",
        "Téléchargement… {} %",
        "Descargando… {} %",
        "Baixando… {} %"
    ],
    UpdateInstalling: [
        "Installing… the app will restart",
        "Установка… приложение перезапустится",
        "Wird installiert… die App startet neu",
        "Installation… l'application va redémarrer",
        "Instalando… la aplicación se reiniciará",
        "Instalando… a aplicação vai reiniciar"
    ],
    UpdateConfirmTitle: [
        "INSTALL UPDATE",
        "УСТАНОВКА ОБНОВЛЕНИЯ",
        "UPDATE INSTALLIEREN",
        "INSTALLER LA MISE À JOUR",
        "INSTALAR ACTUALIZACIÓN",
        "INSTALAR ATUALIZAÇÃO"
    ],
    UpdateConfirmQuestion: [
        "Install the update and restart?",
        "Установить обновление и перезапустить?",
        "Update installieren und neu starten?",
        "Installer la mise à jour et redémarrer ?",
        "¿Instalar la actualización y reiniciar?",
        "Instalar a atualização e reiniciar?"
    ],
    UpdateConfirmText: [
        "Clicking stops, the daemon shuts down and the app relaunches with the new version.",
        "Клики остановятся, демон завершится, а приложение запустится заново с новой версией.",
        "Die Klicks stoppen, der Daemon beendet sich und die App startet mit der neuen Version neu.",
        "Les clics s'arrêtent, le démon quitte et l'application redémarre avec la nouvelle version.",
        "Los clics se detienen, el daemon se cierra y la aplicación se reinicia con la nueva versión.",
        "Os cliques param, o daemon encerra e a aplicação reinicia com a nova versão."
    ],
    UpdateConfirm: [
        "INSTALL AND RESTART",
        "УСТАНОВИТЬ И ПЕРЕЗАПУСТИТЬ",
        "INSTALLIEREN UND NEU STARTEN",
        "INSTALLER ET REDÉMARRER",
        "INSTALAR Y REINICIAR",
        "INSTALAR E REINICIAR"
    ],
    UpdateCheckOnStart: [
        "Check on start",
        "Проверка при старте",
        "Beim Start prüfen",
        "Vérifier au démarrage",
        "Buscar al iniciar",
        "Verificar ao iniciar"
    ],
    UpdateCheckOnStartHint: [
        "Look for a new release when the window opens",
        "Искать новую версию при открытии окна",
        "Beim Öffnen des Fensters nach einer neuen Version suchen",
        "Rechercher une nouvelle version à l'ouverture de la fenêtre",
        "Buscar una nueva versión al abrir la ventana",
        "Procurar uma nova versão ao abrir a janela"
    ],
    UpdateAuto: [
        "Auto-update",
        "Автообновление",
        "Automatisches Update",
        "Mise à jour auto",
        "Actualización automática",
        "Atualização automática"
    ],
    UpdateAutoHint: [
        "Download, install and restart automatically after the startup check",
        "Скачивать, устанавливать и перезапускать приложение автоматически после проверки при запуске",
        "Nach der Startprüfung automatisch herunterladen, installieren und neu starten",
        "Télécharger, installer et redémarrer automatiquement après la vérification au démarrage",
        "Descargar, instalar y reiniciar automáticamente tras la búsqueda al iniciar",
        "Baixar, instalar e reiniciar automaticamente após a verificação ao iniciar"
    ],
    UpdateDevBuild: [
        "Updates are disabled in development builds.",
        "В dev-сборках обновление недоступно.",
        "In Entwicklungs-Builds sind Updates deaktiviert.",
        "Les mises à jour sont désactivées dans les versions de développement.",
        "Las actualizaciones están desactivadas en las compilaciones de desarrollo.",
        "As atualizações estão desativadas em compilações de desenvolvimento."
    ],
    UpdatePlatformUnavailable: [
        "Automatic updates are not available on this platform.",
        "Автоматическое обновление недоступно на этой платформе.",
        "Automatische Updates sind auf dieser Plattform nicht verfügbar.",
        "Les mises à jour automatiques ne sont pas disponibles sur cette plateforme.",
        "Las actualizaciones automáticas no están disponibles en esta plataforma.",
        "As atualizações automáticas não estão disponíveis nesta plataforma."
    ],
    UpdateCheckFailed: [
        "Could not check for updates: {}",
        "Не удалось проверить обновления: {}",
        "Updates konnten nicht geprüft werden: {}",
        "Impossible de vérifier les mises à jour : {}",
        "No se pudieron buscar actualizaciones: {}",
        "Não foi possível verificar atualizações: {}"
    ],
    UpdateDownloadFailed: [
        "Could not download the update: {}",
        "Не удалось загрузить обновление: {}",
        "Update konnte nicht heruntergeladen werden: {}",
        "Impossible de télécharger la mise à jour : {}",
        "No se pudo descargar la actualización: {}",
        "Não foi possível baixar a atualização: {}"
    ],
    UpdateInstallFailed: [
        "Could not install the update: {}",
        "Не удалось установить обновление: {}",
        "Update konnte nicht installiert werden: {}",
        "Impossible d'installer la mise à jour : {}",
        "No se pudo instalar la actualización: {}",
        "Não foi possível instalar a atualização: {}"
    ],
    UpdateRestartFailed: [
        "The update was installed, but the app could not restart: {}",
        "Обновление установлено, но приложение не удалось перезапустить: {}",
        "Das Update wurde installiert, aber die App konnte nicht neu gestartet werden: {}",
        "La mise à jour est installée, mais l'application n'a pas pu redémarrer : {}",
        "La actualización se instaló, pero no se pudo reiniciar la aplicación: {}",
        "A atualização foi instalada, mas não foi possível reiniciar a aplicação: {}"
    ],
    DaemonRunning: ["DAEMON RUNNING", "ДЕМОН РАБОТАЕТ", "DAEMON LÄUFT", "DÉMON ACTIF", "DAEMON ACTIVO", "DAEMON ATIVO"],
    DaemonStopped: ["DAEMON NOT RUNNING", "ДЕМОН НЕ ЗАПУЩЕН", "DAEMON NICHT AKTIV", "DÉMON INACTIF", "DAEMON INACTIVO", "DAEMON INATIVO"],
    QuitDaemon: ["STOP DAEMON", "ЗАВЕРШИТЬ ДЕМОН", "DAEMON BEENDEN", "ARRÊTER LE DÉMON", "DETENER DAEMON", "ENCERRAR DAEMON"],
    QuitTitle: ["SHUTDOWN", "ЗАВЕРШЕНИЕ РАБОТЫ", "BEENDEN", "ARRÊT", "APAGADO", "ENCERRAMENTO"],
    QuitQuestion: ["Stop the daemon?", "Завершить демон?", "Daemon beenden?", "Arrêter le démon ?", "¿Detener el daemon?", "Encerrar o daemon?"],
    QuitText: [
        "Clicks will stop and the daemon will exit.",
        "Клики будут остановлены, демон завершит работу.",
        "Die Klicks werden gestoppt und der Daemon beendet.",
        "Les clics s'arrêteront et le démon quittera.",
        "Los clics se detendrán y el daemon saldrá.",
        "Os cliques pararão e o daemon será encerrado."
    ],
    QuitConfirm: ["QUIT", "ЗАВЕРШИТЬ", "BEENDEN", "QUITTER", "SALIR", "SAIR"],
    Cancel: ["CANCEL", "ОТМЕНА", "ABBRECHEN", "ANNULER", "CANCELAR", "CANCELAR"],
    Quitting: ["Stopping the daemon…", "Завершаю демон…", "Daemon wird beendet…", "Arrêt du démon…", "Deteniendo el daemon…", "Encerrando o daemon…"],
    DaemonStoppedNotice: ["Daemon stopped.", "Демон остановлен.", "Daemon beendet.", "Démon arrêté.", "Daemon detenido.", "Daemon encerrado."],
    ToggleTimeout: [
        "The daemon did not answer. Check its state.",
        "Демон не ответил на команду. Проверь его состояние.",
        "Der Daemon hat nicht geantwortet. Prüfe seinen Zustand.",
        "Le démon n'a pas répondu. Vérifiez son état.",
        "El daemon no respondió. Comprueba su estado.",
        "O daemon não respondeu. Verifique o estado."
    ],
    LegacyRestart: [
        "Old daemon version: restarting it for the new settings…",
        "Демон старой версии: перезапускаю его для новых настроек…",
        "Alte Daemon-Version: Neustart für die neuen Einstellungen…",
        "Ancienne version du démon : redémarrage pour les nouveaux réglages…",
        "Versión antigua del daemon: reiniciando para los nuevos ajustes…",
        "Versão antiga do daemon: reiniciando para as novas configurações…"
    ],
    SaveFailed: [
        "Could not save the settings: {:#}",
        "Не удалось сохранить настройки: {:#}",
        "Einstellungen konnten nicht gespeichert werden: {:#}",
        "Impossible d'enregistrer les réglages : {:#}",
        "No se pudo guardar la configuración: {:#}",
        "Não foi possível salvar as configurações: {:#}"
    ],
    WorkerStartClicks: [
        "Could not start clicking: {:#}",
        "Не удалось запустить клики: {:#}",
        "Klicks konnten nicht gestartet werden: {:#}",
        "Impossible de démarrer les clics : {:#}",
        "No se pudieron iniciar los clics: {:#}",
        "Não foi possível iniciar os cliques: {:#}"
    ],
    WorkerStartDaemon: [
        "Could not start the daemon: {:#}",
        "Не удалось запустить демон: {:#}",
        "Daemon konnte nicht gestartet werden: {:#}",
        "Impossible de démarrer le démon : {:#}",
        "No se pudo iniciar el daemon: {:#}",
        "Não foi possível iniciar o daemon: {:#}"
    ],
    WorkerStopClicks: [
        "Could not stop clicking: {:#}",
        "Не удалось остановить клики: {:#}",
        "Klicks konnten nicht gestoppt werden: {:#}",
        "Impossible d'arrêter les clics : {:#}",
        "No se pudieron detener los clics: {:#}",
        "Não foi possível parar os cliques: {:#}"
    ],
    WorkerApply: [
        "Could not apply the settings: {:#}",
        "Не удалось применить настройки: {:#}",
        "Einstellungen konnten nicht übernommen werden: {:#}",
        "Impossible d'appliquer les réglages : {:#}",
        "No se pudo aplicar la configuración: {:#}",
        "Não foi possível aplicar as configurações: {:#}"
    ],
    WorkerHotkey: [
        "Could not apply the hotkey: {:#}",
        "Не удалось применить горячую клавишу: {:#}",
        "Tastenkürzel konnte nicht übernommen werden: {:#}",
        "Impossible d'appliquer le raccourci : {:#}",
        "No se pudo aplicar el atajo: {:#}",
        "Não foi possível aplicar o atalho: {:#}"
    ],
    WorkerHoldHotkey: [
        "Could not apply the hold key: {:#}",
        "Не удалось применить клавишу удержания: {:#}",
        "Haltetaste konnte nicht übernommen werden: {:#}",
        "Impossible d'appliquer la touche de maintien : {:#}",
        "No se pudo aplicar la tecla de mantener: {:#}",
        "Não foi possível aplicar a tecla de segurar: {:#}"
    ],
    WorkerPauseHotkey: [
        "Could not pause the hotkey: {:#}",
        "Не удалось приостановить горячую клавишу: {:#}",
        "Tastenkürzel konnte nicht pausiert werden: {:#}",
        "Impossible de mettre le raccourci en pause : {:#}",
        "No se pudo pausar el atajo: {:#}",
        "Não foi possível pausar o atalho: {:#}"
    ],
    WorkerResumeHotkey: [
        "Could not restore the hotkey: {:#}",
        "Не удалось восстановить горячую клавишу: {:#}",
        "Tastenkürzel konnte nicht wiederhergestellt werden: {:#}",
        "Impossible de restaurer le raccourci : {:#}",
        "No se pudo restaurar el atajo: {:#}",
        "Não foi possível restaurar o atalho: {:#}"
    ],
    WorkerStopOldDaemon: [
        "Could not stop the old daemon for the protocol update.",
        "Не удалось остановить старый демон для обновления протокола.",
        "Der alte Daemon konnte für das Protokoll-Update nicht beendet werden.",
        "Impossible d'arrêter l'ancien démon pour la mise à jour du protocole.",
        "No se pudo detener el daemon antiguo para actualizar el protocolo.",
        "Não foi possível parar o daemon antigo para atualizar o protocolo."
    ],
    WorkerRestartDaemon: [
        "Could not restart the daemon: {:#}",
        "Не удалось перезапустить демон: {:#}",
        "Daemon konnte nicht neu gestartet werden: {:#}",
        "Impossible de redémarrer le démon : {:#}",
        "No se pudo reiniciar el daemon: {:#}",
        "Não foi possível reiniciar o daemon: {:#}"
    ],
    WorkerResumeFailed: [
        "The daemon restarted, but clicking could not resume: {:#}",
        "Демон перезапущен, но клики не возобновлены: {:#}",
        "Daemon neu gestartet, aber Klicks konnten nicht fortgesetzt werden: {:#}",
        "Le démon a redémarré, mais les clics n'ont pas repris : {:#}",
        "El daemon se reinició, pero los clics no se reanudaron: {:#}",
        "O daemon reiniciou, mas os cliques não retomaram: {:#}"
    ],
    WorkerQuitFailed: [
        "Could not stop the daemon: {:#}",
        "Не удалось завершить демон: {:#}",
        "Daemon konnte nicht beendet werden: {:#}",
        "Impossible d'arrêter le démon : {:#}",
        "No se pudo detener el daemon: {:#}",
        "Não foi possível encerrar o daemon: {:#}"
    ],
    WorkerBadResponse: [
        "Invalid daemon response: {:#}",
        "Некорректный ответ демона: {:#}",
        "Ungültige Daemon-Antwort: {:#}",
        "Réponse invalide du démon : {:#}",
        "Respuesta no válida del daemon: {:#}",
        "Resposta inválida do daemon: {:#}"
    ],
    WorkerReconnect: [
        "The interface lost contact with the daemon and reconnected.",
        "Интерфейс потерял связь с демоном и переподключился.",
        "Die Oberfläche hat die Verbindung zum Daemon verloren und neu verbunden.",
        "L'interface a perdu le contact avec le démon et s'est reconnectée.",
        "La interfaz perdió el contacto con el daemon y se reconectó.",
        "A interface perdeu o contato com o daemon e se reconectou."
    ],
    SectionExperimental: [
        "Experimental",
        "Экспериментальное",
        "Experimentell",
        "Expérimental",
        "Experimental",
        "Experimental"
    ],
    ChatExperimental: [
        "Local assistant",
        "Помощник",
        "Lokaler Assistent",
        "Assistant local",
        "Asistente local",
        "Assistente local"
    ],
    HintChatExperimental: [
        "A tiny neural network trained on this device. Describe settings in the chat; nothing is sent online.",
        "Крошечная нейросеть, обученная на этом устройстве. Опишите настройки в чате; ничего не отправляется в сеть.",
        "Ein winziges, auf diesem Gerät trainiertes neuronales Netz. Einstellungen im Chat beschreiben; nichts wird online gesendet.",
        "Un minuscule réseau de neurones entraîné sur cet appareil. Décrivez les réglages dans le chat ; rien n'est envoyé en ligne.",
        "Una pequeña red neuronal entrenada en este dispositivo. Describe los ajustes en el chat; nada se envía en línea.",
        "Uma pequena rede neural treinada neste dispositivo. Descreva os ajustes no chat; nada é enviado online."
    ],
    ChatTitle: [
        "LOCAL ASSISTANT",
        "ЛОКАЛЬНЫЙ ПОМОЩНИК",
        "LOKALER ASSISTENT",
        "ASSISTANT LOCAL",
        "ASISTENTE LOCAL",
        "ASSISTENTE LOCAL"
    ],
    ChatOpen: [
        "Open the local assistant",
        "Открыть локального помощника",
        "Lokalen Assistenten öffnen",
        "Ouvrir l'assistant local",
        "Abrir el asistente local",
        "Abrir o assistente local"
    ],
    ChatPlaceholder: [
        "Describe a setting, e.g. speed 12 cps",
        "Опишите настройку, например: скорость 12 cps",
        "Einstellung beschreiben, z. B. Geschwindigkeit 12 cps",
        "Décrivez un réglage, par ex. vitesse 12 cps",
        "Describe un ajuste, p. ej. velocidad 12 cps",
        "Descreva um ajuste, ex. velocidade 12 cps"
    ],
    ChatSend: ["SEND", "ОТПРАВИТЬ", "SENDEN", "ENVOYER", "ENVIAR", "ENVIAR"],
    ChatTraining: [
        "Training the tiny network…",
        "Обучение крошечной сети…",
        "Das winzige Netz wird trainiert…",
        "Entraînement du petit réseau…",
        "Entrenando la pequeña red…",
        "Treinando a pequena rede…"
    ],
    ChatError: [
        "The assistant could not start: {}",
        "Помощник не смог запуститься: {}",
        "Der Assistent konnte nicht starten: {}",
        "L'assistant n'a pas pu démarrer : {}",
        "El asistente no pudo iniciarse: {}",
        "O assistente não pôde iniciar: {}"
    ],
    ChatConfirmStart: [
        "START NOW",
        "НАЧАТЬ СЕЙЧАС",
        "JETZT STARTEN",
        "DÉMARRER",
        "INICIAR AHORA",
        "INICIAR AGORA"
    ],
    ChatMemory: [
        "Trained locally · in memory only",
        "Обучено локально · только в памяти",
        "Lokal trainiert · nur im Speicher",
        "Entraîné localement · en mémoire seulement",
        "Entrenado localmente · solo en memoria",
        "Treinado localmente · apenas na memória"
    ],
    ChatClose: ["CLOSE", "ЗАКРЫТЬ", "SCHLIESSEN", "FERMER", "CERRAR", "FECHAR"],
    ChatStop: ["Stop", "Остановка", "Stopp", "Arrêter", "Detener", "Parar"],
    ChatFaster: ["Faster", "Быстрее", "Schneller", "Plus vite", "Más rápido", "Mais rápido"],
    ChatSlower: ["Slower", "Медленнее", "Langsamer", "Plus lent", "Más lento", "Mais lento"],
    ChatHelpTitle: ["Help", "Помощь", "Hilfe", "Aide", "Ayuda", "Ajuda"],
    ChatUnknownTitle: ["Unknown", "Неизвестно", "Unbekannt", "Inconnu", "Desconocido", "Desconhecido"],
    ChatApply: ["APPLY", "ПРИМЕНИТЬ", "ANWENDEN", "APPLIQUER", "APLICAR", "APLICAR"],
    ChatWhy: ["WHY?", "ПОЧЕМУ?", "WARUM?", "POURQUOI ?", "¿POR QUÉ?", "POR QUÊ?"],
    ChatWhyDetails: [
        "Intent: {} · confidence: {}%{}",
        "Намерение: {} · уверенность: {}%{}",
        "Absicht: {} · Konfidenz: {} %{}",
        "Intention : {} · confiance : {} %{}",
        "Intención: {} · confianza: {} %{}",
        "Intenção: {} · confiança: {} %{}"
    ],
    ChatWhyChanges: [
        "\nChanges: {}",
        "\nИзменения: {}",
        "\nÄnderungen: {}",
        "\nModifications : {}",
        "\nCambios: {}",
        "\nAlterações: {}"
    ],
    RowHighContrast: [
        "High contrast",
        "Высокая контрастность",
        "Hoher Kontrast",
        "Contraste élevé",
        "Alto contraste",
        "Alto contraste"
    ],
    HintHighContrast: [
        "Use solid high-contrast surfaces over the current theme.",
        "Сплошные контрастные поверхности поверх выбранной темы.",
        "Deckende kontrastreiche Flächen über dem gewählten Design.",
        "Des surfaces opaques à fort contraste par-dessus le thème actuel.",
        "Superficies sólidas de alto contraste sobre el tema actual.",
        "Superfícies sólidas de alto contraste sobre o tema atual."
    ],
    ThemeImport: ["Import…", "Импорт…", "Importieren…", "Importer…", "Importar…", "Importar…"],
    ThemeExport: ["Export…", "Экспорт…", "Exportieren…", "Exporter…", "Exportar…", "Exportar…"],
    ThemeImportTitle: ["Import theme", "Импорт темы", "Design importieren", "Importer un thème", "Importar tema", "Importar tema"],
    ThemeImportQuestion: [
        "Import a theme file?",
        "Импортировать файл темы?",
        "Designdatei importieren?",
        "Importer un fichier de thème ?",
        "¿Importar un archivo de tema?",
        "Importar um arquivo de tema?"
    ],
    ThemeImportText: [
        "Pick a theme .toml file. A background image stored next to it is copied too.",
        "Выберите файл темы .toml. Картинка фона рядом с ним тоже будет скопирована.",
        "Wähle eine Design-TOML-Datei. Ein daneben liegendes Hintergrundbild wird mitkopiert.",
        "Choisissez un fichier .toml de thème. Une image de fond placée à côté est aussi copiée.",
        "Elige un archivo .toml de tema. La imagen de fondo junto a él también se copia.",
        "Escolha um arquivo .toml de tema. A imagem de fundo ao lado também é copiada."
    ],
    ThemeExportTitle: ["Export theme", "Экспорт темы", "Design exportieren", "Exporter un thème", "Exportar tema", "Exportar tema"],
    ThemeExportQuestion: [
        "Export this theme?",
        "Экспортировать эту тему?",
        "Dieses Design exportieren?",
        "Exporter ce thème ?",
        "¿Exportar este tema?",
        "Exportar este tema?"
    ],
    ThemeExportText: [
        "Saves a portable .toml file. A background image is copied next to it.",
        "Сохраняет переносимый файл .toml. Картинка фона копируется рядом.",
        "Speichert eine portable .toml-Datei. Ein Hintergrundbild wird daneben kopiert.",
        "Enregistre un fichier .toml portable. Une image de fond est copiée à côté.",
        "Guarda un archivo .toml portable. La imagen de fondo se copia junto a él.",
        "Salva um arquivo .toml portátil. A imagem de fundo é copiada ao lado."
    ],
    ThemePathHint: [
        "~/Documents/theme.toml",
        "~/Документы/тема.toml",
        "~/Dokumente/design.toml",
        "~/Documents/theme.toml",
        "~/Documentos/tema.toml",
        "~/Documentos/tema.toml"
    ],
    ThemeExported: [
        "Theme exported to {}.",
        "Тема экспортирована в {}.",
        "Design exportiert nach {}.",
        "Thème exporté vers {}.",
        "Tema exportado a {}.",
        "Tema exportado para {}."
    ],
    ThemeImported: [
        "Theme “{}” imported.",
        "Тема «{}» импортирована.",
        "Design „{}“ importiert.",
        "Thème « {} » importé.",
        "Tema «{}» importado.",
        "Tema “{}” importado."
    ],
    ThemeExportFailed: [
        "Could not export the theme: {}",
        "Не удалось экспортировать тему: {}",
        "Design konnte nicht exportiert werden: {}",
        "Impossible d'exporter le thème : {}",
        "No se pudo exportar el tema: {}",
        "Não foi possível exportar o tema: {}"
    ],
    ThemeImportFailed: [
        "Could not import the theme: {}",
        "Не удалось импортировать тему: {}",
        "Design konnte nicht importiert werden: {}",
        "Impossible d'importer le thème : {}",
        "No se pudo importar el tema: {}",
        "Não foi possível importar o tema: {}"
    ],
    ThemeResetField: [
        "Reset to the base value",
        "Сбросить к значению основы",
        "Auf den Basiswert zurücksetzen",
        "Rétablir la valeur de base",
        "Restablecer al valor base",
        "Redefinir para o valor base"
    ],
    ThemeLimitReached: [
        "The limit of 64 custom themes is reached.",
        "Достигнут лимит 64 пользовательских тем.",
        "Das Limit von 64 eigenen Designs ist erreicht.",
        "La limite de 64 thèmes personnalisés est atteinte.",
        "Se alcanzó el límite de 64 temas personalizados.",
        "O limite de 64 temas personalizados foi atingido."
    ],
    ChatQuickHelp: [
        "What can you do",
        "Что ты умеешь",
        "Was kannst du",
        "Que peux-tu faire",
        "Qué puedes hacer",
        "O que você pode fazer"
    ],
    ChatQuickExplain: [
        "Explain settings",
        "Объяснить настройки",
        "Einstellungen erklären",
        "Expliquer les réglages",
        "Explicar ajustes",
        "Explicar configurações"
    ],
    ChatQuickDiagnostics: [
        "Diagnostics",
        "Диагностика",
        "Diagnose",
        "Diagnostic",
        "Diagnóstico",
        "Diagnóstico"
    ],
    ChatQuickUndo: ["Undo", "Отменить", "Rückgängig", "Annuler la modification", "Deshacer", "Desfazer"],
    ChatClearHistory: [
        "Clear history",
        "Очистить историю",
        "Verlauf löschen",
        "Effacer l'historique",
        "Borrar historial",
        "Limpar histórico"
    ],
    ChatCopyDiagnostics: [
        "Copy diagnostics",
        "Скопировать диагностику",
        "Diagnose kopieren",
        "Copier le diagnostic",
        "Copiar diagnóstico",
        "Copiar diagnóstico"
    ],
    Pause: ["Pause", "Пауза", "Pause", "Pause", "Pausa", "Pausar"],
    Resume: ["Resume", "Продолжить", "Fortsetzen", "Reprendre", "Reanudar", "Continuar"],
    HeroPausedTitle: ["Paused", "Пауза", "Pausiert", "En pause", "En pausa", "Pausado"],
    HeroPausedText: [
        "Session suspended. Resume to continue from the same timer and count.",
        "Сессия приостановлена. Продолжите с тем же таймером и счётчиком.",
        "Sitzung pausiert. Setze mit demselben Timer und Zähler fort.",
        "Session suspendue. Reprenez avec le même minuteur et compteur.",
        "Sesión suspendida. Reanuda con el mismo temporizador y contador.",
        "Sessão suspensa. Continue com o mesmo temporizador e contagem."
    ],
    WorkerPauseClicks: [
        "Could not pause clicking: {}",
        "Не удалось поставить клики на паузу: {}",
        "Klicken konnte nicht pausiert werden: {}",
        "Impossible de mettre les clics en pause : {}",
        "No se pudo pausar el clicado: {}",
        "Não foi possível pausar os cliques: {}"
    ],
    WorkerResumeClicks: [
        "Could not resume clicking: {}",
        "Не удалось продолжить клики: {}",
        "Klicken konnten nicht fortgesetzt werden: {}",
        "Impossible de reprendre les clics : {}",
        "No se pudo reanudar el clicado: {}",
        "Não foi possível retomar os cliques: {}"
    ],
    MetricEta: ["ETA", "ДО КОНЦА", "GESCHÄTZT", "ESTIMÉ", "ESTIMADO", "ESTIMADO"],
    SessionSummaryTitle: [
        "RECENT SESSIONS",
        "ПОСЛЕДНИЕ СЕССИИ",
        "LETZTE SITZUNGEN",
        "SESSIONS RÉCENTES",
        "SESIONES RECIENTES",
        "SESSÕES RECENTES"
    ],
    SessionEmpty: [
        "No finished sessions yet.",
        "Завершённых сессий пока нет.",
        "Noch keine beendeten Sitzungen.",
        "Aucune session terminée pour l'instant.",
        "Aún no hay sesiones terminadas.",
        "Ainda não há sessões concluídas."
    ],
    SessionCopy: ["COPY", "КОПИРОВАТЬ", "KOPIEREN", "COPIER", "COPIAR", "COPIAR"],
    SessionCopyHint: [
        "Copy the session summary to the clipboard",
        "Скопировать сводку сессий в буфер обмена",
        "Sitzungsübersicht in die Zwischenablage kopieren",
        "Copier le résumé des sessions dans le presse-papiers",
        "Copiar el resumen de sesiones al portapapeles",
        "Copiar o resumo das sessões para a área de transferência"
    ],
    SessionCopied: [
        "Session summary copied.",
        "Сводка сессий скопирована.",
        "Sitzungsübersicht kopiert.",
        "Résumé des sessions copié.",
        "Resumen de sesiones copiado.",
        "Resumo das sessões copiado."
    ],
    SessionClearHint: [
        "Remove all saved sessions",
        "Удалить все сохранённые сессии",
        "Alle gespeicherten Sitzungen entfernen",
        "Supprimer toutes les sessions enregistrées",
        "Eliminar todas las sesiones guardadas",
        "Remover todas as sessões salvas"
    ],
    SessionCleared: [
        "Session history cleared.",
        "История сессий очищена.",
        "Sitzungsverlauf gelöscht.",
        "Historique des sessions effacé.",
        "Historial de sesiones borrado.",
        "Histórico de sessões limpo."
    ],
    SessionRow: [
        "{} clicks · {} · {} CPS · {}",
        "{} кликов · {} · {} CPS · {}",
        "{} Klicks · {} · {} CPS · {}",
        "{} clics · {} · {} CPS · {}",
        "{} clics · {} · {} CPS · {}",
        "{} cliques · {} · {} CPS · {}"
    ],
    SessionReasonManual: ["manual", "вручную", "manuell", "manuel", "manual", "manual"],
    SessionReasonLimit: ["limit", "лимит", "Limit", "limite", "límite", "limite"],
    SessionReasonHold: ["hold", "удержание", "Halten", "maintien", "mantenido", "retenção"],
    SessionReasonQuit: ["quit", "выход", "Beenden", "arrêt", "salida", "saída"],
    SessionReasonError: ["error", "ошибка", "Fehler", "erreur", "error", "erro"],
    SessionReasonTimer: ["timer", "таймер", "Timer", "minuteur", "temporizador", "temporizador"],
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_language_names_and_codes() {
        assert_eq!(Language::parse("Auto"), Some(Language::Auto));
        assert_eq!(Language::parse("ru"), Some(Language::Ru));
        assert_eq!(Language::parse("Deutsch"), Some(Language::De));
        assert_eq!(Language::parse("français"), Some(Language::Fr));
        assert_eq!(Language::parse("en-US"), None);
        assert_eq!(Language::parse("klingon"), None);
    }

    #[test]
    fn detects_languages_from_locales() {
        assert_eq!(lang_from_locale("ru_RU.UTF-8"), Some(Lang::Ru));
        assert_eq!(lang_from_locale("de-DE"), Some(Lang::De));
        assert_eq!(lang_from_locale("pt_BR"), Some(Lang::Pt));
        assert_eq!(lang_from_locale("es_ES@euro"), Some(Lang::Es));
        assert_eq!(lang_from_locale("fr_CA.UTF-8"), Some(Lang::Fr));
        assert_eq!(lang_from_locale("en_GB"), Some(Lang::En));
        assert_eq!(lang_from_locale("ja_JP"), None);
    }

    fn placeholders(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(start) = rest.find('{') {
            let Some(end) = rest[start..].find('}') else {
                break;
            };
            found.push(&rest[start..=start + end]);
            rest = &rest[start + end + 1..];
        }
        found.sort_unstable();
        found
    }

    #[test]
    fn title_case_capitalizes_only_the_first_letter() {
        assert_eq!(title_case("CLICKS"), "Clicks");
        assert_eq!(title_case("КЛИКИ"), "Клики");
        assert_eq!(title_case("DÉBIT RÉEL"), "Débit réel");
        assert_eq!(title_case(""), "");
    }

    #[test]
    fn title_case_keeps_already_mixed_case_text() {
        assert_eq!(title_case("Neues Design"), "Neues Design");
        assert_eq!(
            title_case("Als Administrator neu starten"),
            "Als Administrator neu starten"
        );
        assert_eq!(title_case("System"), "System");
        assert_eq!(title_case("CPS-Modus"), "CPS-Modus");
    }

    #[test]
    fn every_key_has_a_translation_with_the_same_placeholders() {
        for key in Key::ALL {
            let reference = tr(Lang::En, *key);
            assert!(!reference.is_empty(), "{key:?} has no English text");
            let expected = placeholders(reference);

            for lang in [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::Pt] {
                let text = tr(lang, *key);
                assert!(!text.is_empty(), "{key:?} has no translation for {lang:?}");
                assert_eq!(
                    placeholders(text),
                    expected,
                    "{key:?} has mismatched placeholders for {lang:?}: {text:?}"
                );
            }
        }
    }
}
