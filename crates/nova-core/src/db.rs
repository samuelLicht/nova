//! Base de datos local (SQLite).
//!
//! Las migraciones se aplican en orden y quedan registradas en
//! `schema_migrations`, así la base se actualiza sola entre versiones.

use std::path::Path;
use std::sync::Mutex;

use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use crate::error::Result;

pub const DB_FILE: &str = "nova.db";

/// Migraciones en orden. Nunca se edita una ya publicada: se agrega otra.
const MIGRATIONS: &[(i64, &str)] = &[
    (
        1,
        "CREATE TABLE action_log (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            created_at TEXT NOT NULL,
            source TEXT NOT NULL,
            action TEXT NOT NULL,
            params TEXT NOT NULL DEFAULT '{}',
            status TEXT NOT NULL CHECK (status IN ('ok', 'error', 'cancelada', 'pendiente')),
            detail TEXT
        );
        CREATE INDEX idx_action_log_created ON action_log(created_at DESC);",
    ),
    (
        2,
        "CREATE TABLE conversations (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE messages (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            conversation_id INTEGER NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
            role TEXT NOT NULL CHECK (role IN ('user', 'assistant', 'tool')),
            content TEXT NOT NULL,
            tool_calls TEXT,
            tool_name TEXT,
            created_at TEXT NOT NULL
        );
        CREATE INDEX idx_messages_conversation ON messages(conversation_id, id);
        CREATE INDEX idx_conversations_updated ON conversations(updated_at DESC);",
    ),
    (
        3,
        "CREATE TABLE events (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            start_at TEXT NOT NULL,
            end_at TEXT NOT NULL,
            rrule TEXT,
            remind_min INTEGER,
            priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('baja', 'normal', 'alta')),
            google_id TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX idx_events_start ON events(start_at);
        CREATE TABLE reminders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            text TEXT NOT NULL,
            anchor_at TEXT NOT NULL,
            next_at TEXT,
            rrule TEXT,
            priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('baja', 'normal', 'alta')),
            google_id TEXT,
            last_fired_at TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE INDEX idx_reminders_next ON reminders(next_at);
        CREATE TABLE tasks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            title TEXT NOT NULL,
            priority TEXT NOT NULL DEFAULT 'normal' CHECK (priority IN ('baja', 'normal', 'alta')),
            due_on TEXT,
            done_at TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE alerts_fired (
            kind TEXT NOT NULL,
            item_id INTEGER NOT NULL,
            occurrence TEXT NOT NULL,
            fired_at TEXT NOT NULL,
            PRIMARY KEY (kind, item_id, occurrence)
        );
        CREATE TABLE sync_queue (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL CHECK (kind IN ('event', 'reminder')),
            item_id INTEGER NOT NULL,
            op TEXT NOT NULL CHECK (op IN ('upsert', 'delete')),
            google_id TEXT,
            attempts INTEGER NOT NULL DEFAULT 0,
            last_error TEXT,
            created_at TEXT NOT NULL
        );
        CREATE TABLE kv (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );",
    ),
    (
        4,
        "CREATE TABLE memories (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            text TEXT NOT NULL,
            kind TEXT NOT NULL DEFAULT 'otro',
            embedding BLOB,
            embed_model TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE routines (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL UNIQUE COLLATE NOCASE,
            phrase TEXT NOT NULL DEFAULT '',
            steps TEXT NOT NULL DEFAULT '[]',
            at_time TEXT,
            days TEXT NOT NULL DEFAULT '',
            enabled INTEGER NOT NULL DEFAULT 1,
            last_run TEXT,
            created_at TEXT NOT NULL,
            updated_at TEXT NOT NULL
        );
        CREATE TABLE rules (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            kind TEXT NOT NULL,
            params TEXT NOT NULL DEFAULT '{}',
            enabled INTEGER NOT NULL DEFAULT 1,
            created_at TEXT NOT NULL
        );
        CREATE TABLE interventions (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            at TEXT NOT NULL,
            rule TEXT NOT NULL,
            key TEXT NOT NULL,
            message TEXT NOT NULL,
            status TEXT NOT NULL CHECK (status IN ('dicha', 'notificada', 'omitida')),
            reason TEXT
        );
        CREATE INDEX idx_interventions_key ON interventions(rule, key);
        CREATE INDEX idx_interventions_at ON interventions(at DESC);
        INSERT INTO rules (kind, params, enabled, created_at) VALUES
            ('antes_evento', '{\"minutos\":30}', 1, datetime('now')),
            ('descanso', '{\"minutos\":90}', 1, datetime('now')),
            ('pendientes', '{\"hora\":\"18:00\"}', 1, datetime('now')),
            ('retomar', '{\"dias\":3}', 1, datetime('now')),
            ('choques', '{\"hora\":\"20:00\"}', 1, datetime('now'));",
    ),
    (
        5,
        "CREATE TABLE indexed_files (
            path TEXT PRIMARY KEY,
            modified INTEGER NOT NULL,
            size INTEGER NOT NULL,
            indexed_at TEXT NOT NULL,
            error TEXT
        );
        CREATE TABLE file_chunks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            path TEXT NOT NULL REFERENCES indexed_files(path) ON DELETE CASCADE,
            chunk INTEGER NOT NULL,
            text TEXT NOT NULL,
            embedding BLOB,
            embed_model TEXT
        );
        CREATE INDEX idx_file_chunks_path ON file_chunks(path);",
    ),
];

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ActionEntry {
    pub id: i64,
    pub created_at: String,
    pub source: String,
    pub action: String,
    pub params: serde_json::Value,
    pub status: String,
    pub detail: Option<String>,
}

