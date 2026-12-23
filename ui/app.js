const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const root = document.getElementById("root");
const notchPill = document.getElementById("notch-pill");
const drawer = document.getElementById("drawer");
const messagesEl = document.getElementById("messages");
const drawerTaskPanelEl = document.getElementById("drawer-task-panel");
const drawerTaskPanel = window.MikoTaskPanel
  ? window.MikoTaskPanel.create({
      container: drawerTaskPanelEl,
      variant: "drawer",
      onStop: () => invoke("stop_task"),
      onClear: () => invoke("clear_task_list"),
    })
  : null;
const toolStatusEl = document.getElementById("tool-status");
const toolStatusTextEl = document.getElementById("tool-status-text");
const promptInput = document.getElementById("prompt-input");
const modelBadge = document.getElementById("model-badge");
const ttsToggleBtn = document.getElementById("btn-tts-toggle");
const themeToggleBtn = document.getElementById("btn-theme-toggle");
const thinkingBtn = document.getElementById("btn-thinking");
const micBtn = document.getElementById("btn-mic");
const sendBtn = document.getElementById("btn-send");
const statusStopBtn = document.getElementById("btn-status-stop");

const chatView = document.getElementById("chat-view");
const settingsView = document.getElementById("settings-view");
const setupView = document.getElementById("setup-view");
const drawerUpdateBar = document.getElementById("drawer-update-bar");
const drawerUpdateText = document.getElementById("drawer-update-text");
const drawerUpdateBtn = document.getElementById("btn-drawer-update");
const bootBadge = document.getElementById("boot-badge");

let expanded = false;
let currentConfig = null;
let ttsReplyEnabled = true;
let themeMode = "dark";
let lastPromptText = "";
let isBusy = false;
let streamingBubble = null;
let bootCountdownTimer = null;
let bootHideTimer = null;
let bootIsReady = false;

function showBootBadge(text, mode = "warming") {
  if (!bootBadge) return;
  bootBadge.textContent = text;
  bootBadge.classList.remove("hidden", "ready", "warn");
  if (mode === "ready") bootBadge.classList.add("ready");
  if (mode === "warn") bootBadge.classList.add("warn");
}

function finishBootReady(wakeEnabled = true) {
  bootIsReady = true;
  clearInterval(bootCountdownTimer);
  clearTimeout(bootHideTimer);
  setEyeState("idle");
  showBootBadge(wakeEnabled ? "Ready" : "Mic off", "ready");
  bootHideTimer = setTimeout(() => {
    bootBadge?.classList.add("hidden");
  }, 1400);
}

function startBootCountdown() {
  if (!bootBadge || bootIsReady) return;
  let secs = 3;
  setEyeState("booting");
  showBootBadge(`Starting ${secs}s`, "warming");
  clearInterval(bootCountdownTimer);
  bootCountdownTimer = setInterval(() => {
    if (bootIsReady) {
      clearInterval(bootCountdownTimer);
      return;
    }
    secs -= 1;
    if (secs > 0) {
      showBootBadge(`Starting ${secs}s`, "warming");
    } else {
      clearInterval(bootCountdownTimer);
      showBootBadge("Warming mic...", "warming");
    }
  }, 1000);
}

function clearStreamingBubble() {
  if (streamingBubble) {
    streamingBubble.remove();
    streamingBubble = null;
  }
}

function syncComposerBusy(busy) {
  isBusy = Boolean(busy);
  if (!sendBtn) return;
  sendBtn.classList.toggle("is-stop", isBusy);
  setBtnIcon(sendBtn, isBusy ? "#i-stop" : "#i-arrow-up");
  const label = isBusy ? "Stop current task (Esc)" : "Send message";
  sendBtn.title = label;
  sendBtn.setAttribute("aria-label", label);
}

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

const FRIENDLY_ACTION_NAMES = {
  read_file: "Reading a file",
  write_file: "Saving a file",
  list_dir: "Browsing folder",
  run_powershell: "Running system command",
  search_web: "Searching the web",
  fetch_webpage: "Reading a webpage",
  open_app_or_url: "Opening app or link",
  get_system_info: "Checking PC health",
  clipboard_read: "Reading clipboard",
  clipboard_write: "Copying to clipboard",
  load_skill: "Reading skill guide",
  save_memory: "Saving memory",
  search_memory: "Searching memory",
  see_screen: "Looking at your screen",
  play_music: "Playing music",
  media_control: "Controlling media",
  list_windows: "Checking open apps",
  list_displays: "Checking displays",
  focus_window: "Switching window",
  manage_window: "Arranging window",
  wait_ms: "Waiting briefly",
  wait_for_ui: "Waiting for UI",
  list_browser_tabs: "Checking browser tabs",
  switch_browser_tab: "Switching browser tab",
  navigate_browser_tab: "Opening link in existing tab",
  close_browser_tab: "Closing browser tab",
  ui_inspect: "Inspecting app controls",
  ui_click: "Clicking app control",
  mouse_click: "Clicking on screen",
  mouse_drag: "Dragging on screen",
  mouse_scroll: "Scrolling screen",
  type_text: "Typing text",
  type_into_field: "Typing into field",
  press_hotkey: "Pressing shortcut",
  word_write_draft: "Writing in Microsoft Word",
  draw_on_screen: "Drawing on screen overlay",
  track_faces_on_screen: "Tracking faces on screen",
  clear_screen_overlay: "Clearing screen overlay",
};

function friendlyActionText(name) {
  if (FRIENDLY_ACTION_NAMES[name]) return FRIENDLY_ACTION_NAMES[name];
  if (String(name).startsWith("mcp_")) return `Running ${name.slice(4).replace(/_/g, " ")}`;
  return `Running ${name.replace(/_/g, " ")}`;
}

function setBtnIcon(btn, symbolId) {
  const useEl = btn?.querySelector("use");
  if (useEl) useEl.setAttribute("href", symbolId);
}

const VALID_PILL_THEMES = new Set([
  "obsidian",
  "sapphire",
  "emerald",
  "pearl",
  "titanium",
  "amethyst",
  "coral",
  "copper",
  "teal",
  "sakura",
  "cyber",
  "sage",
]);
const LIGHT_PILL_THEMES = new Set(["pearl", "titanium", "sakura"]);

function applyPillTheme(themeId) {
  if (!notchPill) return;
  const id = VALID_PILL_THEMES.has(themeId) ? themeId : "obsidian";
  Array.from(notchPill.classList)
    .filter((c) => c.startsWith("pill-theme-"))
    .forEach((c) => notchPill.classList.remove(c));
  notchPill.classList.add(`pill-theme-${id}`);
  notchPill.classList.toggle("pill-light", LIGHT_PILL_THEMES.has(id));
}

function applyTheme(mode) {
  themeMode = mode === "light" ? "light" : "dark";
  document.body.classList.toggle("theme-light", themeMode === "light");
  setBtnIcon(themeToggleBtn, themeMode === "light" ? "#i-sun" : "#i-moon");
  const label = themeMode === "light" ? "Light mode (click for Dark)" : "Dark mode (click for Light)";
  themeToggleBtn.title = label;
  themeToggleBtn.setAttribute("aria-label", label);
}

