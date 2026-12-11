use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use lime_core::Learning;
use rusqlite::{Connection, params};

use crate::Error;

/// A keystroke must never wait long for another process holding the write lock.
const BUSY_TIMEOUT: Duration = Duration::from_millis(50);
/// How often a lookup may look at the file; a choice made in another app shows up within this.
pub(crate) const REFRESH_INTERVAL: Duration = Duration::from_millis(200);
const APP_DIR: &str = "LIMEE";
const DB_FILE: &str = "learning.db";

const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS learned(
    reading TEXT PRIMARY KEY,
    surface TEXT NOT NULL,
    updated_at INTEGER
)";
const UPSERT: &str = "INSERT INTO learned(reading, surface, updated_at) VALUES(?1, ?2, ?3)
    ON CONFLICT(reading) DO UPDATE SET surface = excluded.surface, updated_at = excluded.updated_at";
const DELETE: &str = "DELETE FROM learned WHERE reading = ?1 AND surface = ?2";

/// `%APPDATA%\LIME\learning.db`, creating the directory.
pub fn default_path() -> Result<PathBuf, Error> {
    let dir = std::env::var_os("APPDATA")
        .map(|appdata| PathBuf::from(appdata).join(APP_DIR))
        .ok_or(Error::NoAppData)?;
    fs::create_dir_all(&dir)?;
    Ok(dir.join(DB_FILE))
}

pub struct SqliteLearning {
    inner: Mutex<Inner>,
}

/// A change the database refused (locked by another process); kept so this process
/// still honours it and retries the write later.
enum Change {
    Set(String),
    Forget(String),
}

struct Inner {
    conn: Connection,
    map: HashMap<String, String>,
    unsynced: HashMap<String, Change>,
    data_version: Option<i64>,
    checked_at: Instant,
    refresh_interval: Duration,
}

impl SqliteLearning {
    pub fn open(path: impl AsRef<Path>) -> Result<SqliteLearning, Error> {
        Self::open_with(path.as_ref(), REFRESH_INTERVAL)
    }

    pub(crate) fn open_with(
        path: &Path,
        refresh_interval: Duration,
    ) -> Result<SqliteLearning, Error> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(BUSY_TIMEOUT)?;
        conn.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.execute(SCHEMA, [])?;
        let mut inner = Inner {
            conn,
            map: HashMap::new(),
            unsynced: HashMap::new(),
            data_version: None,
            checked_at: Instant::now(),
            refresh_interval,
        };
        inner.reload()?;
        Ok(SqliteLearning {
            inner: Mutex::new(inner),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Learning for SqliteLearning {
    fn lookup(&self, reading: &str) -> Option<String> {
        let mut inner = self.lock();
        inner.refresh_if_due();
        inner.map.get(reading).cloned()
    }

    fn record(&self, reading: &str, surface: &str) {
        let mut inner = self.lock();
        inner.map.insert(reading.to_string(), surface.to_string());
        let change = Change::Set(surface.to_string());
        inner.write_or_keep(reading, change);
    }

    fn forget(&self, reading: &str, surface: &str) {
        let mut inner = self.lock();
        if inner.map.get(reading).is_some_and(|s| s == surface) {
            inner.map.remove(reading);
        }
        let change = Change::Forget(surface.to_string());
        inner.write_or_keep(reading, change);
    }
}

impl Inner {
    fn data_version(&self) -> Option<i64> {
        self.conn
            .query_row("PRAGMA data_version", [], |row| row.get(0))
            .ok()
    }

    fn refresh_if_due(&mut self) {
        if self.checked_at.elapsed() < self.refresh_interval {
            return;
        }
        self.checked_at = Instant::now();
        self.retry_unsynced();
        // Only other connections move `data_version`, so our own writes never trigger a reload.
        let version = self.data_version();
        if version.is_some() && version != self.data_version {
            // A failed reload keeps the old map; the next due check tries again.
            let _ = self.reload();
        }
    }

    /// Read the version before the rows: a write landing in between is caught next time.
    fn reload(&mut self) -> Result<(), Error> {
        let version = self.data_version();
        let mut statement = self.conn.prepare("SELECT reading, surface FROM learned")?;
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut map = rows.collect::<Result<HashMap<String, String>, _>>()?;
        drop(statement);
        for (reading, change) in &self.unsynced {
            apply_to_map(&mut map, reading, change);
        }
        self.map = map;
        self.data_version = version;
        Ok(())
    }

    fn write(&self, reading: &str, change: &Change) -> rusqlite::Result<()> {
        match change {
            Change::Set(surface) => self
                .conn
                .execute(UPSERT, params![reading, surface, unix_seconds()]),
            Change::Forget(surface) => self.conn.execute(DELETE, params![reading, surface]),
        }
        .map(|_| ())
    }

    fn write_or_keep(&mut self, reading: &str, change: Change) {
        match self.write(reading, &change) {
            Ok(()) => {
                self.unsynced.remove(reading);
            }
            Err(_) => {
                self.unsynced.insert(reading.to_string(), change);
            }
        }
    }

    fn retry_unsynced(&mut self) {
        let pending = std::mem::take(&mut self.unsynced);
        for (reading, change) in pending {
            self.write_or_keep(&reading, change);
        }
    }
}

fn apply_to_map(map: &mut HashMap<String, String>, reading: &str, change: &Change) {
    match change {
        Change::Set(surface) => {
            map.insert(reading.to_string(), surface.clone());
        }
        Change::Forget(surface) => {
            if map.get(reading).is_some_and(|s| s == surface) {
                map.remove(reading);
            }
        }
    }
}

fn unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
}
