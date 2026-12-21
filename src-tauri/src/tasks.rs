use serde::{Deserialize, Serialize};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TaskItem {
    pub id: String,
    pub title: String,
    pub status: String, // "queued" | "running" | "done" | "failed" | "stopped"
    pub detail: String,
    pub started_at_ms: Option<u64>,
    pub finished_at_ms: Option<u64>,
    pub duration_ms: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TaskListSnapshot {
    pub run_id: u64,
    pub prompt: String,
    pub mode: String, // "auto" | "planned"
    pub started_at_ms: u64,
    pub finished_at_ms: Option<u64>,
    pub tasks: Vec<TaskItem>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn normalize_status(raw: &str) -> String {
    match raw.trim().to_ascii_lowercase().as_str() {
        "running" | "in_progress" | "active" => "running".to_string(),
        "done" | "completed" | "complete" | "success" => "done".to_string(),
        "failed" | "error" => "failed".to_string(),
        "stopped" | "cancelled" | "canceled" => "stopped".to_string(),
        _ => "queued".to_string(),
    }
}

fn is_terminal(status: &str) -> bool {
    matches!(status, "done" | "failed" | "stopped")
}

fn clip_chars(s: &str, max: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_string()
    } else {
        let mut out: String = trimmed.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

pub struct TaskTracker {
    run_id: u64,
    next_seq: u64,
    prompt: String,
    mode: String,
    started_at_ms: u64,
    finished_at_ms: Option<u64>,
    tasks: Vec<TaskItem>,
}

impl Default for TaskTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl TaskTracker {
    pub fn new() -> Self {
        Self {
            run_id: 0,
            next_seq: 1,
            prompt: String::new(),
            mode: "auto".to_string(),
            started_at_ms: 0,
            finished_at_ms: None,
            tasks: Vec::new(),
        }
    }

    pub fn snapshot(&self) -> TaskListSnapshot {
        TaskListSnapshot {
            run_id: self.run_id,
            prompt: self.prompt.clone(),
            mode: self.mode.clone(),
            started_at_ms: self.started_at_ms,
            finished_at_ms: self.finished_at_ms,
            tasks: self.tasks.clone(),
        }
    }

    pub fn begin_run(&mut self, prompt: &str) -> TaskListSnapshot {
        self.run_id = self.run_id.saturating_add(1);
        self.next_seq = 1;
        self.prompt = clip_chars(prompt, 140);
        self.mode = "auto".to_string();
        self.started_at_ms = now_ms();
        self.finished_at_ms = None;
        self.tasks.clear();
        self.snapshot()
    }

    pub fn set_planned_tasks(
        &mut self,
        incoming: Vec<(String, String, String)>,
    ) -> TaskListSnapshot {
        let now = now_ms();
        if self.run_id == 0 {
            self.run_id = 1;
            self.started_at_ms = now;
        }
        self.mode = "planned".to_string();
        let prev = std::mem::take(&mut self.tasks);
        let mut next_tasks: Vec<TaskItem> = Vec::with_capacity(incoming.len());

        for (idx, (raw_id, raw_title, raw_status)) in incoming.into_iter().enumerate() {
            let title = clip_chars(&raw_title, 110);
            if title.is_empty() {
                continue;
            }
            let id = if raw_id.trim().is_empty() {
                format!("task-{}", idx + 1)
            } else {
                raw_id.trim().to_string()
            };
            let status = normalize_status(&raw_status);

            let matched = prev
                .iter()
                .find(|p| p.id == id || p.title.eq_ignore_ascii_case(&title));

            let (detail, started_at_ms, finished_at_ms, duration_ms) = if let Some(p) = matched {
                match status.as_str() {
                    "running" => {
                        let start = if p.status == "running" {
                            p.started_at_ms.unwrap_or(now)
                        } else {
                            now
                        };
                        (p.detail.clone(), Some(start), None, None)
                    }
                    s if is_terminal(s) => {
                        if is_terminal(&p.status) {
                            (
                                String::new(),
                                p.started_at_ms,
                                p.finished_at_ms.or(Some(now)),
                                p.duration_ms.or_else(|| {
                                    p.started_at_ms.map(|st| now.saturating_sub(st))
                                }),
                            )
                        } else {
                            let start = p.started_at_ms.unwrap_or(now);
                            (
                                String::new(),
                                Some(start),
                                Some(now),
                                Some(now.saturating_sub(start)),
                            )
                        }
                    }
                    _ => (String::new(), None, None, None),
                }
            } else {
                match status.as_str() {
                    "running" => (String::new(), Some(now), None, None),
                    s if is_terminal(s) => (String::new(), Some(now), Some(now), Some(0)),
                    _ => (String::new(), None, None, None),
                }
            };

            next_tasks.push(TaskItem {
                id,
                title,
                status,
                detail,
                started_at_ms,
                finished_at_ms,
                duration_ms,
            });
        }

        self.tasks = next_tasks;
        let all_terminal = !self.tasks.is_empty()
            && self.tasks.iter().all(|t| is_terminal(&t.status));
        self.finished_at_ms = if all_terminal { Some(now) } else { None };
        self.snapshot()
    }

    pub fn record_tool_start(
        &mut self,
        tool_name: &str,
        title: &str,
    ) -> Option<(String, TaskListSnapshot)> {
        if tool_name == "update_task_list" {
            return None;
        }
        let now = now_ms();
        let clean_title = clip_chars(title, 72);
        if self.mode == "planned" {
            let task = self.tasks.iter_mut().find(|t| t.status == "running")?;
            task.detail = clean_title;
            let id = task.id.clone();
            return Some((id, self.snapshot()));
        }

        if self.run_id == 0 {
            self.run_id = 1;
            self.started_at_ms = now;
        }
        let id = format!("auto-{}", self.next_seq);
        self.next_seq = self.next_seq.saturating_add(1);
        self.finished_at_ms = None;
        self.tasks.push(TaskItem {
            id: id.clone(),
            title: clean_title,
            status: "running".to_string(),
            detail: String::new(),
            started_at_ms: Some(now),
            finished_at_ms: None,
            duration_ms: None,
        });
        Some((id, self.snapshot()))
    }

    pub fn record_tool_finish(
        &mut self,
        task_id: &str,
        ok: bool,
        stopped: bool,
    ) -> TaskListSnapshot {
        let now = now_ms();
        if let Some(task) = self.tasks.iter_mut().find(|t| t.id == task_id) {
            if self.mode == "planned" {
                task.detail.clear();
                if stopped {
                    let start = task.started_at_ms.unwrap_or(now);
                    task.status = "stopped".to_string();
                    task.finished_at_ms = Some(now);
                    task.duration_ms = Some(now.saturating_sub(start));
                }
            } else {
                let start = task.started_at_ms.unwrap_or(now);
                task.status = if stopped {
                    "stopped"
                } else if ok {
                    "done"
                } else {
                    "failed"
                }
                .to_string();
                task.finished_at_ms = Some(now);
                task.duration_ms = Some(now.saturating_sub(start));
            }
        }
        self.snapshot()
    }

    pub fn finish_run(&mut self, stopped: bool) -> Option<TaskListSnapshot> {
        if self.tasks.is_empty() {
            return None;
        }
        let now = now_ms();
        for task in &mut self.tasks {
            if task.status == "running" {
                let start = task.started_at_ms.unwrap_or(now);
                task.status = if stopped { "stopped" } else { "done" }.to_string();
                task.detail.clear();
                task.finished_at_ms = Some(now);
                task.duration_ms = Some(now.saturating_sub(start));
            } else if stopped && task.status == "queued" {
                task.status = "stopped".to_string();
                task.detail.clear();
                task.finished_at_ms = Some(now);
                task.duration_ms = Some(0);
            }
        }
        self.finished_at_ms = Some(now);
        Some(self.snapshot())
    }

    pub fn clear(&mut self) -> TaskListSnapshot {
        self.prompt.clear();
        self.mode = "auto".to_string();
        self.started_at_ms = 0;
        self.finished_at_ms = None;
        self.tasks.clear();
        self.snapshot()
    }
}

pub fn emit_task_list(app: &AppHandle, snap: &TaskListSnapshot) {
    let _ = app.emit(
        "miko-event",
        json!({ "event": "task_list_updated", "data": snap }),
    );
}
