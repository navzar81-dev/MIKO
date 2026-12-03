const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let currentConfig = null;
let allSkills = [];

function applyTheme(mode) {
  const isLight = mode === "light";
  document.body.classList.toggle("theme-light", isLight);
  document.getElementById("dash-theme-btn").textContent = isLight ? "☀️ Light Mode" : "🌙 Dark Mode";
}

async function init() {
  currentConfig = await invoke("get_config");
  applyTheme(currentConfig.ui?.theme_mode || "dark");
  await loadOverview();
}

document.getElementById("dash-theme-btn").addEventListener("click", async () => {
  if (!currentConfig) return;
  const next = document.body.classList.contains("theme-light") ? "dark" : "light";
  applyTheme(next);
  currentConfig.ui.theme_mode = next;
  await invoke("set_theme", { mode: next });
  await invoke("update_config", { payload: currentConfig });
});

listen("miko-event", (e) => {
  if (e.payload?.event === "theme_changed") applyTheme(e.payload.data);
});

document.querySelectorAll(".nav-item").forEach((btn) => {
  btn.addEventListener("click", async () => {
    document.querySelectorAll(".nav-item").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    const tab = btn.dataset.tab;
    document.querySelectorAll(".tab-panel").forEach((p) => p.classList.add("hidden"));
    document.getElementById(`tab-${tab}`).classList.remove("hidden");
    if (tab === "overview") await loadOverview();
    if (tab === "history") await loadHistory();
    if (tab === "memory") await loadMemory();
    if (tab === "skills") await loadSkills();
  });
});

async function loadOverview() {
  const st = await invoke("get_status");
  const cards = [
    { label: "AI Brain", value: `${st.provider} · ${st.model}` },
    { label: "Indexed Skills", value: `${st.skills_count}` },
    { label: "Voice Input", value: "Native WASAPI (Rust)" },
    { label: "Wake Phrases", value: (st.wake_phrases || []).join(", ") },
  ];
  document.getElementById("overview-cards").innerHTML = cards
    .map((c) => `<div class="card"><div class="card-label">${c.label}</div><div class="card-value">${c.value}</div></div>`)
    .join("");
}

async function loadHistory(q = "") {
  const msgs = await invoke("get_history", { query: q });
  const el = document.getElementById("history-list");
  if (!msgs.length) {
    el.innerHTML = `<div class="card">No conversation history yet.</div>`;
    return;
  }
  el.innerHTML = msgs
    .map((m) => `<div class="list-item"><div><div class="item-meta">${m.created_at} · ${m.role}</div><div class="item-body"></div></div></div>`)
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
    .map((f) => `<div class="list-item"><div><div class="item-meta">${f.created_at}</div><div class="item-body"></div></div><button class="danger" data-id="${f.id}">Delete</button></div>`)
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

async function loadSkills() {
  allSkills = await invoke("get_skills");
  document.getElementById("mcp-summary").innerHTML =
    `<div class="card-label">Runtime</div><div class="item-body">Pure Rust Tauri v2 Core · ${allSkills.length} Skills Indexed</div>`;
  renderSkills("");
}

function renderSkills(filter) {
  const q = filter.toLowerCase();
  const list = allSkills.filter((s) => s.name.toLowerCase().includes(q) || s.description.toLowerCase().includes(q)).slice(0, 80);
  document.getElementById("skills-list").innerHTML = list
    .map((s) => `<div class="list-item"><div><div class="item-meta">${s.name}</div><div class="item-body">${s.description}</div></div></div>`)
    .join("");
}

document.getElementById("skills-search").addEventListener("input", (e) => renderSkills(e.target.value));

init();
