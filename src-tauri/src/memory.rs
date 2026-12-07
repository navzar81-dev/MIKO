use chrono::Local;
use rusqlite::{params, params_from_iter, types::Value as SqlValue, Connection};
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

#[derive(Debug, Clone, Serialize)]
pub struct AuditEntry {
    pub id: i64,
    pub tool_name: String,
    pub args_summary: String,
    pub execution_mode: String, // "autonomous" | "user_approved" | "user_denied" | "blocked"
    pub outcome: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StoredLesson {
    pub id: i64,
    pub trigger_context: String,
    pub mistake: String,
    pub better_rule: String,
    pub category: String, // "tool_usage" | "app_preference" | "communication_style" | "safety_boundary"
    pub status: String,   // "active" | "pending" | "disabled"
    pub source: String,   // "auto" | "user_feedback" | "manual"
    pub times_applied: i64,
    pub helpful_votes: i64,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenUsageSummary {
    pub total_prompt: u64,
    pub total_output: u64,
    pub total_thoughts: u64,
    pub total_tokens: u64,
    pub total_calls: u64,
    pub total_tool_steps: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenBucket {
    pub bucket: String,
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    pub thoughts_tokens: u64,
    pub total_tokens: u64,
    pub calls: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ModelUsageBreakdown {
    pub provider: String,
    pub model: String,
    pub total_tokens: u64,
    pub prompt_tokens: u64,
    pub output_tokens: u64,
    pub thoughts_tokens: u64,
    pub calls: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceUsageBreakdown {
    pub source: String,
    pub total_tokens: u64,
    pub calls: u64,
    pub est_cost_usd: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TokenUsageReport {
    pub summary: TokenUsageSummary,
    pub series: Vec<TokenBucket>,
    pub by_model: Vec<ModelUsageBreakdown>,
    pub by_source: Vec<SourceUsageBreakdown>,
    pub providers: Vec<String>,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScheduledJob {
    pub id: i64,
    pub name: String,
    pub prompt: String,
    pub schedule_kind: String, // "interval" | "daily" | "weekdays" | "weekly" | "once" | "cron"
    pub schedule_expr: String,
    pub enabled: bool,
    pub delivery: String, // "voice_toast" | "toast"
    pub catch_up_window_mins: i64,
    pub last_run_at: String,
    pub next_run_at: String,
    pub last_status: String,
    pub last_result: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct StoredSkillDraft {
    pub id: i64,
    pub name: String,
    pub description: String,
    pub markdown_body: String,
    pub trigger_summary: String,
    pub step_count: i64,
    pub status: String, // "pending" | "approved" | "dismissed"
    pub created_at: String,
}

pub fn sanitize_fts5_query(raw: &str, use_or: bool) -> String {
    let mut words: Vec<String> = raw
        .split(|c: char| !c.is_alphanumeric())
        .map(|w| w.trim().replace('"', ""))
        .filter(|w| w.chars().count() >= 2)
        .collect();
    if words.is_empty() {
        words = raw
            .split(|c: char| !c.is_alphanumeric())
            .map(|w| w.trim().replace('"', ""))
            .filter(|w| !w.is_empty())
            .collect();
    }
    words.truncate(12);
    if words.is_empty() {
        return String::new();
    }
    let joiner = if use_or { " OR " } else { " AND " };
    words
        .into_iter()
        .map(|w| format!("\"{}\"*", w))
        .collect::<Vec<_>>()
        .join(joiner)
}

pub fn estimate_cost_usd(
    provider: &str,
    model: &str,
    prompt_tokens: u64,
    output_tokens: u64,
    thoughts_tokens: u64,
) -> f64 {
    let p = provider.trim().to_ascii_lowercase();
    let m = model.trim().to_ascii_lowercase();
    if p == "ollama" {
        return 0.0;
    }
    let (in_per_m, out_per_m) = if m.contains("gemini") {
        if m.contains("pro") {
            (1.25, 10.0)
        } else if m.contains("lite") {
            (0.10, 0.40)
        } else {
            (0.30, 2.50)
        }
    } else if m.contains("gpt-4o-mini") || m.contains("gpt-4.1-mini") || m.contains("gpt-5-mini") || m.contains("gpt-5-nano") {
        (0.15, 0.60)
    } else if m.contains("gpt-4o") || m.contains("gpt-4.1") || m.contains("gpt-5") {
        (2.50, 10.0)
    } else if m.contains("haiku") {
        (0.80, 4.0)
    } else if m.contains("opus") {
        (15.0, 75.0)
    } else if m.contains("sonnet") || m.contains("claude") {
        (3.0, 15.0)
    } else {
        (0.50, 2.0)
    };
    let in_cost = (prompt_tokens as f64 / 1_000_000.0) * in_per_m;
    let out_cost = ((output_tokens + thoughts_tokens) as f64 / 1_000_000.0) * out_per_m;
    in_cost + out_cost
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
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
            );
            CREATE TABLE IF NOT EXISTS audit_log (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                tool_name TEXT NOT NULL,
                args_summary TEXT NOT NULL,
                execution_mode TEXT NOT NULL,
                outcome TEXT NOT NULL,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS lessons (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                trigger_context TEXT NOT NULL,
                mistake TEXT NOT NULL,
                better_rule TEXT NOT NULL,
                category TEXT NOT NULL,
                status TEXT NOT NULL,
                source TEXT NOT NULL,
                times_applied INTEGER NOT NULL DEFAULT 0,
                helpful_votes INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS session_summaries (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                summary TEXT NOT NULL,
                up_to_message_id INTEGER NOT NULL DEFAULT 0,
                turns_compacted INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS token_usage (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                created_at TEXT NOT NULL,
                provider TEXT NOT NULL,
                model TEXT NOT NULL,
                source TEXT NOT NULL,
                prompt_tokens INTEGER NOT NULL DEFAULT 0,
                output_tokens INTEGER NOT NULL DEFAULT 0,
                thoughts_tokens INTEGER NOT NULL DEFAULT 0,
                total_tokens INTEGER NOT NULL DEFAULT 0,
                tool_steps INTEGER NOT NULL DEFAULT 0,
                est_cost_usd REAL NOT NULL DEFAULT 0.0
            );
            CREATE INDEX IF NOT EXISTS idx_token_usage_created_at ON token_usage(created_at);
            CREATE TABLE IF NOT EXISTS scheduled_jobs (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                prompt TEXT NOT NULL,
                schedule_kind TEXT NOT NULL,
                schedule_expr TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                delivery TEXT NOT NULL DEFAULT 'voice_toast',
                catch_up_window_mins INTEGER NOT NULL DEFAULT 60,
                last_run_at TEXT NOT NULL DEFAULT '',
                next_run_at TEXT NOT NULL DEFAULT '',
                last_status TEXT NOT NULL DEFAULT 'idle',
                last_result TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS skill_drafts (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                name TEXT NOT NULL,
                description TEXT NOT NULL,
                markdown_body TEXT NOT NULL,
                trigger_summary TEXT NOT NULL,
                step_count INTEGER NOT NULL DEFAULT 0,
                status TEXT NOT NULL DEFAULT 'pending',
                created_at TEXT NOT NULL
            );",
        )?;
        let _ = conn.execute_batch(
            "CREATE VIRTUAL TABLE IF NOT EXISTS messages_fts USING fts5(
                content,
                role UNINDEXED,
                created_at UNINDEXED,
                content='messages',
                content_rowid='id',
                tokenize='unicode61'
            );
            CREATE TRIGGER IF NOT EXISTS messages_ai AFTER INSERT ON messages BEGIN
                INSERT INTO messages_fts(rowid, content, role, created_at) VALUES (new.id, new.content, new.role, new.created_at);
            END;
            CREATE TRIGGER IF NOT EXISTS messages_ad AFTER DELETE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content, role, created_at) VALUES ('delete', old.id, old.content, old.role, old.created_at);
            END;
            CREATE TRIGGER IF NOT EXISTS messages_au AFTER UPDATE ON messages BEGIN
                INSERT INTO messages_fts(messages_fts, rowid, content, role, created_at) VALUES ('delete', old.id, old.content, old.role, old.created_at);
                INSERT INTO messages_fts(rowid, content, role, created_at) VALUES (new.id, new.content, new.role, new.created_at);
            END;
            CREATE VIRTUAL TABLE IF NOT EXISTS facts_fts USING fts5(
                note,
                created_at UNINDEXED,
                content='facts',
                content_rowid='id',
                tokenize='unicode61'
            );
            CREATE TRIGGER IF NOT EXISTS facts_ai AFTER INSERT ON facts BEGIN
                INSERT INTO facts_fts(rowid, note, created_at) VALUES (new.id, new.note, new.created_at);
            END;
            CREATE TRIGGER IF NOT EXISTS facts_ad AFTER DELETE ON facts BEGIN
                INSERT INTO facts_fts(facts_fts, rowid, note, created_at) VALUES ('delete', old.id, old.note, old.created_at);
            END;
            CREATE TRIGGER IF NOT EXISTS facts_au AFTER UPDATE ON facts BEGIN
                INSERT INTO facts_fts(facts_fts, rowid, note, created_at) VALUES ('delete', old.id, old.note, old.created_at);
                INSERT INTO facts_fts(rowid, note, created_at) VALUES (new.id, new.note, new.created_at);
            END;",
        );
        // Backfill existing messages/facts into FTS5 when upgrading an older SQLite file.
        if let Ok(cnt) = conn.query_row("SELECT COUNT(*) FROM messages", [], |r| r.get::<_, i64>(0)) {
            if cnt > 0 {
                let fts_cnt = conn
                    .query_row("SELECT COUNT(*) FROM messages_fts", [], |r| r.get::<_, i64>(0))
                    .unwrap_or(0);
                if fts_cnt == 0 {
                    let _ = conn.execute("INSERT INTO messages_fts(messages_fts) VALUES('rebuild')", []);
                }
            }
        }
        if let Ok(cnt) = conn.query_row("SELECT COUNT(*) FROM facts", [], |r| r.get::<_, i64>(0)) {
            if cnt > 0 {
                let fts_cnt = conn
                    .query_row("SELECT COUNT(*) FROM facts_fts", [], |r| r.get::<_, i64>(0))
                    .unwrap_or(0);
                if fts_cnt == 0 {
                    let _ = conn.execute("INSERT INTO facts_fts(facts_fts) VALUES('rebuild')", []);
                }
            }
        }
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
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<StoredMessage> {
            Ok(StoredMessage {
                id: r.get(0)?,
                role: r.get(1)?,
                content: r.get(2)?,
                created_at: r.get(3)?,
            })
        };
        if q.is_empty() {
            let Ok(mut stmt) = conn.prepare(
                "SELECT id, role, content, created_at FROM messages ORDER BY id DESC LIMIT ?1",
            ) else {
                return vec![];
            };
            return stmt
                .query_map(params![limit as i64], map_row)
                .ok()
                .map(|iter| iter.filter_map(|x| x.ok()).collect())
                .unwrap_or_default();
        }
        let fts_q = sanitize_fts5_query(q, false);
        if !fts_q.is_empty() {
            if let Ok(mut stmt) = conn.prepare(
                "SELECT m.id, m.role, m.content, m.created_at FROM messages_fts f JOIN messages m ON m.id = f.rowid WHERE messages_fts MATCH ?2 ORDER BY bm25(messages_fts), m.id DESC LIMIT ?1",
            ) {
                if let Ok(rows) = stmt.query_map(params![limit as i64, fts_q], map_row) {
                    let hits: Vec<StoredMessage> = rows.filter_map(|x| x.ok()).collect();
                    if !hits.is_empty() {
                        return hits;
                    }
                }
            }
        }
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, role, content, created_at FROM messages WHERE content LIKE ?2 ORDER BY id DESC LIMIT ?1",
        ) else {
            return vec![];
        };
        let like = format!("%{}%", q);
        stmt.query_map(params![limit as i64, like], map_row)
            .ok()
            .map(|iter| iter.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    pub fn clear_messages(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM messages", []);
            let _ = conn.execute("DELETE FROM session_summaries", []);
        }
    }

    pub fn save_session_summary(&self, summary: &str, up_to_message_id: i64, turns_compacted: usize) {
        let clean = summary.trim();
        if clean.is_empty() {
            return;
        }
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO session_summaries (summary, up_to_message_id, turns_compacted, created_at) VALUES (?1, ?2, ?3, ?4)",
                params![clean, up_to_message_id, turns_compacted as i64, now],
            );
        }
    }

    pub fn get_latest_session_summary(&self) -> Option<(String, i64, String)> {
        let Ok(conn) = self.conn.lock() else {
            return None;
        };
        conn.query_row(
            "SELECT summary, turns_compacted, created_at FROM session_summaries ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .ok()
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
        let raw_q = query.trim();
        if raw_q.is_empty() {
            return "Provide a non-empty search query.".to_string();
        }
        let mut lines = Vec::new();
        if let Ok(conn) = self.conn.lock() {
            let mut found_facts = false;
            for use_or in [false, true] {
                let fq = sanitize_fts5_query(raw_q, use_or);
                if fq.is_empty() {
                    continue;
                }
                if let Ok(mut st) = conn.prepare(
                    "SELECT note, created_at FROM facts_fts WHERE facts_fts MATCH ?1 ORDER BY bm25(facts_fts) LIMIT 8",
                ) {
                    if let Ok(rows) = st.query_map(params![fq], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                        for row in rows.flatten() {
                            lines.push(format!("[Fact {}] {}", row.1, row.0));
                            found_facts = true;
                        }
                    }
                }
                if found_facts {
                    break;
                }
            }
            if !found_facts {
                let like = format!("%{}%", raw_q);
                if let Ok(mut st) = conn.prepare("SELECT note, created_at FROM facts WHERE note LIKE ?1 ORDER BY id DESC LIMIT 8") {
                    if let Ok(rows) = st.query_map(params![like], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                        for row in rows.flatten() {
                            lines.push(format!("[Fact {}] {}", row.1, row.0));
                        }
                    }
                }
            }

            let mut found_msgs = false;
            for use_or in [false, true] {
                let fq = sanitize_fts5_query(raw_q, use_or);
                if fq.is_empty() {
                    continue;
                }
                if let Ok(mut st) = conn.prepare(
                    "SELECT role, content, created_at FROM messages_fts WHERE messages_fts MATCH ?1 ORDER BY bm25(messages_fts) LIMIT 10",
                ) {
                    if let Ok(rows) = st.query_map(params![fq], |r| {
                        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?))
                    }) {
                        for row in rows.flatten() {
                            let snippet: String = row.1.chars().take(240).collect();
                            lines.push(format!("[{} {}] {}", row.2, row.0, snippet));
                            found_msgs = true;
                        }
                    }
                }
                if found_msgs {
                    break;
                }
            }
            if !found_msgs {
                let like = format!("%{}%", raw_q);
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

            let like = format!("%{}%", raw_q);
            if let Ok(mut st) = conn.prepare("SELECT summary, created_at FROM session_summaries WHERE summary LIKE ?1 ORDER BY id DESC LIMIT 3") {
                if let Ok(rows) = st.query_map(params![like], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))) {
                    for row in rows.flatten() {
                        let snippet: String = row.0.chars().take(260).collect();
                        lines.push(format!("[Session Summary {}] {}", row.1, snippet));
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

    pub fn log_audit(&self, tool_name: &str, args_summary: &str, execution_mode: &str, outcome: &str) {
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let args_clip: String = args_summary.chars().take(240).collect();
        let out_clip: String = outcome.chars().take(240).collect();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO audit_log (tool_name, args_summary, execution_mode, outcome, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![tool_name, args_clip, execution_mode, out_clip, now],
            );
        }
    }

    pub fn list_audit(&self, mode_filter: &str, limit: usize) -> Vec<AuditEntry> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let mf = mode_filter.trim();
        let sql = if mf.is_empty() || mf == "all" {
            "SELECT id, tool_name, args_summary, execution_mode, outcome, created_at FROM audit_log ORDER BY id DESC LIMIT ?1"
        } else {
            "SELECT id, tool_name, args_summary, execution_mode, outcome, created_at FROM audit_log WHERE execution_mode = ?2 ORDER BY id DESC LIMIT ?1"
        };
        let Ok(mut stmt) = conn.prepare(sql) else {
            return vec![];
        };
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<AuditEntry> {
            Ok(AuditEntry {
                id: r.get(0)?,
                tool_name: r.get(1)?,
                args_summary: r.get(2)?,
                execution_mode: r.get(3)?,
                outcome: r.get(4)?,
                created_at: r.get(5)?,
            })
        };
        let mapped = if mf.is_empty() || mf == "all" {
            stmt.query_map(params![limit as i64], map_row)
        } else {
            stmt.query_map(params![limit as i64, mf], map_row)
        };
        mapped
            .ok()
            .map(|iter| iter.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    pub fn clear_audit(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM audit_log", []);
        }
    }

    pub fn add_lesson(
        &self,
        trigger_context: &str,
        mistake: &str,
        better_rule: &str,
        category: &str,
        status: &str,
        source: &str,
    ) -> i64 {
        let trig: String = trigger_context.trim().chars().take(160).collect();
        let mist: String = mistake.trim().chars().take(240).collect();
        let rule: String = better_rule.trim().chars().take(260).collect();
        if rule.is_empty() {
            return 0;
        }
        let cat = match category.trim() {
            "tool_usage" | "app_preference" | "communication_style" | "safety_boundary" => {
                category.trim()
            }
            _ => "tool_usage",
        };
        let st = match status.trim() {
            "active" | "pending" | "disabled" => status.trim(),
            _ => "active",
        };
        let src = match source.trim() {
            "auto" | "user_feedback" | "manual" => source.trim(),
            _ => "auto",
        };
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let norm_new = rule.to_ascii_lowercase();

        if let Ok(conn) = self.conn.lock() {
            if let Ok(mut stmt) = conn.prepare("SELECT id, better_rule FROM lessons") {
                if let Ok(rows) = stmt.query_map([], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
                }) {
                    for row in rows.flatten() {
                        if row.1.trim().to_ascii_lowercase() == norm_new {
                            let _ = conn.execute(
                                "UPDATE lessons SET trigger_context = ?1, mistake = ?2, status = ?3, updated_at = ?4 WHERE id = ?5",
                                params![trig, mist, st, now, row.0],
                            );
                            return row.0;
                        }
                    }
                }
            }
            if conn
                .execute(
                    "INSERT INTO lessons (trigger_context, mistake, better_rule, category, status, source, times_applied, helpful_votes, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, 0, ?7, ?7)",
                    params![trig, mist, rule, cat, st, src, now],
                )
                .is_ok()
            {
                return conn.last_insert_rowid();
            }
        }
        0
    }

    pub fn list_lessons(&self) -> Vec<StoredLesson> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, trigger_context, mistake, better_rule, category, status, source, times_applied, helpful_votes, created_at, updated_at FROM lessons ORDER BY id DESC",
        ) else {
            return vec![];
        };
        stmt.query_map([], |r| {
            Ok(StoredLesson {
                id: r.get(0)?,
                trigger_context: r.get(1)?,
                mistake: r.get(2)?,
                better_rule: r.get(3)?,
                category: r.get(4)?,
                status: r.get(5)?,
                source: r.get(6)?,
                times_applied: r.get(7)?,
                helpful_votes: r.get(8)?,
                created_at: r.get(9)?,
                updated_at: r.get(10)?,
            })
        })
        .ok()
        .map(|iter| iter.filter_map(|x| x.ok()).collect())
        .unwrap_or_default()
    }

    pub fn update_lesson_status(&self, id: i64, status: &str) {
        let st = match status.trim() {
            "active" | "pending" | "disabled" => status.trim(),
            _ => return,
        };
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE lessons SET status = ?1, updated_at = ?2 WHERE id = ?3",
                params![st, now, id],
            );
        }
    }

    pub fn delete_lesson(&self, id: i64) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM lessons WHERE id = ?1", params![id]);
        }
    }

