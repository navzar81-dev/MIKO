use chrono::Local;
use rusqlite::{params, Connection};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct StoredMessage {
    pub id: i64,
    pub role: String,
    pub content: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StoredFact {
    pub id: i64,
    pub note: String,
    pub created_at: String,
}

pub struct MemoryStore {
    conn: Mutex<Connection>,
}

impl MemoryStore {
    pub fn open(db_path: PathBuf) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(db_path)?;
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS messages (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                role TEXT NOT NULL,
                content TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS facts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                note TEXT NOT NULL,
                created_at TEXT NOT NULL
            );",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn add_message(&self, role: &str, content: &str) {
        let clean = content.trim();
        if clean.is_empty() || (role != "user" && role != "assistant") {
            return;
        }
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO messages (role, content, created_at) VALUES (?1, ?2, ?3)",
                params![role, clean, now],
            );
        }
    }

    pub fn get_recent(&self, limit: usize) -> Vec<(String, String)> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT role, content FROM messages ORDER BY id DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        let rows = stmt
            .query_map(params![limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))
            .ok();
        let mut out: Vec<(String, String)> = rows
            .map(|iter| iter.filter_map(|x| x.ok()).collect())
            .unwrap_or_default();
        out.reverse();
        out
    }

    pub fn list_messages(&self, query: &str, limit: usize) -> Vec<StoredMessage> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let q = query.trim();
        let sql = if q.is_empty() {
            "SELECT id, role, content, created_at FROM messages ORDER BY id DESC LIMIT ?1"
        } else {
            "SELECT id, role, content, created_at FROM messages WHERE content LIKE ?2 ORDER BY id DESC LIMIT ?1"
        };
        let Ok(mut stmt) = conn.prepare(sql) else {
            return vec![];
        };
        let like = format!("%{}%", q);
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<StoredMessage> {
            Ok(StoredMessage {
                id: r.get(0)?,
                role: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
            })
        };
        let mapped = if q.is_empty() {
            stmt.query_map(params![limit as i64], map_row)
        } else {
            stmt.query_map(params![limit as i64, like], map_row)
        };
        mapped
            .ok()
            .map(|iter| iter.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    pub fn clear_messages(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM messages", []);
        }
    }

    pub fn add_fact(&self, note: &str) -> i64 {
        let clean = note.trim();
        if clean.is_empty() {
            return 0;
        }
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            if conn
                .execute(
                    "INSERT INTO facts (note, created_at) VALUES (?1, ?2)",
                    params![clean, now],
                )
                .is_ok()
            {
                return conn.last_insert_rowid();
            }
        }
        0
    }

    pub fn list_facts(&self) -> Vec<StoredFact> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare("SELECT id, note, created_at FROM facts ORDER BY id DESC") else {
            return vec![];
        };
        stmt.query_map([], |r| {
            Ok(StoredFact {
                id: r.get(0)?,
                note: r.get(1)?,
                created_at: r.get(2)?,
            })
        })
        .ok()
        .map(|iter| iter.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    pub fn delete_fact(&self, id: i64) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM facts WHERE id = ?1", params![id]);
        }
    }

    pub fn search(&self, query: &str) -> String {
        let like = format!("%{}%", query.trim());
        let mut lines = Vec::new();
        if let Ok(conn) = self.conn.lock() {
            if let Ok(mut st) = conn.prepare("SELECT note, created_at FROM facts WHERE note LIKE ?1 ORDER BY id DESC LIMIT 8") {
                if let Ok(rows) = st.query_map(params![like], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    for row in rows.flatten() {
                        lines.push(format!("[Fact {}] {}", row.1, row.0));
                    }
                }
            }
            if let Ok(mut st) = conn.prepare("SELECT role, content, created_at FROM messages WHERE content LIKE ?1 ORDER BY id DESC LIMIT 8") {
                if let Ok(rows) = st.query_map(params![like], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                }) {
                    for row in rows.flatten() {
                        let snippet: String = row.1.chars().take(200).collect();
                        lines.push(format!("[{} {}] {}", row.2, row.0, snippet));
                    }
                }
            }
        }
        if lines.is_empty() {
            "No matching memories found.".to_string()
        } else {
            lines.join("\n")
        }
    }
}
