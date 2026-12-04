//! UI string tables for the six supported languages, ported verbatim from the
//! `translations` object in `index.html` (lines 383–622) and the language
//! selector (lines 275–282).
//!
//! Every value is transcribed byte-for-byte — CJK text, arrows, the Cyrillic
//! «Ё», em dashes, French apostrophes, Spanish «¡» — because a later task
//! derives a font-subset glyph inventory from these strings: any normalization
//! (dash folding, quote "cleanup", whitespace trimming) would silently drop
//! glyphs the UI still renders. The `error` values keep their trailing space —
//! the JS renderer concatenates the message right after the prefix.
//!
//! Variant names are the JS keys camelCased to PascalCase
//! (`clicks10sec` → `Clicks10sec`).

/// A UI language, one per selector entry in `index.html`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    En,
    Zh,
    Es,
    Fr,
    Ru,
    Ko,
}

/// Selector entries (language, native name), verbatim from
/// `index.html:275-282`, in selector order.
pub const ALL_LANGUAGES: [(Language, &str); 6] = [
    (Language::En, "English"),
    (Language::Zh, "中文"),
    (Language::Es, "Español"),
    (Language::Fr, "Français"),
    (Language::Ru, "Русский"),
    (Language::Ko, "한국어"),
];

impl Language {
    /// Resolve a language code. Matching is exact lowercase — unknown, empty
    /// or wrongly-cased codes fall back to `En`, like the JS renderer's
    /// `translations[currentLang] || translations.en` lookup.
    pub fn from_code(code: &str) -> Language {
        match code {
            "en" => Language::En,
            "zh" => Language::Zh,
            "es" => Language::Es,
            "fr" => Language::Fr,
            "ru" => Language::Ru,
            "ko" => Language::Ko,
            _ => Language::En,
        }
    }

    /// The lowercase selector code for this language.
    pub fn code(&self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Zh => "zh",
            Language::Es => "es",
            Language::Fr => "fr",
            Language::Ru => "ru",
            Language::Ko => "ko",
        }
    }
}

/// One translatable string of the UI — 37 keys, exactly the key set of the
/// `translations` object in `index.html` (every language block has the same
/// keys in the same order). Variant order follows the JS key order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Title,
    Clicks10sec,
    ClicksEsc,
    ClickKeys10sec,
    ClickKeysEsc,
    PressToStart,
    PressEscToStop,
    CursorMovement,
    IntervalMs,
    AddPoint,
    NoCoordinates,
    Interval,
    ChangePosition,
    Delete,
    ClickAnywhere,
    ClickNewPosition,
    IntervalMin10,
    Clicking10sec,
    ClickingEsc,
    ClicksKeys10sec,
    ClicksKeysEsc,
    Done,
    Stopped,
    Error,
    StartMovingMouse,
    MovingMouseEsc,
    KeysInCycle,
    KeysShow,
    KeysHide,
    KeysHint,
    KeysAllOff,
    KgLetters,
    KgDigits,
    KgNumpad,
    KgNavigation,
    KgOther,
    KgF13,
}

/// Translate `key` for `lang`. Total: every (lang, key) pair has a table
/// entry (the compiler enforces exhaustiveness per language, the completeness
/// test enforces non-emptiness for every pair).
pub fn t(lang: Language, key: Key) -> &'static str {
    match lang {
        Language::En => en(key),
        Language::Zh => zh(key),
        Language::Es => es(key),
        Language::Fr => fr(key),
        Language::Ru => ru(key),
        Language::Ko => ko(key),
    }
}

