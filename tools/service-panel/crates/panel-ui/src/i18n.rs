//! Локализация интерфейса панели: русский (по умолчанию) и английский.
//!
//! Тексты и пояснения подготовлены в `docs/gui-copy-ru-en.md`.

use panel_domain::capabilities::ServiceMode;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    Ru,
    En,
}

impl Language {
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "en" => Self::En,
            _ => Self::Ru,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Ru => "ru",
            Self::En => "en",
        }
    }

    pub fn pick(self, ru: &'static str, en: &'static str) -> &'static str {
        match self {
            Self::Ru => ru,
            Self::En => en,
        }
    }

    pub fn fmt(self, ru: impl FnOnce() -> String, en: impl FnOnce() -> String) -> String {
        match self {
            Self::Ru => ru(),
            Self::En => en(),
        }
    }

    pub fn window_title(self) -> &'static str {
        self.pick(
            "RSP Control — служба и приёмник",
            "RSP Control — Service & Receiver",
        )
    }
}

/// Название состояния службы Windows по коду SCM (`None` — показать исходную строку).
pub fn service_state_label(lang: Language, code: u32) -> Option<&'static str> {
    Some(match code {
        1 => lang.pick("остановлена", "Stopped"),
        2 => lang.pick("запускается…", "Starting…"),
        3 => lang.pick("останавливается…", "Stopping…"),
        4 => lang.pick("работает", "Running"),
        5 => lang.pick("продолжается…", "Resuming…"),
        6 => lang.pick("приостанавливается…", "Pausing…"),
        7 => lang.pick("пауза", "Paused"),
        _ => return None,
    })
}

pub fn diag_mode_label(lang: Language, mode: ServiceMode) -> &'static str {
    match mode {
        ServiceMode::Enhanced => lang.pick("Расширенный", "Enhanced"),
        ServiceMode::Compatibility => lang.pick("Базовый", "Basic"),
        ServiceMode::Reconnecting => lang.pick("Переподключение…", "Reconnecting…"),
        ServiceMode::Degraded => lang.pick("Ограничен", "Degraded"),
        ServiceMode::Connecting => lang.pick("Проверка…", "Checking…"),
    }
}

pub fn owner_label(lang: Language, kind: u8) -> &'static str {
    use panel_domain::diag::owner_kind;
    match kind {
        owner_kind::LEGACY => lang.pick("занят приложением", "in use by application"),
        owner_kind::DIAG_LEASE => lang.pick("аренда диагностики", "diagnostic lease"),
        _ => lang.pick("свободен", "free"),
    }
}

pub fn level_label(lang: Language, level: u8) -> &'static str {
    use panel_domain::diag::log_level;
    match level {
        log_level::DISABLE => lang.pick("выкл", "off"),
        log_level::VERBOSE => lang.pick("подробный", "debug"),
        log_level::WARNING => lang.pick("предупреждение", "warning"),
        log_level::ERROR => lang.pick("ошибка", "error"),
        log_level::MESSAGE => lang.pick("сообщение", "info"),
        _ => "?",
    }
}

pub fn component_label(lang: Language, component: u16) -> &'static str {
    match component {
        1 => lang.pick("служба", "service"),
        2 => lang.pick("приёмник", "receiver"),
        3 => lang.pick("приложение", "client"),
        _ => lang.pick("неизвестно", "unknown"),
    }
}

pub fn log_level_label(lang: Language, level: u8) -> String {
    match (lang, level) {
        (_, 0) => lang.pick("0 · вывод отключён", "0 · off").to_string(),
        (_, 1) => lang.pick("1 · подробный", "1 · debug").to_string(),
        (_, 2) => lang.pick("2 · предупреждения", "2 · warnings").to_string(),
        (_, 3) => lang.pick("3 · ошибки", "3 · errors").to_string(),
        (_, 4) => lang.pick("4 · сообщения", "4 · messages").to_string(),
        _ => lang.pick("неизвестно", "unknown").to_string(),
    }
}

