//! Экспорт данных панели (JSON/CSV) в `%APPDATA%\OpenRSP\Panel\exports`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn export_dir() -> PathBuf {
    match std::env::var("APPDATA") {
        Ok(appdata) if !appdata.trim().is_empty() => PathBuf::from(appdata)
            .join("OpenRSP")
            .join("Panel")
            .join("exports"),
        _ => std::env::temp_dir().join("OpenRSP").join("exports"),
    }
}

/// Записывает файл экспорта и возвращает полный путь.
pub fn write_export(prefix: &str, ext: &str, content: &str) -> Result<String, String> {
    let dir = export_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("не удалось создать {}: {e}", dir.display()))?;
    let ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let prefix = safe_component(prefix, "export");
    let ext = safe_component(ext, "txt");
    let mut n = 0u32;
    loop {
        let name = if n == 0 {
            format!("{prefix}-{ms}.{ext}")
        } else {
            format!("{prefix}-{ms}-{n}.{ext}")
        };
        let candidate = dir.join(name);
        // create_new атомарно резервирует имя: два экспорта не перезапишут друг друга.
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&candidate)
        {
            Ok(mut f) => {
                if let Err(e) = f.write_all(content.as_bytes()) {
                    let _ = fs::remove_file(&candidate);
                    return Err(format!("запись {}: {e}", candidate.display()));
                }
                return Ok(candidate.display().to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                n += 1;
                if n > 10_000 {
                    return Err("не удалось подобрать свободное имя экспорта".to_string());
                }
            }
            Err(e) => return Err(format!("запись {}: {e}", candidate.display())),
        }
    }
}

fn safe_component(value: &str, fallback: &str) -> String {
    let cleaned: String = value
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
        .take(64)
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_writes_file_into_configured_dir() {
        let dir = export_dir();
        let path = write_export("selftest", "json", "{\"ok\": true}\n").unwrap();
        assert!(path.starts_with(&dir.display().to_string()));
        let body = fs::read_to_string(&path).unwrap();
        assert_eq!(body, "{\"ok\": true}\n");
        let _ = fs::remove_file(&path);
    }
}
