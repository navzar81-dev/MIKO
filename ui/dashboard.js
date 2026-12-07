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
  { name: "save_memory", label: "Remember a Fact", desc: "Save a note or preference in MIKO's memory", risk: "safe" },
  { name: "search_memory", label: "Recall Past Notes", desc: "Search saved facts and previous chats (read-only)", risk: "safe" },
  { name: "see_screen", label: "Look at Your Screen", desc: "Take a screenshot so MIKO can see what is open (read-only)", risk: "safe" },
  { name: "find_text_on_screen", label: "Find Text on Screen", desc: "Scan visible text on screen using offline Windows OCR to get exact positions (read-only)", risk: "safe" },
  { name: "locate_on_screen", label: "Locate Element on Screen", desc: "Pinpoint exact screen coordinates for an icon or graphic UI control (read-only)", risk: "safe" },
  { name: "media_control", label: "Control Music & Volume", desc: "Play, pause, skip track, or change volume", risk: "safe" },
  { name: "list_windows", label: "See Open Apps", desc: "List visible windows on your desktop (read-only)", risk: "safe" },
  { name: "wait_ms", label: "Wait Briefly", desc: "Pause briefly while an app loads", risk: "safe" },
  { name: "list_browser_tabs", label: "See Open Browser Tabs", desc: "Check which tabs are open in Edge, Chrome, Brave, or Firefox (read-only)", risk: "safe" },
  { name: "ui_inspect", label: "Inspect App Buttons", desc: "Read button names inside an open window (read-only)", risk: "safe" },

  { name: "open_app_or_url", label: "Open an App or Website", desc: "Launch a Windows program, file, or web link (blocking this also prevents launching apps/URLs via PowerShell, Play Music, Word, or browser navigation)", risk: "moderate" },
  { name: "play_music", label: "Play Music", desc: "Play a song, artist, or playlist on YouTube, YouTube Music, or Spotify (also blocked if Open an App or Website is blocked)", risk: "moderate" },
  { name: "clipboard_write", label: "Copy Text to Clipboard", desc: "Replace what is currently on your clipboard", risk: "moderate" },
  { name: "focus_window", label: "Switch to an App", desc: "Bring an already-open app window to the front", risk: "moderate" },
  { name: "switch_browser_tab", label: "Switch Browser Tab", desc: "Move to another open tab in your browser", risk: "moderate" },
  { name: "navigate_browser_tab", label: "Open Link in Existing Tab", desc: "Reuse an already-open browser tab for a new link instead of opening a duplicate", risk: "moderate" },
  { name: "close_browser_tab", label: "Close a Browser Tab", desc: "Close a specific open browser tab", risk: "moderate" },
  { name: "ui_click", label: "Click a Button in an App", desc: "Press a named button or menu inside an open app", risk: "moderate" },
  { name: "click_text", label: "Click Text on Screen", desc: "Find visible text on screen via offline OCR and click its exact center", risk: "moderate" },
  { name: "mouse_click", label: "Click on Screen", desc: "Move the mouse cursor and click at a screen location", risk: "moderate" },
  { name: "mouse_scroll", label: "Scroll on Screen", desc: "Scroll the mouse wheel up or down", risk: "moderate" },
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
});

document.querySelectorAll(".nav-item").forEach((btn) => {
  btn.addEventListener("click", async () => {
    document.querySelectorAll(".nav-item").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    const tab = btn.dataset.tab;
    document.querySelectorAll(".tab-panel").forEach((p) => p.classList.add("hidden"));
    document.getElementById(`tab-${tab}`).classList.remove("hidden");
    if (tab === "overview") await loadOverview();
    if (tab === "permissions") await loadPermissions();
    if (tab === "connectors") await loadConnectors();
    if (tab === "memory") { await loadMemory(); await loadHistory(); }
    if (tab === "skills") await loadSkills();
    if (tab === "learning") await loadLearningTab();
    if (tab === "settings") await loadSettingsTab();
  });
});