function syncTtsButton() {
  setBtnIcon(ttsToggleBtn, ttsReplyEnabled ? "#i-vol" : "#i-vol-off");
  ttsToggleBtn.classList.toggle("active", ttsReplyEnabled);
  const label = ttsReplyEnabled ? "Voice replies on" : "Voice replies muted";
  ttsToggleBtn.title = label;
  ttsToggleBtn.setAttribute("aria-label", label);
}

function setEyeState(state) {
  Array.from(root.classList)
    .filter((c) => c.startsWith("state-"))
    .forEach((c) => root.classList.remove(c));
  root.classList.add(`state-${state}`);
}

function applyDrawerLayout(layout) {
  if (!layout) return;
  root.classList.toggle("drawer-up", Boolean(layout.open_up));
  root.classList.remove("align-left", "align-center", "align-right");
  const align = layout.align === "left" || layout.align === "right" ? layout.align : "center";
  root.classList.add(`align-${align}`);
}

async function setExpanded(next) {
  expanded = next;
  drawer.classList.toggle("hidden", !expanded);
  const layout = await invoke("set_expanded", { expanded });
  if (expanded) {
    applyDrawerLayout(layout);
    setTimeout(() => promptInput.focus(), 50);
  } else {
    root.classList.remove("drawer-up", "align-left", "align-center", "align-right");
  }
}

function createSvgIcon(symbolId, cls = "ico ico-xs") {
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("class", cls);
  const use = document.createElementNS("http://www.w3.org/2000/svg", "use");
  use.setAttribute("href", symbolId);
  svg.appendChild(use);
  return svg;
}