/// The `en` table — index.html lines 385-421, verbatim.
fn en(key: Key) -> &'static str {
    match key {
        Key::Title => "Auto Clicker",
        Key::Clicks10sec => "Clicks (10 sec)",
        Key::ClicksEsc => "Clicks until ESC",
        Key::ClickKeys10sec => "Click+Keys (10 sec)",
        Key::ClickKeysEsc => "Click+Keys until ESC",
        Key::PressToStart => "Press to start",
        Key::PressEscToStop => "Press ESC to stop",
        Key::CursorMovement => "Cursor Movement by Coordinates",
        Key::IntervalMs => "Interval (ms):",
        Key::AddPoint => "Add point by clicking",
        Key::NoCoordinates => "No coordinates",
        Key::Interval => "Interval:",
        Key::ChangePosition => "Change position",
        Key::Delete => "Delete",
        Key::ClickAnywhere => "Click anywhere...",
        Key::ClickNewPosition => "Click on new position...",
        Key::IntervalMin10 => "Interval must be at least 10 ms",
        Key::Clicking10sec => "Clicking for 10 seconds...",
        Key::ClickingEsc => "Clicking... (press ESC to stop)",
        Key::ClicksKeys10sec => "Clicks + keys for 10 seconds...",
        Key::ClicksKeysEsc => "Clicks + keys... (press ESC to stop)",
        Key::Done => "Done! Clicking complete.",
        Key::Stopped => "Clicking stopped.",
        Key::Error => "Error: ",
        Key::StartMovingMouse => "Start moving mouse with click",
        Key::MovingMouseEsc => "Moving mouse with click... (press ESC to stop)",
        Key::KeysInCycle => "Keys in cycle",
        Key::KeysShow => "Show",
        Key::KeysHide => "Hide",
        Key::KeysHint => "Keys pressed by the hybrid mode (Click+Keys). Click a key to toggle it.",
        Key::KeysAllOff => "All keys are off — only clicks will be sent",
        Key::KgLetters => "Letters",
        Key::KgDigits => "Digits",
        Key::KgNumpad => "Numpad",
        Key::KgNavigation => "Navigation",
        Key::KgOther => "Other keys",
        Key::KgF13 => "F13-F24",
    }
}

/// The `zh` table — index.html lines 424-460, verbatim.
fn zh(key: Key) -> &'static str {
    match key {
        Key::Title => "自动点击器",
        Key::Clicks10sec => "点击 (10 秒)",
        Key::ClicksEsc => "点击直到 ESC",
        Key::ClickKeys10sec => "点击+按键 (10 秒)",
        Key::ClickKeysEsc => "点击+按键直到 ESC",
        Key::PressToStart => "按下开始",
        Key::PressEscToStop => "按 ESC 停止",
        Key::CursorMovement => "按坐标移动光标",
        Key::IntervalMs => "间隔 (毫秒):",
        Key::AddPoint => "点击添加坐标",
        Key::NoCoordinates => "没有坐标",
        Key::Interval => "间隔:",
        Key::ChangePosition => "更改位置",
        Key::Delete => "删除",
        Key::ClickAnywhere => "点击任意位置...",
        Key::ClickNewPosition => "点击新位置...",
        Key::IntervalMin10 => "间隔不能少于 10 毫秒",
        Key::Clicking10sec => "点击中，持续 10 秒...",
        Key::ClickingEsc => "点击中... (按 ESC 停止)",
        Key::ClicksKeys10sec => "点击+按键，持续 10 秒...",
        Key::ClicksKeysEsc => "点击+按键... (按 ESC 停止)",
        Key::Done => "完成！点击结束。",
        Key::Stopped => "点击已停止。",
        Key::Error => "错误: ",
        Key::StartMovingMouse => "开始通过点击移动鼠标",
        Key::MovingMouseEsc => "移动鼠标并点击中... (按 ESC 停止)",
        Key::KeysInCycle => "循环中的按键",
        Key::KeysShow => "显示",
        Key::KeysHide => "隐藏",
        Key::KeysHint => "混合模式（点击+按键）使用的按键。点击按键可切换开关。",
        Key::KeysAllOff => "所有按键已关闭——只会发送点击",
        Key::KgLetters => "字母",
        Key::KgDigits => "数字",
        Key::KgNumpad => "小键盘",
        Key::KgNavigation => "导航键",
        Key::KgOther => "其他按键",
        Key::KgF13 => "F13-F24",
    }
}

