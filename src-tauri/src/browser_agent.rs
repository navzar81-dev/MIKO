use crate::browser;
use crate::config::LLMConfig;
use crate::guardrails;
use crate::llm;
use crate::memory::MemoryStore;
use serde::Deserialize;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};

const MAX_AGENT_STEPS: usize = 14;

#[derive(Debug, Clone, Deserialize)]
pub struct BrowserAgentStep {
    #[serde(default)]
    pub thought: String,
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub target: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub submit: bool,
    #[serde(default)]
    pub summary: String,
}

pub fn parse_agent_step_json(raw: &str) -> Result<BrowserAgentStep, String> {
    let t = raw.trim();
    let stripped = if let Some(rest) = t.strip_prefix("```json") {
        rest.trim().trim_end_matches("```").trim()
    } else if let Some(rest) = t.strip_prefix("```") {
        rest.trim().trim_end_matches("```").trim()
    } else {
        t
    };
    let candidate = if let (Some(start), Some(end)) = (stripped.find('{'), stripped.rfind('}')) {
        if end > start {
            &stripped[start..=end]
        } else {
            stripped
        }
    } else {
        stripped
    };
    serde_json::from_str::<BrowserAgentStep>(candidate)
        .map_err(|e| format!("Invalid browser agent JSON: {}", e))
}

pub fn is_sensitive_browser_action(action: &str, target: &str, snapshot_text: &str) -> Option<String> {
    if !action.trim().eq_ignore_ascii_case("click") {
        return None;
    }
    let clean_target = browser::strip_bidi_marks(target).trim().to_ascii_lowercase();
    let target_context = if clean_target.starts_with('@') {
        let prefix = format!("{} ", clean_target);
        snapshot_text
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with(&prefix))
            .map(|l| l.to_ascii_lowercase())
            .unwrap_or(clean_target)
    } else {
        clean_target
    };
    let blocked_terms = [
        "pay now",
        "complete payment",
        "confirm booking",
        "place order",
        "book now",
        "checkout",
        "delete account",
        "confirm purchase",
        "submit payment",
    ];
    blocked_terms
        .iter()
        .find(|term| target_context.contains(**term))
        .map(|term| {
            format!(
                "Paused before clicking sensitive action matching '{}'. Please confirm or click it yourself in MIKO Browser.",
                term
            )
        })
}

fn publish_canvas_if_rich(app: &AppHandle, goal: &str, summary: &str) {
    let trimmed = summary.trim();
    if trimmed.len() < 250 || !(trimmed.contains('|') || trimmed.contains("##")) {
        return;
    }
    let title: String = goal.chars().take(72).collect();
    let title = if title.trim().is_empty() {
        "MIKO Browser Report".to_string()
    } else {
        title
    };
    let artifact = json!({
        "title": title,
        "prompt": goal,
        "markdown": trimmed,
        "steps": ["browser_task"],
        "created_at": chrono::Local::now().format("%H:%M").to_string(),
    });
    if let Some(st) = app.try_state::<Arc<crate::AppState>>() {
        if let Ok(mut guard) = st.latest_workspace_artifact.lock() {
            *guard = Some(artifact.clone());
        }
    }
    let _ = app.emit("miko-event", json!({"event": "workspace_artifact", "data": artifact}));
    if let Some(ws_win) = app.get_webview_window("workspace") {
        let _ = ws_win.unminimize();
        let _ = ws_win.show();
        let _ = ws_win.set_focus();
    }
}

