//! Редактируемая конфигурация службы: notch-фильтр (`notch.conf`) и уровень логирования.
//!
//! Черновик (`ConfigDraft`) живёт в UI и не знает о проводном протоколе; `to_edit`
//! проверяет поля до отправки в службу, а служба повторно валидирует запрос.

pub const MAX_NOTCH_LINES: usize = 1024;
pub const LOG_LEVEL_MIN: u8 = 0;
pub const LOG_LEVEL_MAX: u8 = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct NotchConfig {
    pub enabled: bool,
    pub bandwidth_hz: f64,
    pub offsets_hz: Vec<f64>,
    pub rf_hz: Vec<f64>,
    pub epoch: u64,
}

impl NotchConfig {
    pub fn line_count(&self) -> usize {
        self.offsets_hz.len() + self.rf_hz.len()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigSnapshot {
    pub log_level: u8,
    pub firmware_set: String,
    pub firmware_dir: String,
    pub own_firmware_dir: String,
    pub notch_config_path: String,
    pub notch: NotchConfig,
}

/// Редактируемая форма конфигурации (строки — как их видит пользователь).
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigDraft {
    pub log_level: u8,
    pub enabled: bool,
    pub bandwidth_hz: String,
    pub offsets_text: String,
    pub rf_text: String,
}

/// Проверенный запрос на проверку (dry-run) или запись/применение конфигурации.
#[derive(Clone, Debug, PartialEq)]
pub struct ConfigEdit {
    pub dry_run: bool,
    pub restore_defaults: bool,
    /// `None` — уровень логирования не менять.
    pub log_level: Option<u8>,
    pub enabled: bool,
    pub bandwidth_hz: f64,
    pub offsets_hz: Vec<f64>,
    pub rf_hz: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConfigApplyResult {
    pub applied: bool,
    pub epoch: u64,
    pub notch_enabled: bool,
    pub log_level: u8,
    pub lines: u32,
    pub bandwidth_hz: f64,
}

pub fn log_level_name(level: u8) -> &'static str {
    match level {
        0 => "0 · вывод отключён",
        1 => "1 · подробный",
        2 => "2 · предупреждения",
        3 => "3 · ошибки",
        4 => "4 · сообщения",
        _ => "неизвестно",
    }
}

fn format_number(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{v:.0}")
    } else {
        format!("{v}")
    }
}

fn parse_number(token: &str) -> Option<f64> {
    let v: f64 = token.trim().parse().ok()?;
    if v.is_finite() {
        Some(v)
    } else {
        None
    }
}

fn parse_list(text: &str, key: &str) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let line = raw.split('#').next().unwrap_or("");
        for token in line.split(|c: char| c.is_whitespace() || c == ',' || c == ';') {
            let t = token.trim();
            if t.is_empty() {
                continue;
            }
            let v = parse_number(t)
                .ok_or_else(|| format!("{key}: «{t}» — ожидается конечное число (Гц)"))?;
            out.push(v);
        }
    }
    Ok(out)
}