/// The `es` table — index.html lines 463-500, verbatim.
fn es(key: Key) -> &'static str {
    match key {
        Key::Title => "Auto Clicker",
        Key::Clicks10sec => "Clics (10 seg)",
        Key::ClicksEsc => "Clics hasta ESC",
        Key::ClickKeys10sec => "Clics+Teclas (10 seg)",
        Key::ClickKeysEsc => "Clics+Teclas hasta ESC",
        Key::PressToStart => "Pulsa para comenzar",
        Key::PressEscToStop => "Pulsa ESC para detener",
        Key::CursorMovement => "Movimiento del cursor por coordenadas",
        Key::IntervalMs => "Intervalo (ms):",
        Key::AddPoint => "Añadir punto haciendo clic",
        Key::NoCoordinates => "Sin coordenadas",
        Key::Interval => "Intervalo:",
        Key::ChangePosition => "Cambiar posición",
        Key::Delete => "Eliminar",
        Key::ClickAnywhere => "Haz clic en cualquier lugar...",
        Key::ClickNewPosition => "Haz clic en la nueva posición...",
        Key::IntervalMin10 => "El intervalo debe ser al menos 10 ms",
        Key::Clicking10sec => "Haciendo clic durante 10 segundos...",
        Key::ClickingEsc => "Haciendo clic... (pulsa ESC para detener)",
        Key::ClicksKeys10sec => "Clics + teclas durante 10 segundos...",
        Key::ClicksKeysEsc => "Clics + teclas... (pulsa ESC para detener)",
        Key::Done => "¡Listo! Clics completados.",
        Key::Stopped => "Clics detenidos.",
        Key::Error => "Error: ",
        Key::StartMovingMouse => "Iniciar movimiento del ratón con clic",
        Key::MovingMouseEsc => "Moviendo el ratón con clic... (pulsa ESC para detener)",
        Key::KeysInCycle => "Teclas en el ciclo",
        Key::KeysShow => "Mostrar",
        Key::KeysHide => "Ocultar",
        Key::KeysHint => "Teclas que pulsa el modo híbrido (Clics+Teclas). Haz clic en una tecla para activarla o desactivarla.",
        Key::KeysAllOff => "Todas las teclas están desactivadas: solo se enviarán clics",
        Key::KgLetters => "Letras",
        Key::KgDigits => "Dígitos",
        Key::KgNumpad => "Teclado numérico",
        Key::KgNavigation => "Navegación",
        Key::KgOther => "Otras teclas",
        Key::KgF13 => "F13-F24",
    }
}

/// The `fr` table — index.html lines 503-540, verbatim.
fn fr(key: Key) -> &'static str {
    match key {
        Key::Title => "Auto Clicker",
        Key::Clicks10sec => "Clics (10 sec)",
        Key::ClicksEsc => "Clics jusqu'à ESC",
        Key::ClickKeys10sec => "Clics+Touches (10 sec)",
        Key::ClickKeysEsc => "Clics+Touches jusqu'à ESC",
        Key::PressToStart => "Appuyez pour démarrer",
        Key::PressEscToStop => "Appuyez sur ESC pour arrêter",
        Key::CursorMovement => "Déplacement du curseur par coordonnées",
        Key::IntervalMs => "Intervalle (ms) :",
        Key::AddPoint => "Ajouter un point en cliquant",
        Key::NoCoordinates => "Aucune coordonnée",
        Key::Interval => "Intervalle :",
        Key::ChangePosition => "Changer la position",
        Key::Delete => "Supprimer",
        Key::ClickAnywhere => "Cliquez n'importe où...",
        Key::ClickNewPosition => "Cliquez sur la nouvelle position...",
        Key::IntervalMin10 => "L'intervalle doit être d'au moins 10 ms",
        Key::Clicking10sec => "Clics pendant 10 secondes...",
        Key::ClickingEsc => "Clics en cours... (appuyez sur ESC pour arrêter)",
        Key::ClicksKeys10sec => "Clics + touches pendant 10 secondes...",
        Key::ClicksKeysEsc => "Clics + touches... (appuyez sur ESC pour arrêter)",
        Key::Done => "Terminé ! Clics effectués.",
        Key::Stopped => "Clics arrêtés.",
        Key::Error => "Erreur : ",
        Key::StartMovingMouse => "Démarrer le déplacement de la souris avec clic",
        Key::MovingMouseEsc => "Déplacement de la souris avec clic... (appuyez sur ESC pour arrêter)",
        Key::KeysInCycle => "Touches dans le cycle",
        Key::KeysShow => "Afficher",
        Key::KeysHide => "Masquer",
        Key::KeysHint => "Touches utilisées par le mode hybride (Clics+Touches). Cliquez sur une touche pour l'activer/désactiver.",
        Key::KeysAllOff => "Toutes les touches sont désactivées — seuls les clics seront envoyés",
        Key::KgLetters => "Lettres",
        Key::KgDigits => "Chiffres",
        Key::KgNumpad => "Pavé numérique",
        Key::KgNavigation => "Navigation",
        Key::KgOther => "Autres touches",
        Key::KgF13 => "F13-F24",
    }
}

