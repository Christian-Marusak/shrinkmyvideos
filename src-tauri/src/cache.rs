//! SQLite: analysis cache (the second run is instant) and a log entry for every processed video.

use crate::probe::VideoInfo;
use rusqlite::{params, Connection, OptionalExtension};
use std::path::Path;
use std::sync::Mutex;

pub struct Cache {
    conn: Mutex<Connection>,
}

#[derive(Clone, Debug)]
pub struct LogRow {
    pub status: String,
    pub source: String,
    pub output: String,
    pub in_bytes: u64,
    pub out_bytes: u64,
    pub deleted: bool,
    pub note: String,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS probe_cache (
    path        TEXT    NOT NULL,
    size        INTEGER NOT NULL,
    mtime_ms    INTEGER NOT NULL,
    codec       TEXT    NOT NULL,
    pix_fmt     TEXT    NOT NULL,
    audio_codec TEXT    NOT NULL,
    duration    REAL    NOT NULL,
    width       INTEGER NOT NULL,
    height      INTEGER NOT NULL,
    PRIMARY KEY (path, size, mtime_ms)
);
CREATE TABLE IF NOT EXISTS job_log (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    run_id      TEXT    NOT NULL,
    finished_at TEXT    NOT NULL DEFAULT (datetime('now')),
    status      TEXT    NOT NULL,
    source      TEXT    NOT NULL,
    output      TEXT    NOT NULL,
    in_bytes    INTEGER NOT NULL,
    out_bytes   INTEGER NOT NULL,
    deleted     INTEGER NOT NULL,
    note        TEXT    NOT NULL
);
CREATE INDEX IF NOT EXISTS job_log_run ON job_log (run_id);
";

impl Cache {
    pub fn open(path: &Path) -> rusqlite::Result<Cache> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        Ok(Cache { conn: Mutex::new(conn) })
    }

    pub fn in_memory() -> rusqlite::Result<Cache> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Cache { conn: Mutex::new(conn) })
    }

    pub fn get(&self, path: &str, size: u64, mtime_ms: i64) -> Option<VideoInfo> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT codec, pix_fmt, audio_codec, duration, width, height
             FROM probe_cache WHERE path = ?1 AND size = ?2 AND mtime_ms = ?3",
            params![path, size as i64, mtime_ms],
            |r| {
                Ok(VideoInfo {
                    codec: r.get(0)?,
                    pix_fmt: r.get(1)?,
                    audio_codec: r.get(2)?,
                    duration: r.get(3)?,
                    width: r.get::<_, i64>(4)? as u32,
                    height: r.get::<_, i64>(5)? as u32,
                })
            },
        )
        .optional()
        .ok()
        .flatten()
    }

    pub fn put_many(&self, rows: &[(String, u64, i64, VideoInfo)]) {
        if rows.is_empty() {
            return;
        }
        let mut conn = self.conn.lock().unwrap();
        let Ok(tx) = conn.transaction() else { return };
        for (path, size, mtime_ms, info) in rows {
            let _ = tx.execute(
                "INSERT OR REPLACE INTO probe_cache
                 (path, size, mtime_ms, codec, pix_fmt, audio_codec, duration, width, height)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![path, *size as i64, mtime_ms, info.codec, info.pix_fmt, info.audio_codec,
                        info.duration, info.width as i64, info.height as i64],
            );
        }
        let _ = tx.commit();
    }

    pub fn log(&self, run_id: &str, row: &LogRow) {
        let conn = self.conn.lock().unwrap();
        let _ = conn.execute(
            "INSERT INTO job_log (run_id, status, source, output, in_bytes, out_bytes, deleted, note)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![run_id, row.status, row.source, row.output, row.in_bytes as i64,
                    row.out_bytes as i64, row.deleted as i64, row.note],
        );
    }

    pub fn log_rows(&self, run_id: &str) -> Vec<LogRow> {
        let conn = self.conn.lock().unwrap();
        let Ok(mut stmt) = conn.prepare(
            "SELECT status, source, output, in_bytes, out_bytes, deleted, note
             FROM job_log WHERE run_id = ?1 ORDER BY id",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![run_id], |r| {
            Ok(LogRow {
                status: r.get(0)?,
                source: r.get(1)?,
                output: r.get(2)?,
                in_bytes: r.get::<_, i64>(3)? as u64,
                out_bytes: r.get::<_, i64>(4)? as u64,
                deleted: r.get::<_, i64>(5)? != 0,
                note: r.get(6)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }
}

fn csv_field(text: &str) -> String {
    if text.contains(';') || text.contains('"') || text.contains('\n') {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// The log as CSV (semicolon-separated, UTF-8 with BOM – Excel opens it). `header` is the translated header row.
pub fn log_to_csv(rows: &[LogRow], header: &str) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(header);
    out.push_str("\r\n");
    for r in rows {
        let saved = if r.in_bytes > 0 && r.out_bytes > 0 {
            format!("{:.1}", 100.0 - 100.0 * r.out_bytes as f64 / r.in_bytes as f64)
        } else {
            String::new()
        };
        let line = [
            csv_field(&r.status),
            csv_field(&r.source),
            csv_field(&r.output),
            (r.in_bytes / 1_048_576).to_string(),
            (r.out_bytes / 1_048_576).to_string(),
            saved,
            if r.deleted { "1".to_string() } else { "0".to_string() },
            csv_field(&r.note),
        ]
        .join(";");
        out.push_str(&line);
        out.push_str("\r\n");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_includes_size_and_time() {
        let cache = Cache::in_memory().unwrap();
        let info = VideoInfo { codec: "h264".into(), pix_fmt: "yuv420p".into(), audio_codec: "aac".into(), duration: 3.5, width: 1920, height: 1080 };
        cache.put_many(&[("C:\\a.mp4".into(), 13_000_000_000, 42, info.clone())]);
        assert_eq!(cache.get("C:\\a.mp4", 13_000_000_000, 42), Some(info));
        assert_eq!(cache.get("C:\\a.mp4", 13_000_000_001, 42), None);
        assert_eq!(cache.get("C:\\a.mp4", 13_000_000_000, 43), None);
    }

    #[test]
    fn csv_escapes_separators() {
        let rows = [LogRow { status: "ok".into(), source: "C:\\a;b.mp4".into(), output: "C:\\a;b.mp4".into(), in_bytes: 200 * 1_048_576, out_bytes: 50 * 1_048_576, deleted: true, note: String::new() }];
        let csv = log_to_csv(&rows, "h");
        assert!(csv.contains("ok;\"C:\\a;b.mp4\";\"C:\\a;b.mp4\";200;50;75.0;1;"));
    }
}
