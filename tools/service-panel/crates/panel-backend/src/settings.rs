//! Пользовательские настройки панели: `%APPDATA%\OpenRSP\Panel\settings.json`
//! (без секретов). Настройки службы сюда не попадают — только через службу.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

static SETTINGS_LOCK: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq)]
pub struct PanelSettings {
    pub auto_refresh: bool,
    /// Логический размер окна (points); 0 — размер по умолчанию.
    pub window_w: f32,
    pub window_h: f32,
    /// Масштаб интерфейса в процентах (80..=150).
    pub zoom_percent: u16,
    /// Язык интерфейса панели: `"ru"` (по умолчанию) или `"en"`.
    pub language: String,
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            auto_refresh: true,
            window_w: 0.0,
            window_h: 0.0,
            zoom_percent: 100,
            language: "ru".to_string(),
        }
    }
}

pub fn settings_path() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(appdata) if !appdata.trim().is_empty() => PathBuf::from(appdata)
            .join("OpenRSP")
            .join("Panel")
            .join("settings.json"),
        _ => std::env::temp_dir()
            .join("OpenRSP")
            .join("panel-settings.json"),
    }
}

fn value_after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let needle = format!("\"{key}\"");
    let pos = text.find(&needle)?;
    let rest = &text[pos + needle.len()..];
    let colon = rest.find(':')?;
    Some(rest[colon + 1..].trim_start())
}

fn parse_bool(text: &str, key: &str) -> Option<bool> {
    let v = value_after(text, key)?;
    if v.starts_with("true") {
        Some(true)
    } else if v.starts_with("false") {
        Some(false)
    } else {
        None
    }
}

fn parse_f32(text: &str, key: &str) -> Option<f32> {
    let v = value_after(text, key)?;
    let token: String = v
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | 'e' | 'E'))
        .collect();
    token.parse::<f32>().ok().filter(|x| x.is_finite())
}

pub fn parse(text: &str) -> PanelSettings {
    let mut s = PanelSettings::default();
    if let Some(b) = parse_bool(text, "auto_refresh") {
        s.auto_refresh = b;
    }
    if let Some(w) = parse_f32(text, "window_w") {
        s.window_w = w;
    }
    if let Some(h) = parse_f32(text, "window_h") {
        s.window_h = h;
    }
    if let Some(z) = parse_f32(text, "zoom_percent") {
        s.zoom_percent = z.round() as u16;
    }
    s.zoom_percent = s.zoom_percent.clamp(80, 150);
    s.language = match parse_string(text, "language").as_deref() {
        Some("en") => "en".to_string(),
        _ => "ru".to_string(),
    };
    s
}

fn parse_string(text: &str, key: &str) -> Option<String> {
    let v = value_after(text, key)?;
    let rest = v.strip_prefix('"')?;
    let end = rest.find('"')?;
    Some(rest[..end].to_string())
}

pub fn load() -> PanelSettings {
    fs::read_to_string(settings_path())
        .map(|t| parse(&t))
        .unwrap_or_default()
}

pub fn save(s: &PanelSettings) -> Result<(), String> {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    write_locked(s)
}

/// Атомарно меняет настройки под единым мьютексом (read-modify-write без гонок).
pub fn update(mutate: impl FnOnce(&mut PanelSettings)) -> Result<(), String> {
    let _guard = SETTINGS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut s = load();
    mutate(&mut s);
    write_locked(&s)
}

fn write_locked(s: &PanelSettings) -> Result<(), String> {
    let path = settings_path();
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("не удалось создать {}: {e}", parent.display()))?;
    }
    // В файл пишутся только известные значения языка — без риска инъекции JSON.
    let language = if s.language == "en" { "en" } else { "ru" };
    let text = format!(
        "{{\n  \"auto_refresh\": {},\n  \"window_w\": {},\n  \"window_h\": {},\n  \"zoom_percent\": {},\n  \"language\": \"{language}\"\n}}\n",
        s.auto_refresh,
        s.window_w,
        s.window_h,
        s.zoom_percent
    );
    // Атомарная замена: уникальный временный файл в том же каталоге, затем rename.
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    {
        use std::io::Write;
        let mut f = fs::File::create(&tmp).map_err(|e| format!("запись {}: {e}", tmp.display()))?;
        f.write_all(text.as_bytes())
            .map_err(|e| format!("запись {}: {e}", tmp.display()))?;
        f.sync_all()
            .map_err(|e| format!("синхронизация {}: {e}", tmp.display()))?;
    }
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("запись {}: {e}", path.display()));
    }
    Ok(())
}

/// Меняет только поле `auto_refresh`, не затирая остальные настройки панели.
pub fn set_auto_refresh(on: bool) -> Result<(), String> {
    update(|s| s.auto_refresh = on)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_parse_roundtrip() {
        assert!(parse("{\"auto_refresh\": true}").auto_refresh);
        assert!(!parse("{\"auto_refresh\": false}").auto_refresh);
        let s = parse(
            "{\n  \"auto_refresh\": false,\n  \"window_w\": 1400.5,\n  \"window_h\": 900,\n  \"zoom_percent\": 125,\n  \"language\": \"en\"\n}\n",
        );
        assert!(!s.auto_refresh);
        assert_eq!(s.window_w, 1400.5);
        assert_eq!(s.window_h, 900.0);
        assert_eq!(s.zoom_percent, 125);
        assert_eq!(s.language, "en");
        assert_eq!(parse("{\"zoom_percent\": 500}").zoom_percent, 150);
        assert_eq!(parse("{\"zoom_percent\": 10}").zoom_percent, 80);
        assert_eq!(parse("{\"language\": \"xx\"}").language, "ru");
        assert_eq!(parse("{\"language\": \"EN\"}").language, "ru");
        let d = PanelSettings::default();
        assert!(d.auto_refresh);
        assert_eq!(d.zoom_percent, 100);
        assert_eq!(d.language, "ru");
    }
}