/// The `ru` table — index.html lines 543-580, verbatim.
fn ru(key: Key) -> &'static str {
    match key {
        Key::Title => "Авто Кликер",
        Key::Clicks10sec => "Клики (10 сек)",
        Key::ClicksEsc => "Клики до ESC",
        Key::ClickKeys10sec => "Клики+Клавиши (10 сек)",
        Key::ClickKeysEsc => "Клики+Клавиши до ESC",
        Key::PressToStart => "Нажмите для запуска",
        Key::PressEscToStop => "Нажмите ESC для остановки",
        Key::CursorMovement => "Перемещение курсора по координатам",
        Key::IntervalMs => "Интервал (мс):",
        Key::AddPoint => "Добавить точку кликом",
        Key::NoCoordinates => "Нет координат",
        Key::Interval => "Интервал:",
        Key::ChangePosition => "Изменить позицию",
        Key::Delete => "Удалить",
        Key::ClickAnywhere => "Кликните в любое место...",
        Key::ClickNewPosition => "Кликните на новую позицию...",
        Key::IntervalMin10 => "Интервал должен быть не менее 10 мс",
        Key::Clicking10sec => "Кликаю 10 секунд...",
        Key::ClickingEsc => "Кликаю... (нажмите ESC для остановки)",
        Key::ClicksKeys10sec => "Клики + клавиши 10 секунд...",
        Key::ClicksKeysEsc => "Клики + клавиши... (нажмите ESC для остановки)",
        Key::Done => "Готово! Клики завершены.",
        Key::Stopped => "Клики остановлены.",
        Key::Error => "Ошибка: ",
        Key::StartMovingMouse => "Начать перемещение мыши с кликом",
        Key::MovingMouseEsc => "Перемещение мыши с кликом... (нажмите ESC для остановки)",
        Key::KeysInCycle => "Клавиши в цикле",
        Key::KeysShow => "Показать",
        Key::KeysHide => "Скрыть",
        Key::KeysHint => "Клавиши, нажимаемые в гибридном режиме (Клики+Клавиши). Клик по клавише включает/выключает её.",
        Key::KeysAllOff => "Все клавиши выключены — будут отправляться только клики",
        Key::KgLetters => "Буквы",
        Key::KgDigits => "Цифры",
        Key::KgNumpad => "Numpad",
        Key::KgNavigation => "Навигация",
        Key::KgOther => "Прочие",
        Key::KgF13 => "F13-F24",
    }
}