function appendMessage(role, text, meta = {}) {
  if (window.MikoMarkdown) {
    window.MikoMarkdown.bindInteractions(messagesEl, invoke);
  }
  if (role === "assistant") {
    const wrap = document.createElement("div");
    wrap.className = "msg-wrap";

    if (Array.isArray(meta.steps) && meta.steps.length > 0) {
      const det = document.createElement("details");
      det.className = "msg-steps";
      const sum = document.createElement("summary");
      sum.textContent = `${meta.steps.length} step${meta.steps.length === 1 ? "" : "s"} completed`;
      det.appendChild(sum);
      const ul = document.createElement("ul");
      for (const st of meta.steps) {
        const li = document.createElement("li");
        li.textContent = friendlyActionText(st);
        ul.appendChild(li);
      }
      det.appendChild(ul);
      wrap.appendChild(det);
    }

    const div = document.createElement("div");
    div.className = "msg assistant";
    if (window.MikoMarkdown) {
      div.innerHTML = window.MikoMarkdown.render(text);
    } else {
      div.textContent = text;
    }
    wrap.appendChild(div);

    if (meta.trackFeedback) {
      const fbBar = document.createElement("div");
      fbBar.className = "msg-feedback";

      const upBtn = document.createElement("button");
      upBtn.type = "button";
      upBtn.className = "fb-btn";
      upBtn.title = "Helpful response";
      upBtn.setAttribute("aria-label", "Helpful response");
      upBtn.appendChild(createSvgIcon("#i-thumb-up"));

      const downBtn = document.createElement("button");
      downBtn.type = "button";
      downBtn.className = "fb-btn";
      downBtn.title = "Not helpful — teach MIKO";
      downBtn.setAttribute("aria-label", "Not helpful — teach MIKO");
      downBtn.appendChild(createSvgIcon("#i-thumb-down"));

      const copyBtn = document.createElement("button");
      copyBtn.type = "button";
      copyBtn.className = "msg-action-pill";
      copyBtn.title = "Copy response Markdown";
      copyBtn.appendChild(createSvgIcon("#i-copy"));
      const copyLabel = document.createElement("span");
      copyLabel.textContent = "Copy";
      copyBtn.appendChild(copyLabel);
      copyBtn.addEventListener("click", async () => {
        try {
          await navigator.clipboard.writeText(text);
          copyLabel.textContent = "Copied";
          setTimeout(() => { copyLabel.textContent = "Copy"; }, 1400);
        } catch (_) {}
      });

      const isRich = Boolean(meta.rich) || (window.MikoMarkdown && window.MikoMarkdown.isRichReport(text));
      const wsBtn = document.createElement("button");
      wsBtn.type = "button";
      wsBtn.className = isRich ? "msg-action-pill primary-subtle" : "msg-action-pill";
      wsBtn.title = "Open formatted report in MIKO Workspace";
      wsBtn.appendChild(createSvgIcon("#i-expand"));
      const wsLabel = document.createElement("span");
      wsLabel.textContent = isRich ? "Open Report" : "Workspace";
      wsBtn.appendChild(wsLabel);
      const promptForTurn = meta.prompt || lastPromptText || "";
      wsBtn.addEventListener("click", () => {
        invoke("open_workspace", {
          artifact: {
            title: (promptForTurn || "MIKO Report").slice(0, 72),
            prompt: promptForTurn,
            markdown: text,
            steps: Array.isArray(meta.steps) ? meta.steps : [],
            created_at: new Date().toISOString(),
          },
          collapseDrawer: false,
        }).catch(() => {});
      });

      upBtn.addEventListener("click", async () => {
        fbBar.classList.add("voted");
        upBtn.classList.add("voted-up");
        upBtn.disabled = true;
        downBtn.disabled = true;
        await invoke("submit_feedback", {
          promptText: promptForTurn,
          replyText: text,
          helpful: true,
          correctionNote: null,
        });
      });

      downBtn.addEventListener("click", () => {
        fbBar.classList.add("voted");
        downBtn.classList.add("voted-down");
        upBtn.disabled = true;
        downBtn.disabled = true;

        const noteRow = document.createElement("div");
        noteRow.className = "fb-note-row";
        const inp = document.createElement("input");
        inp.type = "text";
        inp.placeholder = "What should MIKO do instead? (optional)";
        const saveBtn = document.createElement("button");
        saveBtn.type = "button";
        saveBtn.className = "primary";
        saveBtn.textContent = "Learn";

        const sendCorrection = async () => {
          const note = inp.value.trim();
          noteRow.remove();
          await invoke("submit_feedback", {
            promptText: promptForTurn,
            replyText: text,
            helpful: false,
            correctionNote: note || null,
          });
        };

        saveBtn.addEventListener("click", sendCorrection);
        inp.addEventListener("keydown", (ev) => {
          if (ev.key === "Enter") sendCorrection();
        });

        noteRow.appendChild(inp);
        noteRow.appendChild(saveBtn);
        wrap.appendChild(noteRow);
        inp.focus();
      });

      fbBar.appendChild(upBtn);
      fbBar.appendChild(downBtn);
      fbBar.appendChild(copyBtn);
      fbBar.appendChild(wsBtn);
      wrap.appendChild(fbBar);
    }
    messagesEl.appendChild(wrap);
  } else {
    const div = document.createElement("div");
    div.className = `msg ${role}`;
    div.textContent = text;
    messagesEl.appendChild(div);
  }
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

async function refreshStatus() {
  const st = await invoke("get_status");
  const shortModel = String(st.model || "").split("/").pop() || st.model;
  modelBadge.textContent = shortModel;
  modelBadge.title = `v${st.version || "1.3.0"} · ${st.provider}:${st.model} · ${st.skills_count} skills`;
}

async function init() {
  startBootCountdown();
  await refreshStatus();
  currentConfig = await invoke("get_config");
  ttsReplyEnabled = Boolean(currentConfig.voice?.tts_enabled ?? true);
  applyTheme(currentConfig.ui?.theme_mode || "dark");
  applyPillTheme(currentConfig.ui?.pill_theme || "obsidian");
  syncExecModeBar(currentConfig.permissions?.execution_mode || "drive");
  syncTtsButton();
  try {
    const boot = await invoke("get_boot_status");
    if (boot?.ready || boot?.wake_enabled === false) {
      finishBootReady(boot?.wake_enabled !== false);
    }
  } catch (_) {}
  try {
    const taskSnap = await invoke("get_task_list");
    drawerTaskPanel?.update(taskSnap);
  } catch (_) {}
  if (!currentConfig.setup_completed) {
    openSetupWizard();
  }
}

listen("miko-event", (e) => {
  const { event, data } = e.payload;
  if (event === "state") {
    setEyeState(data.state);
    const busy = data.state === "thinking" || data.state === "acting" || data.state === "speaking";
    syncComposerBusy(busy);
    if (data.state === "idle") {
      toolStatusEl.classList.add("hidden");
      clearStreamingBubble();
    }
    const isSpeaking = data.state === "speaking";
    setBtnIcon(micBtn, isSpeaking ? "#i-stop" : "#i-mic");
    micBtn.title = isSpeaking ? "Stop speaking (Esc)" : "Voice command";
    micBtn.setAttribute("aria-label", micBtn.title);
  } else if (event === "task_stopped") {
    syncComposerBusy(false);
    toolStatusEl.classList.add("hidden");
    clearStreamingBubble();
    appendMessage("assistant", "Stopped the current task.");
  } else if (event === "boot_status" && data) {
    if (data.ready || data.wake_enabled === false) {
      finishBootReady(data.wake_enabled !== false);
    } else if (data.label && data.label !== "Warming mic...") {
      clearInterval(bootCountdownTimer);
      clearTimeout(bootHideTimer);
      setEyeState("idle");
      showBootBadge("Mic issue", "warn");
      if (bootBadge) bootBadge.title = String(data.label);
      bootHideTimer = setTimeout(() => bootBadge?.classList.add("hidden"), 4000);
    }
  } else if (event === "conversation_mode") {
    micBtn.classList.toggle("active", Boolean(data.active));
  } else if (event === "wake") {
    notchPill.classList.add("wake-flash");
    setTimeout(() => notchPill.classList.remove("wake-flash"), 650);
    setEyeState("listening");
    setExpanded(true);
    if (!data?.remainder) {
      toolStatusTextEl.textContent = "Listening — speak now...";
      toolStatusEl.classList.remove("hidden");
    }
  } else if (event === "user_transcript") {
    appendMessage("user", data.text);
  } else if (event === "user_prompt_synced") {
    if (data?.text && data?.source !== "drawer") {
      lastPromptText = data.text;
      appendMessage("user", data.text);
    }
  } else if (event === "tool_call") {
    setEyeState("acting");
    clearStreamingBubble();
    toolStatusTextEl.textContent = `${friendlyActionText(data.name)}...`;
    toolStatusEl.classList.remove("hidden");
  } else if (event === "task_list_updated") {
    drawerTaskPanel?.update(data);
  } else if (event === "llm_status" && data?.body) {
    if (String(data.title || "").includes("Retrying")) {
      toolStatusTextEl.textContent = String(data.body);
      toolStatusEl.classList.remove("hidden");
    }
  } else if (event === "reply_chunk") {
    const chunkText = String(data?.text || "");
    if (chunkText) {
      toolStatusEl.classList.add("hidden");
      if (!streamingBubble) {
        streamingBubble = document.createElement("div");
        streamingBubble.className = "msg assistant streaming";
        messagesEl.appendChild(streamingBubble);
      }
      streamingBubble.textContent = chunkText;
      messagesEl.scrollTop = messagesEl.scrollHeight;
    }
  } else if (event === "reply") {
    toolStatusEl.classList.add("hidden");
    clearStreamingBubble();
    appendMessage("assistant", data.text, {
      trackFeedback: true,
      prompt: data.prompt || lastPromptText,
      steps: Array.isArray(data.steps) ? data.steps : [],
      rich: Boolean(data.rich),
    });
  } else if (event === "drawer_collapsed") {
    expanded = false;
    drawer.classList.add("hidden");
    root.classList.remove("drawer-up", "align-left", "align-center", "align-right");
  } else if (event === "thinking_toggled" && thinkingBtn) {
    const open = Boolean(data?.open);
    thinkingBtn.classList.toggle("active", open);
    const label = open ? "Hide Thinking (Ctrl+Shift+T)" : "Show Thinking (Ctrl+Shift+T)";
    thinkingBtn.title = label;
    thinkingBtn.setAttribute("aria-label", label);
  } else if (event === "error") {
    toolStatusEl.classList.add("hidden");
    clearStreamingBubble();
    appendMessage("error", data.message);
  } else if (event === "theme_changed") {
    applyTheme(data);
  } else if (event === "config_updated" && data) {
    currentConfig = data;
    ttsReplyEnabled = Boolean(currentConfig.voice?.tts_enabled ?? true);
    syncTtsButton();
    applyTheme(currentConfig.ui?.theme_mode || "dark");
    applyPillTheme(currentConfig.ui?.pill_theme || "obsidian");
    syncExecModeBar(currentConfig.permissions?.execution_mode || "drive");
    refreshStatus();
  } else if (event === "toggle_hotkey") {
    setExpanded(!expanded);
  } else if (event === "update_available" && data?.version) {
    if (drawerUpdateText) drawerUpdateText.textContent = `MIKO v${data.version} ready`;
    drawerUpdateBar?.classList.remove("hidden");
  } else if (event === "update_downloading") {
    if (drawerUpdateBtn) {
      drawerUpdateBtn.disabled = true;
      drawerUpdateBtn.textContent = "Updating...";
    }
  } else if (event === "scheduled_job_result" && data?.reply) {
    const tag = data.missed_mins > 0 ? ` (catch-up +${data.missed_mins}m)` : "";
    appendMessage("assistant", `[Schedule: ${data.name}${tag}]\n${data.reply}`);
  } else if (event === "skill_draft_created" && data?.name) {
    appendMessage("assistant", `Workflow completed cleanly. Drafted reusable skill "${data.name}" (${data.step_count} steps) — review & approve it in Dashboard → Skills & Playbooks.`);
  }
});

drawerUpdateBtn?.addEventListener("click", async () => {
  drawerUpdateBtn.disabled = true;
  drawerUpdateBtn.textContent = "Updating...";
  try {
    await invoke("install_update");
  } catch (err) {
    appendMessage("error", `Update failed: ${err}`);
    drawerUpdateBtn.disabled = false;
    drawerUpdateBtn.textContent = "Update";
  }
});

async function sendPromptText(raw) {
  const text = String(raw || "").trim();
  if (!text) return;
  lastPromptText = text;
  appendMessage("user", text);
  await invoke("send_prompt", { text, speak: ttsReplyEnabled, source: "drawer" });
}

async function sendPrompt() {
  const text = promptInput.value.trim();
  if (!text) return;
  promptInput.value = "";
  await sendPromptText(text);
}

// Dragging on pill
let isDragging = false;
let didMove = false;
let lastX = 0;
let lastY = 0;
let accumX = 0;
let accumY = 0;

notchPill.addEventListener("mousedown", (e) => {
  if (e.button !== 0) return;
  isDragging = true;
  didMove = false;
  lastX = e.screenX;
  lastY = e.screenY;
  accumX = 0;
  accumY = 0;
});

window.addEventListener("mousemove", (e) => {
  if (!isDragging) return;
  const dx = e.screenX - lastX;
  const dy = e.screenY - lastY;
  lastX = e.screenX;
  lastY = e.screenY;
  accumX += Math.abs(dx);
  accumY += Math.abs(dy);
  if (accumX > 4 || accumY > 4) {
    didMove = true;
    notchPill.classList.add("dragging");
  }
  if (didMove && (dx !== 0 || dy !== 0)) {
    invoke("move_by", { dx, dy });
  }
});

window.addEventListener("mouseup", () => {
  if (!isDragging) return;
  isDragging = false;
  notchPill.classList.remove("dragging");
});

const pillCloseBtn = document.getElementById("btn-pill-close");
pillCloseBtn.addEventListener("mousedown", (e) => e.stopPropagation());
pillCloseBtn.addEventListener("click", (e) => {
  e.stopPropagation();
  invoke("quit_app");
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") invoke("stop_task");
});

notchPill.addEventListener("click", () => {
  if (didMove) {
    didMove = false;
    return;
  }
  setExpanded(!expanded);
});

document.getElementById("btn-collapse").addEventListener("click", () => setExpanded(false));
sendBtn?.addEventListener("click", () => {
  if (isBusy) {
    invoke("stop_task");
  } else {
    sendPrompt();
  }
});
statusStopBtn?.addEventListener("click", () => invoke("stop_task"));
promptInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") sendPrompt();
});
document.querySelectorAll(".quick-chip").forEach((chip) => {
  chip.addEventListener("click", () => {
    const prompt = chip.dataset.prompt || "";
    if (!prompt) return;
    if (chip.dataset.action === "send") {
      sendPromptText(prompt);
    } else {
      promptInput.value = prompt;
      promptInput.focus();
      const pos = chip.dataset.cursor ? Number(chip.dataset.cursor) : prompt.length;
      promptInput.setSelectionRange(pos, pos);
    }
  });
});
micBtn.addEventListener("click", () => invoke("toggle_conversation"));
document.getElementById("btn-clear").addEventListener("click", async () => {
  messagesEl.innerHTML = "";
  drawerTaskPanel?.clear();
  await invoke("clear_history");
});
document.getElementById("btn-dashboard").addEventListener("click", () => invoke("open_dashboard"));
document.getElementById("btn-workspace")?.addEventListener("click", () => {
  invoke("open_workspace", { artifact: null, collapseDrawer: true }).catch(() => {});
});
thinkingBtn?.addEventListener("click", () => invoke("toggle_thinking"));
notchPill.addEventListener("contextmenu", (e) => {
  e.preventDefault();
  invoke("show_pill_context_menu");
});

