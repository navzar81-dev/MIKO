const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let currentConfig = null;
let allSkills = [];
let activeConnectorCategory = "all";
let connectorSearchQuery = "";

const BUILTIN_TOOLS = [
  { name: "read_file", label: "Read a File", desc: "Look inside text files on your computer (read-only)", risk: "safe" },
  { name: "list_dir", label: "Browse a Folder", desc: "See which files and folders are inside a directory (read-only)", risk: "safe" },
  { name: "get_system_info", label: "Check PC Health", desc: "Read CPU and memory usage (read-only)", risk: "safe" },
  { name: "search_web", label: "Search the Web", desc: "Look up live answers online (read-only)", risk: "safe" },
  { name: "fetch_webpage", label: "Read a Webpage", desc: "Fetch clean text from a public webpage without opening a browser (read-only)", risk: "safe" },
  { name: "clipboard_read", label: "Read Clipboard", desc: "See the text you currently copied (read-only)", risk: "safe" },
  { name: "load_skill", label: "Read a Skill Guide", desc: "Open MIKO's built-in instruction guides (read-only)", risk: "safe" },
  { name: "search_skills", label: "Search Installed Skills", desc: "Find relevant presentation, 3D, design, or workflow skills (read-only)", risk: "safe" },
  { name: "publish_html_preview", label: "Publish Live HTML Preview", desc: "Render interactive presentations, Three.js 3D, or charts inside Workspace Canvas", risk: "safe" },
  { name: "create_visual_preview", label: "Design Visual Preview", desc: "Generate studio-grade rounded charts, dashboards, and slide decks in Workspace Canvas", risk: "safe" },
  { name: "update_task_list", label: "Update Task Checklist", desc: "Show live multi-task progress with timers and checkmarks in Workspace and Drawer", risk: "safe" },
  { name: "save_memory", label: "Remember a Fact", desc: "Save a note or preference in MIKO's memory", risk: "safe" },
  { name: "search_memory", label: "Recall Past Notes", desc: "Search saved facts and previous chats (read-only)", risk: "safe" },
  { name: "see_screen", label: "Look at Your Screen", desc: "Take a screenshot so MIKO can see what is open (read-only)", risk: "safe" },
  { name: "find_text_on_screen", label: "Find Text on Screen", desc: "Scan visible text on screen using offline Windows OCR to get exact positions (read-only)", risk: "safe" },
  { name: "locate_on_screen", label: "Locate Element on Screen", desc: "Pinpoint exact screen coordinates for an icon or graphic UI control (read-only)", risk: "safe" },
  { name: "media_control", label: "Control Music & Volume", desc: "Play, pause, skip track, or change volume", risk: "safe" },
  { name: "list_windows", label: "See Open Apps", desc: "List visible windows on your desktop (read-only)", risk: "safe" },
  { name: "list_displays", label: "Check Connected Displays", desc: "Read monitor layout, work areas, and DPI scale (read-only)", risk: "safe" },
  { name: "wait_ms", label: "Wait Briefly", desc: "Pause briefly while an app loads", risk: "safe" },
  { name: "wait_for_ui", label: "Wait for UI State", desc: "Poll locally until a window, text, or button appears (read-only)", risk: "safe" },
  { name: "list_browser_tabs", label: "See Open Browser Tabs", desc: "Check which tabs are open in Edge, Chrome, Brave, or Firefox (read-only)", risk: "safe" },
  { name: "ui_inspect", label: "Inspect App Buttons", desc: "Read button names inside an open window (read-only)", risk: "safe" },

  { name: "open_app_or_url", label: "Open an App or Website", desc: "Launch a Windows program, file, or web link (blocking this also prevents launching apps/URLs via PowerShell, Play Music, Word, or browser navigation)", risk: "moderate" },
  { name: "play_music", label: "Play Music", desc: "Play a song, artist, or playlist on YouTube, YouTube Music, or Spotify (also blocked if Open an App or Website is blocked)", risk: "moderate" },
  { name: "clipboard_write", label: "Copy Text to Clipboard", desc: "Replace what is currently on your clipboard", risk: "moderate" },
  { name: "focus_window", label: "Switch to an App", desc: "Bring an already-open app window to the front", risk: "moderate" },
  { name: "manage_window", label: "Arrange or Resize a Window", desc: "Maximize, minimize, restore, snap/tile, center, or move/resize a window", risk: "moderate" },
  { name: "switch_browser_tab", label: "Switch Browser Tab", desc: "Move to another open tab in your browser", risk: "moderate" },
  { name: "navigate_browser_tab", label: "Open Link in Existing Tab", desc: "Reuse an already-open browser tab for a new link instead of opening a duplicate", risk: "moderate" },
  { name: "close_browser_tab", label: "Close a Browser Tab", desc: "Close a specific open browser tab", risk: "moderate" },
  { name: "list_schedules", label: "View Scheduled Jobs", desc: "List MIKO's configured proactive schedules", risk: "safe" },
  { name: "ui_click", label: "Click a Button in an App", desc: "Press a named button or menu inside an open app", risk: "moderate" },
  { name: "create_schedule", label: "Create a Proactive Schedule", desc: "Schedule recurring or one-shot background MIKO tasks", risk: "moderate" },
  { name: "delete_schedule", label: "Delete a Scheduled Job", desc: "Remove an existing proactive schedule", risk: "moderate" },
  { name: "click_text", label: "Click Text on Screen", desc: "Find visible text on screen via offline OCR and click its exact center", risk: "moderate" },
  { name: "mouse_click", label: "Click on Screen", desc: "Move the mouse cursor and click at a screen location", risk: "moderate" },
  { name: "mouse_drag", label: "Drag on Screen", desc: "Smoothly click and drag across the screen (auto-aborts if you move the mouse)", risk: "moderate" },
  { name: "mouse_scroll", label: "Scroll on Screen", desc: "Scroll the mouse wheel vertically or horizontally", risk: "moderate" },
  { name: "type_text", label: "Type on Your Keyboard", desc: "Type text into whichever app is currently active", risk: "moderate" },
  { name: "press_hotkey", label: "Press a Keyboard Shortcut", desc: "Send shortcuts like Ctrl+S or Alt+Tab to an app", risk: "moderate" },
  { name: "word_write_draft", label: "Write or Edit in Microsoft Word", desc: "Write a document in Word (kept open for review unless saved)", risk: "moderate" },

  { name: "write_file", label: "Save or Overwrite a File", desc: "Create or overwrite files on your hard drive (changes files)", risk: "critical" },
  { name: "run_powershell", label: "Run a System Command", desc: "Execute Windows PowerShell commands on your PC (system-changing)", risk: "critical" },
];

const RISK_META = {
  safe: { tag: "Safe · Read-Only" },
  moderate: { tag: "App Control" },
  critical: { tag: "Critical · System Change" },
};

const TOOL_MAP = Object.fromEntries(BUILTIN_TOOLS.map((t) => [t.name, t]));

function friendlyToolLabel(name) {
  if (TOOL_MAP[name]) return TOOL_MAP[name].label;
  if (String(name).startsWith("mcp_")) return `Connector: ${name.slice(4).replace(/_/g, " ")}`;
  return name;
}

let toastTimer = null;
function showToast(msg, isError = false) {
  const el = document.getElementById("dash-toast");
  if (!el) return;
  el.textContent = msg;
  el.classList.toggle("error", Boolean(isError));
  el.classList.remove("hidden");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => el.classList.add("hidden"), 2600);
}

function applyTheme(mode) {
  const isLight = mode === "light";
  document.body.classList.toggle("theme-light", isLight);
  document.getElementById("dash-theme-btn").textContent = isLight ? "☀️ Light Mode" : "🌙 Dark Mode";
  document.getElementById("app-theme-dark")?.classList.toggle("primary", !isLight);
  document.getElementById("app-theme-light")?.classList.toggle("primary", isLight);
}

function showUpdateBanner(info) {
  const banner = document.getElementById("update-banner");
  const title = document.getElementById("update-banner-title");
  const notes = document.getElementById("update-banner-notes");
  if (!banner || !info?.version) return;
  title.textContent = `MIKO v${info.version} is available`;
  notes.textContent = info.notes || "Signed desktop update ready to download and install.";
  banner.classList.remove("hidden");
}

async function init() {
  currentConfig = await invoke("get_config");
  applyTheme(currentConfig.ui?.theme_mode || "dark");
  try {
    const ver = await invoke("get_app_version");
    const badge = document.getElementById("dash-version");
    if (badge && ver) badge.textContent = `v${ver}`;
  } catch (_) {}
  await loadOverview();
}

document.getElementById("dash-version")?.addEventListener("click", () => {
  activateTab("versions");
});

document.getElementById("btn-check-update")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-check-update");
  btn.disabled = true;
  btn.textContent = "Checking...";
  try {
    const res = await invoke("check_for_update");
    if (res.available) {
      showUpdateBanner(res);
      showToast(`Update v${res.version} available!`);
    } else {
      showToast(`MIKO v${res.current_version} is up to date.`);
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    btn.disabled = false;
    btn.textContent = "Check Updates";
  }
});

document.getElementById("btn-install-update")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-install-update");
  btn.disabled = true;
  btn.textContent = "Downloading & installing...";
  try {
    await invoke("install_update");
  } catch (err) {
    showToast(String(err), true);
    btn.disabled = false;
    btn.textContent = "Install Update & Restart";
  }
});

document.getElementById("dash-theme-btn").addEventListener("click", async () => {
  const next = document.body.classList.contains("theme-light") ? "dark" : "light";
  applyTheme(next);
  currentConfig = await invoke("get_config");
  if (!currentConfig) return;
  currentConfig.ui.theme_mode = next;
  await invoke("set_theme", { mode: next });
  await invoke("update_config", { payload: currentConfig });
});

listen("miko-event", (e) => {
  if (e.payload?.event === "theme_changed") applyTheme(e.payload.data);
  if (e.payload?.event === "config_updated" && e.payload.data) {
    currentConfig = e.payload.data;
    applyTheme(currentConfig.ui?.theme_mode || "dark");
    if (!document.getElementById("tab-appearance")?.classList.contains("hidden")) {
      renderAppearanceTab();
    }
  }
  if (e.payload?.event === "update_available" && e.payload.data) {
    showUpdateBanner(e.payload.data);
  }
  if (e.payload?.event === "update_downloading") {
    const btn = document.getElementById("btn-install-update");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Downloading & installing...";
    }
  }
  if (e.payload?.event === "lesson_learned") {
    loadLearningTab();
    loadOverview();
  }
  if (e.payload?.event === "skill_draft_created") {
    updateDraftBadge();
    loadSkillDrafts();
    showToast("New workflow skill draft ready for review in Skills");
  }
  if (e.payload?.event === "scheduled_job_result") {
    if (!document.getElementById("tab-schedules")?.classList.contains("hidden")) {
      loadSchedules();
    }
  }
});

async function activateTab(tab) {
  const target = document.getElementById(`tab-${tab}`);
  if (!target) return;
  document.querySelectorAll(".nav-item").forEach((b) => b.classList.toggle("active", b.dataset.tab === tab));
  document.querySelectorAll(".tab-panel").forEach((p) => p.classList.add("hidden"));
  target.classList.remove("hidden");
  if (tab === "overview") await loadOverview();
  if (tab === "tokens") await loadTokenUsage();
  if (tab === "schedules") await loadSchedules();
  if (tab === "permissions") await loadPermissions();
  if (tab === "connectors") await loadConnectors();
  if (tab === "memory") { await loadMemory(); await loadHistory(); }
  if (tab === "skills") await loadSkills();
  if (tab === "learning") await loadLearningTab();
  if (tab === "settings") await loadSettingsTab();
  if (tab === "appearance") await loadAppearanceTab();
  if (tab === "versions") await loadVersionControlTab();
}

document.querySelectorAll(".nav-item").forEach((btn) => {
  btn.addEventListener("click", () => activateTab(btn.dataset.tab));
});

// 1. Overview
async function loadOverview() {
  const todayIso = formatLocalDate(new Date());
  const [st, mcpList, audit, lessons, todayUsage] = await Promise.all([
    invoke("get_status"),
    invoke("get_mcp_status"),
    invoke("get_audit_log", { modeFilter: "all" }),
    invoke("get_lessons"),
    invoke("get_token_usage", { startDate: todayIso, endDate: todayIso, groupBy: "day", provider: "all", model: "all" }).catch(() => null),
  ]);
  updateDraftBadge();
  const policies = currentConfig?.permissions?.tool_policies || {};
  const allowCount = Object.values(policies).filter((v) => v === "allow").length;
  const askCount = Object.values(policies).filter((v) => v === "ask").length;
  const blockCount = Object.values(policies).filter((v) => v === "block").length;
  const connCount = mcpList.filter((m) => m.connected).length;
  const activeLessons = (lessons || []).filter((l) => l.status === "active").length;
  const gProfile = currentConfig?.guardrails?.profile || "balanced";

  const modeLabels = {
    smart: "Smart",
    ask_always: "Ask Always",
    autonomous: "Autonomous",
    block_all: "Lockdown",
  };
  const modeKey = currentConfig?.permissions?.approval_mode || "smart";
  const todayTokText = todayUsage
    ? `${formatCompactNum(todayUsage.summary?.total_tokens || 0)} ($${Number(todayUsage.summary?.est_cost_usd || 0).toFixed(4)})`
    : "0";

  const cards = [
    { label: "App Version", value: `v${st.version || "1.4.0"}` },
    { label: "AI Brain", value: `${st.provider} · ${st.model}`, jump: "settings" },
    { label: "Tokens Today", value: todayTokText, jump: "tokens" },
    { label: "Security Mode", value: `${modeLabels[modeKey] || modeKey} (${allowCount} allow / ${askCount} ask / ${blockCount} block)` },
    { label: "Guardrails & Learning", value: `${gProfile} · ${activeLessons} active rule(s)` },
    { label: "MCP Connectors", value: `${connCount} / ${mcpList.length} connected` },
    { label: "Skills Indexed", value: `${st.skills_count}` },
  ];
  const ovCardsEl = document.getElementById("overview-cards");
  ovCardsEl.innerHTML = cards
    .map((c) => {
      const cls = c.jump ? "card clickable" : "card";
      const attr = c.jump ? ` data-jump="${escapeHtml(c.jump)}" title="Open tab"` : "";
      return `<div class="${cls}"${attr}><div class="card-label">${escapeHtml(c.label)}</div><div class="card-value">${escapeHtml(c.value)}</div></div>`;
    })
    .join("");
  ovCardsEl.querySelectorAll(".card.clickable[data-jump]").forEach((el) => {
    el.addEventListener("click", () => activateTab(el.dataset.jump));
  });

  const ovAudit = document.getElementById("overview-audit");
  if (!audit.length) {
    ovAudit.innerHTML = `<div class="card">No tool actions recorded yet.</div>`;
    return;
  }
  ovAudit.innerHTML = audit.slice(0, 6).map(renderAuditRow).join("");
}

function renderAuditRow(a) {
  const modeMeta = {
    autonomous: { cls: "pill-allow", text: "Auto-Allowed" },
    user_approved: { cls: "pill-ask", text: "Approved by You" },
    user_denied: { cls: "pill-block", text: "Cancelled by You" },
    blocked: { cls: "pill-block", text: "Blocked" },
  }[a.execution_mode] || { cls: "pill-block", text: a.execution_mode };
  const label = friendlyToolLabel(a.tool_name);
  return `<div class="list-item">
    <div>
      <div class="item-meta">${escapeHtml(a.created_at)} · <strong title="${escapeHtml(a.tool_name)}">${escapeHtml(label)}</strong></div>
      <div class="item-body">${escapeHtml(a.args_summary)} → ${escapeHtml(a.outcome)}</div>
    </div>
    <span class="pill-badge ${modeMeta.cls}">${escapeHtml(modeMeta.text)}</span>
  </div>`;
}

