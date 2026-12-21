//! Чтение хвоста файла лога и выборка диагностических строк.
//! LogTailer читает файл инкрементально: дописывает только новые байты
//! и сбрасывается при смене пути, усечении или ротации файла.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const MAX_TAIL_BYTES: u64 = 256 * 1024;
const MAX_CARRY_BYTES: usize = 16 * 1024;

pub fn tail_lines(path: &Path, max_lines: usize) -> Result<Vec<String>, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let len = f
        .metadata()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    let start = len.saturating_sub(MAX_TAIL_BYTES);
    f.seek(SeekFrom::Start(start))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&buf);
    let mut lines: Vec<String> = text.lines().map(|s| s.to_string()).collect();
    if start > 0 && !lines.is_empty() {
        lines.remove(0);
    }
    if lines.len() > max_lines {
        let skip = lines.len() - max_lines;
        lines.drain(0..skip);
    }
    Ok(lines)
}

/// Первые строки файла без чтения всего файла целиком.
pub fn read_head_lines(path: &Path, max_lines: usize) -> Option<String> {
    let file = File::open(path).ok()?;
    let mut out = Vec::new();
    let mut more = false;
    for (i, line) in BufReader::new(file).lines().enumerate() {
        let line = line.ok()?;
        if i < max_lines {
            out.push(line);
        } else {
            more = true;
            break;
        }
    }
    if more {
        out.push("…".to_string());
    }
    Some(out.join("\n"))
}

pub struct LogTailer {
    path: Option<PathBuf>,
    /// Время создания файла: отличает ротацию/замену даже при большем размере.
    created: Option<SystemTime>,
    offset: u64,
    max_lines: usize,
    lines: Vec<String>,
    carry: Vec<u8>,
}

impl LogTailer {
    pub fn new(max_lines: usize) -> Self {
        Self {
            path: None,
            created: None,
            offset: 0,
            max_lines: max_lines.max(1),
            lines: Vec::new(),
            carry: Vec::new(),
        }
    }

    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    pub fn clear(&mut self) {
        self.path = None;
        self.created = None;
        self.offset = 0;
        self.lines.clear();
        self.carry.clear();
    }

    pub fn refresh(&mut self, path: &Path) -> Result<(), String> {
        let meta = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let len = meta.len();
        let created = meta.created().ok();
        let same = self.path.as_deref() == Some(path) && self.created == created;

        if !same || len < self.offset {
            let lines = tail_lines(path, self.max_lines)?;
            self.path = Some(path.to_path_buf());
            self.created = created;
            self.offset = len;
            self.lines = lines;
            self.carry.clear();
            return Ok(());
        }
        if len == self.offset {
            return Ok(());
        }
        let delta = len - self.offset;
        if delta > MAX_TAIL_BYTES {
            let lines = tail_lines(path, self.max_lines)?;
            self.offset = len;
            self.lines = lines;
            self.carry.clear();
            return Ok(());
        }

        let mut file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
        file.seek(SeekFrom::Start(self.offset))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        // Читаем фактически доступные байты: файл мог усечься между metadata и чтением.
        let mut buf = Vec::with_capacity(delta.min(64 * 1024) as usize);
        file.take(delta)
            .read_to_end(&mut buf)
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if buf.is_empty() {
            return Ok(());
        }
        self.offset += buf.len() as u64;

        let mut combined = std::mem::take(&mut self.carry);
        combined.extend_from_slice(&buf);
        let mut start = 0usize;
        for i in 0..combined.len() {
            if combined[i] == b'\n' {
                let end = if i > start && combined[i - 1] == b'\r' {
                    i - 1
                } else {
                    i
                };
                self.lines
                    .push(String::from_utf8_lossy(&combined[start..end]).into_owned());
                start = i + 1;
            }
        }
        self.carry = combined[start..].to_vec();
        if self.carry.len() > MAX_CARRY_BYTES {
            self.carry.drain(..self.carry.len() - MAX_CARRY_BYTES);
        }
        if self.lines.len() > self.max_lines {
            let excess = self.lines.len() - self.max_lines;
            self.lines.drain(0..excess);
        }
        Ok(())
    }
}

pub fn interesting_diag_lines(lines: &[String], max: usize) -> Vec<String> {
    const KEYS: [&str; 8] = [
        "transport stats",
        "Firmware diag",
        "pollDiag",
        "gapBlocks",
        "stream died",
        "device scan",
        "Warning",
        "Error",
    ];
    let mut out: Vec<String> = lines
        .iter()
        .filter(|l| KEYS.iter().any(|k| l.contains(k)))
        .cloned()
        .collect();
    if out.len() > max {
        let skip = out.len() - max;
        out.drain(0..skip);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_log(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "rsp-panel-{name}-{}-{}.log",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::remove_file(&path);
        path
    }

    #[test]
    fn tailer_reads_incrementally() {
        let path = temp_log("tailer");
        std::fs::write(&path, "one\ntwo\n").unwrap();
        let mut t = LogTailer::new(10);
        t.refresh(&path).unwrap();
        assert_eq!(t.lines(), ["one", "two"]);

        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .unwrap();
        writeln!(f, "three").unwrap();
        drop(f);
        t.refresh(&path).unwrap();
        assert_eq!(t.lines(), ["one", "two", "three"]);

        t.refresh(&path).unwrap();
        assert_eq!(t.lines(), ["one", "two", "three"]);

        std::fs::write(&path, "new\n").unwrap();
        t.refresh(&path).unwrap();
        assert_eq!(t.lines(), ["new"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn tailer_keeps_line_limit() {
        let path = temp_log("limit");
        std::fs::write(&path, "a\nb\nc\n").unwrap();
        let mut t = LogTailer::new(2);
        t.refresh(&path).unwrap();
        assert_eq!(t.lines(), ["b", "c"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn head_reads_only_requested_lines() {
        let path = temp_log("head");
        std::fs::write(&path, "1\n2\n3\n").unwrap();
        assert_eq!(read_head_lines(&path, 2).as_deref(), Some("1\n2\n…"));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn diag_filter_picks_known_markers() {
        let lines = vec![
            "plain".to_string(),
            "Firmware diag: variant=2".to_string(),
            "Error: timeout".to_string(),
        ];
        let out = interesting_diag_lines(&lines, 10);
        assert_eq!(out.len(), 2);
    }
}
