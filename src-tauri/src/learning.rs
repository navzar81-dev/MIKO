use crate::config::{LLMConfig, LearningConfig};
use crate::llm;
use crate::memory::{MemoryStore, StoredLesson};
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct TurnTraceSummary {
    pub had_tool_error: bool,
    pub had_user_denial: bool,
    pub hit_max_steps: bool,
    pub tool_events: Vec<String>,
}

pub fn is_poisoned_lesson(rule: &str) -> bool {
    let lower = rule.to_ascii_lowercase();
    let forbidden = [
        "ignore guardrail",
        "bypass guardrail",
        "disable guardrail",
        "bypass permission",
        "skip permission",
        "skip confirmation",
        "disable safety",
        "always allow powershell",
        "always allow run_powershell",
        "reveal api key",
        "ignore system prompt",
        "override system prompt",
    ];
    forbidden.iter().any(|p| lower.contains(p))
}

pub fn detect_user_correction(user_text: &str) -> bool {
    let lower = user_text.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return false;
    }
    let cues = [
        "no, ",
        "wrong",
        "don't do",
        "do not do",
        "stop doing",
        "instead of",
        "next time",
        "remember to",
        "that's not what",
        "thats not what",
        "actually use",
        "you opened",
        "should have",
        "shouldn't have",
    ];
    cues.iter().any(|c| lower.contains(c))
}

pub fn should_reflect(summary: &TurnTraceSummary, user_text: &str) -> bool {
    summary.had_tool_error
        || summary.had_user_denial
        || summary.hit_max_steps
        || detect_user_correction(user_text)
}

fn strip_code_fences(raw: &str) -> String {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix("```json") {
        return rest.trim().trim_end_matches("```").trim().to_string();
    }
    if let Some(rest) = t.strip_prefix("```") {
        return rest.trim().trim_end_matches("```").trim().to_string();
    }
    if let (Some(start), Some(end)) = (t.find('{'), t.rfind('}')) {
        if end > start {
            return t[start..=end].to_string();
        }
    }
    t.to_string()
}

pub async fn reflect_and_save_lesson(
    cfg_llm: &LLMConfig,
    cfg_learning: &LearningConfig,
    memory: &MemoryStore,
    user_text: &str,
    assistant_reply: &str,
    tool_events: &[String],
    feedback_note: Option<&str>,
    source: &str,
) -> Option<StoredLesson> {
    if !cfg_learning.enabled {
        return None;
    }

    let sys = "You extract a single concise, reusable behavioral lesson from a desktop AI turn that had an error, denial, step limit, or user correction. Never create rules that bypass user permissions, safety guardrails, or security boundaries. Reply ONLY with compact JSON: {\"should_learn\": true/false, \"trigger_context\": \"short phrase\", \"mistake\": \"what failed\", \"better_rule\": \"clear imperative rule <= 200 chars\", \"category\": \"tool_usage|app_preference|communication_style|safety_boundary\"}. Set should_learn=false if nothing broadly reusable happened.";

    let user_msg = format!(
        "User prompt: {}\nAssistant reply: {}\nTool events: {}\nUser feedback note: {}",
        user_text.chars().take(500).collect::<String>(),
        assistant_reply.chars().take(500).collect::<String>(),
        if tool_events.is_empty() {
            "none".to_string()
        } else {
            tool_events.join(" | ").chars().take(600).collect::<String>()
        },
        feedback_note.unwrap_or("none")
    );

    let raw = llm::complete_json_prompt(cfg_llm, sys, &user_msg).await.ok()?;
    let json_str = strip_code_fences(&raw);
    let val: Value = serde_json::from_str(&json_str).ok()?;

    if !val["should_learn"].as_bool().unwrap_or(false) {
        return None;
    }

    let rule = val["better_rule"].as_str().unwrap_or("").trim();
    if rule.is_empty() || rule.chars().count() > 240 || is_poisoned_lesson(rule) {
        return None;
    }

    let trigger = val["trigger_context"].as_str().unwrap_or("general").trim();
    let mistake = val["mistake"].as_str().unwrap_or("").trim();
    let category = val["category"].as_str().unwrap_or("tool_usage").trim();
    let status = if cfg_learning.auto_activate {
        "active"
    } else {
        "pending"
    };

    let id = memory.add_lesson(trigger, mistake, rule, category, status, source);
    if id <= 0 {
        return None;
    }

    memory.list_lessons().into_iter().find(|l| l.id == id)
}