// 2. Permissions & Safety (Simplified 3 Presets + 5 Human Categories + Advanced)
const SIMPLE_PERM_GROUPS = [
  {
    id: "read_look",
    title: "Read & Look",
    desc: "View your screen, read files, search the web, and check open apps or memory.",
    tools: [
      "read_file", "list_dir", "see_screen", "find_text_on_screen", "locate_on_screen",
      "search_web", "fetch_webpage", "get_system_info", "clipboard_read",
      "list_windows", "list_displays", "list_browser_tabs", "ui_inspect",
      "wait_for_ui", "wait_ms", "search_memory", "save_memory", "load_skill", "search_skills", "publish_html_preview", "create_visual_preview", "update_task_list", "list_schedules",
      "draw_on_screen", "track_faces_on_screen", "clear_screen_overlay"
    ],
  },
  {
    id: "apps_folders",
    title: "Apps, Folders & Browser",
    desc: "Open apps, folders & websites, play music, arrange windows, and switch or close tabs.",
    tools: [
      "open_app_or_url", "play_music", "media_control", "focus_window", "manage_window",
      "switch_browser_tab", "navigate_browser_tab", "close_browser_tab", "clipboard_write"
    ],
  },
  {
    id: "mouse_keyboard",
    title: "Mouse & Keyboard Control",
    desc: "Click buttons on screen, scroll, drag, type text, press shortcuts, and draft in Word.",
    tools: [
      "click_text", "ui_click", "mouse_click", "mouse_drag", "mouse_scroll",
      "type_text", "press_hotkey", "word_write_draft"
    ],
  },
  {
    id: "files_folders",
    title: "Create & Edit Files / Folders",
    desc: "Save or overwrite files, create folders, and create or delete schedules.",
    tools: ["write_file", "create_schedule", "delete_schedule"],
  },
  {
    id: "system_commands",
    title: "System Commands (PowerShell)",
    desc: "Run Windows PowerShell commands and scripts on your PC.",
    tools: ["run_powershell"],
  },
];

function updatePermModeHint(mode) {
  const el = document.getElementById("perm-mode-hint");
  const m = String(mode || "smart").toLowerCase();
  document.querySelectorAll("#perm-presets .perm-preset-card").forEach((btn) => {
    btn.classList.toggle("active", btn.dataset.mode === m);
  });
  const lockBtn = document.getElementById("btn-perm-lockdown");
  if (lockBtn) {
    const locked = m === "block_all";
    lockBtn.classList.toggle("active-lockdown", locked);
    lockBtn.textContent = locked ? "Resume Actions (Locked)" : "Pause All Actions";
  }
  if (!el) return;
  if (m === "autonomous") {
    el.textContent = "Full Control is active: anything not set to Block runs automatically without popups. Click 'Ask Me' on any category below to automatically switch to Smart mode.";
  } else if (m === "ask_always") {
    el.textContent = "Ask Every Time is active: MIKO will show a plain-English Allow / Cancel popup before every desktop action.";
  } else if (m === "block_all") {
    el.textContent = "All actions are paused (Lockdown). Pick any mode above or click Resume Actions to allow MIKO to act again.";
  } else {
    el.textContent = "Smart mode is active: Allow runs freely, Ask Me shows a plain-English approval popup, and Block prevents the action.";
  }
}

async function applyApprovalMode(nextMode, silentToast = false) {
  currentConfig = currentConfig || (await invoke("get_config"));
  currentConfig.permissions = currentConfig.permissions || { approval_mode: "smart", tool_policies: {}, allowed_paths: [] };
  currentConfig.permissions.approval_mode = nextMode;
  document.getElementById("perm-mode").value = nextMode;
  updatePermModeHint(nextMode);
  await invoke("update_config", { payload: currentConfig });
  if (!silentToast) {
    const names = { smart: "Smart", autonomous: "Full Control (No Popups)", ask_always: "Ask Every Time", block_all: "Lockdown (All Paused)" };
    showToast(`Permission mode set to ${names[nextMode] || nextMode}`);
  }
}

document.querySelectorAll("#perm-presets .perm-preset-card").forEach((btn) => {
  btn.addEventListener("click", async () => {
    try {
      await applyApprovalMode(btn.dataset.mode || "smart");
    } catch (err) {
      showToast(`Failed to save mode: ${err}`, true);
    }
  });
});

document.getElementById("btn-perm-lockdown")?.addEventListener("click", async () => {
  const cur = document.getElementById("perm-mode")?.value || "smart";
  const next = cur === "block_all" ? "smart" : "block_all";
  try {
    await applyApprovalMode(next);
  } catch (err) {
    showToast(`Failed to toggle lockdown: ${err}`, true);
  }
});

async function loadPermissions() {
  currentConfig = await invoke("get_config");
  const perms = currentConfig.permissions;
  const mode = perms.approval_mode || "smart";
  document.getElementById("perm-mode").value = mode;
  updatePermModeHint(mode);
  renderDashExecutionMode(perms.execution_mode || "drive");
  renderPrivacyShield(currentConfig.privacy || { mask_passwords: true, private_mode: false, private_app: "" });
  renderAppNotesList(currentConfig.app_notes || {});
  refreshRunningAppsPickers();
  document.getElementById("perm-paths").value = (perms.allowed_paths || []).join(", ");

  const mcpList = await invoke("get_mcp_status");
  const allTools = [...BUILTIN_TOOLS];
  const mcpToolNames = [];
  for (const srv of mcpList) {
    for (const t of srv.tools || []) {
      mcpToolNames.push(t.exposed_name);
      allTools.push({
        name: t.exposed_name,
        label: `Connector: ${srv.name} — ${t.original_name}`,
        desc: t.description || "External connector action",
        risk: "critical",
      });
    }
  }

  const DEFAULT_ALLOW_TOOLS = new Set([
    "read_file", "list_dir", "get_system_info", "search_web", "fetch_webpage", "clipboard_read", "clipboard_write",
    "load_skill", "save_memory", "search_memory", "see_screen", "find_text_on_screen", "locate_on_screen", "play_music",
    "media_control", "list_windows", "list_displays", "focus_window", "wait_ms", "wait_for_ui", "list_browser_tabs",
    "switch_browser_tab", "navigate_browser_tab", "ui_inspect", "list_schedules",
    "draw_on_screen", "track_faces_on_screen", "clear_screen_overlay"
  ]);
  const defaultPol = (name) => DEFAULT_ALLOW_TOOLS.has(name) ? "allow" : "ask";
  const normPol = (raw, name) => {
    const v = raw || defaultPol(name);
    if (v === "allow" || v === "ask" || v === "block") return v;
    return "ask";
  };

  const policies = perms.tool_policies || {};

  // Render simple 5-group view (+ MCP group if connected)
  const groups = [...SIMPLE_PERM_GROUPS];
  if (mcpToolNames.length > 0) {
    groups.push({
      id: "mcp_connectors",
      title: "External Connectors (MCP)",
      desc: `Actions from your ${mcpToolNames.length} connected MCP tools.`,
      tools: mcpToolNames,
    });
  }

  const simpleEl = document.getElementById("perm-simple-groups");
  if (simpleEl) {
    simpleEl.innerHTML = groups.map((g) => {
      const vals = g.tools.map((t) => normPol(policies[t], t));
      const unique = new Set(vals);
      const state = unique.size === 1 ? vals[0] : "mixed";
      return `<div class="perm-group-row" data-group="${escapeHtml(g.id)}">
        <div class="perm-group-info">
          <div class="perm-group-title">
            <span>${escapeHtml(g.title)}</span>
            ${state === "mixed" ? `<span class="perm-mixed-tag" title="Tools in this group have different settings in Advanced">Mixed</span>` : ""}
          </div>
          <div class="perm-group-desc">${escapeHtml(g.desc)}</div>
        </div>
        <div class="perm-seg" role="group" aria-label="${escapeHtml(g.title)}">
          <button type="button" class="perm-seg-btn ${state === "allow" ? "active-allow" : ""}" data-group="${escapeHtml(g.id)}" data-val="allow">Allow</button>
          <button type="button" class="perm-seg-btn ${state === "ask" ? "active-ask" : ""}" data-group="${escapeHtml(g.id)}" data-val="ask">Ask Me</button>
          <button type="button" class="perm-seg-btn ${state === "block" ? "active-block" : ""}" data-group="${escapeHtml(g.id)}" data-val="block">Block</button>
        </div>
      </div>`;
    }).join("");

    simpleEl.querySelectorAll(".perm-seg-btn").forEach((btn) => {
      btn.addEventListener("click", async () => {
        const gid = btn.dataset.group;
        const val = btn.dataset.val;
        const grp = groups.find((x) => x.id === gid);
        if (!grp) return;
        try {
          currentConfig = await invoke("get_config");
          currentConfig.permissions = currentConfig.permissions || { approval_mode: "smart", tool_policies: {}, allowed_paths: [] };
          currentConfig.permissions.tool_policies = currentConfig.permissions.tool_policies || {};
          for (const t of grp.tools) {
            currentConfig.permissions.tool_policies[t] = val;
          }
          let switchedMsg = "";
          if (val === "ask" && currentConfig.permissions.approval_mode === "autonomous") {
            currentConfig.permissions.approval_mode = "smart";
            switchedMsg = " (switched to Smart mode so popups will appear)";
          }
          await invoke("update_config", { payload: currentConfig });
          await loadPermissions();
          const label = val === "allow" ? "Allow" : val === "ask" ? "Ask Me" : "Block";
          showToast(`${grp.title} set to ${label}${switchedMsg}`);
        } catch (err) {
          showToast(`Failed to update permission: ${err}`, true);
        }
      });
    });
  }

  const counts = { allow: 0, ask: 0, block: 0 };
  allTools.forEach((t) => {
    const p = normPol(policies[t.name], t.name);
    counts[p] = (counts[p] || 0) + 1;
  });
  document.getElementById("perm-summary-pills").innerHTML =
    `<span class="pill-badge pill-allow">Allowed: ${counts.allow}</span>` +
    `<span class="pill-badge pill-ask">Ask Me: ${counts.ask}</span>` +
    `<span class="pill-badge pill-block">Blocked: ${counts.block}</span>`;

  const matrix = document.getElementById("perm-matrix");
  matrix.innerHTML = allTools.map((t) => {
    const val = normPol(policies[t.name], t.name);
    const safeName = escapeHtml(t.name);
    const risk = ["safe", "moderate", "critical"].includes(t.risk) ? t.risk : "moderate";
    const riskInfo = RISK_META[risk];
    return `<div class="list-item">
      <div>
        <div class="tool-title-row">
          <span class="tool-title risk-${risk}" title="Tool ID: ${safeName}">${escapeHtml(t.label)}</span>
          <span class="risk-tag risk-tag-${risk}">${escapeHtml(riskInfo.tag)}</span>
        </div>
        <div class="item-body">${escapeHtml(t.desc)}</div>
      </div>
      <select class="tool-policy-sel" data-tool="${safeName}">
        <option value="allow" ${val === "allow" ? "selected" : ""}>Allow</option>
        <option value="ask" ${val === "ask" ? "selected" : ""}>Ask Permission</option>
        <option value="block" ${val === "block" ? "selected" : ""}>Block</option>
      </select>
    </div>`;
  }).join("");

  await loadAuditLog();
}

document.getElementById("btn-save-perms").addEventListener("click", async () => {
  const btn = document.getElementById("btn-save-perms");
  try {
    currentConfig = currentConfig || (await invoke("get_config"));
    currentConfig.permissions = currentConfig.permissions || { approval_mode: "smart", tool_policies: {}, allowed_paths: [] };
    currentConfig.permissions.tool_policies = currentConfig.permissions.tool_policies || {};
    currentConfig.permissions.approval_mode = document.getElementById("perm-mode").value;
    currentConfig.permissions.allowed_paths = document
      .getElementById("perm-paths")
      .value.split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    document.querySelectorAll(".tool-policy-sel").forEach((sel) => {
      currentConfig.permissions.tool_policies[sel.dataset.tool] = sel.value;
    });
    await invoke("update_config", { payload: currentConfig });
    await loadPermissions();
    btn.textContent = "Saved ✓";
    showToast("Permissions & policies saved");
    setTimeout(() => { btn.textContent = "Save Policies"; }, 1800);
  } catch (err) {
    showToast(`Failed to save policies: ${err}`, true);
  }
});

async function loadAuditLog() {
  const filter = document.getElementById("audit-filter").value;
  const rows = await invoke("get_audit_log", { modeFilter: filter });
  const el = document.getElementById("audit-list");
  if (!rows.length) {
    el.innerHTML = `<div class="card">No audit entries for this filter.</div>`;
    return;
  }
  el.innerHTML = rows.map(renderAuditRow).join("");
}

document.getElementById("audit-filter").addEventListener("change", loadAuditLog);
document.getElementById("btn-clear-audit").addEventListener("click", async () => {
  await invoke("clear_audit_log");
  await loadAuditLog();
  showToast("Audit log cleared");
});

// 3. Connectors & MCP
function populateMcpFormFromPreset(p) {
  const isHttp = p.transport === "http";
  document.getElementById("mcp-name").value = p.name || "";
  document.getElementById("mcp-transport").value = isHttp ? "http" : "stdio";
  document.getElementById("mcp-cmd").value = p.cmd || "";
  document.getElementById("mcp-args").value = (p.args || []).join(" ");
  document.getElementById("mcp-url").value = p.url || "";
  document.getElementById("mcp-headers").value = p.headerHint ? `${p.headerHint}` : "";
  document.getElementById("mcp-env").value = p.envKey ? `${p.envKey}=` : "";
  toggleMcpTransportUI();
  document.getElementById("mcp-form-card")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  if (isHttp) {
    document.getElementById("mcp-headers").focus();
  } else {
    document.getElementById("mcp-env").focus();
  }
}

function populateMcpFormFromServer(srv) {
  const isHttp = srv.transport === "http";
  document.getElementById("mcp-name").value = srv.name || "";
  document.getElementById("mcp-transport").value = isHttp ? "http" : "stdio";
  document.getElementById("mcp-cmd").value = srv.command || "";
  document.getElementById("mcp-args").value = (srv.args || []).join(" ");
  document.getElementById("mcp-url").value = srv.url || "";
  document.getElementById("mcp-headers").value = Object.entries(srv.headers || {})
    .map(([k, v]) => `${k}: ${v}`)
    .join("\n");
  document.getElementById("mcp-env").value = Object.entries(srv.env || {})
    .map(([k, v]) => `${k}=${v}`)
    .join("\n");
  toggleMcpTransportUI();
  document.getElementById("mcp-form-card")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
}

function renderConnectorLogo(slug, label, small = false) {
  const icons = typeof CONNECTOR_ICONS !== "undefined" ? CONNECTOR_ICONS : {};
  const entry = icons[slug];
  const hex = entry?.hex || "6366F1";
  const cls = `connector-logo${small ? " sm" : ""}${entry?.mono ? " mono" : ""}`;
  if (entry?.inner) {
    return `<span class="${cls}" style="--brand-color:#${escapeHtml(hex)}"><svg viewBox="0 0 24 24" aria-hidden="true">${entry.inner}</svg></span>`;
  }
  if (entry?.d) {
    return `<span class="${cls}" style="--brand-color:#${escapeHtml(hex)}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="${escapeHtml(entry.d)}"/></svg></span>`;
  }
  const words = String(label || slug || "?").trim().split(/[\s.-]+/).filter(Boolean);
  const abbr = words.length >= 2
    ? `${words[0][0]}${words[1][0]}`.toUpperCase()
    : String(label || slug || "?").replace(/[^a-zA-Z0-9]/g, "").slice(0, 2).toUpperCase() || "?";
  return `<span class="${cls}" style="--brand-color:#${escapeHtml(hex)}"><span class="connector-monogram">${escapeHtml(abbr)}</span></span>`;
}