// 1. Overview
async function loadOverview() {
  const [st, mcpList, audit, lessons] = await Promise.all([
    invoke("get_status"),
    invoke("get_mcp_status"),
    invoke("get_audit_log", { modeFilter: "all" }),
    invoke("get_lessons"),
  ]);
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

  const cards = [
    { label: "App Version", value: `v${st.version || "1.3.0"}` },
    { label: "AI Brain", value: `${st.provider} · ${st.model}` },
    { label: "Security Mode", value: `${modeLabels[modeKey] || modeKey} (${allowCount} allow / ${askCount} ask / ${blockCount} block)` },
    { label: "Guardrails & Learning", value: `${gProfile} · ${activeLessons} active rule(s)` },
    { label: "MCP Connectors", value: `${connCount} / ${mcpList.length} connected` },
    { label: "Skills Indexed", value: `${st.skills_count}` },
  ];
  document.getElementById("overview-cards").innerHTML = cards
    .map((c) => `<div class="card"><div class="card-label">${escapeHtml(c.label)}</div><div class="card-value">${escapeHtml(c.value)}</div></div>`)
    .join("");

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

// 2. Permissions & Safety
async function loadPermissions() {
  currentConfig = await invoke("get_config");
  const perms = currentConfig.permissions;
  document.getElementById("perm-mode").value = perms.approval_mode || "smart";
  document.getElementById("perm-paths").value = (perms.allowed_paths || []).join(", ");

  const mcpList = await invoke("get_mcp_status");
  const allTools = [...BUILTIN_TOOLS];
  for (const srv of mcpList) {
    for (const t of srv.tools || []) {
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
    "media_control", "list_windows", "focus_window", "wait_ms", "list_browser_tabs",
    "switch_browser_tab", "navigate_browser_tab", "ui_inspect"
  ]);
  const defaultPol = (name) => DEFAULT_ALLOW_TOOLS.has(name) ? "allow" : "ask";
  const normPol = (raw, name) => {
    const v = raw || defaultPol(name);
    if (v === "allow" || v === "ask" || v === "block") return v;
    return "ask";
  };

  const policies = perms.tool_policies || {};
  const counts = { allow: 0, ask: 0, block: 0 };
  allTools.forEach((t) => {
    const p = normPol(policies[t.name], t.name);
    counts[p] = (counts[p] || 0) + 1;
  });
  document.getElementById("perm-summary-pills").innerHTML =
    `<span class="pill-badge pill-allow">Allowed: ${counts.allow}</span>` +
    `<span class="pill-badge pill-ask">Ask Permission: ${counts.ask}</span>` +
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
    const transportTag = (p.transport || "stdio").toUpperCase();
    const noSignInBadge = p.noSignIn ? `<span class="badge-nosignin">No Sign-In</span>` : "";
    const btnLabel = added ? "Configured ✓" : (p.noSignIn ? "+ Add & Connect" : "Configure");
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
        };
        currentConfig.mcp_servers = (currentConfig.mcp_servers || []).filter((s) => s.name !== srv.name);
        currentConfig.mcp_servers.push(srv);
        await invoke("update_config", { payload: currentConfig });
        await invoke("reload_mcp");
        await loadConnectors();
        showToast(`Added ${p.label}`);
      } else {
        populateMcpFormFromPreset(p);
      }
    });
  });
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
    return `<div class="list-item" style="flex-direction:column;">
      <div class="row" style="width:100%; justify-content:space-between;">
        <div class="row" style="gap:10px; min-width:0; flex:1;">
          ${srvLogo}
          <div style="min-width:0;">
            <div class="item-meta"><strong>${escapeHtml(srv.name)}</strong> · ${escapeHtml(srv.transport)}</div>
            <div class="item-body">${escapeHtml(detailText)}</div>
          </div>
        </div>
        <div class="row">
          ${badge}
          <button class="mcp-edit-btn" data-idx="${idx}">Edit</button>
          <button class="mcp-toggle-btn" data-idx="${idx}">${srv.enabled ? "Disable" : "Enable"}</button>
          <button class="mcp-del-btn danger" data-idx="${idx}">Remove</button>
        </div>
      </div>
      ${toolsHtml ? `<div class="mcp-tools-wrap">${toolsHtml}</div>` : ""}
    </div>`;
  }).join("");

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
  return {
    name: document.getElementById("mcp-name").value.trim(),
    transport: document.getElementById("mcp-transport").value,
    command: document.getElementById("mcp-cmd").value.trim(),
    args: document.getElementById("mcp-args").value.trim().split(/\s+/).filter(Boolean),
    url: document.getElementById("mcp-url").value.trim(),
    env,
    headers,
    enabled: true,
    disabled_tools: [],
  };
}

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
  renderSkills(document.getElementById("skills-search").value || "");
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
async function loadSettingsTab() {
  currentConfig = await invoke("get_config");
  document.getElementById("d-provider").value = currentConfig.llm.provider;
  document.getElementById("d-model").value = currentConfig.llm.model;
  document.getElementById("d-apikey").value = currentConfig.llm.api_key || "";
  document.getElementById("d-baseurl").value = currentConfig.llm.base_url || "";
  document.getElementById("d-lang").value = currentConfig.voice.language || "en-US";
  document.getElementById("d-voice").value = currentConfig.voice.tts_voice || "en-US-JennyNeural";
  document.getElementById("d-wake-phrases").value = (currentConfig.voice.wake_phrases || []).join(", ");
  document.getElementById("d-y-offset").value = currentConfig.ui.notch_y_offset ?? 6;
  document.getElementById("d-tts").checked = Boolean(currentConfig.voice.tts_enabled);
  document.getElementById("d-wake").checked = Boolean(currentConfig.voice.wake_enabled);
}