    pub fn record_lesson_vote(&self, id: i64, delta: i64) {
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE lessons SET helpful_votes = helpful_votes + ?1, updated_at = ?2 WHERE id = ?3",
                params![delta, now, id],
            );
        }
    }

    pub fn retrieve_relevant_lessons(
        &self,
        query: &str,
        active_app: &str,
        limit: usize,
    ) -> Vec<StoredLesson> {
        if limit == 0 {
            return vec![];
        }
        let active: Vec<StoredLesson> = self
            .list_lessons()
            .into_iter()
            .filter(|l| l.status == "active")
            .collect();
        if active.is_empty() {
            return vec![];
        }

        let combined = format!("{} {}", query, active_app).to_ascii_lowercase();
        let stopwords = [
            "the", "and", "for", "with", "that", "this", "from", "you", "your", "can", "please",
            "could", "would", "what", "when", "where", "how", "are", "was", "have", "has", "not",
            "into", "about", "miko",
        ];
        let keywords: Vec<String> = combined
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.len() >= 3 && !stopwords.contains(w))
            .map(|w| w.to_string())
            .collect();

        let mut scored: Vec<(i64, StoredLesson)> = active
            .iter()
            .filter_map(|lesson| {
                let hay = format!(
                    "{} {} {} {}",
                    lesson.trigger_context, lesson.better_rule, lesson.mistake, lesson.category
                )
                .to_ascii_lowercase();
                let mut overlap = 0_i64;
                for kw in &keywords {
                    if hay.contains(kw) {
                        overlap += 2;
                    }
                }
                if overlap > 0 {
                    Some((overlap * 10 + lesson.helpful_votes, lesson.clone()))
                } else {
                    None
                }
            })
            .collect();

        if scored.is_empty() {
            scored = active
                .into_iter()
                .filter(|l| l.category == "communication_style")
                .map(|l| (l.helpful_votes, l))
                .collect();
        }

        scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.id.cmp(&a.1.id)));
        let selected: Vec<StoredLesson> = scored.into_iter().take(limit).map(|(_, l)| l).collect();

        if let Ok(conn) = self.conn.lock() {
            for l in &selected {
                let _ = conn.execute(
                    "UPDATE lessons SET times_applied = times_applied + 1 WHERE id = ?1",
                    params![l.id],
                );
            }
        }
        selected
    }

    pub fn log_token_usage(
        &self,
        provider: &str,
        model: &str,
        source: &str,
        prompt_tokens: u64,
        output_tokens: u64,
        thoughts_tokens: u64,
        tool_steps: usize,
    ) {
        self.log_token_usage_at(
            &Local::now().format("%Y-%m-%dT%H:%M:%S").to_string(),
            provider,
            model,
            source,
            prompt_tokens,
            output_tokens,
            thoughts_tokens,
            tool_steps,
        );
    }

    pub fn log_token_usage_at(
        &self,
        created_at: &str,
        provider: &str,
        model: &str,
        source: &str,
        prompt_tokens: u64,
        output_tokens: u64,
        thoughts_tokens: u64,
        tool_steps: usize,
    ) {
        let total = prompt_tokens + output_tokens + thoughts_tokens;
        if total == 0 {
            return;
        }
        let cost = estimate_cost_usd(provider, model, prompt_tokens, output_tokens, thoughts_tokens);
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "INSERT INTO token_usage (created_at, provider, model, source, prompt_tokens, output_tokens, thoughts_tokens, total_tokens, tool_steps, est_cost_usd) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    created_at,
                    provider.trim(),
                    model.trim(),
                    source.trim(),
                    prompt_tokens as i64,
                    output_tokens as i64,
                    thoughts_tokens as i64,
                    total as i64,
                    tool_steps as i64,
                    cost
                ],
            );
        }
    }

    fn build_token_where(
        start_date: Option<&str>,
        end_date: Option<&str>,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> (String, Vec<SqlValue>) {
        let mut clauses: Vec<&str> = Vec::new();
        let mut vals: Vec<SqlValue> = Vec::new();
        if let Some(s) = start_date.map(|v| v.trim()).filter(|v| !v.is_empty()) {
            clauses.push("substr(created_at, 1, 10) >= ?");
            vals.push(SqlValue::Text(s.to_string()));
        }
        if let Some(e) = end_date.map(|v| v.trim()).filter(|v| !v.is_empty()) {
            clauses.push("substr(created_at, 1, 10) <= ?");
            vals.push(SqlValue::Text(e.to_string()));
        }
        if let Some(p) = provider
            .map(|v| v.trim())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("all"))
        {
            clauses.push("LOWER(provider) = LOWER(?)");
            vals.push(SqlValue::Text(p.to_string()));
        }
        if let Some(m) = model
            .map(|v| v.trim())
            .filter(|v| !v.is_empty() && !v.eq_ignore_ascii_case("all"))
        {
            clauses.push("LOWER(model) = LOWER(?)");
            vals.push(SqlValue::Text(m.to_string()));
        }
        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };
        (where_sql, vals)
    }

    pub fn query_token_usage(
        &self,
        start_date: Option<&str>,
        end_date: Option<&str>,
        group_by: &str,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> TokenUsageReport {
        let empty = TokenUsageReport {
            summary: TokenUsageSummary {
                total_prompt: 0,
                total_output: 0,
                total_thoughts: 0,
                total_tokens: 0,
                total_calls: 0,
                total_tool_steps: 0,
                est_cost_usd: 0.0,
            },
            series: vec![],
            by_model: vec![],
            by_source: vec![],
            providers: vec![],
            models: vec![],
        };
        let Ok(conn) = self.conn.lock() else {
            return empty;
        };
        let (where_sql, vals) = Self::build_token_where(start_date, end_date, provider, model);

        let sum_sql = format!(
            "SELECT COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(output_tokens),0), COALESCE(SUM(thoughts_tokens),0), COALESCE(SUM(total_tokens),0), COUNT(*), COALESCE(SUM(tool_steps),0), COALESCE(SUM(est_cost_usd),0.0) FROM token_usage {}",
            where_sql
        );
        let summary = conn
            .query_row(&sum_sql, params_from_iter(vals.iter()), |r| {
                Ok(TokenUsageSummary {
                    total_prompt: r.get::<_, i64>(0)?.max(0) as u64,
                    total_output: r.get::<_, i64>(1)?.max(0) as u64,
                    total_thoughts: r.get::<_, i64>(2)?.max(0) as u64,
                    total_tokens: r.get::<_, i64>(3)?.max(0) as u64,
                    total_calls: r.get::<_, i64>(4)?.max(0) as u64,
                    total_tool_steps: r.get::<_, i64>(5)?.max(0) as u64,
                    est_cost_usd: r.get::<_, f64>(6)?,
                })
            })
            .unwrap_or(empty.summary.clone());

        let bucket_expr = match group_by.trim().to_ascii_lowercase().as_str() {
            "hour" => "substr(created_at, 12, 2) || ':00'",
            "month" => "substr(created_at, 1, 7)",
            _ => "substr(created_at, 1, 10)",
        };
        let series_sql = format!(
            "SELECT {b} AS bucket, COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(output_tokens),0), COALESCE(SUM(thoughts_tokens),0), COALESCE(SUM(total_tokens),0), COUNT(*), COALESCE(SUM(est_cost_usd),0.0) FROM token_usage {w} GROUP BY bucket ORDER BY bucket ASC",
            b = bucket_expr,
            w = where_sql
        );
        let mut series = Vec::new();
        if let Ok(mut st) = conn.prepare(&series_sql) {
            if let Ok(rows) = st.query_map(params_from_iter(vals.iter()), |r| {
                Ok(TokenBucket {
                    bucket: r.get(0)?,
                    prompt_tokens: r.get::<_, i64>(1)?.max(0) as u64,
                    output_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                    thoughts_tokens: r.get::<_, i64>(3)?.max(0) as u64,
                    total_tokens: r.get::<_, i64>(4)?.max(0) as u64,
                    calls: r.get::<_, i64>(5)?.max(0) as u64,
                    est_cost_usd: r.get::<_, f64>(6)?,
                })
            }) {
                series = rows.filter_map(|x| x.ok()).collect();
            }
        }

        let model_sql = format!(
            "SELECT provider, model, COALESCE(SUM(total_tokens),0) AS tot, COALESCE(SUM(prompt_tokens),0), COALESCE(SUM(output_tokens),0), COALESCE(SUM(thoughts_tokens),0), COUNT(*), COALESCE(SUM(est_cost_usd),0.0) FROM token_usage {} GROUP BY provider, model ORDER BY tot DESC",
            where_sql
        );
        let mut by_model = Vec::new();
        if let Ok(mut st) = conn.prepare(&model_sql) {
            if let Ok(rows) = st.query_map(params_from_iter(vals.iter()), |r| {
                Ok(ModelUsageBreakdown {
                    provider: r.get(0)?,
                    model: r.get(1)?,
                    total_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                    prompt_tokens: r.get::<_, i64>(3)?.max(0) as u64,
                    output_tokens: r.get::<_, i64>(4)?.max(0) as u64,
                    thoughts_tokens: r.get::<_, i64>(5)?.max(0) as u64,
                    calls: r.get::<_, i64>(6)?.max(0) as u64,
                    est_cost_usd: r.get::<_, f64>(7)?,
                })
            }) {
                by_model = rows.filter_map(|x| x.ok()).collect();
            }
        }

        let source_sql = format!(
            "SELECT source, COALESCE(SUM(total_tokens),0) AS tot, COUNT(*), COALESCE(SUM(est_cost_usd),0.0) FROM token_usage {} GROUP BY source ORDER BY tot DESC",
            where_sql
        );
        let mut by_source = Vec::new();
        if let Ok(mut st) = conn.prepare(&source_sql) {
            if let Ok(rows) = st.query_map(params_from_iter(vals.iter()), |r| {
                Ok(SourceUsageBreakdown {
                    source: r.get(0)?,
                    total_tokens: r.get::<_, i64>(1)?.max(0) as u64,
                    calls: r.get::<_, i64>(2)?.max(0) as u64,
                    est_cost_usd: r.get::<_, f64>(3)?,
                })
            }) {
                by_source = rows.filter_map(|x| x.ok()).collect();
            }
        }

        let providers = conn
            .prepare("SELECT DISTINCT provider FROM token_usage WHERE provider != '' ORDER BY provider ASC")
            .ok()
            .and_then(|mut st| {
                st.query_map([], |r| r.get::<_, String>(0))
                    .ok()
                    .map(|it| it.filter_map(|x| x.ok()).collect())
            })
            .unwrap_or_default();
        let models = conn
            .prepare("SELECT DISTINCT model FROM token_usage WHERE model != '' ORDER BY model ASC")
            .ok()
            .and_then(|mut st| {
                st.query_map([], |r| r.get::<_, String>(0))
                    .ok()
                    .map(|it| it.filter_map(|x| x.ok()).collect())
            })
            .unwrap_or_default();

        TokenUsageReport {
            summary,
            series,
            by_model,
            by_source,
            providers,
            models,
        }
    }

    pub fn export_token_usage_csv(
        &self,
        start_date: Option<&str>,
        end_date: Option<&str>,
        provider: Option<&str>,
        model: Option<&str>,
    ) -> String {
        let mut out = String::from(
            "id,created_at,provider,model,source,prompt_tokens,output_tokens,thoughts_tokens,total_tokens,tool_steps,est_cost_usd\n",
        );
        let Ok(conn) = self.conn.lock() else {
            return out;
        };
        let (where_sql, vals) = Self::build_token_where(start_date, end_date, provider, model);
        let sql = format!(
            "SELECT id, created_at, provider, model, source, prompt_tokens, output_tokens, thoughts_tokens, total_tokens, tool_steps, est_cost_usd FROM token_usage {} ORDER BY id DESC LIMIT 20000",
            where_sql
        );
        if let Ok(mut st) = conn.prepare(&sql) {
            if let Ok(rows) = st.query_map(params_from_iter(vals.iter()), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                    r.get::<_, i64>(8)?,
                    r.get::<_, i64>(9)?,
                    r.get::<_, f64>(10)?,
                ))
            }) {
                for row in rows.flatten() {
                    out.push_str(&format!(
                        "{},{},{},{},{},{},{},{},{},{},{:.6}\n",
                        row.0,
                        csv_escape(&row.1),
                        csv_escape(&row.2),
                        csv_escape(&row.3),
                        csv_escape(&row.4),
                        row.5,
                        row.6,
                        row.7,
                        row.8,
                        row.9,
                        row.10
                    ));
                }
            }
        }
        out
    }

    pub fn clear_token_usage(&self) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM token_usage", []);
        }
    }

    pub fn add_scheduled_job(
        &self,
        name: &str,
        prompt: &str,
        schedule_kind: &str,
        schedule_expr: &str,
        delivery: &str,
        catch_up_window_mins: i64,
        next_run_at: &str,
    ) -> i64 {
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let del = match delivery.trim() {
            "toast" => "toast",
            _ => "voice_toast",
        };
        let catch = catch_up_window_mins.clamp(1, 10080);
        if let Ok(conn) = self.conn.lock() {
            if conn
                .execute(
                    "INSERT INTO scheduled_jobs (name, prompt, schedule_kind, schedule_expr, enabled, delivery, catch_up_window_mins, last_run_at, next_run_at, last_status, last_result, created_at) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?6, '', ?7, 'scheduled', '', ?8)",
                    params![
                        name.trim(),
                        prompt.trim(),
                        schedule_kind.trim(),
                        schedule_expr.trim(),
                        del,
                        catch,
                        next_run_at.trim(),
                        now
                    ],
                )
                .is_ok()
            {
                return conn.last_insert_rowid();
            }
        }
        0
    }

    fn map_scheduled_job(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduledJob> {
        Ok(ScheduledJob {
            id: r.get(0)?,
            name: r.get(1)?,
            prompt: r.get(2)?,
            schedule_kind: r.get(3)?,
            schedule_expr: r.get(4)?,
            enabled: r.get::<_, i64>(5)? != 0,
            delivery: r.get(6)?,
            catch_up_window_mins: r.get(7)?,
            last_run_at: r.get(8)?,
            next_run_at: r.get(9)?,
            last_status: r.get(10)?,
            last_result: r.get(11)?,
            created_at: r.get(12)?,
        })
    }

    pub fn list_scheduled_jobs(&self) -> Vec<ScheduledJob> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let Ok(mut st) = conn.prepare(
            "SELECT id, name, prompt, schedule_kind, schedule_expr, enabled, delivery, catch_up_window_mins, last_run_at, next_run_at, last_status, last_result, created_at FROM scheduled_jobs ORDER BY id DESC",
        ) else {
            return vec![];
        };
        st.query_map([], Self::map_scheduled_job)
            .ok()
            .map(|it| it.filter_map(|x| x.ok()).collect())
            .unwrap_or_default()
    }

    pub fn get_scheduled_job(&self, id: i64) -> Option<ScheduledJob> {
        let Ok(conn) = self.conn.lock() else {
            return None;
        };
        conn.query_row(
            "SELECT id, name, prompt, schedule_kind, schedule_expr, enabled, delivery, catch_up_window_mins, last_run_at, next_run_at, last_status, last_result, created_at FROM scheduled_jobs WHERE id = ?1",
            params![id],
            Self::map_scheduled_job,
        )
        .ok()
    }

    pub fn toggle_scheduled_job(&self, id: i64, enabled: bool) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE scheduled_jobs SET enabled = ?1 WHERE id = ?2",
                params![if enabled { 1 } else { 0 }, id],
            );
        }
    }

    pub fn delete_scheduled_job(&self, id: i64) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM scheduled_jobs WHERE id = ?1", params![id]);
        }
    }

    pub fn find_and_delete_scheduled_job(&self, id_or_name: &str) -> Result<String, String> {
        let key = id_or_name.trim();
        if key.is_empty() {
            return Err("Provide schedule ID or name to delete.".to_string());
        }
        let jobs = self.list_scheduled_jobs();
        if let Ok(num_id) = key.parse::<i64>() {
            if let Some(j) = jobs.iter().find(|x| x.id == num_id) {
                self.delete_scheduled_job(j.id);
                return Ok(format!("Deleted scheduled job '{}' (ID {}).", j.name, j.id));
            }
        }
        let lower = key.to_ascii_lowercase();
        if let Some(j) = jobs.iter().find(|x| x.name.to_ascii_lowercase().contains(&lower)) {
            self.delete_scheduled_job(j.id);
            return Ok(format!("Deleted scheduled job '{}' (ID {}).", j.name, j.id));
        }
        Err(format!("No scheduled job matching '{}' was found.", id_or_name))
    }

    pub fn update_scheduled_job_run(
        &self,
        id: i64,
        last_run_at: &str,
        next_run_at: &str,
        last_status: &str,
        last_result: &str,
        keep_enabled: bool,
    ) {
        let clipped: String = last_result.trim().chars().take(600).collect();
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE scheduled_jobs SET last_run_at = ?1, next_run_at = ?2, last_status = ?3, last_result = ?4, enabled = ?5 WHERE id = ?6",
                params![
                    last_run_at,
                    next_run_at,
                    last_status,
                    clipped,
                    if keep_enabled { 1 } else { 0 },
                    id
                ],
            );
        }
    }

    pub fn add_skill_draft(
        &self,
        name: &str,
        description: &str,
        markdown_body: &str,
        trigger_summary: &str,
        step_count: usize,
    ) -> i64 {
        let clean_name = name.trim();
        if clean_name.is_empty() || markdown_body.trim().is_empty() {
            return 0;
        }
        let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        if let Ok(conn) = self.conn.lock() {
            if let Ok(existing_id) = conn.query_row(
                "SELECT id FROM skill_drafts WHERE LOWER(name) = LOWER(?1) AND status = 'pending' LIMIT 1",
                params![clean_name],
                |r| r.get::<_, i64>(0),
            ) {
                return existing_id;
            }
            if conn
                .execute(
                    "INSERT INTO skill_drafts (name, description, markdown_body, trigger_summary, step_count, status, created_at) VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6)",
                    params![
                        clean_name,
                        description.trim(),
                        markdown_body.trim(),
                        trigger_summary.trim(),
                        step_count as i64,
                        now
                    ],
                )
                .is_ok()
            {
                return conn.last_insert_rowid();
            }
        }
        0
    }

    pub fn list_skill_drafts(&self, status_filter: Option<&str>) -> Vec<StoredSkillDraft> {
        let Ok(conn) = self.conn.lock() else {
            return vec![];
        };
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<StoredSkillDraft> {
            Ok(StoredSkillDraft {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                markdown_body: r.get(3)?,
                trigger_summary: r.get(4)?,
                step_count: r.get(5)?,
                status: r.get(6)?,
                created_at: r.get(7)?,
            })
        };
        if let Some(st_f) = status_filter.map(|s| s.trim()).filter(|s| !s.is_empty() && *s != "all") {
            let Ok(mut st) = conn.prepare(
                "SELECT id, name, description, markdown_body, trigger_summary, step_count, status, created_at FROM skill_drafts WHERE status = ?1 ORDER BY id DESC",
            ) else {
                return vec![];
            };
            st.query_map(params![st_f], map_row)
                .ok()
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default()
        } else {
            let Ok(mut st) = conn.prepare(
                "SELECT id, name, description, markdown_body, trigger_summary, step_count, status, created_at FROM skill_drafts ORDER BY id DESC",
            ) else {
                return vec![];
            };
            st.query_map([], map_row)
                .ok()
                .map(|it| it.filter_map(|x| x.ok()).collect())
                .unwrap_or_default()
        }
    }

    pub fn get_skill_draft(&self, id: i64) -> Option<StoredSkillDraft> {
        let Ok(conn) = self.conn.lock() else {
            return None;
        };
        conn.query_row(
            "SELECT id, name, description, markdown_body, trigger_summary, step_count, status, created_at FROM skill_drafts WHERE id = ?1",
            params![id],
            |r| {
                Ok(StoredSkillDraft {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    markdown_body: r.get(3)?,
                    trigger_summary: r.get(4)?,
                    step_count: r.get(5)?,
                    status: r.get(6)?,
                    created_at: r.get(7)?,
                })
            },
        )
        .ok()
    }

    pub fn update_skill_draft_status(&self, id: i64, status: &str) {
        let st = match status.trim() {
            "pending" | "approved" | "dismissed" => status.trim(),
            _ => return,
        };
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute(
                "UPDATE skill_drafts SET status = ?1 WHERE id = ?2",
                params![st, id],
            );
        }
    }

    pub fn delete_skill_draft(&self, id: i64) {
        if let Ok(conn) = self.conn.lock() {
            let _ = conn.execute("DELETE FROM skill_drafts WHERE id = ?1", params![id]);
        }
    }
}