function renderConnectorDirectory() {
  const q = connectorSearchQuery.trim().toLowerCase();
  const list = typeof CONNECTOR_PRESETS !== "undefined" ? CONNECTOR_PRESETS : [];
  const cats = typeof CONNECTOR_CATEGORIES !== "undefined" ? CONNECTOR_CATEGORIES : [];
  const configured = currentConfig?.mcp_servers || [];

  const counts = {
    all: list.length,
    "no-signin": list.filter((p) => p.noSignIn).length,
  };
  list.forEach((p) => {
    counts[p.category] = (counts[p.category] || 0) + 1;
  });

  const pillsEl = document.getElementById("connector-cat-pills");
  if (pillsEl) {
    pillsEl.innerHTML = cats
      .map((c) => {
        const active = activeConnectorCategory === c.id ? "active" : "";
        const n = counts[c.id] ?? 0;
        return `<button class="cat-pill ${active}" data-cat="${escapeHtml(c.id)}">${escapeHtml(c.label)} (${n})</button>`;
      })
      .join("");
    pillsEl.querySelectorAll(".cat-pill").forEach((btn) => {
      btn.addEventListener("click", () => {
        activeConnectorCategory = btn.dataset.cat || "all";
        renderConnectorDirectory();
      });
    });
  }

  const filtered = list.filter((p) => {
    const catOk =
      activeConnectorCategory === "all" ||
      (activeConnectorCategory === "no-signin" ? Boolean(p.noSignIn) : p.category === activeConnectorCategory);
    if (!catOk) return false;
    if (!q) return true;
    return `${p.label} ${p.name} ${p.subgroup || ""} ${p.desc || ""} ${p.category || ""}`
      .toLowerCase()
      .includes(q);
  });

  const countEl = document.getElementById("connector-count");
  if (countEl) {
    countEl.textContent = filtered.length === list.length
      ? `${list.length} connectors`
      : `${filtered.length} of ${list.length} connectors`;
  }

  const presetsEl = document.getElementById("preset-connectors");
  if (!filtered.length) {
    presetsEl.innerHTML = `<div class="card">No connectors matched "${escapeHtml(connectorSearchQuery)}". Try another keyword or add a custom MCP server below.</div>`;
    return;
  }

  presetsEl.innerHTML = filtered.map((p) => {
    const existing = configured.find((s) => s.name === p.name);
    const added = Boolean(existing);
    const hasOAuth = Boolean(existing?.oauth?.access_token);
    const canOAuth = p.transport === "http" && !p.noSignIn;
    const transportTag = (p.transport || "stdio").toUpperCase();
    const noSignInBadge = p.noSignIn ? `<span class="badge-nosignin">No Sign-In</span>` : "";
    const oauthBadge = !p.noSignIn && canOAuth ? `<span class="badge-oauth">1-Click Sign In</span>` : "";
    const btnLabel = hasOAuth
      ? "Signed In ✓"
      : added
        ? "Configured ✓"
        : p.noSignIn
          ? "+ Add & Connect"
          : canOAuth
            ? "Sign In"
            : "Configure";
    const btnCls = added ? "" : "primary";
    const logoHtml = renderConnectorLogo(p.name, p.label, false);
    return `<div class="preset-card">
      <div>
        <div class="preset-head">
          ${logoHtml}
          <div style="min-width:0; flex:1;">
            <div class="preset-badges">
              <strong>${escapeHtml(p.label)}</strong>
              ${noSignInBadge}
              ${oauthBadge}
              <span class="badge-transport">${escapeHtml(transportTag)}</span>
            </div>
            <div class="preset-subgroup">${escapeHtml(p.subgroup || "")}</div>
          </div>
        </div>
        <p>${escapeHtml(p.desc)}</p>
      </div>
      <button class="preset-add-btn ${btnCls}" data-name="${escapeHtml(p.name)}">${btnLabel}</button>
    </div>`;
  }).join("");

  presetsEl.querySelectorAll(".preset-add-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const p = list.find((x) => x.name === btn.dataset.name);
      if (!p) return;
      const existing = (currentConfig.mcp_servers || []).find((s) => s.name === p.name);
      if (existing) {
        populateMcpFormFromServer(existing);
        showToast(`Loaded existing config for ${p.label}`);
        return;
      }
      if (p.noSignIn) {
        btn.disabled = true;
        btn.textContent = "Connecting...";
        const srv = {
          name: p.name,
          transport: p.transport === "http" ? "http" : "stdio",
          command: p.cmd || "",
          args: p.args || [],
          url: p.url || "",
          env: {},
          headers: {},
          enabled: true,
          disabled_tools: [],
          oauth: null,
        };
        currentConfig.mcp_servers = (currentConfig.mcp_servers || []).filter((s) => s.name !== srv.name);
        currentConfig.mcp_servers.push(srv);
        await invoke("update_config", { payload: currentConfig });
        await invoke("reload_mcp");
        await loadConnectors();
        showToast(`Added ${p.label}`);
      } else if (p.transport === "http" && p.url) {
        await runOAuthSignIn(p.name, p.url, p.label, btn, p);
      } else {
        populateMcpFormFromPreset(p);
      }
    });
  });
}

async function runOAuthSignIn(name, url, label, btnEl, fallbackPreset) {
  const prevText = btnEl ? btnEl.textContent : "";
  if (btnEl) {
    btnEl.disabled = true;
    btnEl.textContent = "Waiting for browser...";
  }
  const stEl = document.getElementById("mcp-test-status");
  if (stEl) stEl.textContent = `Opening browser to sign in to ${label}...`;
  try {
    const res = await invoke("oauth_sign_in_mcp", { name, url });
    if (res?.ok) {
      await loadConnectors();
      const msg = res.connected
        ? `Connected ${label} (${res.tools_count ?? 0} tools)`
        : `Signed in to ${label}: ${res.status || "ready"}`;
      if (stEl) stEl.textContent = msg;
      showToast(msg);
      return;
    }
    if (res?.no_oauth && fallbackPreset) {
      populateMcpFormFromPreset(fallbackPreset);
      const msg = `${label} uses an API key — paste it below`;
      if (stEl) stEl.textContent = msg;
      showToast(msg);
      return;
    }
    const errMsg = res?.error || "OAuth sign-in failed.";
    if (stEl) stEl.textContent = errMsg;
    showToast(errMsg, true);
  } catch (e) {
    const errMsg = String(e);
    if (stEl) stEl.textContent = errMsg;
    showToast(errMsg, true);
  } finally {
    if (btnEl) {
      btnEl.disabled = false;
      btnEl.textContent = prevText;
    }
  }
}

async function loadConnectors() {
  currentConfig = await invoke("get_config");
  renderConnectorDirectory();

  const statuses = await invoke("get_mcp_status");
  const statusMap = Object.fromEntries(statuses.map((s) => [s.name, s]));
  const listEl = document.getElementById("mcp-configured-list");
  const servers = currentConfig.mcp_servers || [];
  if (!servers.length) {
    listEl.innerHTML = `<div class="card">No MCP servers configured yet. Click any connector above (start with "No Sign-In" for instant zero-key servers) or add a custom server below.</div>`;
    return;
  }
  listEl.innerHTML = servers.map((srv, idx) => {
    const st = statusMap[srv.name];
    const badgeText = escapeHtml(st?.status_text || "Not connected");
    const badge = st?.connected ? `<span class="pill-badge pill-allow">${badgeText}</span>` : `<span class="pill-badge pill-ask">${badgeText}</span>`;
    const toolsHtml = (st?.tools || []).map((t) => {
      const off = (srv.disabled_tools || []).includes(t.original_name);
      const safeTool = escapeHtml(t.original_name);
      return `<button class="tool-chip ${off ? "off" : ""}" data-srv="${idx}" data-tool="${safeTool}" title="${escapeHtml(t.description)}">${safeTool}</button>`;
    }).join("");
    const detailText = srv.transport === "http" ? srv.url : `${srv.command} ${(srv.args || []).join(" ")}`;
    const srvLogo = renderConnectorLogo(srv.name, srv.name, true);
    const hasOAuth = Boolean(srv.oauth?.access_token);
    const oauthTag = hasOAuth ? ` <span class="badge-oauth" title="Token encrypted locally with Windows DPAPI">OAuth · Local Encrypted</span>` : "";
    const oauthActionBtn = srv.transport === "http" && srv.url
      ? (hasOAuth
          ? `${!st?.connected ? `<button class="mcp-oauth-in-btn primary" data-idx="${idx}">Reconnect</button>` : ""}<button class="mcp-oauth-out-btn" data-idx="${idx}">Sign Out</button>`
          : (!st?.connected ? `<button class="mcp-oauth-in-btn primary" data-idx="${idx}">Sign In</button>` : ""))
      : "";
    return `<div class="list-item" style="flex-direction:column;">
      <div class="row" style="width:100%; justify-content:space-between;">
        <div class="row" style="gap:10px; min-width:0; flex:1;">
          ${srvLogo}
          <div style="min-width:0;">
            <div class="item-meta"><strong>${escapeHtml(srv.name)}</strong> · ${escapeHtml(srv.transport)}${oauthTag}</div>
            <div class="item-body">${escapeHtml(detailText)}</div>
          </div>
        </div>
        <div class="row">
          ${badge}
          ${oauthActionBtn}
          <button class="mcp-edit-btn" data-idx="${idx}">Edit</button>
          <button class="mcp-toggle-btn" data-idx="${idx}">${srv.enabled ? "Disable" : "Enable"}</button>
          <button class="mcp-del-btn danger" data-idx="${idx}">Remove</button>
        </div>
      </div>
      ${toolsHtml ? `<div class="mcp-tools-wrap">${toolsHtml}</div>` : ""}
    </div>`;
  }).join("");

  listEl.querySelectorAll(".mcp-oauth-in-btn").forEach((b) => {
    b.addEventListener("click", async () => {
      const s = currentConfig.mcp_servers[Number(b.dataset.idx)];
      if (s?.url) await runOAuthSignIn(s.name, s.url, s.name, b, null);
    });
  });

  listEl.querySelectorAll(".mcp-oauth-out-btn").forEach((b) => {
    b.addEventListener("click", async () => {
      const s = currentConfig.mcp_servers[Number(b.dataset.idx)];
      if (!s) return;
      await invoke("oauth_sign_out_mcp", { name: s.name });
      await loadConnectors();
      showToast(`Signed out of ${s.name}`);
    });
  });

  listEl.querySelectorAll(".mcp-edit-btn").forEach((b) => {
    b.addEventListener("click", () => {
      const s = currentConfig.mcp_servers[Number(b.dataset.idx)];
      if (s) populateMcpFormFromServer(s);
    });
  });

  listEl.querySelectorAll(".mcp-toggle-btn").forEach((b) => {
    b.addEventListener("click", async () => {
      const s = currentConfig.mcp_servers[Number(b.dataset.idx)];
      s.enabled = !s.enabled;
      await invoke("update_config", { payload: currentConfig });
      await invoke("reload_mcp");
      await loadConnectors();
    });
  });

  listEl.querySelectorAll(".mcp-del-btn").forEach((b) => {
    b.addEventListener("click", async () => {
      currentConfig.mcp_servers.splice(Number(b.dataset.idx), 1);
      await invoke("update_config", { payload: currentConfig });
      await invoke("reload_mcp");
      await loadConnectors();
    });
  });

  listEl.querySelectorAll(".tool-chip").forEach((chip) => {
    chip.addEventListener("click", async () => {
      const srv = currentConfig.mcp_servers[Number(chip.dataset.srv)];
      const tname = chip.dataset.tool;
      srv.disabled_tools = srv.disabled_tools || [];
      if (srv.disabled_tools.includes(tname)) {
        srv.disabled_tools = srv.disabled_tools.filter((x) => x !== tname);
      } else {
        srv.disabled_tools.push(tname);
      }
      await invoke("update_config", { payload: currentConfig });
      await invoke("reload_mcp");
      await loadConnectors();
    });
  });
}

document.getElementById("connector-search")?.addEventListener("input", (e) => {
  connectorSearchQuery = e.target.value || "";
  renderConnectorDirectory();
});

document.getElementById("btn-paste-mcp-json")?.addEventListener("click", () => {
  const box = document.getElementById("mcp-paste-box");
  box?.classList.toggle("hidden");
  if (box && !box.classList.contains("hidden")) {
    document.getElementById("mcp-paste-input")?.focus();
  }
});

document.getElementById("btn-cancel-paste-json")?.addEventListener("click", () => {
  document.getElementById("mcp-paste-box")?.classList.add("hidden");
});

document.getElementById("btn-apply-paste-json")?.addEventListener("click", async () => {
  const raw = document.getElementById("mcp-paste-input")?.value?.trim();
  if (!raw) {
    showToast("Paste an mcpServers JSON object first", true);
    return;
  }
  try {
    const res = await invoke("import_mcp_json", { rawJson: raw });
    document.getElementById("mcp-paste-box")?.classList.add("hidden");
    await loadConnectors();
    showToast(`Imported ${res?.count ?? 0} MCP server(s)`);
  } catch (e) {
    showToast(String(e), true);
  }
});

function toggleMcpTransportUI() {
  const isHttp = document.getElementById("mcp-transport").value === "http";
  document.getElementById("mcp-cmd-wrap").classList.toggle("hidden", isHttp);
  document.getElementById("mcp-args-wrap").classList.toggle("hidden", isHttp);
  document.getElementById("mcp-env-wrap")?.classList.toggle("hidden", isHttp);
  document.getElementById("mcp-url-wrap").classList.toggle("hidden", !isHttp);
  document.getElementById("mcp-headers-wrap")?.classList.toggle("hidden", !isHttp);
  document.getElementById("btn-oauth-mcp")?.classList.toggle("hidden", !isHttp);
}
document.getElementById("mcp-transport").addEventListener("change", toggleMcpTransportUI);

function readMcpForm() {
  const env = {};
  document.getElementById("mcp-env").value.split(/\r?\n/).forEach((line) => {
    const eq = line.indexOf("=");
    if (eq > 0) env[line.slice(0, eq).trim()] = line.slice(eq + 1).trim();
  });
  const headers = {};
  (document.getElementById("mcp-headers")?.value || "").split(/\r?\n/).forEach((line) => {
    const colon = line.indexOf(":");
    if (colon > 0) {
      const k = line.slice(0, colon).trim();
      const v = line.slice(colon + 1).trim();
      if (k && v && !v.endsWith("...")) headers[k] = v;
    }
  });
  const name = document.getElementById("mcp-name").value.trim();
  const existing = (currentConfig?.mcp_servers || []).find((s) => s.name === name);
  return {
    name,
    transport: document.getElementById("mcp-transport").value,
    command: document.getElementById("mcp-cmd").value.trim(),
    args: document.getElementById("mcp-args").value.trim().split(/\s+/).filter(Boolean),
    url: document.getElementById("mcp-url").value.trim(),
    env,
    headers,
    enabled: true,
    disabled_tools: existing?.disabled_tools || [],
    oauth: existing?.oauth || null,
  };
}