pub struct Database {
    pub(crate) conn: Mutex<Connection>,
}

impl Database {
    pub fn open(dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let conn = Connection::open(dir.join(DB_FILE))?;
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        conn.pragma_update(None, "busy_timeout", 5000)?;
        let db = Self {
            conn: Mutex::new(conn),
        };
        db.migrate()?;
        Ok(db)
    }

    fn migrate(&self) -> Result<()> {
        let mut conn = self.conn.lock().expect("bloqueo de la base de datos");
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY,
                applied_at TEXT NOT NULL
            );",
        )?;
        let current: i64 = conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?;
        for (version, sql) in MIGRATIONS.iter().filter(|(v, _)| *v > current) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)?;
            tx.execute(
                "INSERT INTO schema_migrations (version, applied_at) VALUES (?1, ?2)",
                params![version, now()],
            )?;
            tx.commit()?;
        }
        Ok(())
    }

    pub fn schema_version(&self) -> Result<i64> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        Ok(conn.query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
            [],
            |row| row.get(0),
        )?)
    }

    /// Registra una acción en el historial y devuelve su id.
    pub fn log_action(
        &self,
        source: &str,
        action: &str,
        params: &serde_json::Value,
        status: &str,
        detail: Option<&str>,
    ) -> Result<i64> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        conn.execute(
            "INSERT INTO action_log (created_at, source, action, params, status, detail)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![now(), source, action, params.to_string(), status, detail],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn recent_actions(&self, limit: u32) -> Result<Vec<ActionEntry>> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        let mut stmt = conn.prepare(
            "SELECT id, created_at, source, action, params, status, detail
             FROM action_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |row| {
            let params: String = row.get(4)?;
            Ok(ActionEntry {
                id: row.get(0)?,
                created_at: row.get(1)?,
                source: row.get(2)?,
                action: row.get(3)?,
                params: serde_json::from_str(&params).unwrap_or(serde_json::Value::Null),
                status: row.get(5)?,
                detail: row.get(6)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    pub fn kv_get(&self, key: &str) -> Result<Option<String>> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        Ok(conn
            .query_row("SELECT value FROM kv WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn kv_set(&self, key: &str, value: Option<&str>) -> Result<()> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        match value {
            Some(v) => conn.execute(
                "INSERT INTO kv (key, value) VALUES (?1, ?2)
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, v],
            )?,
            None => conn.execute("DELETE FROM kv WHERE key = ?1", [key])?,
        };
        Ok(())
    }

    pub fn journal_mode(&self) -> Result<String> {
        let conn = self.conn.lock().expect("bloqueo de la base de datos");
        Ok(conn
            .query_row("PRAGMA journal_mode", [], |row| row.get::<_, String>(0))
            .optional()?
            .unwrap_or_default())
    }
}

pub(crate) fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn migrations_apply_once() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(dir.path()).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
        assert_eq!(db.journal_mode().unwrap(), "wal");
        drop(db);
        // Abrir otra vez no vuelve a aplicar nada.
        let db = Database::open(dir.path()).unwrap();
        assert_eq!(db.schema_version().unwrap(), MIGRATIONS.len() as i64);
    }

    #[test]
    fn logs_and_reads_actions() {
        let db = Database::open_in_memory().unwrap();
        let first = db
            .log_action("sistema", "iniciar", &json!({}), "ok", None)
            .unwrap();
        let second = db
            .log_action(
                "usuario",
                "abrir_app",
                &json!({"app": "Spotify"}),
                "error",
                Some("no encontrada"),
            )
            .unwrap();
        let actions = db.recent_actions(10).unwrap();
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].id, second);
        assert_eq!(actions[0].params["app"], "Spotify");
        assert_eq!(actions[0].detail.as_deref(), Some("no encontrada"));
        assert_eq!(actions[1].id, first);
    }

    #[test]
    fn rejects_unknown_status() {
        let db = Database::open_in_memory().unwrap();
        assert!(db
            .log_action("sistema", "x", &json!({}), "inventado", None)
            .is_err());
    }
}