themeToggleBtn.addEventListener("click", async () => {
  const next = themeMode === "dark" ? "light" : "dark";
  applyTheme(next);
  await invoke("set_theme", { mode: next });
  currentConfig = await invoke("get_config");
  if (currentConfig) {
    currentConfig.ui.theme_mode = next;
    await invoke("update_config", { payload: currentConfig });
  }
});

ttsToggleBtn.addEventListener("click", async () => {
  ttsReplyEnabled = !ttsReplyEnabled;
  syncTtsButton();
  currentConfig = await invoke("get_config");
  if (currentConfig) {
    currentConfig.voice.tts_enabled = ttsReplyEnabled;
    await invoke("update_config", { payload: currentConfig });
  }
});

function normalizeDrawerModelId(raw, provider) {
  let s = String(raw || "").trim().replace(/^["'`]+|["'`]+$/g, "").trim();
  if (!s) return "";
  if (provider === "openrouter" || /openrouter\.ai\//i.test(s)) {
    s = s
      .replace(/^https?:\/\/(?:www\.)?openrouter\.ai\/(?:models\/)?/i, "")
      .split(/[?#]/)[0]
      .replace(/\/(api|providers|apps|uptime)\/?$/i, "")
      .replace(/^\/+|\/+$/g, "")
      .trim();
  }
  return s;
}

function getDrawerProviderForInput(inpId) {
  if (inpId === "cfg-model") return document.getElementById("cfg-provider")?.value || "";
  if (inpId === "setup-model") return setupProvider || "";
  return "";
}

function shouldShowDrawerModelInput(provider, selectVal) {
  return provider === "openrouter" || provider === "custom" || selectVal === "__custom__";
}

function syncDrawerModelPicker(selId, inpId, models, currentVal) {
  const sel = document.getElementById(selId);
  const inp = document.getElementById(inpId);
  if (!sel || !inp) return;
  const provider = getDrawerProviderForInput(inpId);
  inp.placeholder = provider === "openrouter"
    ? "Or paste exact OpenRouter model ID (e.g. meta-llama/llama-3.3-70b-instruct:free)"
    : "Custom model ID";
  const cur = normalizeDrawerModelId(currentVal ?? inp.value ?? "", provider);
  const list = Array.isArray(models) ? models : [];
  const inList = list.some((m) => m.id === cur);
  const parts = [];
  if (cur && !inList) {
    parts.push(`<option value="${escapeHtml(cur)}">${escapeHtml(cur)}</option>`);
  }
  const hasGroups = list.some((m) => m.group);
  if (hasGroups) {
    const groups = new Map();
    for (const m of list) {
      const g = m.group || "Other Models";
      if (!groups.has(g)) groups.set(g, []);
      groups.get(g).push(m);
    }
    for (const [gName, items] of groups.entries()) {
      const inner = items
        .map((m) => `<option value="${escapeHtml(m.id)}">${escapeHtml(m.label || m.id)}</option>`)
        .join("");
      parts.push(`<optgroup label="${escapeHtml(`${gName} (${items.length})`)}">${inner}</optgroup>`);
    }
  } else {
    for (const m of list) {
      parts.push(`<option value="${escapeHtml(m.id)}">${escapeHtml(m.label || m.id)}</option>`);
    }
  }
  parts.push(`<option value="__custom__">Custom model ID...</option>`);
  sel.innerHTML = parts.join("");
  if (cur) {
    sel.value = cur;
    inp.value = cur;
  } else if (list.length) {
    sel.value = list[0].id;
    inp.value = list[0].id;
  } else {
    sel.value = "__custom__";
  }
  inp.classList.toggle("hidden", !shouldShowDrawerModelInput(provider, sel.value));
}

async function fetchModelsForDrawer({ provider, apiKey, baseUrl, selId, inpId, btnId, statusEl }) {
  const btn = btnId ? document.getElementById(btnId) : null;
  const cur = document.getElementById(inpId)?.value.trim() || "";
  if (btn) {
    btn.disabled = true;
    btn.textContent = "...";
  }
  try {
    const res = await invoke("list_provider_models", { provider, apiKey, baseUrl });
    if (res?.ok && Array.isArray(res.models) && res.models.length) {
      syncDrawerModelPicker(selId, inpId, res.models, cur);
      if (statusEl) {
        statusEl.textContent = `Loaded ${res.models.length} models`;
        statusEl.className = "setup-status ok";
      }
    } else {
      syncDrawerModelPicker(selId, inpId, [], cur);
      if (statusEl && res?.error && (apiKey || provider === "ollama")) {
        statusEl.textContent = res.error;
        statusEl.className = "setup-status err";
      }
    }
  } catch (err) {
    syncDrawerModelPicker(selId, inpId, [], cur);
    if (statusEl) {
      statusEl.textContent = String(err);
      statusEl.className = "setup-status err";
    }
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "↻";
    }
  }
}

async function populateDrawerVoiceSelect(selId, language, preferredVoice) {
  const sel = document.getElementById(selId);
  if (!sel) return;
  try {
    const [langVoices, allVoices] = await Promise.all([
      invoke("list_tts_voices", { language }),
      invoke("list_tts_voices", { language: "all" }),
    ]);
    sel.innerHTML = "";
    const langGroup = document.createElement("optgroup");
    langGroup.label = `Voices for ${language}`;
    const seen = new Set();
    for (const v of langVoices || []) {
      const o = document.createElement("option");
      o.value = v.id;
      o.textContent = v.label;
      langGroup.appendChild(o);
      seen.add(v.id);
    }
    if (langGroup.children.length) sel.appendChild(langGroup);

    const otherGroup = document.createElement("optgroup");
    otherGroup.label = "Other Languages & Accents";
    for (const v of (allVoices || []).slice(0, 60)) {
      if (seen.has(v.id)) continue;
      const o = document.createElement("option");
      o.value = v.id;
      o.textContent = v.label;
      otherGroup.appendChild(o);
      seen.add(v.id);
    }
    if (otherGroup.children.length) sel.appendChild(otherGroup);

    if (preferredVoice && seen.has(preferredVoice)) {
      sel.value = preferredVoice;
    } else if (langVoices && langVoices.length) {
      sel.value = langVoices[0].id;
    }
  } catch (_) {}
}

async function refreshQuickLocalVoiceStatus() {
  const lbl = document.getElementById("cfg-local-voice-status");
  const btn = document.getElementById("btn-cfg-install-local");
  if (!lbl || !btn) return;
  try {
    const st = await invoke("get_local_voice_status");
    if (!st.ort_available) {
      lbl.textContent = "ONNX Runtime DLL not found (using RMS + Cloud)";
      btn.textContent = "Install (~4.5 MB)";
    } else if (st.silero_vad_ready && st.oww_backbone_ready) {
      lbl.textContent = `Local ONNX Ready · VAD + Wake (${st.enrolled_samples} voice samples)`;
      btn.textContent = "Manage in Dashboard";
    } else {
      lbl.textContent = "Local Voice Pack not installed (~4.5 MB)";
      btn.textContent = "Install (~4.5 MB)";
    }
  } catch (_) {}
}

document.getElementById("btn-settings").addEventListener("click", async () => {
  currentConfig = await invoke("get_config");
  document.getElementById("cfg-provider").value = currentConfig.llm.provider;
  document.getElementById("cfg-model").value = currentConfig.llm.model;
  document.getElementById("cfg-apikey").value = currentConfig.llm.api_key || "";
  document.getElementById("cfg-baseurl").value = currentConfig.llm.base_url || "";
  document.getElementById("cfg-wake-phrases").value = (currentConfig.voice.wake_phrases || []).join(", ");
  document.getElementById("cfg-y-offset").value = currentConfig.ui.notch_y_offset ?? 6;
  const pillThemeSel = document.getElementById("cfg-pill-theme");
  if (pillThemeSel) {
    const pt = VALID_PILL_THEMES.has(currentConfig.ui?.pill_theme) ? currentConfig.ui.pill_theme : "obsidian";
    pillThemeSel.value = pt;
  }
  const lang = currentConfig.voice.language || "en-US";
  document.getElementById("cfg-language").value = lang;
  const rateSel = document.getElementById("cfg-tts-rate");
  if (rateSel) {
    const r = Number(currentConfig.voice.tts_rate ?? 8);
    const closest = [-10, 0, 8, 18, 28].reduce((a, b) => (Math.abs(b - r) < Math.abs(a - r) ? b : a), 8);
    rateSel.value = String(closest);
  }
  const weSel = document.getElementById("cfg-wake-engine");
  if (weSel) weSel.value = currentConfig.voice.wake_engine || "hybrid";
  const vmSel = document.getElementById("cfg-voice-mode");
  if (vmSel) vmSel.value = currentConfig.voice.voice_mode || "standard";
  const lvSel = document.getElementById("cfg-live-voice");
  if (lvSel) lvSel.value = currentConfig.voice.gemini_live_voice || "Aoede";
  document.getElementById("cfg-tts").checked = Boolean(currentConfig.voice.tts_enabled);
  document.getElementById("cfg-wake-enabled").checked = Boolean(currentConfig.voice.wake_enabled);
  const bargeEl = document.getElementById("cfg-barge-in");
  if (bargeEl) bargeEl.checked = currentConfig.voice.voice_barge_in !== false;
  const vadEl = document.getElementById("cfg-local-vad");
  if (vadEl) vadEl.checked = currentConfig.voice.local_vad_enabled !== false;
  syncDrawerModelPicker("cfg-model-select", "cfg-model", [], currentConfig.llm.model || "");
  chatView.classList.add("hidden");
  settingsView.classList.remove("hidden");
  populateDrawerVoiceSelect("cfg-tts-voice", lang, currentConfig.voice.tts_voice || "en-US-JennyNeural");
  refreshQuickLocalVoiceStatus();
  fetchModelsForDrawer({
    provider: currentConfig.llm.provider,
    apiKey: currentConfig.llm.api_key || "",
    baseUrl: currentConfig.llm.base_url || "",
    selId: "cfg-model-select",
    inpId: "cfg-model",
    btnId: "btn-cfg-fetch-models",
  });
});

document.getElementById("cfg-language")?.addEventListener("change", (e) => {
  populateDrawerVoiceSelect("cfg-tts-voice", e.target.value, "");
});

document.getElementById("cfg-pill-theme")?.addEventListener("change", (e) => {
  applyPillTheme(e.target.value);
});

document.getElementById("btn-cfg-install-local")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-cfg-install-local");
  const lbl = document.getElementById("cfg-local-voice-status");
  if (btn.textContent.includes("Manage")) {
    invoke("open_dashboard");
    return;
  }
  btn.disabled = true;
  lbl.textContent = "Downloading Silero VAD + openWakeWord (~4.5 MB)...";
  try {
    await invoke("download_local_voice_models", { preset: currentConfig?.voice?.local_wake_model || "enrolled_miko" });
    await refreshQuickLocalVoiceStatus();
  } catch (err) {
    lbl.textContent = `Download error: ${err}`;
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("cfg-model-select")?.addEventListener("change", (e) => {
  const inp = document.getElementById("cfg-model");
  const prov = document.getElementById("cfg-provider")?.value || "";
  if (e.target.value === "__custom__") {
    inp.classList.remove("hidden");
    inp.focus();
  } else {
    inp.value = e.target.value;
    inp.classList.toggle("hidden", !shouldShowDrawerModelInput(prov, e.target.value));
  }
});

document.getElementById("cfg-model")?.addEventListener("blur", (e) => {
  const prov = document.getElementById("cfg-provider")?.value || "";
  const cleaned = normalizeDrawerModelId(e.target.value, prov);
  if (cleaned !== e.target.value) e.target.value = cleaned;
  const sel = document.getElementById("cfg-model-select");
  if (sel && cleaned) {
    const hasOpt = Array.from(sel.options).some((o) => o.value === cleaned);
    sel.value = hasOpt ? cleaned : "__custom__";
  }
});

document.getElementById("btn-cfg-fetch-models")?.addEventListener("click", () => {
  fetchModelsForDrawer({
    provider: document.getElementById("cfg-provider").value,
    apiKey: document.getElementById("cfg-apikey").value.trim(),
    baseUrl: document.getElementById("cfg-baseurl").value.trim(),
    selId: "cfg-model-select",
    inpId: "cfg-model",
    btnId: "btn-cfg-fetch-models",
  });
});

document.getElementById("cfg-apikey")?.addEventListener("blur", () => {
  fetchModelsForDrawer({
    provider: document.getElementById("cfg-provider").value,
    apiKey: document.getElementById("cfg-apikey").value.trim(),
    baseUrl: document.getElementById("cfg-baseurl").value.trim(),
    selId: "cfg-model-select",
    inpId: "cfg-model",
    btnId: "btn-cfg-fetch-models",
  });
});

document.getElementById("btn-cancel-settings").addEventListener("click", () => {
  applyPillTheme(currentConfig?.ui?.pill_theme || "obsidian");
  settingsView.classList.add("hidden");
  chatView.classList.remove("hidden");
});
document.getElementById("btn-quit").addEventListener("click", () => invoke("quit_app"));
document.getElementById("btn-snap").addEventListener("click", () => invoke("snap_to_notch"));
document.getElementById("btn-test-voice").addEventListener("click", () => {
  invoke("test_voice", {
    ttsVoice: document.getElementById("cfg-tts-voice").value,
    language: document.getElementById("cfg-language").value,
    ttsRate: Number(document.getElementById("cfg-tts-rate")?.value ?? 8),
    ttsPitch: currentConfig?.voice?.tts_pitch ?? 4,
  });
});

document.getElementById("btn-save-settings").addEventListener("click", async () => {
  if (!currentConfig) return;
  const cfgProv = document.getElementById("cfg-provider").value;
  currentConfig.llm.provider = cfgProv;
  currentConfig.llm.model = normalizeDrawerModelId(document.getElementById("cfg-model").value, cfgProv) || "gemini-3.5-flash-lite";
  currentConfig.llm.api_key = document.getElementById("cfg-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("cfg-baseurl").value.trim();
  currentConfig.voice.wake_phrases = document
    .getElementById("cfg-wake-phrases")
    .value.split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  currentConfig.ui.notch_y_offset = Number(document.getElementById("cfg-y-offset").value) || 6;
  currentConfig.ui.pill_theme = document.getElementById("cfg-pill-theme")?.value || "obsidian";
  applyPillTheme(currentConfig.ui.pill_theme);
  currentConfig.voice.language = document.getElementById("cfg-language").value || "en-US";
  currentConfig.voice.tts_voice = document.getElementById("cfg-tts-voice").value || "en-US-JennyNeural";
  currentConfig.voice.tts_rate = Number(document.getElementById("cfg-tts-rate")?.value ?? 8);
  currentConfig.voice.wake_engine = document.getElementById("cfg-wake-engine")?.value || "hybrid";
  currentConfig.voice.voice_mode = document.getElementById("cfg-voice-mode")?.value || "standard";
  currentConfig.voice.gemini_live_voice = document.getElementById("cfg-live-voice")?.value || "Aoede";
  currentConfig.voice.tts_enabled = document.getElementById("cfg-tts").checked;
  currentConfig.voice.wake_enabled = document.getElementById("cfg-wake-enabled").checked;
  currentConfig.voice.voice_barge_in = document.getElementById("cfg-barge-in")?.checked ?? true;
  currentConfig.voice.local_vad_enabled = document.getElementById("cfg-local-vad")?.checked ?? true;
  ttsReplyEnabled = currentConfig.voice.tts_enabled;
  syncTtsButton();

  await invoke("update_config", { payload: currentConfig });
  await refreshStatus();
  settingsView.classList.add("hidden");
  chatView.classList.remove("hidden");
});

// Setup Wizard
let setupProvider = "gemini";
const providerDefaults = {
  gemini: { model: "gemini-3.5-flash-lite", baseUrl: "" },
  openai: { model: "gpt-4o-mini", baseUrl: "" },
  anthropic: { model: "claude-3-5-sonnet-latest", baseUrl: "" },
  openrouter: { model: "openrouter/free", baseUrl: "https://openrouter.ai/api/v1" },
  ollama: { model: "llama3.2", baseUrl: "http://localhost:11434/v1" },
  custom: { model: "", baseUrl: "http://localhost:1234/v1" },
};

document.getElementById("cfg-provider").addEventListener("change", (e) => {
  const p = e.target.value;
  const def = providerDefaults[p];
  if (!def) return;
  document.getElementById("cfg-baseurl").value = def.baseUrl || "";
  document.getElementById("cfg-model").value = def.model || "";
  syncDrawerModelPicker("cfg-model-select", "cfg-model", [], def.model || "");
  fetchModelsForDrawer({
    provider: p,
    apiKey: document.getElementById("cfg-apikey").value.trim(),
    baseUrl: def.baseUrl || "",
    selId: "cfg-model-select",
    inpId: "cfg-model",
    btnId: "btn-cfg-fetch-models",
  });
});

function showSetupStep(step) {
  document.querySelectorAll(".step-pill").forEach((el) => el.classList.toggle("active", Number(el.dataset.step) === step));
  document.querySelectorAll(".setup-step").forEach((el) => el.classList.toggle("hidden", Number(el.dataset.step) !== step));
  if (step === 3) {
    const defModel = providerDefaults[setupProvider]?.model || "";
    const model = document.getElementById("setup-model").value.trim() || defModel;
    const voice = document.getElementById("setup-voice").value;
    const phrases = document.getElementById("setup-wake-phrases").value.trim();
    const micTxt = document.getElementById("setup-mic-status").textContent;
    document.getElementById("setup-summary").innerHTML =
      `<strong>Brain:</strong> ${escapeHtml(setupProvider)} (${escapeHtml(model)})<br>` +
      `<strong>Voice:</strong> ${escapeHtml(voice)}<br>` +
      `<strong>Wake Phrases:</strong> ${escapeHtml(phrases)}<br>` +
      `<strong>Mic:</strong> ${escapeHtml(micTxt)}`;
  }
}

function selectSetupProvider(p) {
  setupProvider = p;
  document.querySelectorAll("#setup-provider-cards .p-card").forEach((b) => b.classList.toggle("active", b.dataset.provider === p));
  const needUrl = p === "ollama" || p === "custom";
  document.getElementById("setup-baseurl").classList.toggle("hidden", !needUrl);
  document.getElementById("setup-apikey").classList.toggle("hidden", p === "ollama");
  document.getElementById("setup-model").value = providerDefaults[p].model;
  document.getElementById("setup-baseurl").value = providerDefaults[p].baseUrl || "";
  syncDrawerModelPicker("setup-model-select", "setup-model", [], providerDefaults[p].model);
  const st = document.getElementById("setup-conn-status");
  if (st) { st.textContent = ""; st.className = "setup-status"; }
}

async function openSetupWizard() {
  await setExpanded(true);
  chatView.classList.add("hidden");
  settingsView.classList.add("hidden");
  setupView.classList.remove("hidden");
  const cfgProvider = currentConfig?.llm?.provider;
  setupProvider = (cfgProvider && providerDefaults[cfgProvider]) ? cfgProvider : "gemini";
  selectSetupProvider(setupProvider);
  if (currentConfig) {
    if (currentConfig.llm?.model) {
      document.getElementById("setup-model").value = currentConfig.llm.model;
    }
    document.getElementById("setup-apikey").value = currentConfig.llm?.api_key || "";
    if (currentConfig.llm?.base_url) {
      document.getElementById("setup-baseurl").value = currentConfig.llm.base_url;
      document.getElementById("setup-baseurl").classList.remove("hidden");
    }
    syncDrawerModelPicker("setup-model-select", "setup-model", [], document.getElementById("setup-model").value);
    const setupLang = currentConfig.voice?.language || "en-US";
    const setupLangEl = document.getElementById("setup-language");
    if (setupLangEl) setupLangEl.value = setupLang;
    populateDrawerVoiceSelect("setup-voice", setupLang, currentConfig.voice?.tts_voice || "en-US-AvaNeural");
    document.getElementById("setup-wake-phrases").value = (currentConfig.voice?.wake_phrases || []).join(", ");
    document.getElementById("setup-y-offset").value = currentConfig.ui?.notch_y_offset ?? 6;
  }
  showSetupStep(1);
  fetchModelsForDrawer({
    provider: setupProvider,
    apiKey: document.getElementById("setup-apikey").value.trim(),
    baseUrl: document.getElementById("setup-baseurl").value.trim(),
    selId: "setup-model-select",
    inpId: "setup-model",
    btnId: "btn-setup-fetch-models",
  });
  const ol = await invoke("detect_ollama");
  const hint = document.getElementById("setup-ollama-hint");
  if (ol.ok && ol.models.length) {
    hint.textContent = `Local Ollama detected: ${ol.models.slice(0, 3).join(", ")}`;
    hint.className = "setup-status ok";
  }
}

document.getElementById("setup-model-select")?.addEventListener("change", (e) => {
  const inp = document.getElementById("setup-model");
  if (e.target.value === "__custom__") {
    inp.classList.remove("hidden");
    inp.focus();
  } else {
    inp.value = e.target.value;
    inp.classList.toggle("hidden", !shouldShowDrawerModelInput(setupProvider, e.target.value));
  }
});

document.getElementById("setup-model")?.addEventListener("blur", (e) => {
  const cleaned = normalizeDrawerModelId(e.target.value, setupProvider);
  if (cleaned !== e.target.value) e.target.value = cleaned;
  const sel = document.getElementById("setup-model-select");
  if (sel && cleaned) {
    const hasOpt = Array.from(sel.options).some((o) => o.value === cleaned);
    sel.value = hasOpt ? cleaned : "__custom__";
  }
});

let setupKeyTimer = null;
document.getElementById("setup-apikey")?.addEventListener("input", () => {
  clearTimeout(setupKeyTimer);
  setupKeyTimer = setTimeout(() => {
    fetchModelsForDrawer({
      provider: setupProvider,
      apiKey: document.getElementById("setup-apikey").value.trim(),
      baseUrl: document.getElementById("setup-baseurl").value.trim(),
      selId: "setup-model-select",
      inpId: "setup-model",
      btnId: "btn-setup-fetch-models",
      statusEl: document.getElementById("setup-conn-status"),
    });
  }, 550);
});

document.getElementById("btn-setup-fetch-models")?.addEventListener("click", () => {
  fetchModelsForDrawer({
    provider: setupProvider,
    apiKey: document.getElementById("setup-apikey").value.trim(),
    baseUrl: document.getElementById("setup-baseurl").value.trim(),
    selId: "setup-model-select",
    inpId: "setup-model",
    btnId: "btn-setup-fetch-models",
    statusEl: document.getElementById("setup-conn-status"),
  });
});

document.querySelectorAll("#setup-provider-cards .p-card").forEach((b) => {
  b.addEventListener("click", () => {
    selectSetupProvider(b.dataset.provider);
    fetchModelsForDrawer({
      provider: setupProvider,
      apiKey: document.getElementById("setup-apikey").value.trim(),
      baseUrl: document.getElementById("setup-baseurl").value.trim(),
      selId: "setup-model-select",
      inpId: "setup-model",
      btnId: "btn-setup-fetch-models",
    });
  });
});
document.getElementById("btn-open-setup").addEventListener("click", openSetupWizard);
document.getElementById("btn-setup-skip").addEventListener("click", () => {
  setupView.classList.add("hidden");
  chatView.classList.remove("hidden");
});
document.getElementById("btn-setup-next-1").addEventListener("click", () => showSetupStep(2));
document.getElementById("btn-setup-back-2").addEventListener("click", () => showSetupStep(1));
document.getElementById("btn-setup-next-2").addEventListener("click", () => showSetupStep(3));
document.getElementById("btn-setup-back-3").addEventListener("click", () => showSetupStep(2));
document.getElementById("btn-setup-snap").addEventListener("click", () => invoke("snap_to_notch"));
document.getElementById("setup-language")?.addEventListener("change", (e) => {
  populateDrawerVoiceSelect("setup-voice", e.target.value, "");
});
document.getElementById("btn-setup-preview-voice").addEventListener("click", () => {
  invoke("test_voice", {
    ttsVoice: document.getElementById("setup-voice").value,
    language: document.getElementById("setup-language")?.value || "en-US",
    ttsRate: 8,
    ttsPitch: 4,
  });
});

document.getElementById("btn-setup-test").addEventListener("click", async () => {
  const btn = document.getElementById("btn-setup-test");
  const st = document.getElementById("setup-conn-status");
  btn.disabled = true;
  st.textContent = "Testing...";
  st.className = "setup-status";
  try {
    const res = await invoke("test_connection", {
      payload: {
        provider: setupProvider,
        model: normalizeDrawerModelId(document.getElementById("setup-model").value, setupProvider) || providerDefaults[setupProvider]?.model || "",
        api_key: document.getElementById("setup-apikey").value.trim(),
        base_url: document.getElementById("setup-baseurl").value.trim(),
        temperature: 0.4,
        max_tool_steps: 8,
      },
    });
    const sec = res?.elapsed_ms ? ` (${(res.elapsed_ms / 1000).toFixed(1)}s)` : "";
    st.textContent = res.ok ? `Connected!${sec}` : (res.error || "Failed");
    st.className = res.ok ? "setup-status ok" : "setup-status err";
  } catch (err) {
    st.textContent = String(err);
    st.className = "setup-status err";
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("btn-setup-calibrate").addEventListener("click", async () => {
  const st = document.getElementById("setup-mic-status");
  st.textContent = "Listening for 1s...";
  const res = await invoke("calibrate_mic");
  if (res.ok) {
    st.textContent = `${res.device} (threshold: ${res.recommended_threshold})`;
    st.className = "setup-status ok";
    if (currentConfig) currentConfig.voice.mic_energy_threshold = res.recommended_threshold;
  } else {
    st.textContent = res.error || "Mic blocked";
    st.className = "setup-status err";
  }
});

document.getElementById("btn-setup-finish").addEventListener("click", async () => {
  if (!currentConfig) return;
  currentConfig.setup_completed = true;
  currentConfig.llm.provider = setupProvider;
  currentConfig.llm.model = normalizeDrawerModelId(document.getElementById("setup-model").value, setupProvider) || providerDefaults[setupProvider]?.model || "";
  currentConfig.llm.api_key = document.getElementById("setup-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("setup-baseurl").value.trim();
  currentConfig.voice.language = document.getElementById("setup-language")?.value || "en-US";
  currentConfig.voice.tts_voice = document.getElementById("setup-voice").value;
  currentConfig.voice.wake_phrases = document
    .getElementById("setup-wake-phrases")
    .value.split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  currentConfig.ui.notch_y_offset = Number(document.getElementById("setup-y-offset").value) || 6;

  await invoke("update_config", { payload: currentConfig });
  await refreshStatus();
  setupView.classList.add("hidden");
  chatView.classList.remove("hidden");
});

// Resizable Drawer (bottom/top edges, left/right edges, corners)
document.querySelectorAll(".drawer-resize-handle").forEach((handle) => {
  const dir = handle.dataset.resize || "se";
  if (dir === "se" || dir === "sw" || dir === "ne" || dir === "nw") {
    handle.addEventListener("dblclick", async () => {
      const res = await invoke("resize_drawer", { width: 460, height: 398, x: null, y: null, save: true });
      if (currentConfig?.ui && res) {
        currentConfig.ui.drawer_width = Math.round(res.width);
        currentConfig.ui.drawer_height = Math.round(res.height);
      }
    });
  }

  handle.addEventListener("pointerdown", async (e) => {
    if (e.button !== 0 || !expanded) return;
    e.preventDefault();
    e.stopPropagation();
    const pointerId = e.pointerId;
    try { handle.setPointerCapture(pointerId); } catch (_) {}

    const startSX = e.screenX;
    const startSY = e.screenY;
    const bounds = await invoke("get_window_bounds");
    const minW = 360;
    const maxW = 920;
    const minH = 300;
    const maxH = 820;
    let rafPending = false;
    let lastPayload = { width: bounds.width, height: bounds.height, x: null, y: null };

    const computePayload = (ev) => {
      const dx = ev.screenX - startSX;
      const dy = ev.screenY - startSY;
      let w = bounds.width;
      let h = bounds.height;
      let nextX = null;
      let nextY = null;

      if (dir.includes("e")) {
        w = Math.min(maxW, Math.max(minW, bounds.width + dx));
      }
      if (dir.includes("w")) {
        w = Math.min(maxW, Math.max(minW, bounds.width - dx));
        nextX = bounds.x + (bounds.width - w);
      }
      if (dir.includes("s")) {
        h = Math.min(maxH, Math.max(minH, bounds.height + dy));
      }
      if (dir.includes("n")) {
        h = Math.min(maxH, Math.max(minH, bounds.height - dy));
        nextY = bounds.y + (bounds.height - h);
      }
      return { width: w, height: h, x: nextX, y: nextY };
    };

    const onMove = (ev) => {
      lastPayload = computePayload(ev);
      if (rafPending) return;
      rafPending = true;
      requestAnimationFrame(() => {
        rafPending = false;
        invoke("resize_drawer", { ...lastPayload, save: false }).catch(() => {});
      });
    };

    const onUp = async (ev) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      try { handle.releasePointerCapture(pointerId); } catch (_) {}
      lastPayload = computePayload(ev);
      try {
        const saved = await invoke("resize_drawer", { ...lastPayload, save: true });
        if (currentConfig?.ui && saved) {
          currentConfig.ui.drawer_width = Math.round(saved.width);
          currentConfig.ui.drawer_height = Math.round(saved.height);
        }
      } catch (_) {}
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  });
});

init();

/* v1.9.0 Execution Mode Switcher (Drive / Background / Dry-Run / Guide) */
function syncExecModeBar(mode) {
  const norm = String(mode || "drive").toLowerCase();
  document.querySelectorAll("#exec-mode-bar .exec-mode-btn").forEach((btn) => {
    const active = btn.dataset.execMode === norm;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-checked", active ? "true" : "false");
  });
}

document.querySelectorAll("#exec-mode-bar .exec-mode-btn").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const mode = btn.dataset.execMode || "drive";
    syncExecModeBar(mode);
    try {
      await invoke("set_execution_mode", { mode });
    } catch (_) {}
  });
});