document.getElementById("btn-oauth-mcp")?.addEventListener("click", async (e) => {
  const srv = readMcpForm();
  if (!srv.name || !srv.url) {
    showToast("Enter Server Name and Server URL first", true);
    return;
  }
  await runOAuthSignIn(srv.name, srv.url, srv.name, e.currentTarget, null);
});

document.getElementById("btn-test-mcp").addEventListener("click", async () => {
  const st = document.getElementById("mcp-test-status");
  st.textContent = "Testing...";
  const res = await invoke("test_mcp_server", { server: readMcpForm() });
  st.textContent = res.ok ? `Connected! Discovered ${res.tools.length} tools.` : `Failed: ${res.error}`;
});

document.getElementById("btn-add-mcp").addEventListener("click", async () => {
  const srv = readMcpForm();
  if (!srv.name) return;
  currentConfig.mcp_servers = (currentConfig.mcp_servers || []).filter((s) => s.name !== srv.name);
  currentConfig.mcp_servers.push(srv);
  await invoke("update_config", { payload: currentConfig });
  await invoke("reload_mcp");
  await loadConnectors();
});

document.getElementById("btn-reload-mcp").addEventListener("click", async () => {
  await invoke("reload_mcp");
  await loadConnectors();
});

document.getElementById("btn-import-antigravity").addEventListener("click", async () => {
  try {
    await invoke("import_mcp_json", { rawJson: null });
    await loadConnectors();
  } catch (e) {
    document.getElementById("mcp-test-status").textContent = String(e);
  }
});

// 4. Memory & History
document.querySelectorAll(".subtab-btn").forEach((b) => {
  b.addEventListener("click", () => {
    document.querySelectorAll(".subtab-btn").forEach((x) => x.classList.remove("active"));
    b.classList.add("active");
    const isFacts = b.dataset.sub === "facts";
    document.getElementById("sub-facts").classList.toggle("hidden", !isFacts);
    document.getElementById("sub-history").classList.toggle("hidden", isFacts);
  });
});

async function loadHistory(q = "") {
  const msgs = await invoke("get_history", { query: q });
  const el = document.getElementById("history-list");
  if (!msgs.length) {
    el.innerHTML = `<div class="card">No conversation history yet.</div>`;
    return;
  }
  el.innerHTML = msgs
    .map((m) => `<div class="list-item"><div><div class="item-meta">${escapeHtml(m.created_at)} · ${escapeHtml(m.role)}</div><div class="item-body"></div></div></div>`)
    .join("");
  el.querySelectorAll(".item-body").forEach((n, i) => { n.textContent = msgs[i].content; });
}

document.getElementById("history-search").addEventListener("input", (e) => loadHistory(e.target.value));
document.getElementById("btn-clear-history").addEventListener("click", async () => {
  await invoke("clear_history");
  await loadHistory();
});

async function loadMemory() {
  const facts = await invoke("get_memory");
  const el = document.getElementById("memory-list");
  if (!facts.length) {
    el.innerHTML = `<div class="card">No remembered facts yet.</div>`;
    return;
  }
  el.innerHTML = facts
    .map((f) => `<div class="list-item"><div><div class="item-meta">${escapeHtml(f.created_at)}</div><div class="item-body"></div></div><button class="danger" data-id="${f.id}">Delete</button></div>`)
    .join("");
  el.querySelectorAll(".item-body").forEach((n, i) => { n.textContent = facts[i].note; });
  el.querySelectorAll("button[data-id]").forEach((btn) => {
    btn.addEventListener("click", async () => {
      await invoke("delete_memory", { id: Number(btn.dataset.id) });
      await loadMemory();
    });
  });
}

document.getElementById("btn-add-fact").addEventListener("click", async () => {
  const input = document.getElementById("new-fact-input");
  const note = input.value.trim();
  if (!note) return;
  await invoke("add_memory", { note });
  input.value = "";
  await loadMemory();
});

// 5. Skills & Playbooks
const CURATED_GITHUB_SKILLS = [
  {
    name: "frontend-slides",
    title: "Frontend Slides",
    tag: "Presentations",
    desc: "Animated zero-dependency HTML presentations & slide decks.",
    url: "https://raw.githubusercontent.com/zarazhangrui/frontend-slides/main/SKILL.md",
  },
  {
    name: "frontend-design",
    title: "Frontend Design",
    tag: "Websites & UI",
    desc: "High-craft web layouts, typography & custom visual systems.",
    url: "https://raw.githubusercontent.com/anthropics/skills/main/skills/frontend-design/SKILL.md",
  },
  {
    name: "threejs-scenes",
    title: "Three.js Scenes",
    tag: "3D WebGL",
    desc: "Interactive 3D Three.js scenes, cameras & staging.",
    url: "https://raw.githubusercontent.com/full-stack-skills/threejs-skills/main/skills/threejs-scenes/SKILL.md",
  },
  {
    name: "threejs-animation",
    title: "Three.js Animation",
    tag: "3D Motion",
    desc: "3D keyframes, procedural motion & interactive WebGL loops.",
    url: "https://raw.githubusercontent.com/full-stack-skills/threejs-skills/main/skills/threejs-animation/SKILL.md",
  },
  {
    name: "web-artifacts-builder",
    title: "Web Artifacts Builder",
    tag: "Charts & Apps",
    desc: "Interactive HTML/JS widgets & Chart.js data dashboards.",
    url: "https://raw.githubusercontent.com/anthropics/skills/main/skills/web-artifacts-builder/SKILL.md",
  },
  {
    name: "canvas-design",
    title: "Canvas Design",
    tag: "Visuals",
    desc: "Visual posters, infographics & editorial compositions.",
    url: "https://raw.githubusercontent.com/anthropics/skills/main/skills/canvas-design/SKILL.md",
  },
  {
    name: "algorithmic-art",
    title: "Algorithmic Art",
    tag: "Generative",
    desc: "Generative art, shaders & interactive visual canvases.",
    url: "https://raw.githubusercontent.com/anthropics/skills/main/skills/algorithmic-art/SKILL.md",
  },
  {
    name: "pptx",
    title: "PowerPoint (.pptx)",
    tag: "Office",
    desc: "Structured PowerPoint slide deck creation & layouts.",
    url: "https://raw.githubusercontent.com/anthropics/skills/main/skills/pptx/SKILL.md",
  },
];

function isCuratedInstalled(item) {
  const target = item.name.toLowerCase();
  return allSkills.some((s) => {
    const sn = (s.name || "").toLowerCase();
    return sn === target || (target === "pptx" && sn === "pptx-official");
  });
}