/// The `ko` table — index.html lines 583-620, verbatim.
fn ko(key: Key) -> &'static str {
    match key {
        Key::Title => "자동 클릭기",
        Key::Clicks10sec => "클릭 (10초)",
        Key::ClicksEsc => "ESC 키를 누를 때까지 클릭",
        Key::ClickKeys10sec => "클릭+키 입력 (10초)",
        Key::ClickKeysEsc => "ESC 키를 누를 때까지 클릭+키 입력",
        Key::PressToStart => "버튼을 눌러 시작하세요",
        Key::PressEscToStop => "중지하려면 ESC 키를 누르세요",
        Key::CursorMovement => "좌표 기반 커서 이동",
        Key::IntervalMs => "간격(ms):",
        Key::AddPoint => "화면을 클릭해 지점 추가",
        Key::NoCoordinates => "등록된 좌표 없음",
        Key::Interval => "간격:",
        Key::ChangePosition => "위치 변경",
        Key::Delete => "삭제",
        Key::ClickAnywhere => "원하는 위치를 클릭하세요...",
        Key::ClickNewPosition => "새 위치를 클릭하세요...",
        Key::IntervalMin10 => "간격은 10ms 이상이어야 합니다",
        Key::Clicking10sec => "10초 동안 클릭하는 중...",
        Key::ClickingEsc => "클릭하는 중... (중지하려면 ESC 키)",
        Key::ClicksKeys10sec => "10초 동안 클릭+키 입력 중...",
        Key::ClicksKeysEsc => "클릭+키 입력 중... (중지하려면 ESC 키)",
        Key::Done => "완료! 클릭이 끝났습니다.",
        Key::Stopped => "클릭을 중지했습니다.",
        Key::Error => "오류: ",
        Key::StartMovingMouse => "클릭하며 마우스 이동 시작",
        Key::MovingMouseEsc => "클릭하며 마우스 이동 중... (중지하려면 ESC 키)",
        Key::KeysInCycle => "사이클 키",
        Key::KeysShow => "표시",
        Key::KeysHide => "숨기기",
        Key::KeysHint => "하이브리드 모드(클릭+키 입력)에서 사용되는 키입니다. 키를 클릭하면 켜기/끄기가 전환됩니다.",
        Key::KeysAllOff => "모든 키가 꺼져 있습니다 — 클릭만 전송됩니다",
        Key::KgLetters => "문자",
        Key::KgDigits => "숫자",
        Key::KgNumpad => "넘패드",
        Key::KgNavigation => "탐색",
        Key::KgOther => "기타 키",
        Key::KgF13 => "F13-F24",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Key variant, in enum order — the iteration source for the
    /// completeness test.
    const EVERY_KEY: [Key; 37] = [
        Key::Title,
        Key::Clicks10sec,
        Key::ClicksEsc,
        Key::ClickKeys10sec,
        Key::ClickKeysEsc,
        Key::PressToStart,
        Key::PressEscToStop,
        Key::CursorMovement,
        Key::IntervalMs,
        Key::AddPoint,
        Key::NoCoordinates,
        Key::Interval,
        Key::ChangePosition,
        Key::Delete,
        Key::ClickAnywhere,
        Key::ClickNewPosition,
        Key::IntervalMin10,
        Key::Clicking10sec,
        Key::ClickingEsc,
        Key::ClicksKeys10sec,
        Key::ClicksKeysEsc,
        Key::Done,
        Key::Stopped,
        Key::Error,
        Key::StartMovingMouse,
        Key::MovingMouseEsc,
        Key::KeysInCycle,
        Key::KeysShow,
        Key::KeysHide,
        Key::KeysHint,
        Key::KeysAllOff,
        Key::KgLetters,
        Key::KgDigits,
        Key::KgNumpad,
        Key::KgNavigation,
        Key::KgOther,
        Key::KgF13,
    ];

    /// Every Language, in enum order.
    const EVERY_LANGUAGE: [Language; 6] = [
        Language::En,
        Language::Zh,
        Language::Es,
        Language::Fr,
        Language::Ru,
        Language::Ko,
    ];

    /// completeness: every (language, key) pair translates to a non-empty string
    #[test]
    fn every_language_translates_every_key_to_a_non_empty_string() {
        for lang in EVERY_LANGUAGE {
            for key in EVERY_KEY {
                let value = t(lang, key);
                assert!(
                    !value.is_empty(),
                    "{:?}/{:?} translated to an empty string",
                    lang,
                    key
                );
            }
        }
    }

    /// pinned values — spot checks byte-for-byte against index.html
    #[test]
    fn pinned_values_match_index_html_verbatim() {
        assert_eq!(t(Language::En, Key::Title), "Auto Clicker");
        assert_eq!(t(Language::Ru, Key::Title), "Авто Кликер");
        assert_eq!(t(Language::Zh, Key::Title), "自动点击器");
        assert_eq!(t(Language::Ko, Key::Title), "자동 클릭기");
        assert_eq!(
            t(Language::Ru, Key::KeysAllOff),
            "Все клавиши выключены — будут отправляться только клики"
        );
    }

    /// the `error` prefix keeps its trailing space — the JS renderer
    /// concatenates the message right after it
    #[test]
    fn error_prefix_keeps_its_trailing_space() {
        for lang in EVERY_LANGUAGE {
            assert!(
                t(lang, Key::Error).ends_with(' '),
                "{:?} error prefix lost its trailing space",
                lang
            );
        }
    }

    /// ALL_LANGUAGES mirrors the selector order and native names
    /// (index.html:275-282)
    #[test]
    fn all_languages_mirrors_the_selector_order_and_native_names() {
        assert_eq!(
            ALL_LANGUAGES,
            [
                (Language::En, "English"),
                (Language::Zh, "中文"),
                (Language::Es, "Español"),
                (Language::Fr, "Français"),
                (Language::Ru, "Русский"),
                (Language::Ko, "한국어"),
            ]
        );
    }

    /// code() round-trips through from_code() for every language
    #[test]
    fn code_round_trips_through_from_code_for_every_language() {
        for (lang, _) in ALL_LANGUAGES {
            assert_eq!(Language::from_code(lang.code()), lang);
        }
    }

    /// from_code accepts exact lowercase codes only — unknown, empty and
    /// wrongly-cased input falls back to En (the JS default)
    #[test]
    fn from_code_accepts_exact_lowercase_codes_only() {
        assert_eq!(Language::from_code("en"), Language::En);
        assert_eq!(Language::from_code("zh"), Language::Zh);
        assert_eq!(Language::from_code("es"), Language::Es);
        assert_eq!(Language::from_code("fr"), Language::Fr);
        assert_eq!(Language::from_code("ru"), Language::Ru);
        assert_eq!(Language::from_code("ko"), Language::Ko);
        assert_eq!(Language::from_code("xx"), Language::En);
        assert_eq!(Language::from_code(""), Language::En);
        assert_eq!(Language::from_code("EN"), Language::En);
        assert_eq!(Language::from_code("RU"), Language::En);
        assert_eq!(Language::from_code("ru "), Language::En);
    }

    /// Font coverage guard: every character the UI can render — each `t()`
    /// value in all six languages, the selector's native language names and
    /// every `key_name()` over `ALL_KEYS` — must exist in
    /// `fonts/charset.txt`, the glyph inventory the committed subset fonts
    /// (`latin.ttf`/`sc.ttf`/`kr.ttf`) were built from. A character missing
    /// here would render as tofu (□). Regenerate inventory and subsets with
    /// `tools/make-font-subsets.py` after editing any UI string.
    #[test]
    fn every_renderable_char_is_present_in_the_font_charset() {
        let charset: std::collections::HashSet<char> =
            include_str!("../fonts/charset.txt").chars().collect();
        let mut sources: Vec<(String, String)> = Vec::new();
        for (lang, name) in ALL_LANGUAGES {
            sources.push((format!("{lang:?} selector name"), (*name).to_owned()));
        }
        for lang in EVERY_LANGUAGE {
            for key in EVERY_KEY {
                sources.push((format!("{lang:?} {key:?}"), t(lang, key).to_owned()));
            }
        }
        for code in crate::keys::ALL_KEYS {
            sources.push((
                format!("key_name(0x{code:02X})"),
                crate::keys::key_name(code).to_owned(),
            ));
        }
        let mut missing: Vec<String> = Vec::new();
        for (source, text) in &sources {
            for ch in text.chars() {
                if !charset.contains(&ch) {
                    missing.push(format!("{source}: {}", ch.escape_unicode()));
                }
            }
        }
        assert!(
            missing.is_empty(),
            "{} char(s) missing from fonts/charset.txt (would render as tofu):\n{}",
            missing.len(),
            missing.join("\n")
        );
    }
}