impl ConfigDraft {
    pub fn from_snapshot(snap: &ConfigSnapshot) -> Self {
        Self {
            log_level: snap.log_level,
            enabled: snap.notch.enabled,
            bandwidth_hz: format_number(snap.notch.bandwidth_hz),
            offsets_text: snap
                .notch
                .offsets_hz
                .iter()
                .map(|v| format_number(*v))
                .collect::<Vec<_>>()
                .join("\n"),
            rf_text: snap
                .notch
                .rf_hz
                .iter()
                .map(|v| format_number(*v))
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }

    /// Количество строк в каждом списке (для счётчиков в UI).
    pub fn line_counts(&self) -> (usize, usize) {
        let count = |text: &str| {
            parse_list(text, "")
                .map(|v| v.len())
                .unwrap_or_else(|_| text.lines().filter(|l| !l.trim().is_empty()).count())
        };
        (count(&self.offsets_text), count(&self.rf_text))
    }

    /// Проверяет черновик и превращает его в запрос к службе.
    pub fn to_edit(&self, dry_run: bool) -> Result<ConfigEdit, String> {
        if self.log_level > LOG_LEVEL_MAX {
            return Err(format!(
                "уровень логирования должен быть в диапазоне {LOG_LEVEL_MIN}..{LOG_LEVEL_MAX}"
            ));
        }
        let bw = parse_number(&self.bandwidth_hz)
            .ok_or_else(|| "bandwidth_hz: ожидается конечное число".to_string())?;
        if bw <= 0.0 || bw > 100_000.0 {
            return Err("bandwidth_hz: допустимо значение в интервале (0; 100000] Гц".to_string());
        }
        let offsets = parse_list(&self.offsets_text, "offset_hz")?;
        let rf = parse_list(&self.rf_text, "rf_hz")?;
        for v in &rf {
            if *v <= 0.0 {
                return Err(format!(
                    "rf_hz: абсолютная частота должна быть больше 0 ({})",
                    format_number(*v)
                ));
            }
        }
        let total = offsets.len() + rf.len();
        if total > MAX_NOTCH_LINES {
            return Err(format!(
                "слишком много линий: {total} (максимум {MAX_NOTCH_LINES})"
            ));
        }
        if self.enabled && total == 0 {
            return Err(
                "notch включён, но не задано ни одной линии offset_hz или rf_hz".to_string(),
            );
        }
        Ok(ConfigEdit {
            dry_run,
            restore_defaults: false,
            log_level: Some(self.log_level),
            enabled: self.enabled,
            bandwidth_hz: bw,
            offsets_hz: offsets,
            rf_hz: rf,
        })
    }

    /// Запрос на возврат к встроенному notch-конфигу службы.
    pub fn restore_defaults(log_level: Option<u8>, dry_run: bool) -> ConfigEdit {
        ConfigEdit {
            dry_run,
            restore_defaults: true,
            log_level,
            enabled: true,
            bandwidth_hz: 100.0,
            offsets_hz: Vec::new(),
            rf_hz: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot() -> ConfigSnapshot {
        ConfigSnapshot {
            log_level: 2,
            firmware_set: "own".into(),
            firmware_dir: "fw".into(),
            own_firmware_dir: "fw/own".into(),
            notch_config_path: r"C:\ProgramData\OpenRSP\notch.conf".into(),
            notch: NotchConfig {
                enabled: true,
                bandwidth_hz: 100.0,
                offsets_hz: vec![-150000.0, 1000.5],
                rf_hz: vec![288000000.0],
                epoch: 7,
            },
        }
    }

    #[test]
    fn draft_roundtrip_from_snapshot() {
        let snap = snapshot();
        let draft = ConfigDraft::from_snapshot(&snap);
        assert_eq!(draft.log_level, 2);
        assert!(draft.enabled);
        assert_eq!(draft.bandwidth_hz, "100");
        assert_eq!(draft.line_counts(), (2, 1));
        let edit = draft.to_edit(true).unwrap();
        assert!(edit.dry_run);
        assert!(!edit.restore_defaults);
        assert_eq!(edit.log_level, Some(2));
        assert_eq!(edit.bandwidth_hz, 100.0);
        assert_eq!(edit.offsets_hz, snap.notch.offsets_hz);
        assert_eq!(edit.rf_hz, snap.notch.rf_hz);
    }

    #[test]
    fn list_parsing_accepts_commas_and_comments() {
        let mut draft = ConfigDraft::from_snapshot(&snapshot());
        draft.offsets_text = "# базовые\n-150000, 200000 ; 300000 # хвост\n\n".into();
        draft.rf_text = "433920000\n".into();
        let edit = draft.to_edit(false).unwrap();
        assert_eq!(edit.offsets_hz, vec![-150000.0, 200000.0, 300000.0]);
        assert_eq!(edit.rf_hz, vec![433920000.0]);
    }

    #[test]
    fn invalid_drafts_are_rejected_before_ipc() {
        let base = ConfigDraft::from_snapshot(&snapshot());
        let mut d = base.clone();
        d.bandwidth_hz = "0".into();
        assert!(d.to_edit(true).is_err());
        let mut d = base.clone();
        d.bandwidth_hz = "100000.5".into();
        assert!(d.to_edit(true).is_err());
        let mut d = base.clone();
        d.bandwidth_hz = "abc".into();
        assert!(d.to_edit(true).is_err());
        let mut d = base.clone();
        d.rf_text = "-1".into();
        assert!(d.to_edit(true).is_err());
        let mut d = base.clone();
        d.offsets_text = "not-a-number".into();
        assert!(d.to_edit(true).is_err());
        let mut d = base.clone();
        d.offsets_text.clear();
        d.rf_text.clear();
        assert!(d.to_edit(true).is_err(), "включённый notch без линий");
        d.enabled = false;
        assert!(
            d.to_edit(true).is_ok(),
            "выключенный notch без линий допустим"
        );
        let mut d = base.clone();
        d.log_level = 5;
        assert!(d.to_edit(true).is_err());
        let mut d = base;
        d.offsets_text = "100000\n".repeat(MAX_NOTCH_LINES + 1);
        assert!(d.to_edit(true).is_err());
    }

    #[test]
    fn restore_defaults_edit_has_no_lines() {
        let e = ConfigDraft::restore_defaults(Some(3), false);
        assert!(e.restore_defaults && !e.dry_run);
        assert!(e.offsets_hz.is_empty() && e.rf_hz.is_empty());
        assert_eq!(e.log_level, Some(3));
    }
}