function renderCuratedSkills() {
  const grid = document.getElementById("curated-skills-grid");
  if (!grid) return;
  grid.innerHTML = CURATED_GITHUB_SKILLS.map((item) => {
    const installed = isCuratedInstalled(item);
    return `<div class="curated-card">
      <div class="curated-head">
        <strong>${escapeHtml(item.title)}</strong>
        <span class="pill-badge pill-allow">${escapeHtml(item.tag)}</span>
      </div>
      <div class="curated-desc">${escapeHtml(item.desc)}</div>
      <div class="curated-foot">
        <span class="item-meta">${escapeHtml(item.name)}</span>
        ${
          installed
            ? `<span class="pill-badge pill-allow">Installed &#10003;</span>`
            : `<button class="curated-install-btn" data-url="${escapeHtml(item.url)}" data-name="${escapeHtml(item.name)}">Install</button>`
        }
      </div>
    </div>`;
  }).join("");

  grid.querySelectorAll(".curated-install-btn").forEach((btn) => {
    btn.addEventListener("click", async () => {
      const orig = btn.textContent;
      btn.disabled = true;
      btn.textContent = "Installing...";
      try {
        const info = await invoke("install_skill_from_github", {
          url: btn.dataset.url,
          name: btn.dataset.name || null,
        });
        showToast(`Installed skill "${info.name}"`);
        await loadSkills();
      } catch (err) {
        showToast(String(err), true);
        btn.disabled = false;
        btn.textContent = orig;
      }
    });
  });
}

document.getElementById("btn-install-github-skill")?.addEventListener("click", async () => {
  const inputEl = document.getElementById("skill-github-url");
  const btn = document.getElementById("btn-install-github-skill");
  const url = (inputEl?.value || "").trim();
  if (!url) {
    showToast("Paste a GitHub repo or SKILL.md URL first", true);
    return;
  }
  const orig = btn.textContent;
  btn.disabled = true;
  btn.textContent = "Installing...";
  try {
    const info = await invoke("install_skill_from_github", { url, name: null });
    if (inputEl) inputEl.value = "";
    showToast(`Installed "${info.name}" from GitHub`);
    await loadSkills();
  } catch (err) {
    showToast(String(err), true);
  } finally {
    btn.disabled = false;
    btn.textContent = orig;
  }
});

document.getElementById("skill-file-input").addEventListener("change", async (e) => {
  const file = e.target.files?.[0];
  if (!file) return;
  const text = await file.text();
  document.getElementById("skill-name").value = file.name.replace(/\.(md|txt)$/i, "");
  document.getElementById("skill-body").value = text;
});

document.getElementById("btn-save-skill").addEventListener("click", async () => {
  const name = document.getElementById("skill-name").value.trim();
  const description = document.getElementById("skill-desc").value.trim();
  const content = document.getElementById("skill-body").value.trim();
  if (!name || !content) return;
  await invoke("add_custom_skill", { name, description, content });
  document.getElementById("skill-name").value = "";
  document.getElementById("skill-desc").value = "";
  document.getElementById("skill-body").value = "";
  await loadSkills();
});

async function loadSkills() {
  currentConfig = await invoke("get_config");
  allSkills = await invoke("get_skills");
  renderCuratedSkills();
  await loadSkillDrafts();
  renderSkills(document.getElementById("skills-search").value || "");
}

async function updateDraftBadge() {
  try {
    const drafts = await invoke("list_skill_drafts");
    const pendingCount = (drafts || []).filter((d) => d.status === "pending").length;
    const badge = document.getElementById("skills-draft-badge");
    if (!badge) return;
    badge.textContent = String(pendingCount);
    badge.classList.toggle("hidden", pendingCount === 0);
  } catch (_) {}
}

async function loadSkillDrafts() {
  const section = document.getElementById("skill-drafts-section");
  const listEl = document.getElementById("skill-drafts-list");
  if (!section || !listEl) return;
  try {
    const drafts = await invoke("list_skill_drafts");
    const pending = (drafts || []).filter((d) => d.status === "pending");
    const badge = document.getElementById("skills-draft-badge");
    if (badge) {
      badge.textContent = String(pending.length);
      badge.classList.toggle("hidden", pending.length === 0);
    }
    if (!pending.length) {
      section.classList.add("hidden");
      listEl.innerHTML = "";
      return;
    }
    section.classList.remove("hidden");
    listEl.innerHTML = pending.map((d) => `
      <div class="draft-card">
        <div class="panel-head" style="margin-bottom:0;">
          <div>
            <strong>${escapeHtml(d.name)}</strong>
            <span class="pill-badge pill-ask">${escapeHtml(String(d.step_count))} steps</span>
          </div>
          <div class="row">
            <button class="primary draft-approve" data-id="${d.id}">Approve &amp; Save Skill</button>
            <button class="danger draft-dismiss" data-id="${d.id}">Dismiss</button>
          </div>
        </div>
        <div class="item-body">${escapeHtml(d.description)}</div>
        <div class="item-meta">Trigger: ${escapeHtml(d.trigger_summary)} · Created ${escapeHtml(d.created_at)}</div>
        <pre class="draft-preview">${escapeHtml(d.markdown_body)}</pre>
      </div>
    `).join("");

    listEl.querySelectorAll(".draft-approve").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          const savedName = await invoke("approve_skill_draft", { id: Number(btn.dataset.id) });
          showToast(`Skill "${savedName}" approved & activated`);
          await loadSkills();
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });

    listEl.querySelectorAll(".draft-dismiss").forEach((btn) => {
      btn.addEventListener("click", async () => {
        try {
          await invoke("dismiss_skill_draft", { id: Number(btn.dataset.id) });
          showToast("Skill draft dismissed");
          await loadSkillDrafts();
        } catch (err) {
          showToast(String(err), true);
        }
      });
    });
  } catch (err) {
    showToast(String(err), true);
  }
}

function renderSkills(filter) {
  const q = filter.toLowerCase();
  const disabled = currentConfig?.disabled_skills || [];
  const list = allSkills.filter((s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q)).slice(0, 80);
  const el = document.getElementById("skills-list");
  el.innerHTML = list.map((s) => {
    const isOff = disabled.includes(s.name);
    const safeName = escapeHtml(s.name);
    return `<div class="list-item">
      <div>
        <div class="item-meta"><strong>${safeName}</strong> · <span class="pill-badge pill-allow">${escapeHtml(s.source)}</span></div>
        <div class="item-body">${escapeHtml(s.description)}</div>
      </div>
      <div class="row">
        <button class="sk-toggle" data-name="${safeName}">${isOff ? "Enable" : "Disable"}</button>
        ${s.source === "custom" ? `<button class="sk-del danger" data-name="${safeName}">Delete</button>` : ""}
      </div>
    </div>`;
  }).join("");

  el.querySelectorAll(".sk-toggle").forEach((b) => {
    b.addEventListener("click", async () => {
      const n = b.dataset.name;
      currentConfig.disabled_skills = currentConfig.disabled_skills || [];
      if (currentConfig.disabled_skills.includes(n)) {
        currentConfig.disabled_skills = currentConfig.disabled_skills.filter((x) => x !== n);
      } else {
        currentConfig.disabled_skills.push(n);
      }
      await invoke("update_config", { payload: currentConfig });
      renderSkills(document.getElementById("skills-search").value || "");
    });
  });

  el.querySelectorAll(".sk-del").forEach((b) => {
    b.addEventListener("click", async () => {
      await invoke("remove_custom_skill", { name: b.dataset.name });
      await loadSkills();
    });
  });
}
document.getElementById("skills-search").addEventListener("input", (e) => renderSkills(e.target.value));

// 6. Learning & Guardrails
async function loadLearningTab() {
  currentConfig = await invoke("get_config");
  const g = currentConfig.guardrails || {};
  const l = currentConfig.learning || {};
  document.getElementById("g-profile").value = g.profile || "balanced";
  document.getElementById("g-redact").checked = g.redact_secrets !== false;
  document.getElementById("g-injection").checked = g.block_prompt_injection !== false;
  document.getElementById("g-truth").checked = g.truth_check_tools !== false;
  document.getElementById("g-rules").value = (g.custom_rules || []).join("\n");
  document.getElementById("l-enabled").checked = l.enabled !== false;
  document.getElementById("l-auto").checked = l.auto_activate !== false;

  const lessons = await invoke("get_lessons");
  const el = document.getElementById("lessons-list");
  if (!lessons.length) {
    el.innerHTML = `<div class="card">No self-learned rules yet. MIKO learns automatically from corrections, tool errors, or thumbs-down feedback.</div>`;
    return;
  }

  el.innerHTML = lessons
    .map((item) => {
      const badgeCls = item.status === "active" ? "pill-allow" : item.status === "pending" ? "pill-ask" : "pill-block";
      const nextStatus = item.status === "active" ? "disabled" : "active";
      const toggleLabel = item.status === "active" ? "Pause" : "Activate";
      return `<div class="list-item">
        <div>
          <div class="item-meta">
            <span class="pill-badge ${badgeCls}">${escapeHtml(item.status)}</span>
            <strong>${escapeHtml(item.category)}</strong> · ${escapeHtml(item.trigger_context || "general")} · used ${Number(item.times_applied || 0)}×
          </div>
          <div class="item-body"><strong>Rule:</strong> ${escapeHtml(item.better_rule)}</div>
          ${item.mistake ? `<div class="muted-text" style="font-size:12px;">Mistake avoided: ${escapeHtml(item.mistake)}</div>` : ""}
        </div>
        <div class="row">
          <button class="lesson-toggle" data-id="${item.id}" data-next="${nextStatus}">${toggleLabel}</button>
          <button class="danger lesson-del" data-id="${item.id}">Delete</button>
        </div>
      </div>`;
    })
    .join("");

  el.querySelectorAll(".lesson-toggle").forEach((b) => {
    b.addEventListener("click", async () => {
      await invoke("update_lesson_status", { id: Number(b.dataset.id), status: b.dataset.next });
      await loadLearningTab();
      await loadOverview();
    });
  });

  el.querySelectorAll(".lesson-del").forEach((b) => {
    b.addEventListener("click", async () => {
      await invoke("delete_lesson", { id: Number(b.dataset.id) });
      await loadLearningTab();
      await loadOverview();
    });
  });
}

document.getElementById("btn-save-learning-cfg")?.addEventListener("click", async () => {
  if (!currentConfig) return;
  currentConfig.guardrails = {
    profile: document.getElementById("g-profile").value || "balanced",
    redact_secrets: document.getElementById("g-redact").checked,
    block_prompt_injection: document.getElementById("g-injection").checked,
    truth_check_tools: document.getElementById("g-truth").checked,
    custom_rules: document
      .getElementById("g-rules")
      .value.split(/\r?\n/)
      .map((s) => s.trim())
      .filter(Boolean),
  };
  currentConfig.learning = {
    enabled: document.getElementById("l-enabled").checked,
    auto_activate: document.getElementById("l-auto").checked,
    max_lessons_in_prompt: currentConfig.learning?.max_lessons_in_prompt ?? 5,
  };
  await invoke("update_config", { payload: currentConfig });
  await loadOverview();
  showToast("Learning & Guardrails settings saved");
});

document.getElementById("btn-add-lesson")?.addEventListener("click", async () => {
  const triggerContext = document.getElementById("l-trigger").value.trim() || "general";
  const category = document.getElementById("l-category").value;
  const betterRule = document.getElementById("l-rule").value.trim();
  if (!betterRule) {
    showToast("Enter a rule first.", true);
    return;
  }
  try {
    await invoke("add_manual_lesson", { triggerContext, betterRule, category });
    document.getElementById("l-rule").value = "";
    await loadLearningTab();
    await loadOverview();
    showToast("Rule added to MIKO");
  } catch (err) {
    showToast(String(err), true);
  }
});

// 7. Voice, Brain & UI
function normalizeModelIdInput(raw, provider) {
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

function buildModelOptionsHtml(list, cur) {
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
  return { html: parts.join(""), inList };
}

function shouldKeepModelInputVisible(provider, selectValue) {
  return provider === "openrouter" || provider === "custom" || selectValue === "__custom__";
}

function updateDashModelInputMeta(provider) {
  const inp = document.getElementById("d-model");
  if (!inp) return;
  inp.placeholder = provider === "openrouter"
    ? "Or paste exact OpenRouter model ID (e.g. meta-llama/llama-3.3-70b-instruct:free)"
    : "Enter custom model ID";
}

function syncDashModelSelect(models, currentVal) {
  const sel = document.getElementById("d-model-select");
  const inp = document.getElementById("d-model");
  const provider = document.getElementById("d-provider")?.value || "";
  if (!sel || !inp) return;
  updateDashModelInputMeta(provider);
  const cur = normalizeModelIdInput(currentVal ?? inp.value ?? "", provider);
  const list = Array.isArray(models) ? models : [];
  const { html } = buildModelOptionsHtml(list, cur);
  sel.innerHTML = html;
  if (cur) {
    sel.value = cur;
    inp.value = cur;
  } else if (list.length) {
    sel.value = list[0].id;
    inp.value = list[0].id;
  } else {
    sel.value = "__custom__";
  }
  inp.classList.toggle("hidden", !shouldKeepModelInputVisible(provider, sel.value));
}

async function refreshDashModels(showErrors = false) {
  const provider = document.getElementById("d-provider").value;
  const apiKey = document.getElementById("d-apikey").value.trim();
  const baseUrl = document.getElementById("d-baseurl").value.trim();
  const cur = document.getElementById("d-model").value.trim();
  const btn = document.getElementById("btn-d-fetch-models");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "...";
  }
  try {
    const res = await invoke("list_provider_models", { provider, apiKey, baseUrl });
    if (res?.ok && Array.isArray(res.models) && res.models.length) {
      syncDashModelSelect(res.models, cur);
      if (showErrors) showToast(`Loaded ${res.models.length} ${provider} model(s)`);
    } else {
      syncDashModelSelect([], cur);
      if (showErrors && res?.error) showToast(res.error, true);
    }
  } catch (err) {
    syncDashModelSelect([], cur);
    if (showErrors) showToast(String(err), true);
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "↻";
    }
  }
}

async function loadSettingsTab() {
  currentConfig = await invoke("get_config");
  document.getElementById("d-provider").value = currentConfig.llm.provider;
  document.getElementById("d-model").value = currentConfig.llm.model;
  document.getElementById("d-apikey").value = currentConfig.llm.api_key || "";
  document.getElementById("d-baseurl").value = currentConfig.llm.base_url || "";
  syncDashModelSelect([], currentConfig.llm.model || "");
  document.getElementById("d-search-provider").value = currentConfig.search?.provider || "auto";
  document.getElementById("d-search-apikey").value = currentConfig.search?.api_key || "";
  const lang = currentConfig.voice.language || "en-US";
  document.getElementById("d-lang").value = lang;
  const rateVal = Number(currentConfig.voice.tts_rate ?? 8);
  const pitchVal = Number(currentConfig.voice.tts_pitch ?? 4);
  document.getElementById("d-tts-rate").value = rateVal;
  document.getElementById("d-tts-rate-val").textContent = `${rateVal >= 0 ? "+" : ""}${rateVal}%`;
  document.getElementById("d-tts-pitch").value = pitchVal;
  document.getElementById("d-tts-pitch-val").textContent = `${pitchVal >= 0 ? "+" : ""}${pitchVal} Hz`;
  document.getElementById("d-wake-phrases").value = (currentConfig.voice.wake_phrases || []).join(", ");
  document.getElementById("d-y-offset").value = currentConfig.ui.notch_y_offset ?? 6;
  refreshMikoBrowserStatus();
  document.getElementById("d-tts").checked = Boolean(currentConfig.voice.tts_enabled);
  document.getElementById("d-wake").checked = Boolean(currentConfig.voice.wake_enabled);
  document.getElementById("d-barge-in").checked = currentConfig.voice.voice_barge_in !== false;
  document.getElementById("d-local-vad").checked = currentConfig.voice.local_vad_enabled !== false;
  document.getElementById("d-wake-engine").value = currentConfig.voice.wake_engine || "hybrid";
  document.getElementById("d-local-wake-model").value = currentConfig.voice.local_wake_model || "enrolled_miko";
  const sensVal = Number(currentConfig.voice.local_wake_sensitivity ?? 0.55);
  document.getElementById("d-wake-sensitivity").value = sensVal.toFixed(2);
  document.getElementById("d-wake-sens-val").textContent = sensVal.toFixed(2);
  const vmEl = document.getElementById("d-voice-mode");
  if (vmEl) vmEl.value = currentConfig.voice.voice_mode || "standard";
  const lvEl = document.getElementById("d-live-voice");
  if (lvEl) lvEl.value = currentConfig.voice.gemini_live_voice || "Aoede";
  const lkEl = document.getElementById("d-live-apikey");
  if (lkEl) lkEl.value = currentConfig.voice.gemini_live_api_key || "";
  const legEl = document.getElementById("d-live-echo-guard");
  if (legEl) legEl.checked = currentConfig.voice.gemini_live_echo_guard !== false;
  const lvisEl = document.getElementById("d-live-vision");
  if (lvisEl) lvisEl.checked = currentConfig.voice.live_vision_enabled !== false;
  const lmInp = document.getElementById("d-live-model");
  const curLiveModel = currentConfig.voice.gemini_live_model || "gemini-3.1-flash-live-preview";
  if (lmInp) lmInp.value = curLiveModel;
  syncDashLiveModelSelect([], curLiveModel);
  populateDashVoiceSelect(lang, currentConfig.voice.tts_voice || "en-US-JennyNeural");
  refreshDashLocalVoiceStatus();
  refreshDashModels(false);
  refreshDashLiveModels(false);
  syncVoiceModeCards(currentConfig.voice.voice_mode || "standard");
  updateSettingsRibbon();
}

function syncDashLiveModelSelect(models, currentVal) {
  const sel = document.getElementById("d-live-model-select");
  const inp = document.getElementById("d-live-model");
  if (!sel || !inp) return;
  const cur = (currentVal ?? inp.value ?? "gemini-3.1-flash-live-preview").trim();
  const list = Array.isArray(models) && models.length
    ? models
    : [
        { id: "gemini-3.1-flash-live-preview", label: "gemini-3.1-flash-live-preview (Recommended)" },
        { id: "gemini-2.5-flash-native-audio-preview-12-2025", label: "gemini-2.5-flash-native-audio-preview-12-2025" },
        { id: "gemini-live-2.5-flash-native-audio", label: "gemini-live-2.5-flash-native-audio" },
      ];
  const opts = list.map((m) => `<option value="${escapeHtml(m.id)}">${escapeHtml(m.label || m.id)}</option>`);
  if (cur && !list.some((m) => m.id === cur)) {
    opts.unshift(`<option value="${escapeHtml(cur)}">${escapeHtml(cur)}</option>`);
  }
  opts.push(`<option value="__custom__">Custom Live model ID...</option>`);
  sel.innerHTML = opts.join("");
  sel.value = cur || list[0].id;
  inp.value = sel.value;
  inp.classList.add("hidden");
}

async function refreshDashLiveModels(showFeedback = false) {
  const btn = document.getElementById("btn-dash-fetch-live-models");
  const cur = document.getElementById("d-live-model")?.value.trim() || "gemini-3.1-flash-live-preview";
  const apiKey = document.getElementById("d-live-apikey")?.value.trim() || "";
  if (btn) { btn.disabled = true; btn.textContent = "..."; }
  try {
    const res = await invoke("list_gemini_live_models", { apiKey: apiKey || null });
    if (Array.isArray(res?.models) && res.models.length) {
      syncDashLiveModelSelect(res.models, cur);
      if (showFeedback) showToast(`Loaded ${res.models.length} Gemini Live model(s)`);
    } else if (showFeedback && res?.error) {
      showToast(res.error, true);
    }
  } catch (err) {
    if (showFeedback) showToast(String(err), true);
  } finally {
    if (btn) { btn.disabled = false; btn.textContent = "↻"; }
  }
}

async function populateDashVoiceSelect(language, preferredVoice) {
  const sel = document.getElementById("d-voice");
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
    for (const v of (allVoices || []).slice(0, 80)) {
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

async function refreshDashLocalVoiceStatus() {
  const el = document.getElementById("d-local-voice-status");
  if (!el) return;
  try {
    const st = await invoke("get_local_voice_status");
    const ortTxt = st.ort_available ? "ONNX Runtime: Ready" : "ONNX Runtime: Missing";
    const vadTxt = st.silero_vad_ready ? "Silero VAD: Ready" : "Silero VAD: Not installed";
    const owwTxt = st.oww_backbone_ready ? "openWakeWord: Ready" : "openWakeWord: Not installed";
    el.textContent = `${ortTxt} · ${vadTxt} · ${owwTxt} · Enrolled Samples: ${st.enrolled_samples}/5`;
    const allReady = Boolean(st.ort_available && st.silero_vad_ready && st.oww_backbone_ready);
    const badgeEl = document.getElementById("d-local-ready-badge");
    if (badgeEl) {
      badgeEl.textContent = allReady ? "✓ Local Models Ready" : "Setup Needed";
      badgeEl.classList.toggle("ready", allReady);
      badgeEl.classList.toggle("missing", !allReady);
    }
    const dlBtn = document.getElementById("btn-dash-download-local");
    if (dlBtn) {
      dlBtn.classList.toggle("primary", !allReady);
      dlBtn.textContent = allReady ? "Re-download Models (~4.5 MB)" : "Download Local Models (~4.5 MB)";
    }
  } catch (err) {
    el.textContent = `Status check failed: ${err}`;
  }
}

document.getElementById("d-model-select")?.addEventListener("change", (e) => {
  const v = e.target.value;
  const inp = document.getElementById("d-model");
  const provider = document.getElementById("d-provider")?.value || "";
  if (v === "__custom__") {
    inp.classList.remove("hidden");
    inp.focus();
  } else {
    inp.value = v;
    inp.classList.toggle("hidden", !shouldKeepModelInputVisible(provider, v));
  }
});

document.getElementById("d-model")?.addEventListener("blur", (e) => {
  const provider = document.getElementById("d-provider")?.value || "";
  const cleaned = normalizeModelIdInput(e.target.value, provider);
  if (cleaned !== e.target.value) e.target.value = cleaned;
  const sel = document.getElementById("d-model-select");
  if (!sel) return;
  const hasOpt = Array.from(sel.options).some((o) => o.value === cleaned);
  if (cleaned && hasOpt) {
    sel.value = cleaned;
  } else if (cleaned) {
    sel.value = "__custom__";
  }
});

document.getElementById("d-model")?.addEventListener("paste", () => {
  setTimeout(() => {
    const inp = document.getElementById("d-model");
    const provider = document.getElementById("d-provider")?.value || "";
    if (!inp) return;
    const cleaned = normalizeModelIdInput(inp.value, provider);
    if (cleaned !== inp.value) inp.value = cleaned;
    const sel = document.getElementById("d-model-select");
    if (sel && cleaned) {
      const hasOpt = Array.from(sel.options).some((o) => o.value === cleaned);
      sel.value = hasOpt ? cleaned : "__custom__";
    }
    scheduleSettingsAutoSave();
  }, 0);
});

document.getElementById("btn-d-fetch-models")?.addEventListener("click", () => refreshDashModels(true));

let dashKeyTimer = null;
document.getElementById("d-apikey")?.addEventListener("input", () => {
  clearTimeout(dashKeyTimer);
  dashKeyTimer = setTimeout(() => refreshDashModels(false), 550);
});
document.getElementById("d-apikey")?.addEventListener("blur", () => refreshDashModels(false));

document.getElementById("d-provider").addEventListener("change", (e) => {
  const p = e.target.value;
  const baseEl = document.getElementById("d-baseurl");
  const modelEl = document.getElementById("d-model");
  if (p === "openrouter") {
    baseEl.value = "https://openrouter.ai/api/v1";
    const m = modelEl.value.trim();
    if (!m || !m.includes("/")) modelEl.value = "openrouter/free";
  } else if (p === "ollama") {
    baseEl.value = "http://localhost:11434/v1";
    modelEl.value = "llama3.2";
  } else if (p === "gemini") {
    baseEl.value = "";
    modelEl.value = "gemini-3.5-flash-lite";
  } else if (p === "openai") {
    baseEl.value = "";
    modelEl.value = "gpt-4o-mini";
  } else if (p === "anthropic") {
    baseEl.value = "";
    modelEl.value = "claude-3-5-sonnet-latest";
  }
  syncDashModelSelect([], modelEl.value);
  refreshDashModels(false);
});

document.getElementById("btn-dash-test-conn")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-dash-test-conn");
  const statusEl = document.getElementById("d-conn-status");
  btn.disabled = true;
  if (statusEl) statusEl.textContent = "Testing...";
  try {
    const res = await invoke("test_connection", {
      payload: {
        provider: document.getElementById("d-provider").value,
        model: normalizeModelIdInput(document.getElementById("d-model").value, document.getElementById("d-provider").value),
        api_key: document.getElementById("d-apikey").value.trim(),
        base_url: document.getElementById("d-baseurl").value.trim(),
        temperature: 0.4,
        max_tool_steps: 8,
      },
    });
    const sec = res?.elapsed_ms ? ` (${(res.elapsed_ms / 1000).toFixed(1)}s)` : "";
    if (res?.ok) {
      if (statusEl) statusEl.textContent = `Connected!${sec}`;
      showToast(`Connected!${sec}`);
    } else {
      const msg = res?.error || "Connection failed";
      if (statusEl) statusEl.textContent = msg;
      showToast(msg, true);
    }
  } catch (err) {
    if (statusEl) statusEl.textContent = String(err);
    showToast(String(err), true);
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("d-lang")?.addEventListener("change", (e) => {
  populateDashVoiceSelect(e.target.value, "");
});
document.getElementById("d-tts-rate")?.addEventListener("input", (e) => {
  const v = Number(e.target.value);
  document.getElementById("d-tts-rate-val").textContent = `${v >= 0 ? "+" : ""}${v}%`;
});
document.getElementById("d-tts-pitch")?.addEventListener("input", (e) => {
  const v = Number(e.target.value);
  document.getElementById("d-tts-pitch-val").textContent = `${v >= 0 ? "+" : ""}${v} Hz`;
});
document.getElementById("d-wake-sensitivity")?.addEventListener("input", (e) => {
  document.getElementById("d-wake-sens-val").textContent = Number(e.target.value).toFixed(2);
});

document.getElementById("btn-dash-download-local")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-dash-download-local");
  const stEl = document.getElementById("d-local-voice-status");
  btn.disabled = true;
  stEl.textContent = "Downloading Silero VAD + openWakeWord ONNX models...";
  try {
    const preset = document.getElementById("d-local-wake-model").value;
    await invoke("download_local_voice_models", { preset });
    await refreshDashLocalVoiceStatus();
    showToast("Local ONNX voice models installed & activated");
  } catch (err) {
    stEl.textContent = `Download failed: ${err}`;
    showToast(`Model download failed: ${err}`);
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("btn-dash-enroll-wake")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-dash-enroll-wake");
  const stEl = document.getElementById("d-local-voice-status");
  btn.disabled = true;
  stEl.textContent = "Listening for 1.8s — say 'Hey MIKO' clearly now...";
  try {
    const label = (document.getElementById("d-wake-phrases").value.split(",")[0] || "Hey MIKO").trim();
    const st = await invoke("enroll_local_wake_sample", { label });
    await refreshDashLocalVoiceStatus();
    showToast(`Enrolled voice sample (${st.enrolled_samples}/5)`);
  } catch (err) {
    stEl.textContent = `Enrollment failed: ${err}`;
    showToast(`Enrollment error: ${err}`);
  } finally {
    btn.disabled = false;
  }
});

document.getElementById("btn-dash-clear-enroll")?.addEventListener("click", async () => {
  try {
    await invoke("clear_local_wake_samples");
    await refreshDashLocalVoiceStatus();
    showToast("Cleared enrolled wake samples");
  } catch (err) {
    showToast(`Clear failed: ${err}`);
  }
});

document.getElementById("d-test-voice").addEventListener("click", () => {
  invoke("test_voice", {
    ttsVoice: document.getElementById("d-voice").value,
    language: document.getElementById("d-lang").value,
    ttsRate: Number(document.getElementById("d-tts-rate").value),
    ttsPitch: Number(document.getElementById("d-tts-pitch").value),
  });
});

document.getElementById("d-live-model-select")?.addEventListener("change", (e) => {
  const inp = document.getElementById("d-live-model");
  if (!inp) return;
  if (e.target.value === "__custom__") {
    inp.classList.remove("hidden");
    inp.focus();
  } else {
    inp.value = e.target.value;
    inp.classList.add("hidden");
  }
});

document.getElementById("btn-dash-fetch-live-models")?.addEventListener("click", () => {
  refreshDashLiveModels(true);
});

document.getElementById("btn-dash-test-live")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-dash-test-live");
  const st = document.getElementById("d-live-test-status");
  if (!btn || !st) return;
  btn.disabled = true;
  st.textContent = "Connecting WebSocket...";
  try {
    const apiKey = document.getElementById("d-live-apikey")?.value.trim() || "";
    const model = document.getElementById("d-live-model")?.value.trim() || "gemini-3.1-flash-live-preview";
    const voiceName = document.getElementById("d-live-voice")?.value || "Aoede";
    const res = await invoke("test_gemini_live_connection", {
      apiKey: apiKey || null,
      model,
      voiceName,
    });
    if (res?.ok) {
      st.textContent = `Connected (${res.elapsed_ms} ms)`;
      showToast(`Gemini Live connected in ${res.elapsed_ms} ms`);
    } else {
      st.textContent = res?.error || "Connection failed";
      showToast(res?.error || "Gemini Live connection failed", true);
    }
  } catch (err) {
    st.textContent = String(err);
    showToast(String(err), true);
  } finally {
    btn.disabled = false;
  }
});

async function saveDashboardSettings(silent = false) {
  if (!currentConfig) return;
  const dashProv = document.getElementById("d-provider").value;
  currentConfig.llm.provider = dashProv;
  currentConfig.llm.model = normalizeModelIdInput(document.getElementById("d-model").value, dashProv) || "gemini-3.5-flash-lite";
  currentConfig.llm.api_key = document.getElementById("d-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("d-baseurl").value.trim();
  currentConfig.search = {
    provider: document.getElementById("d-search-provider").value || "auto",
    api_key: document.getElementById("d-search-apikey").value.trim(),
  };
  currentConfig.voice.language = document.getElementById("d-lang").value;
  currentConfig.voice.tts_voice = document.getElementById("d-voice").value;
  currentConfig.voice.tts_rate = Number(document.getElementById("d-tts-rate").value);
  currentConfig.voice.tts_pitch = Number(document.getElementById("d-tts-pitch").value);
  currentConfig.voice.wake_phrases = document.getElementById("d-wake-phrases").value.split(",").map((s) => s.trim()).filter(Boolean);
  currentConfig.ui.notch_y_offset = Number(document.getElementById("d-y-offset").value) || 6;
  currentConfig.voice.tts_enabled = document.getElementById("d-tts").checked;
  currentConfig.voice.wake_enabled = document.getElementById("d-wake").checked;
  currentConfig.voice.voice_barge_in = document.getElementById("d-barge-in").checked;
  currentConfig.voice.local_vad_enabled = document.getElementById("d-local-vad").checked;
  currentConfig.voice.wake_engine = document.getElementById("d-wake-engine").value || "hybrid";
  currentConfig.voice.local_wake_model = document.getElementById("d-local-wake-model").value || "enrolled_miko";
  currentConfig.voice.local_wake_sensitivity = Number(document.getElementById("d-wake-sensitivity").value) || 0.55;
  currentConfig.voice.voice_mode = document.getElementById("d-voice-mode")?.value || "standard";
  currentConfig.voice.gemini_live_model = document.getElementById("d-live-model")?.value.trim() || "gemini-3.1-flash-live-preview";
  currentConfig.voice.gemini_live_voice = document.getElementById("d-live-voice")?.value || "Aoede";
  currentConfig.voice.gemini_live_api_key = document.getElementById("d-live-apikey")?.value.trim() || "";
  currentConfig.voice.gemini_live_echo_guard = document.getElementById("d-live-echo-guard")?.checked ?? true;
  currentConfig.voice.live_vision_enabled = document.getElementById("d-live-vision")?.checked ?? true;
  await invoke("update_config", { payload: currentConfig });
  updateSettingsRibbon();
  const stEl = document.getElementById("d-save-status");
  if (stEl) stEl.textContent = silent ? "✓ Auto-saved" : "✓ Settings saved";
  if (!silent) showToast("Settings saved");
}

document.getElementById("btn-dash-save-cfg").addEventListener("click", () => {
  saveDashboardSettings(false);
});

async function refreshMikoBrowserStatus() {
  const statusEl = document.getElementById("d-browser-status");
  const toggleBtn = document.getElementById("btn-browser-toggle");
  if (!statusEl) return;
  try {
    const st = await invoke("get_miko_browser_status");
    if (st.open_tabs === 0) {
      statusEl.textContent = "No tabs open · Isolated WebView2 profile ready.";
      if (toggleBtn) toggleBtn.textContent = "Open Browser";
    } else {
      statusEl.textContent = `${st.open_tabs} tab(s) open · ${st.any_visible ? "Visible" : "Hidden in background"}`;
      if (toggleBtn) toggleBtn.textContent = st.any_visible ? "Hide Browser" : "Show Browser";
    }
  } catch (_) {}
}

document.getElementById("btn-browser-toggle")?.addEventListener("click", async () => {
  try {
    const msg = await invoke("toggle_miko_browser_visibility");
    showToast(msg);
    await refreshMikoBrowserStatus();
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("btn-browser-clear")?.addEventListener("click", async () => {
  try {
    const msg = await invoke("clear_miko_browser_profile");
    showToast(msg);
    await refreshMikoBrowserStatus();
  } catch (err) {
    showToast(String(err), true);
  }
});

// Token Usage Analytics
function formatLocalDate(dt) {
  const y = dt.getFullYear();
  const m = String(dt.getMonth() + 1).padStart(2, "0");
  const d = String(dt.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

function formatCompactNum(n) {
  const val = Number(n || 0);
  if (val >= 1_000_000) return `${(val / 1_000_000).toFixed(2)}M`;
  if (val >= 1_000) return `${(val / 1_000).toFixed(1)}k`;
  return val.toLocaleString();
}

let tokFiltersInitialized = false;
function ensureTokDefaultDates() {
  if (tokFiltersInitialized) return;
  tokFiltersInitialized = true;
  applyTokQuickRange("daily", false);
}

function applyTokQuickRange(range, reload = true) {
  const now = new Date();
  const fromEl = document.getElementById("tok-from");
  const toEl = document.getElementById("tok-to");
  const groupEl = document.getElementById("tok-group");
  document.querySelectorAll("#tok-range-pills .cat-pill").forEach((p) => {
    p.classList.toggle("active", p.dataset.range === range);
  });

  if (range === "daily") {
    const iso = formatLocalDate(now);
    fromEl.value = iso;
    toEl.value = iso;
    groupEl.value = "hour";
  } else if (range === "weekly") {
    const start = new Date(now);
    start.setDate(start.getDate() - 6);
    fromEl.value = formatLocalDate(start);
    toEl.value = formatLocalDate(now);
    groupEl.value = "day";
  } else if (range === "monthly") {
    const start = new Date(now);
    start.setDate(start.getDate() - 29);
    fromEl.value = formatLocalDate(start);
    toEl.value = formatLocalDate(now);
    groupEl.value = "day";
  } else {
    fromEl.value = "";
    toEl.value = "";
    groupEl.value = "month";
  }
  if (reload) loadTokenUsage();
}

function currentTokQuery() {
  ensureTokDefaultDates();
  return {
    startDate: document.getElementById("tok-from").value || null,
    endDate: document.getElementById("tok-to").value || null,
    groupBy: document.getElementById("tok-group").value || "day",
    provider: document.getElementById("tok-provider").value || "all",
    model: document.getElementById("tok-model").value || "all",
  };
}

async function loadTokenUsage() {
  const q = currentTokQuery();
  try {
    const rep = await invoke("get_token_usage", q);
    const provSel = document.getElementById("tok-provider");
    const modSel = document.getElementById("tok-model");
    const prevProv = provSel.value;
    const prevMod = modSel.value;

    provSel.innerHTML = `<option value="all">All Providers</option>` +
      (rep.providers || []).map((p) => `<option value="${escapeHtml(p)}">${escapeHtml(p)}</option>`).join("");
    if (prevProv && Array.from(provSel.options).some((o) => o.value === prevProv)) provSel.value = prevProv;

    modSel.innerHTML = `<option value="all">All Models</option>` +
      (rep.models || []).map((m) => `<option value="${escapeHtml(m)}">${escapeHtml(m)}</option>`).join("");
    if (prevMod && Array.from(modSel.options).some((o) => o.value === prevMod)) modSel.value = prevMod;

    const s = rep.summary || {};
    const avgPerCall = s.total_calls ? Math.round((s.total_tokens || 0) / s.total_calls) : 0;
    const cards = [
      { label: "Total Tokens", value: formatCompactNum(s.total_tokens) },
      { label: "Prompt / Input", value: formatCompactNum(s.total_prompt) },
      { label: "Output Tokens", value: formatCompactNum(s.total_output) },
      { label: "Reasoning Tokens", value: formatCompactNum(s.total_thoughts) },
      { label: "Est. API Cost", value: `$${Number(s.est_cost_usd || 0).toFixed(4)}` },
      { label: "LLM Calls (Avg)", value: `${s.total_calls || 0} (${formatCompactNum(avgPerCall)}/call)` },
    ];
    document.getElementById("tok-summary-cards").innerHTML = cards
      .map((c) => `<div class="card"><div class="card-label">${escapeHtml(c.label)}</div><div class="card-value">${escapeHtml(c.value)}</div></div>`)
      .join("");

    renderTokenChartSvg(rep.series || []);
    renderTokenBreakdowns(rep.by_model || [], rep.by_source || [], s.total_tokens || 0);
  } catch (err) {
    showToast(String(err), true);
  }
}

function renderTokenChartSvg(series) {
  const wrap = document.getElementById("tok-chart-wrap");
  if (!wrap) return;
  if (!series.length) {
    wrap.innerHTML = `<div class="item-meta" style="padding:36px 12px; text-align:center;">No token usage recorded for this filter range yet.</div>`;
    return;
  }
  const maxTotal = Math.max(1, ...series.map((b) => Number(b.total_tokens || 0)));
  const padL = 48;
  const padR = 16;
  const padT = 16;
  const padB = 34;
  const plotW = Math.max(540, series.length * 36) - padL - padR;
  const svgW = plotW + padL + padR;
  const svgH = 230;
  const plotH = svgH - padT - padB;
  const slotW = plotW / series.length;
  const barW = Math.max(10, Math.min(34, slotW * 0.62));

  const gridSteps = [0, 0.25, 0.5, 0.75, 1];
  const gridSvg = gridSteps.map((f) => {
    const y = (padT + plotH * (1 - f)).toFixed(1);
    const val = Math.round(maxTotal * f);
    return `<line x1="${padL}" y1="${y}" x2="${svgW - padR}" y2="${y}" class="tok-grid-line" />
      <text x="${padL - 6}" y="${Number(y) + 3}" text-anchor="end" class="tok-axis-label">${escapeHtml(formatCompactNum(val))}</text>`;
  }).join("");

  const labelStep = Math.max(1, Math.ceil(series.length / 10));
  const barsSvg = series.map((b, idx) => {
    const x = padL + idx * slotW + (slotW - barW) / 2;
    const pTok = Number(b.prompt_tokens || 0);
    const oTok = Number(b.output_tokens || 0);
    const tTok = Number(b.thoughts_tokens || 0);

    const pH = (pTok / maxTotal) * plotH;
    const oH = (oTok / maxTotal) * plotH;
    const tH = (tTok / maxTotal) * plotH;

    const pY = padT + plotH - pH;
    const oY = pY - oH;
    const tY = oY - tH;

    const lbl = idx % labelStep === 0
      ? `<text x="${(x + barW / 2).toFixed(1)}" y="${svgH - 10}" text-anchor="middle" class="tok-axis-label">${escapeHtml(b.bucket.length > 11 ? b.bucket.slice(5) : b.bucket)}</text>`
      : "";

    return `<g class="tok-bar-group" data-idx="${idx}">
      <rect x="${x.toFixed(1)}" y="${pY.toFixed(1)}" width="${barW.toFixed(1)}" height="${pH.toFixed(1)}" fill="#10b981" rx="2" />
      <rect x="${x.toFixed(1)}" y="${oY.toFixed(1)}" width="${barW.toFixed(1)}" height="${oH.toFixed(1)}" fill="#38bdf8" rx="2" />
      <rect x="${x.toFixed(1)}" y="${tY.toFixed(1)}" width="${barW.toFixed(1)}" height="${tH.toFixed(1)}" fill="#a78bfa" rx="2" />
      ${lbl}
    </g>`;
  }).join("");

  wrap.innerHTML = `<svg class="tok-svg" viewBox="0 0 ${svgW} ${svgH}" preserveAspectRatio="none">${gridSvg}${barsSvg}</svg><div id="tok-tooltip" class="tok-tooltip hidden"></div>`;
  const tip = document.getElementById("tok-tooltip");
  wrap.querySelectorAll(".tok-bar-group").forEach((g) => {
    g.addEventListener("mousemove", (ev) => {
      const b = series[Number(g.dataset.idx)];
      if (!b || !tip) return;
      tip.innerHTML = `<strong>${escapeHtml(b.bucket)}</strong><br/>Total: ${Number(b.total_tokens).toLocaleString()} (${b.calls} calls)<br/>Prompt: ${Number(b.prompt_tokens).toLocaleString()} · Output: ${Number(b.output_tokens).toLocaleString()} · Reasoning: ${Number(b.thoughts_tokens).toLocaleString()}<br/>Est. Cost: $${Number(b.est_cost_usd || 0).toFixed(4)}`;
      const rect = wrap.getBoundingClientRect();
      tip.style.left = `${Math.min(rect.width - 210, Math.max(8, ev.clientX - rect.left + 12))}px`;
      tip.style.top = `${Math.max(4, ev.clientY - rect.top - 48)}px`;
      tip.classList.remove("hidden");
    });
    g.addEventListener("mouseleave", () => tip?.classList.add("hidden"));
  });
}

function renderTokenBreakdowns(byModel, bySource, grandTotal) {
  const denom = Math.max(1, Number(grandTotal || 0));
  const modelEl = document.getElementById("tok-by-model");
  modelEl.innerHTML = byModel.length
    ? byModel.map((m) => {
        const pct = Math.min(100, Math.round((Number(m.total_tokens) / denom) * 100));
        return `<div class="bar-row">
          <div class="bar-row-head">
            <span><strong>${escapeHtml(m.provider)}</strong> · ${escapeHtml(m.model)}</span>
            <span>${formatCompactNum(m.total_tokens)} (${pct}%) · $${Number(m.est_cost_usd || 0).toFixed(4)}</span>
          </div>
          <div class="bar-track"><div class="bar-fill" style="width:${pct}%"></div></div>
        </div>`;
      }).join("")
    : `<div class="item-meta">No model data yet.</div>`;

  const sourceEl = document.getElementById("tok-by-source");
  sourceEl.innerHTML = bySource.length
    ? bySource.map((src) => {
        const pct = Math.min(100, Math.round((Number(src.total_tokens) / denom) * 100));
        return `<div class="bar-row">
          <div class="bar-row-head">
            <span><strong>${escapeHtml(src.source)}</strong> (${src.calls} calls)</span>
            <span>${formatCompactNum(src.total_tokens)} (${pct}%) · $${Number(src.est_cost_usd || 0).toFixed(4)}</span>
          </div>
          <div class="bar-track"><div class="bar-fill" style="width:${pct}%"></div></div>
        </div>`;
      }).join("")
    : `<div class="item-meta">No source data yet.</div>`;
}

document.querySelectorAll("#tok-range-pills .cat-pill").forEach((btn) => {
  btn.addEventListener("click", () => applyTokQuickRange(btn.dataset.range, true));
});
["tok-from", "tok-to"].forEach((id) => {
  document.getElementById(id)?.addEventListener("change", () => {
    document.querySelectorAll("#tok-range-pills .cat-pill").forEach((p) => p.classList.remove("active"));
    loadTokenUsage();
  });
});
["tok-group", "tok-provider", "tok-model"].forEach((id) => {
  document.getElementById(id)?.addEventListener("change", () => loadTokenUsage());
});

document.getElementById("btn-export-tokens-csv")?.addEventListener("click", async () => {
  try {
    const q = currentTokQuery();
    const csv = await invoke("export_token_usage_csv", {
      startDate: q.startDate,
      endDate: q.endDate,
      provider: q.provider,
      model: q.model,
    });
    const blob = new Blob([csv], { type: "text/csv;charset=utf-8;" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `miko-tokens-${q.startDate || "all"}-to-${q.endDate || "now"}.csv`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
    showToast("Token usage CSV downloaded");
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("btn-clear-tokens")?.addEventListener("click", async () => {
  if (!confirm("Clear all recorded token usage analytics?")) return;
  try {
    await invoke("clear_token_usage");
    showToast("Token usage stats cleared");
    await loadTokenUsage();
    await loadOverview();
  } catch (err) {
    showToast(String(err), true);
  }
});

// Proactive Local Scheduler
async function loadSchedules() {
  const el = document.getElementById("schedules-list");
  if (!el) return;
  try {
    const jobs = await invoke("list_scheduled_jobs");
    if (!jobs.length) {
      el.innerHTML = `<div class="card">No proactive schedules yet. Create one above or ask MIKO in chat to schedule a recurring check.</div>`;
      return;
    }
    el.innerHTML = jobs.map((j) => `
      <div class="list-item sched-card">
        <div style="flex:1;">
          <div class="item-meta">
            <strong>${escapeHtml(j.name)}</strong>
            · <span class="pill-badge ${j.enabled ? "pill-allow" : "pill-block"}">${j.enabled ? "Enabled" : "Paused"}</span>
            · <span class="pill-badge pill-ask">${escapeHtml(j.schedule_kind)}: ${escapeHtml(j.schedule_expr)}</span>
            · Delivery: ${escapeHtml(j.delivery)} · Catch-up: ${j.catch_up_window_mins}m
          </div>
          <div class="item-body" style="margin-top:4px;">${escapeHtml(j.prompt)}</div>
          <div class="item-meta" style="margin-top:4px;">
            Next: ${escapeHtml(j.next_run_at || "n/a")} · Last: ${escapeHtml(j.last_run_at || "never")} (${escapeHtml(j.last_status)})
            ${j.last_result ? `<br/>Last output: ${escapeHtml(j.last_result)}` : ""}
          </div>
        </div>
        <div class="row">
          <button class="sched-run" data-id="${j.id}">Run Now</button>
          <button class="sched-toggle" data-id="${j.id}" data-enabled="${j.enabled ? "1" : "0"}">${j.enabled ? "Pause" : "Resume"}</button>
          <button class="sched-del danger" data-id="${j.id}">Delete</button>
        </div>
      </div>
    `).join("");

    el.querySelectorAll(".sched-run").forEach((b) => {
      b.addEventListener("click", async () => {
        b.disabled = true;
        b.textContent = "Running...";
        try {
          await invoke("run_scheduled_job_now", { id: Number(b.dataset.id) });
          showToast("Scheduled job executed");
          await loadSchedules();
        } catch (err) {
          showToast(String(err), true);
        } finally {
          b.disabled = false;
        }
      });
    });

    el.querySelectorAll(".sched-toggle").forEach((b) => {
      b.addEventListener("click", async () => {
        const nextEnabled = b.dataset.enabled !== "1";
        await invoke("toggle_scheduled_job", { id: Number(b.dataset.id), enabled: nextEnabled });
        await loadSchedules();
      });
    });

    el.querySelectorAll(".sched-del").forEach((b) => {
      b.addEventListener("click", async () => {
        await invoke("delete_scheduled_job", { id: Number(b.dataset.id) });
        showToast("Schedule deleted");
        await loadSchedules();
      });
    });
  } catch (err) {
    showToast(String(err), true);
  }
}

document.getElementById("btn-create-sched")?.addEventListener("click", async () => {
  const name = document.getElementById("sched-name").value.trim();
  const scheduleKind = document.getElementById("sched-kind").value;
  const scheduleExpr = document.getElementById("sched-expr").value.trim();
  const delivery = document.getElementById("sched-delivery").value;
  const catchUpWindowMins = Number(document.getElementById("sched-catchup").value) || 0;
  const prompt = document.getElementById("sched-prompt").value.trim();
  if (!name || !scheduleExpr || !prompt) {
    showToast("Please fill job name, schedule expression, and prompt", true);
    return;
  }
  try {
    await invoke("create_scheduled_job", { name, prompt, scheduleKind, scheduleExpr, delivery, catchUpWindowMins });
    document.getElementById("sched-name").value = "";
    document.getElementById("sched-prompt").value = "";
    showToast(`Schedule "${name}" created`);
    await loadSchedules();
  } catch (err) {
    showToast(String(err), true);
  }
});

// Appearance Tab (12 3D Glossy Capsule Colorways + Interface/Position)
const PILL_THEMES = [
  { id: "obsidian", name: "Obsidian Slate", tag: "Default", desc: "Deep smoked charcoal with crisp glacier-white eyes.", light: false },
  { id: "sapphire", name: "Midnight Sapphire", tag: "Deep Blue", desc: "Rich navy glass shell with soft ice-blue glow.", light: false },
  { id: "emerald", name: "Emerald Forest", tag: "Botanical", desc: "Lustrous deep emerald with mint-lit eyes.", light: false },
  { id: "pearl", name: "Arctic Pearl", tag: "Light", desc: "Ceramic white capsule with high-contrast slate eyes.", light: true },
  { id: "titanium", name: "Champagne Titanium", tag: "Light", desc: "Warm brushed titanium sheen with charcoal eyes.", light: true },
  { id: "amethyst", name: "Cosmic Amethyst", tag: "Violet", desc: "Velvet ultraviolet glass with lilac eye luminance.", light: false },
  { id: "coral", name: "Sunset Coral", tag: "Warm", desc: "Crimson-coral ceramic with warm apricot glow.", light: false },
  { id: "copper", name: "Copper Ember", tag: "Metallic", desc: "Burnished bronze-copper with amber-gold eyes.", light: false },
  { id: "teal", name: "Ocean Teal", tag: "Aqua", desc: "Deep lagoon teal with bright cyan eyes.", light: false },
  { id: "sakura", name: "Sakura Quartz", tag: "Light", desc: "Soft rose-quartz glaze with deep berry eyes.", light: true },
  { id: "cyber", name: "Cyber Indigo", tag: "Neon", desc: "Electric indigo shell with neon cyan eyes.", light: false },
  { id: "sage", name: "Sage Ceramic", tag: "Calm", desc: "Muted eucalyptus ceramic with soft frost eyes.", light: false },
];

let appearancePreviewState = "idle";

function renderAppearanceTab() {
  const grid = document.getElementById("pill-theme-grid");
  if (!grid) return;
  const activeId = currentConfig?.ui?.pill_theme || "obsidian";
  grid.className = `pill-theme-grid preview-state-${appearancePreviewState}`;
  grid.innerHTML = PILL_THEMES.map((t) => {
    const isActive = t.id === activeId;
    const stageCls = t.light ? "pill-stage stage-for-light" : "pill-stage";
    const pillCls = `preview-pill pill-theme-${t.id}${t.light ? " pill-light" : ""}`;
    return `<button type="button" class="pill-theme-card${isActive ? " active" : ""}" data-pill-theme="${escapeHtml(t.id)}">
      <div class="${stageCls}">
        <div class="${pillCls}">
          <div class="preview-eyes">
            <span class="preview-eye"></span>
            <span class="preview-eye"></span>
          </div>
        </div>
      </div>
      <div class="pill-theme-meta">
        <span class="pill-theme-name">${escapeHtml(t.name)}</span>
        <span class="pill-theme-tag">${isActive ? "Active" : escapeHtml(t.tag)}</span>
      </div>
      <div class="pill-theme-desc">${escapeHtml(t.desc)}</div>
    </button>`;
  }).join("");

  grid.querySelectorAll(".pill-theme-card").forEach((card) => {
    card.addEventListener("click", async () => {
      const nextId = card.dataset.pillTheme;
      const meta = PILL_THEMES.find((x) => x.id === nextId);
      if (!meta) return;
      try {
        currentConfig = await invoke("get_config");
        currentConfig.ui = currentConfig.ui || {};
        currentConfig.ui.pill_theme = nextId;
        await invoke("update_config", { payload: currentConfig });
        renderAppearanceTab();
        showToast(`MIKO capsule set to ${meta.name}`);
      } catch (err) {
        showToast(String(err), true);
      }
    });
  });

  const yInp = document.getElementById("app-y-offset");
  if (yInp) yInp.value = currentConfig?.ui?.notch_y_offset ?? 6;
  const autoWs = document.getElementById("app-auto-open-ws");
  if (autoWs) autoWs.checked = currentConfig?.ui?.auto_open_workspace !== false;
  applyTheme(currentConfig?.ui?.theme_mode || "dark");
}

async function loadAppearanceTab() {
  currentConfig = await invoke("get_config");
  renderAppearanceTab();
}

document.querySelectorAll("#app-state-pills .cat-pill").forEach((btn) => {
  btn.addEventListener("click", () => {
    appearancePreviewState = btn.dataset.state || "idle";
    document.querySelectorAll("#app-state-pills .cat-pill").forEach((b) => {
      b.classList.toggle("active", b.dataset.state === appearancePreviewState);
    });
    const grid = document.getElementById("pill-theme-grid");
    if (grid) grid.className = `pill-theme-grid preview-state-${appearancePreviewState}`;
  });
});

async function setDashboardThemeMode(mode) {
  applyTheme(mode);
  currentConfig = await invoke("get_config");
  if (!currentConfig) return;
  currentConfig.ui.theme_mode = mode;
  await invoke("set_theme", { mode });
  await invoke("update_config", { payload: currentConfig });
  showToast(`Interface theme set to ${mode === "light" ? "Light" : "Dark"} Mode`);
}

document.getElementById("app-theme-dark")?.addEventListener("click", () => setDashboardThemeMode("dark"));
document.getElementById("app-theme-light")?.addEventListener("click", () => setDashboardThemeMode("light"));

document.getElementById("btn-app-save-offset")?.addEventListener("click", async () => {
  try {
    currentConfig = await invoke("get_config");
    currentConfig.ui.notch_y_offset = Number(document.getElementById("app-y-offset").value) || 6;
    await invoke("update_config", { payload: currentConfig });
    showToast(`Notch Y-Offset saved (${currentConfig.ui.notch_y_offset}px)`);
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("btn-app-snap")?.addEventListener("click", async () => {
  try {
    await invoke("snap_to_notch");
    showToast("MIKO snapped below the camera notch");
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("btn-app-open-workspace")?.addEventListener("click", async () => {
  try {
    await invoke("open_workspace", { artifact: null, collapseDrawer: false });
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("app-auto-open-ws")?.addEventListener("change", async (e) => {
  try {
    currentConfig = await invoke("get_config");
    currentConfig.ui = currentConfig.ui || {};
    currentConfig.ui.auto_open_workspace = Boolean(e.target.checked);
    await invoke("update_config", { payload: currentConfig });
    showToast(e.target.checked ? "Workspace will auto-open for rich reports" : "Workspace auto-open disabled");
  } catch (err) {
    showToast(String(err), true);
  }
});

document.getElementById("btn-app-reset-drawer")?.addEventListener("click", async () => {
  try {
    await invoke("resize_drawer", { width: 460, height: 398, x: null, y: null, save: true });
    showToast("Drawer size reset to default (460×398)");
  } catch (err) {
    showToast(String(err), true);
  }
});

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

init();

/* ============================================================================
   v1.9.0 Execution Mode, Privacy Shield & Per-App Notes Controllers
   ============================================================================ */

function renderDashExecutionMode(mode) {
  const norm = String(mode || "drive").toLowerCase();
  document.querySelectorAll("#dash-exec-modes [data-exec-mode]").forEach((btn) => {
    const active = btn.dataset.execMode === norm;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-checked", active ? "true" : "false");
  });
}

document.querySelectorAll("#dash-exec-modes [data-exec-mode]").forEach((btn) => {
  btn.addEventListener("click", async () => {
    const mode = btn.dataset.execMode || "drive";
    renderDashExecutionMode(mode);
    try {
      await invoke("set_execution_mode", { mode });
      if (currentConfig?.permissions) currentConfig.permissions.execution_mode = mode;
      showToast(`Execution mode: ${mode.replace("_", "-")}`);
    } catch (e) {
      showToast(`Failed to switch mode: ${e}`);
    }
  });
});

function renderPrivacyShield(priv) {
  const p = priv || { mask_passwords: true, private_mode: false, private_app: "" };
  const mp = document.getElementById("priv-mask-passwords");
  const pm = document.getElementById("priv-single-app-mode");
  const pa = document.getElementById("priv-app-input");
  if (mp) mp.checked = p.mask_passwords !== false;
  if (pm) pm.checked = Boolean(p.private_mode);
  if (pa) pa.value = p.private_app || "";
}

async function refreshRunningAppsPickers() {
  try {
    const apps = await invoke("list_running_app_names");
    for (const selId of ["priv-app-select", "app-note-select"]) {
      const sel = document.getElementById(selId);
      if (!sel) continue;
      const firstLabel = selId === "priv-app-select" ? "Pick a running app…" : "Running app…";
      sel.innerHTML = `<option value="">${firstLabel}</option>`;
      for (const name of apps || []) {
        const opt = document.createElement("option");
        opt.value = name;
        opt.textContent = name;
        sel.appendChild(opt);
      }
    }
  } catch (_) {}
}

document.getElementById("priv-app-select")?.addEventListener("change", (e) => {
  const val = e.target.value;
  if (val) {
    const inp = document.getElementById("priv-app-input");
    if (inp) inp.value = val;
  }
});

document.getElementById("app-note-select")?.addEventListener("change", (e) => {
  const val = e.target.value;
  if (val) {
    const inp = document.getElementById("app-note-app");
    if (inp) inp.value = val;
  }
});

document.getElementById("btn-refresh-apps")?.addEventListener("click", () => {
  refreshRunningAppsPickers();
  showToast("Refreshed running apps");
});

async function savePrivacyFromUI() {
  const privacy = {
    mask_passwords: document.getElementById("priv-mask-passwords")?.checked ?? true,
    private_mode: document.getElementById("priv-single-app-mode")?.checked ?? false,
    private_app: (document.getElementById("priv-app-input")?.value || "").trim(),
  };
  try {
    const saved = await invoke("save_privacy_config", { privacy });
    if (currentConfig) currentConfig.privacy = saved;
    showToast(saved.private_mode ? `Private Mode locked to ${saved.private_app || "app"}` : "Privacy settings saved");
  } catch (e) {
    showToast(`Failed to save privacy: ${e}`);
  }
}

document.getElementById("btn-save-privacy")?.addEventListener("click", savePrivacyFromUI);
document.getElementById("priv-mask-passwords")?.addEventListener("change", savePrivacyFromUI);

function renderAppNotesList(notesMap) {
  const box = document.getElementById("app-notes-list");
  if (!box) return;
  const entries = Object.entries(notesMap || {});
  if (entries.length === 0) {
    box.innerHTML = `<div class="muted-text" style="font-size:12px;">No per-app notes yet. Add a rule for Outlook, VS Code, Chrome, etc.</div>`;
    return;
  }
  box.innerHTML = "";
  for (const [appName, lines] of entries) {
    for (const line of lines || []) {
      const row = document.createElement("div");
      row.className = "app-note-row";
      const meta = document.createElement("div");
      meta.className = "app-note-meta";
      const aEl = document.createElement("span");
      aEl.className = "app-note-app";
      aEl.textContent = appName;
      const bEl = document.createElement("span");
      bEl.className = "app-note-body";
      bEl.textContent = line;
      meta.appendChild(aEl);
      meta.appendChild(bEl);
      const del = document.createElement("button");
      del.type = "button";
      del.className = "danger-outline";
      del.textContent = "Remove";
      del.addEventListener("click", async () => {
        const next = { ...(currentConfig?.app_notes || {}) };
        next[appName] = (next[appName] || []).filter((x) => x !== line);
        if (next[appName].length === 0) delete next[appName];
        const saved = await invoke("save_app_notes", { notes: next });
        if (currentConfig) currentConfig.app_notes = saved;
        renderAppNotesList(saved);
        showToast("Removed app note");
      });
      row.appendChild(meta);
      row.appendChild(del);
      box.appendChild(row);
    }
  }
}

document.getElementById("btn-add-app-note")?.addEventListener("click", async () => {
  const appInp = document.getElementById("app-note-app");
  const txtInp = document.getElementById("app-note-text");
  const appName = (appInp?.value || "").trim();
  const noteText = (txtInp?.value || "").trim();
  if (!appName || !noteText) {
    showToast("Enter both an app name and a note");
    return;
  }
  const next = { ...(currentConfig?.app_notes || {}) };
  const list = Array.isArray(next[appName]) ? [...next[appName]] : [];
  if (list.length >= 5) {
    showToast("Max 5 notes per app");
    return;
  }
  list.push(noteText);
  next[appName] = list;
  try {
    const saved = await invoke("save_app_notes", { notes: next });
    if (currentConfig) currentConfig.app_notes = saved;
    if (txtInp) txtInp.value = "";
    renderAppNotesList(saved);
    showToast(`Added note for ${appName}`);
  } catch (e) {
    showToast(`Failed to save note: ${e}`);
  }
});

/* ============================================================================
   v1.9.3 Brain, Voice & AI — Option A Clean Sub-Tabs & Auto-Save Controller
   ============================================================================ */

function switchSettingsSubtab(subKey) {
  const key = subKey || "brain";
  document.querySelectorAll("#settings-subtabs .settings-subtab").forEach((btn) => {
    const active = btn.dataset.sub === key;
    btn.classList.toggle("active", active);
    btn.setAttribute("aria-selected", active ? "true" : "false");
  });
  document.querySelectorAll("#tab-settings .settings-subpanel").forEach((panel) => {
    panel.classList.toggle("hidden", panel.id !== `set-panel-${key}`);
  });
}

document.querySelectorAll("#settings-subtabs .settings-subtab").forEach((btn) => {
  btn.addEventListener("click", () => {
    switchSettingsSubtab(btn.dataset.sub);
  });
});

function syncVoiceModeCards(mode) {
  const norm = mode === "gemini_live" ? "gemini_live" : "standard";
  const hiddenSel = document.getElementById("d-voice-mode");
  if (hiddenSel) hiddenSel.value = norm;
  document.querySelectorAll("#voice-mode-cards [data-vmode]").forEach((card) => {
    const active = card.dataset.vmode === norm;
    card.classList.toggle("active", active);
    card.setAttribute("aria-checked", active ? "true" : "false");
  });
  document.getElementById("voice-panel-live")?.classList.toggle("hidden", norm !== "gemini_live");
  document.getElementById("voice-panel-standard")?.classList.toggle("hidden", norm === "gemini_live");
  updateSettingsRibbon();
}

document.querySelectorAll("#voice-mode-cards [data-vmode]").forEach((card) => {
  card.addEventListener("click", () => {
    syncVoiceModeCards(card.dataset.vmode);
    scheduleSettingsAutoSave();
  });
});

function updateSettingsRibbon() {
  const provEl = document.getElementById("d-provider");
  const modelEl = document.getElementById("d-model");
  const brainChip = document.getElementById("d-ribbon-brain");
  if (brainChip && provEl && modelEl) {
    const provLabel = provEl.options[provEl.selectedIndex]?.text || provEl.value || "Gemini";
    const modelName = modelEl.value.trim() || "default";
    brainChip.textContent = `${provLabel} · ${modelName}`;
  }
  const voiceChip = document.getElementById("d-ribbon-voice");
  if (voiceChip) {
    const vMode = document.getElementById("d-voice-mode")?.value || "standard";
    if (vMode === "gemini_live") {
      const lv = document.getElementById("d-live-voice")?.value || "Zephyr";
      voiceChip.textContent = `Gemini Live · ${lv}`;
    } else {
      const svSel = document.getElementById("d-voice");
      const svLabel = svSel?.options[svSel.selectedIndex]?.text?.split("(")[0]?.trim() || svSel?.value || "Neural";
      voiceChip.textContent = `Standard · ${svLabel}`;
    }
  }
}

let settingsAutoSaveTimer = null;
function scheduleSettingsAutoSave() {
  updateSettingsRibbon();
  const stEl = document.getElementById("d-save-status");
  if (stEl) stEl.textContent = "Saving…";
  if (settingsAutoSaveTimer) clearTimeout(settingsAutoSaveTimer);
  settingsAutoSaveTimer = setTimeout(() => {
    saveDashboardSettings(true).catch(() => {});
  }, 350);
}

const settingsTabRoot = document.getElementById("tab-settings");
if (settingsTabRoot) {
  settingsTabRoot.addEventListener("change", (ev) => {
    const tag = ev.target?.tagName;
    if (tag === "SELECT" || tag === "INPUT") {
      scheduleSettingsAutoSave();
    }
  });
  settingsTabRoot.addEventListener("input", (ev) => {
    const el = ev.target;
    if (el && el.tagName === "INPUT" && (el.type === "range" || el.type === "text" || el.type === "number" || el.type === "password")) {
      scheduleSettingsAutoSave();
    }
  });
}

// 10. Version Control & Release History
let versionHistoryData = null;

function formatReleaseNoteHtml(text) {
  const escaped = escapeHtml(String(text || ""));
  return escaped
    .replace(/\*\*([^*]+)\*\*/g, "<strong>$1</strong>")
    .replace(/`([^`]+)`/g, "<code>$1</code>");
}

function renderReleaseItemHtml(item) {
  const lines = String(item || "").split("\n");
  const main = formatReleaseNoteHtml(lines[0] || "");
  if (lines.length === 1) return `<li>${main}</li>`;
  const subs = lines
    .slice(1)
    .map((l) => l.replace(/^\s*-\s*/, "").trim())
    .filter(Boolean)
    .map((l) => `<div class="vc-sub-item">• ${formatReleaseNoteHtml(l)}</div>`)
    .join("");
  return `<li>${main}${subs}</li>`;
}

function renderVersionHistory(filter) {
  const timeline = document.getElementById("vc-timeline");
  if (!timeline || !versionHistoryData) return;
  const q = String(filter || "").trim().toLowerCase();
  const current = versionHistoryData.current_version;
  const releases = (versionHistoryData.releases || []).filter((r) => {
    if (!q) return true;
    if (`v${r.version}`.toLowerCase().includes(q) || (r.date || "").toLowerCase().includes(q)) {
      return true;
    }
    return (r.sections || []).some(
      (s) =>
        (s.heading || "").toLowerCase().includes(q) ||
        (s.items || []).some((it) => String(it).toLowerCase().includes(q))
    );
  });

  if (!releases.length) {
    timeline.innerHTML = `<div class="card">No versions matched "${escapeHtml(filter)}".</div>`;
    return;
  }

  timeline.innerHTML = releases
    .map((r) => {
      const isCurrent = r.version === current;
      const changeCount = (r.sections || []).reduce((acc, s) => acc + (s.items?.length || 0), 0);
      const openAttr = isCurrent || Boolean(q) ? " open" : "";
      const dlLabel = isCurrent ? "Download Installer" : `Rollback to v${escapeHtml(r.version)}`;
      const sectionsHtml = (r.sections || [])
        .map(
          (s) => `<div class="vc-section">
            <div class="vc-section-title">${escapeHtml(s.heading)}</div>
            <ul class="vc-notes-list">${(s.items || []).map(renderReleaseItemHtml).join("")}</ul>
          </div>`
        )
        .join("");

      return `<details class="vc-card${isCurrent ? " current" : ""}"${openAttr}>
        <summary class="vc-card-head">
          <div class="vc-head-left">
            <span class="version-pill${isCurrent ? " vc-pill-current" : ""}">v${escapeHtml(r.version)}</span>
            ${isCurrent ? `<span class="pill-badge pill-allow">Current</span>` : ""}
            <span class="vc-date">${escapeHtml(r.date || "—")}</span>
            <span class="item-meta">${changeCount} ${changeCount === 1 ? "entry" : "entries"}</span>
          </div>
          <button type="button" class="vc-dl-btn" data-url="${escapeHtml(r.download_url)}">${dlLabel}</button>
        </summary>
        <div class="vc-card-body">${sectionsHtml}</div>
      </details>`;
    })
    .join("");

  timeline.querySelectorAll(".vc-dl-btn").forEach((btn) => {
    btn.addEventListener("click", async (e) => {
      e.preventDefault();
      e.stopPropagation();
      const url = btn.dataset.url;
      if (!url) return;
      try {
        await invoke("open_external_url", { url });
        showToast("Opening installer download in browser...");
      } catch (err) {
        showToast(`Download failed: ${err}`, true);
      }
    });
  });
}

async function loadVersionControlTab() {
  try {
    versionHistoryData = await invoke("get_version_history");
    const releases = versionHistoryData.releases || [];
    const curEl = document.getElementById("vc-current-ver");
    const totEl = document.getElementById("vc-total-count");
    const rangeEl = document.getElementById("vc-range");
    if (curEl) curEl.textContent = `v${versionHistoryData.current_version}`;
    if (totEl) totEl.textContent = String(versionHistoryData.total_releases ?? releases.length);
    if (rangeEl) {
      if (releases.length > 1) {
        rangeEl.textContent = `v${releases[releases.length - 1].version} → v${releases[0].version}`;
      } else if (releases.length === 1) {
        rangeEl.textContent = `v${releases[0].version}`;
      } else {
        rangeEl.textContent = "—";
      }
    }
    renderVersionHistory(document.getElementById("versions-search")?.value || "");
  } catch (err) {
    showToast(`Failed to load version history: ${err}`, true);
  }
}

document.getElementById("versions-search")?.addEventListener("input", (e) => {
  renderVersionHistory(e.target.value);
});

document.getElementById("btn-vc-check-update")?.addEventListener("click", async () => {
  const btn = document.getElementById("btn-vc-check-update");
  btn.disabled = true;
  const orig = btn.textContent;
  btn.textContent = "Checking...";
  try {
    const res = await invoke("check_for_update");
    if (res.available) {
      showUpdateBanner(res);
      showToast(`Update v${res.version} available!`);
    } else {
      showToast(`MIKO v${res.current_version} is up to date.`);
    }
  } catch (err) {
    showToast(String(err), true);
  } finally {
    btn.disabled = false;
    btn.textContent = orig;
  }
});

document.getElementById("btn-vc-github")?.addEventListener("click", async () => {
  const url = versionHistoryData?.releases_url || "https://github.com/navzar81-dev/MIKO/tags";
  try {
    await invoke("open_external_url", { url });
  } catch (err) {
    showToast(`Could not open GitHub tags: ${err}`, true);
  }
});