pub async fn run_browser_task(
    app: &AppHandle,
    goal: &str,
    start_url: Option<&str>,
    visible: bool,
    llm_cfg: &LLMConfig,
    memory: &MemoryStore,
    abort_actions: Arc<AtomicBool>,
) -> String {
    let clean_goal = goal.trim();
    if clean_goal.is_empty() {
        return "Error: browser_task goal cannot be empty.".to_string();
    }

    if let Some(u) = start_url.map(str::trim).filter(|s| !s.is_empty()) {
        if let Err(e) = browser::open_or_navigate(app, Some(u), visible) {
            return format!("Error opening MIKO Browser: {}", e);
        }
        let _ = browser::wait_for(app, None, Some(2200), None, None).await;
    } else if app.get_webview_window(browser::BROWSER_WINDOW_LABEL).is_none() {
        if let Err(e) = browser::open_or_navigate(app, None, visible) {
            return format!("Error opening MIKO Browser: {}", e);
        }
        let _ = browser::wait_for(app, None, Some(1500), None, None).await;
    } else if visible {
        let _ = browser::set_visibility(app, true);
    }

    let sys = "You are MIKO's dedicated visual Web Browser Agent controlling an isolated WebView2 browser.\n\
        Each turn you receive the current URL, `Visible Headers/Months`, a numbered `@ref` list of visible unoccluded interactive elements (matching `[N]` colored badges on the screenshot when visible), and recent action history.\n\
        Rules:\n\
        - ALWAYS prefer `@ref` targets (e.g. \"@14\") over raw text.\n\
        - Check `Visible Headers/Months` AND the `(in: ...)` section label before clicking calendar dates or traveller counts (Adults vs Children vs Infants).\n\
        - For travel sites (MakeMyTrip, Google Flights, Booking, Skyscanner), you may use `navigate` directly to a clean search URL when faster than clicking through calendars.\n\
        - Never repeat a click that produced no change. If stuck or a login/CAPTCHA/payment appears, use `ask_user`.\n\
        - When the goal is complete, use `extract` if you need full tables/text, then return `done` with a crisp Markdown summary (use `| ... |` tables for comparisons/itineraries/flights).\n\
        Reply ONLY with compact JSON: {\"thought\":\"short reason\",\"action\":\"click|type|navigate|scroll|wait|extract|done|ask_user\",\"target\":\"@12 or url or down\",\"text\":\"text for type\",\"submit\":false,\"summary\":\"final markdown or question\"}";

    let mut history: Vec<String> = Vec::new();
    let mut prev_hash: Option<u64> = None;
    let mut stall_count: usize = 0;
    let mut last_sig = String::new();
    let mut repeat_count: usize = 0;
    let mut recent_sigs: Vec<String> = Vec::new();

    for step_idx in 1..=MAX_AGENT_STEPS {
        if abort_actions.load(Ordering::SeqCst) {
            return "Browser task stopped by user.".to_string();
        }

        let snap = match browser::capture_som_snapshot(app, None, "", visible).await {
            Ok(s) => s,
            Err(e) => return format!("Error capturing MIKO Browser snapshot at step {}: {}", step_idx, e),
        };

        if let Some(ph) = prev_hash {
            if snap.state_hash == ph {
                stall_count += 1;
            } else {
                stall_count = 0;
            }
        }
        prev_hash = Some(snap.state_hash);

        if stall_count >= 4 {
            return format!(
                "Browser task paused at {} (page did not change after 4 consecutive actions). Recent steps: {}",
                snap.url,
                history.iter().rev().take(4).cloned().collect::<Vec<_>>().join(" | ")
            );
        }

        let wrapped_dom = guardrails::wrap_untrusted_tool_output("browser_inspect", &snap.text_summary, true);
        let stall_note = if stall_count >= 2 {
            format!("\nWARNING: The page state hash has NOT changed for {} steps! Try a different @ref, scroll, navigate directly to a search URL, or call `ask_user`.", stall_count)
        } else {
            String::new()
        };
        let hist_block = if history.is_empty() {
            "none yet".to_string()
        } else {
            history.iter().rev().take(8).rev().cloned().collect::<Vec<_>>().join("\n")
        };

        let user_prompt = format!(
            "Goal: {}\nTitle: {}\nStep: {}/{}\n{}\n\nRecent actions:\n{}\n\nCurrent browser snapshot:\n{}",
            clean_goal, snap.title, step_idx, MAX_AGENT_STEPS, stall_note, hist_block, wrapped_dom
        );
        let full_prompt = format!("{}\n\n{}", sys, user_prompt);

        let llm_res = if let Some(b64) = snap.screenshot_b64.as_deref() {
            llm::analyze_image_with_usage(llm_cfg, &full_prompt, b64).await
        } else {
            llm::complete_json_prompt_with_usage(llm_cfg, sys, &user_prompt).await
        };

        let (raw, usage) = match llm_res {
            Ok(pair) => pair,
            Err(e) => return format!("Browser agent LLM error at step {}: {}", step_idx, e),
        };
        memory.log_token_usage(
            &llm_cfg.provider,
            &llm_cfg.model,
            "browser_agent",
            usage.prompt_tokens,
            usage.output_tokens,
            usage.thoughts_tokens,
            1,
        );

        let step = match parse_agent_step_json(&raw) {
            Ok(s) => s,
            Err(e) => {
                history.push(format!("Step {}: parse error ({})", step_idx, e));
                continue;
            }
        };

        let action = step.action.trim().to_ascii_lowercase();
        let target = step.target.trim().to_string();
        if action == "done" {
            let final_text = if step.summary.trim().is_empty() {
                format!("Completed browser task on {}.", snap.url)
            } else {
                step.summary.trim().to_string()
            };
            publish_canvas_if_rich(app, clean_goal, &final_text);
            return final_text;
        }
        if action == "ask_user" {
            let msg = if step.summary.trim().is_empty() {
                step.thought.trim()
            } else {
                step.summary.trim()
            };
            return format!("Need your confirmation/input: {}", msg);
        }

        if let Some(reason) = is_sensitive_browser_action(&action, &target, &snap.text_summary) {
            return format!("Need your confirmation/input: {}", reason);
        }

        let sig = format!("{}|{}|{}", action, target, step.text);
        if sig == last_sig {
            repeat_count += 1;
        } else {
            last_sig = sig.clone();
            repeat_count = 1;
        }
        recent_sigs.push(sig);
        let oscillating = recent_sigs.len() >= 4
            && recent_sigs[recent_sigs.len() - 1] == recent_sigs[recent_sigs.len() - 3]
            && recent_sigs[recent_sigs.len() - 2] == recent_sigs[recent_sigs.len() - 4];
        if repeat_count >= 3 || oscillating {
            return format!(
                "Browser task stopped to prevent a loop on {} (repeated/oscillating action '{} {}').",
                snap.url, action, target
            );
        }

        let outcome = match action.as_str() {
            "click" => browser::click_element(app, None, &target).await,
            "type" => browser::type_into_element(app, None, &target, &step.text, step.submit).await,
            "navigate" => match browser::open_or_navigate(app, Some(&target), visible) {
                Ok(msg) => {
                    let _ = browser::wait_for(app, None, Some(2200), None, None).await;
                    Ok(msg)
                }
                Err(e) => Err(e),
            },
            "scroll" => {
                // Scrolling intentionally changes view; don't penalize stall counter as harshly
                stall_count = stall_count.saturating_sub(1);
                browser::scroll_page(app, None, if target.is_empty() { "down" } else { &target }).await
            }
            "wait" => {
                stall_count = stall_count.saturating_sub(1);
                let ms = target.parse::<u64>().ok().or(Some(1500));
                browser::wait_for(app, None, ms, None, None).await
            }
            "extract" => {
                stall_count = stall_count.saturating_sub(1);
                let mode = if target.is_empty() { "all" } else { &target };
                browser::extract_page(app, None, mode)
                    .await
                    .map(|s| s.chars().take(3000).collect())
            }
            other => Err(format!("Unsupported action '{}'", other)),
        };

        match outcome {
            Ok(msg) => history.push(format!("Step {}: {} '{}' -> {}", step_idx, action, target, msg.chars().take(220).collect::<String>())),
            Err(err) => history.push(format!("Step {}: {} '{}' FAILED -> {}", step_idx, action, target, err.chars().take(220).collect::<String>())),
        }
    }

    format!(
        "Browser task reached max {} steps without finishing. Recent steps: {}",
        MAX_AGENT_STEPS,
        history.iter().rev().take(4).cloned().collect::<Vec<_>>().join(" | ")
    )
}