/// Частота с локализованными единицами измерения (G/M/k/GHz, Гц).
pub fn fmt_hz(lang: Language, hz: f64) -> String {
    fn trim(v: f64, decimals: usize) -> String {
        let s = format!("{v:.decimals$}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        s.to_string()
    }
    if hz >= 1e9 {
        format!("{} {}", trim(hz / 1e9, 6), lang.pick("ГГц", "GHz"))
    } else if hz >= 1e6 {
        format!("{} {}", trim(hz / 1e6, 6), lang.pick("МГц", "MHz"))
    } else if hz >= 1e3 {
        format!("{} {}", trim(hz / 1e3, 3), lang.pick("кГц", "kHz"))
    } else {
        format!("{} {}", trim(hz, 1), lang.pick("Гц", "Hz"))
    }
}

/// Перевод ключевых сообщений панели (domain/workers) для английского интерфейса.
/// Строки, пришедшие от службы как данные, возвращаются без изменений.
pub fn localize_message(lang: Language, text: &str) -> String {
    if lang == Language::Ru {
        return text.to_string();
    }
    if let Some(rest) = text.strip_prefix("устройство ") {
        if let Some(serial) = rest.strip_suffix(" открыто в службе") {
            return format!("device {serial} opened in the service");
        }
        if let Some(serial) = rest.strip_suffix(" освобождено") {
            return format!("device {serial} released");
        }
    }
    if let Some(detail) = text.strip_prefix("экспорт сохранён: ") {
        return format!("export saved: {detail}");
    }
    if let Some(detail) = text.strip_prefix("конфигурация загружена: ") {
        let detail = translate_config_detail(detail);
        return format!("configuration loaded: {detail}");
    }
    if let Some(detail) = text.strip_prefix("конфигурация записана и применена: ")
    {
        let detail = translate_config_detail(detail);
        return format!("configuration saved and applied: {detail}");
    }
    if let Some(detail) = text.strip_prefix("конфигурация не применена: ") {
        let detail = translate_config_detail(detail);
        return format!("configuration not applied: {detail}");
    }
    if text == "конфигурация записана и применена" {
        return "configuration saved and applied".to_string();
    }
    if text == "конфигурация не применена" {
        return "configuration not applied".to_string();
    }
    if text == "служба запущена" {
        return "service started".to_string();
    }
    if text == "служба остановлена" {
        return "service stopped".to_string();
    }
    if text == "служба перезапущена" {
        return "service restarted".to_string();
    }
    if text == "служба продолжена" {
        return "service resumed".to_string();
    }
    if text == "служба не остановилась за 15 с" {
        return "service did not stop within 15 s".to_string();
    }
    if text == "внутренняя ошибка выполнения операции" {
        return "internal operation error".to_string();
    }
    if text == "Не удалось открыть или подготовить приёмник по USB. Проверьте драйвер и журнал службы (io error)." {
        return "Cannot open or prepare the USB receiver. Check the driver and service log (io error).".to_string();
    }
    if text == "Слот уже занят. Обновите список слотов и проверьте владельца (not owner)."
    {
        return "Slot already in use. Refresh slots and check the owner (not owner).".to_string();
    }
    if text == "диагностическая аренда освобождена" {
        return "diagnostic lease released".to_string();
    }
    if let Some(detail) = text.strip_prefix("проверка пройдена (dry-run)") {
        let detail = translate_config_detail(detail);
        return format!("validation passed (dry run){detail}");
    }
    if let Some(detail) = text.strip_prefix("проверка не пройдена: ") {
        return format!("validation failed: {detail}");
    }
    if let Some(detail) = text.strip_prefix("уровень логирования применён: ")
    {
        let detail = detail.replace("слот", "slot").replace("все", "all");
        return format!("log level applied: {detail}");
    }
    if let Some(detail) = text.strip_prefix("notch.conf перечитан: ") {
        let detail = detail.replace("линий", "lines");
        return format!("notch.conf reloaded: {detail}");
    }
    if let Some(detail) = text.strip_prefix("файловый лог службы: ") {
        return format!("service file log: {detail}");
    }
    // Сообщения аппаратных операций (state.rs) для английского интерфейса.
    if let Some(detail) = text.strip_prefix("аренда получена: ") {
        return format!("lease acquired: {}", translate_ms(detail));
    }
    if let Some(detail) = text.strip_prefix("unlock-сессия: ") {
        return format!("unlock session: {}", translate_ms(detail));
    }
    if text == "журнал FwDiag получен" {
        return "FwDiag log received".to_string();
    }
    if let Some(detail) = text.strip_prefix("self-test: ") {
        return format!("self-test: {detail}");
    }
    if let Some(detail) = text.strip_prefix("WREG выполнен, прежнее значение ")
    {
        return format!("WREG done, previous value {detail}");
    }
    if let Some(detail) = text.strip_prefix("RDREG: ") {
        return format!("RDREG: {detail}");
    }
    if let Some(detail) = text.strip_prefix("BATCH: применено ") {
        let detail = detail.replace("ошибка", "error");
        return format!("BATCH: applied {detail}");
    }
    if let Some(detail) = text.strip_prefix("EEPROM прочитано: ") {
        return format!("EEPROM read: {detail}");
    }
    if let Some(detail) = text.strip_prefix("EEPROM записано ") {
        let detail = detail.replace(" байт по адресу ", " bytes at address ");
        return format!("EEPROM written {detail}");
    }
    if text == "журнал очищен" {
        return "log cleared".to_string();
    }
    if text == "журнал FwDiag очищен" {
        return "FwDiag log cleared".to_string();
    }
    if text == "команда перезагрузки в ROM-loader отправлена" {
        return "reboot to ROM-loader command sent".to_string();
    }
    if text == "SPI тюнера: записано" {
        return "Tuner SPI: written".to_string();
    }
    if text == "unlock-сессия закрыта" {
        return "unlock session closed".to_string();
    }
    if text == "диагностическая аренда освобождена" {
        return "diagnostic lease released".to_string();
    }
    if text.starts_with("Файловый лог службы не настроен") {
        return "Service file log is not configured. Set HKLM\\SOFTWARE\\SdrplayServiceApi\\Log_File \
                (or SDRPLAY_LOG_FILE in the service environment) and restart the service."
            .to_string();
    }
    for (prefix, translation) in [
        ("недостаточно прав: ", "insufficient access: "),
        ("связь v2 потеряна: ", "v2 connection lost: "),
        ("ошибка протокола v2: ", "v2 protocol error: "),
        ("несовместимая версия v2: ", "incompatible v2 version: "),
        ("ошибка ввода-вывода v2: ", "v2 I/O error: "),
        ("не удалось загрузить ", "could not load "),
        ("Устройство не найдено: ", "Device not found: "),
    ] {
        if let Some(detail) = text.strip_prefix(prefix) {
            return format!("{translation}{}", localize_message(lang, detail));
        }
    }
    match text {
        "проверка Diag/Control v2…" => "Checking Diag/Control v2…".into(),
        "таймаут Diag/Control v2" => "Diag/Control v2 timed out".into(),
        "named pipe OpenRSP.Control.v1 не найден (служба без v2?)" => {
            "Named pipe OpenRSP.Control.v1 not found (service has no v2 channel?)".into()
        }
        "доступ к named pipe OpenRSP.Control.v1 запрещён" => {
            "Access to named pipe OpenRSP.Control.v1 denied".into()
        }
        "Диагностический канал не принадлежит установленной службе" => {
            "Diagnostics pipe is not owned by the installed service".into()
        }
        "API не загружен" => "API not loaded".into(),
        "устройство не выбрано" => "No receiver selected".into(),
        "Нет выбранного устройства" => "No receiver selected".into(),
        "Сначала освободите выбранное устройство" => {
            "Release the selected receiver first".into()
        }
        "поток уже запущен (Init выполнен)" => {
            "Stream is already running (Init completed)".into()
        }
        _ => text.to_string(),
    }
}

/// Переводит русский суффикс сообщений о конфигурации («линий 5, полоса 100 Гц, notch вкл…»).
fn translate_config_detail(detail: &str) -> String {
    detail
        .replace("линий ", "lines ")
        .replace("полоса ", "bandwidth ")
        .replace("notch вкл", "notch on")
        .replace("notch выкл", "notch off")
        .replace("Гц", "Hz")
}

/// Заменяет русские единицы «мс» на «ms» внутри детали сообщения.
fn translate_ms(detail: &str) -> String {
    detail.replace("мс", "ms")
}