document.getElementById("d-provider").addEventListener("change", (e) => {
  const p = e.target.value;
  const baseEl = document.getElementById("d-baseurl");
  const modelEl = document.getElementById("d-model");
  if (p === "openrouter") {
    baseEl.value = "https://openrouter.ai/api/v1";
    const m = modelEl.value.trim();
    if (!m || !m.includes("/")) modelEl.value = "google/gemini-2.5-flash";
  } else if (p === "ollama") {
    baseEl.value = "http://localhost:11434/v1";
    if (!modelEl.value.trim()) modelEl.value = "llama3.2";
  } else if (p === "gemini") {
    baseEl.value = "";
    if (!modelEl.value.trim() || modelEl.value.includes("/")) modelEl.value = "gemini-2.5-flash";
  } else if (p === "openai") {
    baseEl.value = "";
    if (!modelEl.value.trim() || modelEl.value.includes("/")) modelEl.value = "gpt-4o-mini";
  } else if (p === "anthropic") {
    baseEl.value = "";
    if (!modelEl.value.trim() || modelEl.value.includes("/")) modelEl.value = "claude-3-5-sonnet-latest";
  }
});

document.getElementById("d-test-voice").addEventListener("click", () => {
  invoke("test_voice", { ttsVoice: document.getElementById("d-voice").value });
});

document.getElementById("btn-dash-save-cfg").addEventListener("click", async () => {
  if (!currentConfig) return;
  currentConfig.llm.provider = document.getElementById("d-provider").value;
  currentConfig.llm.model = document.getElementById("d-model").value.trim() || "gemini-2.5-flash";
  currentConfig.llm.api_key = document.getElementById("d-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("d-baseurl").value.trim();
  currentConfig.voice.language = document.getElementById("d-lang").value;
  currentConfig.voice.tts_voice = document.getElementById("d-voice").value;
  currentConfig.voice.wake_phrases = document.getElementById("d-wake-phrases").value.split(",").map((s) => s.trim()).filter(Boolean);
  currentConfig.ui.notch_y_offset = Number(document.getElementById("d-y-offset").value) || 6;
  currentConfig.voice.tts_enabled = document.getElementById("d-tts").checked;
  currentConfig.voice.wake_enabled = document.getElementById("d-wake").checked;
  await invoke("update_config", { payload: currentConfig });
  document.getElementById("d-save-status").textContent = "Settings saved.";
  showToast("Settings saved");
});

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

init();
