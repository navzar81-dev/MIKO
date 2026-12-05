const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const feedEl = document.getElementById("think-feed");
const modelEl = document.getElementById("think-model");
const copyBtn = document.getElementById("btn-think-copy");

let entries = [];

function applyTheme(mode) {
  document.body.classList.toggle("theme-light", mode === "light");
}

function renderFeed() {
  feedEl.textContent = "";
  if (!entries.length) {
    const empty = document.createElement("div");
    empty.className = "think-empty";
    empty.textContent =
      "Ask MIKO anything to inspect live model reasoning, applied self-learned rules, guardrails, and desktop steps.";
    feedEl.appendChild(empty);
    return;
  }

  for (const item of entries) {
    const card = document.createElement("div");
    card.className = `think-card kind-${item.kind || "info"}`;

    const head = document.createElement("div");
    head.className = "think-card-head";

    const title = document.createElement("span");
    title.className = "think-card-title";
    title.textContent = item.title || "Step";

    const ts = document.createElement("span");
    ts.className = "think-card-time";
    ts.textContent = item.timestamp || "";

    head.appendChild(title);
    head.appendChild(ts);

    const body = document.createElement("div");
    body.className = "think-card-body";
    body.textContent = item.body || "";

    card.appendChild(head);
    card.appendChild(body);
    feedEl.appendChild(card);
  }
  feedEl.scrollTop = feedEl.scrollHeight;
}

async function init() {
  try {
    const [cfg, st, log] = await Promise.all([
      invoke("get_config"),
      invoke("get_status"),
      invoke("get_thinking_log"),
    ]);
    applyTheme(cfg?.ui?.theme_mode || "dark");
    if (st?.model) {
      const shortModel = String(st.model).split("/").pop() || st.model;
      modelEl.textContent = `${st.provider}:${shortModel}`;
    }
    entries = Array.isArray(log) ? log : [];
    renderFeed();
  } catch (_) {}
}

listen("miko-event", (e) => {
  const { event, data } = e.payload || {};
  if (event === "thinking_entry" && data) {
    entries.push(data);
    if (entries.length > 80) entries = entries.slice(-80);
    renderFeed();
  } else if (event === "thinking_cleared") {
    entries = [];
    renderFeed();
  } else if (event === "theme_changed") {
    applyTheme(data);
  } else if (event === "config_updated" && data) {
    applyTheme(data.ui?.theme_mode || "dark");
    if (data.llm?.model) {
      const shortModel = String(data.llm.model).split("/").pop() || data.llm.model;
      modelEl.textContent = `${data.llm.provider}:${shortModel}`;
    }
  } else if (event === "state" && data?.state) {
    if (data.state === "thinking") {
      modelEl.textContent = "reasoning...";
    } else if (data.state === "acting") {
      modelEl.textContent = "running tool...";
    }
  }
});

copyBtn.addEventListener("click", async () => {
  const txt = entries
    .map((x) => `[${x.timestamp || ""}] ${x.title || ""}\n${x.body || ""}`)
    .join("\n\n");
  try {
    await navigator.clipboard.writeText(txt || "No trace recorded yet.");
  } catch (_) {}
});

document.getElementById("btn-think-clear").addEventListener("click", async () => {
  entries = [];
  renderFeed();
  await invoke("clear_thinking_log");
});

document.getElementById("btn-think-close").addEventListener("click", async () => {
  await invoke("toggle_thinking");
});

init();
