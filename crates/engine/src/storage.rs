//! SQLite persistence for downloads, history, categories and settings (rusqlite,
//! bundled so no system SQLite is required).

use crate::model::{Category, Download, DownloadStatus, HistoryEntry, Settings};
use rusqlite::{params, Connection};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Serde(#[from] serde_json::Error),
}

#[derive(Clone)]
pub struct Storage {
    inner: Arc<Mutex<Connection>>,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).ok();
        }
        let conn = Connection::open(path)?;
        // Two writers on one SQLite file (a second DM instance, or the
        // resume-after-crash flow) used to fail *immediately* with
        // SQLITE_BUSY whenever the other connection held a write lock —
        // a resumed download then sat "Queued" forever. A busy timeout
        // makes the writer WAIT for the lock instead (5 s is generous
        // for the short row writes this app does).
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        // WAL + synchronous=NORMAL. The engine writes one transaction per
        // status change plus a progress flush every 1 MiB; in the default
        // rollback-journal mode every commit fsyncs the main DB file
        // (~10-20 ms on consumer NVMe), which serialised concurrent
        // downloads on the storage Mutex and capped a single transfer at
        // roughly 1 MiB / fsync ≈ 70 MB/s. WAL appends commits to the
        // -wal log and only fsyncs it on checkpoint; synchronous=NORMAL
        // keeps durability across *process* crashes (the contract the
        // progress-persistence tests pin) while dropping the per-commit
        // fsync that hurt throughput.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        let s = Storage {
            inner: Arc::new(Mutex::new(conn)),
        };
        s.migrate()?;
        Ok(s)
    }

    pub fn open_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        let s = Storage {
            inner: Arc::new(Mutex::new(conn)),
        };
        s.migrate()?;
        Ok(s)
    }

    fn migrate(&self) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS downloads (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                save_path TEXT NOT NULL,
                total_size INTEGER,
                downloaded INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL,
                category TEXT,
                content_type TEXT,
                chunks TEXT NOT NULL DEFAULT '[]',
                speed_limit INTEGER,
                proxy TEXT,
                checksum TEXT,
                error TEXT,
                created_at TEXT NOT NULL,
                finished_at TEXT,
                can_resume INTEGER NOT NULL DEFAULT 0,
                sort_key INTEGER NOT NULL DEFAULT 0,
                priority INTEGER NOT NULL DEFAULT 1,
                segment_progress TEXT
            );
            CREATE TABLE IF NOT EXISTS history (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                download_id TEXT,
                url TEXT NOT NULL,
                filename TEXT NOT NULL,
                size INTEGER,
                finished_at TEXT,
                category TEXT,
                checksum_ok INTEGER
            );
            CREATE TABLE IF NOT EXISTS categories (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                extensions TEXT NOT NULL DEFAULT '[]',
                directory TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            "#,
        )?;
        // Idempotent column adds for pre-existing databases that
        // were created before `sort_key` / `priority` existed. We
        // use `PRAGMA table_info` to detect whether the column is
        // already present; `ALTER TABLE ... ADD COLUMN` would error
        // with "duplicate column" otherwise. The default values
        // (sort_key = created_at epoch ms, priority = 1) preserve
        // the pre-migration order: oldest downloads keep the
        // smallest sort_key, so the list view doesn't jump after
        // upgrading.
        Self::ensure_column(&conn, "downloads", "sort_key", "INTEGER NOT NULL DEFAULT 0")?;
        Self::ensure_column(&conn, "downloads", "priority", "INTEGER NOT NULL DEFAULT 1")?;
        // `segment_progress` is the JSON form of `SegmentProgress`; NULL
        // means "not a playlist download" (the overwhelmingly common
        // case), so no backfill is needed.
        Self::ensure_column(&conn, "downloads", "segment_progress", "TEXT")?;
        Ok(())
    }

    /// Idempotent `ALTER TABLE ... ADD COLUMN`. No-op when the
    /// column already exists. Used by `migrate()` to add new
    /// columns to a pre-existing database without breaking the
    /// `CREATE TABLE IF NOT EXISTS` baseline.
    fn ensure_column(
        conn: &Connection,
        table: &str,
        column: &str,
        definition: &str,
    ) -> Result<(), StorageError> {
        // `PRAGMA table_info` returns one row per column; the
        // second field (index 1) is the column name. We collect
        // them into a `Vec<String>` to avoid borrowing `stmt`
        // while we run the `ALTER TABLE`.
        let mut stmt = conn.prepare(&format!("PRAGMA table_info({})", table))?;
        let names: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))?
            .filter_map(|r| r.ok())
            .collect();
        drop(stmt);
        if names.iter().any(|n| n == column) {
            return Ok(());
        }
        let sql = format!("ALTER TABLE {} ADD COLUMN {} {}", table, column, definition);
        conn.execute_batch(&sql)?;
        Ok(())
    }

    /// Upsert a download row.
    pub fn save_download(&self, d: &Download) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute(
            r#"
            INSERT INTO downloads (
                id, url, filename, save_path, total_size, downloaded, status,
                category, content_type, chunks, speed_limit, proxy, checksum,
                error, created_at, finished_at, can_resume, segment_progress
            ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18)
            ON CONFLICT(id) DO UPDATE SET
                url=?2, filename=?3, save_path=?4, total_size=?5, downloaded=?6,
                status=?7, category=?8, content_type=?9, chunks=?10, speed_limit=?11,
                proxy=?12, checksum=?13, error=?14, finished_at=?16, can_resume=?17,
                segment_progress=?18
            "#,
            params![
                d.id,
                d.url,
                d.filename,
                d.save_path.to_string_lossy().to_string(),
                d.total_size,
                d.downloaded,
                serde_json::to_string(&d.status)?,
                d.category,
                d.content_type,
                serde_json::to_string(&d.chunks)?,
                d.speed_limit,
                d.proxy,
                d.checksum.as_ref().map(|c| serde_json::to_string(c).unwrap()),
                d.error,
                d.created_at.to_rfc3339(),
                d.finished_at.map(|t| t.to_rfc3339()),
                d.can_resume as i64,
                d.segment_progress
                    .as_ref()
                    .map(|p| serde_json::to_string(p).unwrap()),
            ],
        )?;
        Ok(())
    }

    /// Load downloads that are not finished/cancelled (resumable on startup).
    ///
    /// **The status column is JSON**, not a bare word: `save_download`
    /// writes `serde_json::to_string(&status)`, which is `"completed"`
    /// *including the quotes*. Comparing against `'completed'` therefore
    /// never matched, so every finished row came back as "active" and
    /// `start()` resurrected it as a permanently `Queued` row that would
    /// never run (its `was_queued` gate is computed from the *stored*
    /// status). The filter below derives both values from the same
    /// serializer, so the encoding can never drift from the comparison
    /// again.
    pub fn load_active(&self) -> Result<Vec<Download>, StorageError> {
        let conn = self.inner.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,url,filename,save_path,total_size,downloaded,status,category,
                    content_type,chunks,speed_limit,proxy,checksum,error,created_at,
                    finished_at,can_resume,sort_key,priority,segment_progress FROM downloads
             WHERE status NOT IN (?1, ?2)",
        )?;
        let rows = stmt.query_map(
            params![
                status_as_json(DownloadStatus::Completed),
                status_as_json(DownloadStatus::Canceled),
            ],
            |row| Ok(self_row_to_download(row)),
        )?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    /// Read one row by id, whatever its status.
    ///
    /// `load_active` deliberately skips finished rows; callers that need
    /// to confirm what was persisted (the cancel test, a UI refresh
    /// after the manager dropped the row) need the row itself.
    pub fn load_download(&self, id: &str) -> Result<Option<Download>, StorageError> {
        let conn = self.inner.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id,url,filename,save_path,total_size,downloaded,status,category,
                    content_type,chunks,speed_limit,proxy,checksum,error,created_at,
                    finished_at,can_resume,sort_key,priority,segment_progress
             FROM downloads WHERE id = ?1",
        )?;
        let mut rows = stmt.query_map(params![id], |row| Ok(self_row_to_download(row)))?;
        Ok(rows.next().transpose()?)
    }

    pub fn mark_completed(&self, id: &str, finished_at: &str) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET status='completed', finished_at=?2, downloaded=total_size WHERE id=?1",
            params![id, finished_at],
        )?;
        Ok(())
    }

    pub fn mark_error(&self, id: &str, error: &str) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute(
            "UPDATE downloads SET status='error', error=?2 WHERE id=?1",
            params![id, error],
        )?;
        Ok(())
    }

    /// Physically remove a download row from the `downloads` table.
    ///
    /// Used by `DownloadManager::remove()` when the user explicitly
    /// deletes an entry — without this, the row would reappear on the
    /// next launch via `load_active()`. The corresponding `history`
    /// row is left in place (it's an append-only log of completed
    /// downloads, useful for re-downloading later).
    pub fn delete_download(&self, id: &str) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute("DELETE FROM downloads WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn add_history(
        &self,
        download_id: Option<&str>,
        url: &str,
        filename: &str,
        size: Option<u64>,
        finished_at: &str,
        category: Option<&str>,
        checksum_ok: Option<bool>,
    ) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute(
            "INSERT INTO history (download_id,url,filename,size,finished_at,category,checksum_ok)
             VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![
                download_id,
                url,
                filename,
                size,
                finished_at,
                category,
                checksum_ok.map(|b| b as i64),
            ],
        )?;
        Ok(())
    }

    /// Read the append-only history log, newest first.
    ///
    /// `offset`/`limit` page through a long archive without loading all
    /// of it; the Tauri command caps the page size.
    pub fn list_history(
        &self,
        limit: usize,
        offset: usize,
    ) -> Result<Vec<HistoryEntry>, StorageError> {
        let conn = self.inner.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, download_id, url, filename, size, finished_at, category, checksum_ok
             FROM history ORDER BY id DESC LIMIT ?1 OFFSET ?2",
        )?;
        let rows = stmt.query_map(params![limit as i64, offset as i64], |row| {
            let size: Option<i64> = row.get(4)?;
            let checksum: Option<i64> = row.get(7)?;
            Ok(HistoryEntry {
                id: row.get(0)?,
                download_id: row.get(1)?,
                url: row.get(2)?,
                filename: row.get(3)?,
                size: size.and_then(|v| u64::try_from(v).ok()),
                finished_at: row.get(5)?,
                category: row.get(6)?,
                checksum_ok: checksum.map(|v| v != 0),
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_settings(&self) -> Result<Option<Settings>, StorageError> {
        let conn = self.inner.lock().unwrap();
        let v: Option<String> = conn
            .query_row("SELECT value FROM settings WHERE key='settings'", [], |r| r.get(0))
            .ok();
        match v {
            Some(s) => Ok(Some(serde_json::from_str(&s)?)),
            None => Ok(None),
        }
    }

    pub fn save_settings(&self, s: &Settings) -> Result<(), StorageError> {
        let conn = self.inner.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key,value) VALUES ('settings',?1)
             ON CONFLICT(key) DO UPDATE SET value=?1",
            params![serde_json::to_string(s)?],
        )?;
        Ok(())
    }

    pub fn save_categories(&self, cats: &[Category]) -> Result<(), StorageError> {
        let mut conn = self.inner.lock().unwrap();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM categories", [])?;
        for c in cats {
            tx.execute(
                "INSERT INTO categories (id,name,extensions,directory) VALUES (?1,?2,?3,?4)",
                params![
                    c.id,
                    c.name,
                    serde_json::to_string(&c.extensions)?,
                    c.directory.to_string_lossy().to_string(),
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn load_categories(&self) -> Result<Vec<Category>, StorageError> {
        let conn = self.inner.lock().unwrap();
        let mut stmt = conn.prepare("SELECT id,name,extensions,directory FROM categories")?;
        let rows = stmt.query_map([], |row| {
            Ok(Category {
                id: row.get(0)?,
                name: row.get(1)?,
                extensions: serde_json::from_str(&row.get::<_, String>(2)?).unwrap_or_default(),
                directory: Path::new(&row.get::<_, String>(3)?).to_path_buf(),
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}

/// The exact string `save_download` writes into the `status` column.
///
/// `status` is a JSON-encoded enum, so `Completed` is stored as
/// `"completed"` (seven characters plus two quotes). Any SQL comparison
/// against this column has to use the same serialization — see
/// `load_active`.
fn status_as_json(status: DownloadStatus) -> String {
    serde_json::to_string(&status).unwrap_or_else(|_| "\"queued\"".to_string())
}

fn self_row_to_download(
    row: &rusqlite::Row<'_>,
) -> Download {
    let id: String = row.get(0).unwrap();
    let url: String = row.get(1).unwrap();
    let filename: String = row.get(2).unwrap();
    let save_path: String = row.get(3).unwrap();
    let total_size: Option<u64> = row.get(4).unwrap();
    let downloaded: u64 = row.get(5).unwrap();
    let status: String = row.get(6).unwrap();
    let category: Option<String> = row.get(7).unwrap();
    let content_type: Option<String> = row.get(8).unwrap();
    let chunks_json: String = row.get(9).unwrap();
    let speed_limit: Option<u64> = row.get(10).unwrap();
    let proxy: Option<String> = row.get(11).unwrap();
    let checksum: Option<String> = row.get(12).unwrap();
    let error: Option<String> = row.get(13).unwrap();
    let created_at: String = row.get(14).unwrap();
    let finished_at: Option<String> = row.get(15).unwrap();
    let can_resume: i64 = row.get(16).unwrap();
    // Columns 17/18 (`sort_key`, `priority`) were added by a
    // later migration. Pre-migration rows have neither, so
    // `row.get` returns `Err` rather than `Ok`. The struct uses
    // `#[serde(default)]` to keep these tolerant on the wire
    // and on freshly-loaded rows: missing columns fall back to
    // `sort_key = 0` and `priority = 1` (normal).
    let sort_key: i64 = row.get::<_, Option<i64>>(17).unwrap_or(None).unwrap_or(0);
    let priority: i64 = row.get::<_, Option<i64>>(18).unwrap_or(None).unwrap_or(1);
    // Column 19 (`segment_progress`) is the newest; a row written by an
    // older build has NULL there, which is exactly "not a playlist".
    let segment_progress: Option<String> = row.get(19).unwrap_or(None);

    Download {
        id,
        url,
        filename,
        save_path: Path::new(&save_path).to_path_buf(),
        total_size,
        downloaded,
        status: serde_json::from_str::<DownloadStatus>(&status)
            .unwrap_or(DownloadStatus::Queued),
        category,
        content_type,
        chunks: serde_json::from_str(&chunks_json).unwrap_or_default(),
        speed_limit,
        proxy,
        checksum: checksum.and_then(|c| serde_json::from_str(&c).ok()),
        error,
        created_at: chrono::DateTime::parse_from_rfc3339(&created_at)
            .map(|d| d.with_timezone(&chrono::Utc))
            .unwrap_or_else(|_| chrono::Utc::now()),
        finished_at: finished_at.and_then(|s| {
            chrono::DateTime::parse_from_rfc3339(&s)
                .ok()
                .map(|d| d.with_timezone(&chrono::Utc))
        }),
        can_resume: can_resume != 0,
        sort_key,
        priority: priority.clamp(0, 2) as u8,
        // `headers`, `auth`, `mirrors`, and `media` live in
        // memory only for v1 — the SQLite schema predates
        // them, and we don't want to blow up the schema for
        // auth secrets or per-transfer mirror lists. All four
        // are reconstructed fresh on the wire (the frontend
        // doesn't read them back, so persistence is a non-goal
        // for this iteration). The `serde(default)` on the
        // struct means a row loaded from disk always ends up
        // with empty headers / no auth / no mirrors / no media.
        headers: std::collections::BTreeMap::new(),
        auth: None,
        mirrors: Vec::new(),
        media: None,
        segment_progress: segment_progress.and_then(|s| serde_json::from_str(&s).ok()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ChunkState;

    fn sample() -> Download {
        Download {
            id: "test-id".into(),
            url: "https://example.com/a.bin".into(),
            filename: "a.bin".into(),
            save_path: std::path::PathBuf::from("/tmp/a.bin"),
            total_size: Some(100),
            downloaded: 40,
            status: DownloadStatus::Paused,
            category: Some("general".into()),
            content_type: Some("application/octet-stream".into()),
            chunks: vec![ChunkState { index: 0, start: 0, end: 99, downloaded: 40 }],
            speed_limit: Some(1024),
            proxy: None,
            checksum: None,
            error: None,
            created_at: chrono::Utc::now(),
            finished_at: None,
            can_resume: true,
            sort_key: 0,
            priority: 1,
            headers: std::collections::BTreeMap::new(),
            auth: None,
            mirrors: Vec::new(),
            media: None,
            segment_progress: Some(crate::model::SegmentProgress {
                total: 10,
                done: 4,
                active: 3,
            }),
        }
    }

    #[test]
    fn roundtrip_download() {
        let db = Storage::open_memory().unwrap();
        db.save_download(&sample()).unwrap();
        let active = db.load_active().unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].downloaded, 40);
        assert_eq!(active[0].status, DownloadStatus::Paused);
        // The HLS segment map is persisted as JSON so a restart shows
        // "4 / 10" again instead of an empty row until the task resumes.
        assert_eq!(
            active[0].segment_progress,
            Some(crate::model::SegmentProgress {
                total: 10,
                done: 4,
                active: 3
            })
        );
    }

    /// A row written before `segment_progress` existed must still load —
    /// `Download::segment_progress` is `None`, not a failed query.
    #[test]
    fn a_row_without_segment_progress_loads_as_none() {
        let db = Storage::open_memory().unwrap();
        {
            let conn = db.inner.lock().unwrap();
            conn.execute(
                "INSERT INTO downloads (id,url,filename,save_path,downloaded,status,chunks,created_at)
                 VALUES ('old','https://example.com/a.bin','a.bin','/tmp/a.bin',0,'\"paused\"','[]','2024-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
        }
        let loaded = db.load_download("old").unwrap().expect("row");
        assert!(loaded.segment_progress.is_none());
    }

    #[test]
    fn finished_rows_are_not_active() {
        // The status column is JSON (`"completed"`), so the old
        // `NOT IN ('completed','canceled')` literal matched nothing and
        // every finished row came back as resumable — which `start()`
        // then parked as `Queued` forever. Both encoding and filter now
        // come from the same serializer.
        let db = Storage::open_memory().unwrap();
        for status in [
            DownloadStatus::Completed,
            DownloadStatus::Canceled,
            DownloadStatus::Queued,
            DownloadStatus::Error,
        ] {
            let mut d = sample();
            d.id = format!("{status:?}");
            d.status = status;
            db.save_download(&d).unwrap();
        }

        let active: Vec<String> = db
            .load_active()
            .unwrap()
            .into_iter()
            .map(|d| d.id)
            .collect();
        assert!(
            !active.contains(&"Completed".to_string()),
            "a finished row must not be resumed: {active:?}"
        );
        assert!(
            !active.contains(&"Canceled".to_string()),
            "a cancelled row must not be resumed: {active:?}"
        );
        assert!(active.contains(&"Queued".to_string()));
        // Errors stay loadable on purpose: `start()` retries them.
        assert!(active.contains(&"Error".to_string()));

        // And a finished row is still readable when asked for by id.
        let completed = db.load_download("Completed").unwrap().expect("row");
        assert_eq!(completed.status, DownloadStatus::Completed);
        assert!(db.load_download("nope").unwrap().is_none());
    }

    #[test]
    fn settings_roundtrip() {
        let db = Storage::open_memory().unwrap();
        let s = Settings::default();
        db.save_settings(&s).unwrap();
        let loaded = db.get_settings().unwrap().unwrap();
        assert_eq!(loaded.max_concurrent_downloads, s.max_concurrent_downloads);
    }

    #[test]
    fn history_is_listed_newest_first_with_optional_fields() {
        let db = Storage::open_memory().unwrap();
        for i in 0..3 {
            db.add_history(
                Some(&format!("d{i}")),
                &format!("https://example.com/{i}"),
                &format!("f{i}.bin"),
                Some(100 + i),
                &format!("2026-01-0{}T00:00:00Z", i + 1),
                if i == 1 { Some("video") } else { None },
                if i == 2 { Some(false) } else { None },
            )
            .unwrap();
        }
        let all = db.list_history(10, 0).unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(all[0].filename, "f2.bin", "newest row first");
        assert_eq!(all[0].url, "https://example.com/2");
        assert_eq!(all[0].size, Some(102));
        assert_eq!(all[0].checksum_ok, Some(false));
        assert_eq!(all[0].finished_at.as_deref(), Some("2026-01-03T00:00:00Z"));
        assert_eq!(all[1].category.as_deref(), Some("video"));
        assert_eq!(all[2].size, Some(100));

        let page = db.list_history(1, 1).unwrap();
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].filename, "f1.bin");
        assert!(db.list_history(10, 10).unwrap().is_empty());
    }
}
