const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const root = document.getElementById("root");
const notchPill = document.getElementById("notch-pill");
const drawer = document.getElementById("drawer");
const messagesEl = document.getElementById("messages");
const toolStatusEl = document.getElementById("tool-status");
const promptInput = document.getElementById("prompt-input");
const modelBadge = document.getElementById("model-badge");
const ttsToggleBtn = document.getElementById("btn-tts-toggle");
const themeToggleBtn = document.getElementById("btn-theme-toggle");
const micBtn = document.getElementById("btn-mic");

const chatView = document.getElementById("chat-view");
const settingsView = document.getElementById("settings-view");
const setupView = document.getElementById("setup-view");

let expanded = false;
let currentConfig = null;
let ttsReplyEnabled = true;
let themeMode = "dark";

function escapeHtml(s) {
  return String(s || "").replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

function applyTheme(mode) {
  themeMode = mode === "light" ? "light" : "dark";
  document.body.classList.toggle("theme-light", themeMode === "light");
  themeToggleBtn.textContent = themeMode === "light" ? "☀️" : "🌙";
}

function syncTtsButton() {
  ttsToggleBtn.textContent = ttsReplyEnabled ? "🔊" : "🔇";
  ttsToggleBtn.classList.toggle("active", ttsReplyEnabled);
}

function setEyeState(state) {
  root.className = `state-${state}`;
}

async function setExpanded(next) {
  expanded = next;
  drawer.classList.toggle("hidden", !expanded);
  await invoke("set_expanded", { expanded });
  if (expanded) setTimeout(() => promptInput.focus(), 50);
}

function appendMessage(role, text) {
  const div = document.createElement("div");
  div.className = `msg ${role}`;
  div.textContent = text;
  messagesEl.appendChild(div);
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

async function refreshStatus() {
  const st = await invoke("get_status");
  modelBadge.textContent = `${st.provider}:${st.model} · ${st.skills_count} skills`;
}

async function init() {
  await refreshStatus();
  currentConfig = await invoke("get_config");
  ttsReplyEnabled = Boolean(currentConfig.voice?.tts_enabled ?? true);
  applyTheme(currentConfig.ui?.theme_mode || "dark");
  syncTtsButton();
  if (!currentConfig.setup_completed) {
    openSetupWizard();
  }
}

listen("miko-event", (e) => {
  const { event, data } = e.payload;
  if (event === "state") {
    setEyeState(data.state);
    if (data.state === "idle") toolStatusEl.classList.add("hidden");
    micBtn.textContent = data.state === "speaking" ? "⏹" : "🎤";
  } else if (event === "conversation_mode") {
    micBtn.classList.toggle("active", Boolean(data.active));
  } else if (event === "wake") {
    setExpanded(true);
  } else if (event === "user_transcript") {
    appendMessage("user", data.text);
  } else if (event === "tool_call") {
    setEyeState("acting");
    toolStatusEl.textContent = `Running: ${data.name}...`;
    toolStatusEl.classList.remove("hidden");
  } else if (event === "reply") {
    toolStatusEl.classList.add("hidden");
    appendMessage("assistant", data.text);
  } else if (event === "error") {
    toolStatusEl.classList.add("hidden");
    appendMessage("error", data.message);
  } else if (event === "theme_changed") {
    applyTheme(data);
  } else if (event === "config_updated" && data) {
    currentConfig = data;
    ttsReplyEnabled = Boolean(currentConfig.voice?.tts_enabled ?? true);
    syncTtsButton();
    applyTheme(currentConfig.ui?.theme_mode || "dark");
    refreshStatus();
  } else if (event === "toggle_hotkey") {
    setExpanded(!expanded);
  }
});

async function sendPrompt() {
  const text = promptInput.value.trim();
  if (!text) return;
  appendMessage("user", text);
  promptInput.value = "";
  await invoke("send_prompt", { text, speak: ttsReplyEnabled });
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
  if (e.key === "Escape") invoke("stop_speaking");
});

notchPill.addEventListener("click", () => {
  if (didMove) {
    didMove = false;
    return;
  }
  setExpanded(!expanded);
});

document.getElementById("btn-collapse").addEventListener("click", () => setExpanded(false));
document.getElementById("btn-send").addEventListener("click", sendPrompt);
promptInput.addEventListener("keydown", (e) => {
  if (e.key === "Enter") sendPrompt();
});
micBtn.addEventListener("click", () => invoke("toggle_conversation"));
document.getElementById("btn-clear").addEventListener("click", async () => {
  messagesEl.innerHTML = "";
  await invoke("clear_history");
});
document.getElementById("btn-dashboard").addEventListener("click", () => invoke("open_dashboard"));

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

document.getElementById("btn-settings").addEventListener("click", async () => {
  currentConfig = await invoke("get_config");
  document.getElementById("cfg-provider").value = currentConfig.llm.provider;
  document.getElementById("cfg-model").value = currentConfig.llm.model;
  document.getElementById("cfg-apikey").value = currentConfig.llm.api_key || "";
  document.getElementById("cfg-baseurl").value = currentConfig.llm.base_url || "";
  document.getElementById("cfg-wake-phrases").value = (currentConfig.voice.wake_phrases || []).join(", ");
  document.getElementById("cfg-y-offset").value = currentConfig.ui.notch_y_offset ?? 6;
  document.getElementById("cfg-language").value = currentConfig.voice.language || "en-US";
  document.getElementById("cfg-tts-voice").value = currentConfig.voice.tts_voice || "en-US-JennyNeural";
  document.getElementById("cfg-tts").checked = Boolean(currentConfig.voice.tts_enabled);
  document.getElementById("cfg-wake-enabled").checked = Boolean(currentConfig.voice.wake_enabled);
  chatView.classList.add("hidden");
  settingsView.classList.remove("hidden");
});

document.getElementById("btn-cancel-settings").addEventListener("click", () => {
  settingsView.classList.add("hidden");
  chatView.classList.remove("hidden");
});
document.getElementById("btn-quit").addEventListener("click", () => invoke("quit_app"));
document.getElementById("btn-snap").addEventListener("click", () => invoke("snap_to_notch"));
document.getElementById("btn-test-voice").addEventListener("click", () => {
  invoke("test_voice", { ttsVoice: document.getElementById("cfg-tts-voice").value });
});

document.getElementById("btn-save-settings").addEventListener("click", async () => {
  if (!currentConfig) return;
  currentConfig.llm.provider = document.getElementById("cfg-provider").value;
  currentConfig.llm.model = document.getElementById("cfg-model").value.trim() || "gemini-2.5-flash";
  currentConfig.llm.api_key = document.getElementById("cfg-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("cfg-baseurl").value.trim();
  currentConfig.voice.wake_phrases = document
    .getElementById("cfg-wake-phrases")
    .value.split(",")
    .map((s) => s.trim())
    .filter(Boolean);
  currentConfig.ui.notch_y_offset = Number(document.getElementById("cfg-y-offset").value) || 6;
  currentConfig.voice.language = document.getElementById("cfg-language").value || "en-US";
  currentConfig.voice.tts_voice = document.getElementById("cfg-tts-voice").value || "en-US-JennyNeural";
  currentConfig.voice.tts_enabled = document.getElementById("cfg-tts").checked;
  currentConfig.voice.wake_enabled = document.getElementById("cfg-wake-enabled").checked;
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
  gemini: { model: "gemini-2.5-flash", baseUrl: "" },
  openai: { model: "gpt-4o-mini", baseUrl: "" },
  anthropic: { model: "claude-3-5-sonnet-latest", baseUrl: "" },
  openrouter: { model: "google/gemini-2.5-flash", baseUrl: "https://openrouter.ai/api/v1" },
  ollama: { model: "llama3.2", baseUrl: "http://localhost:11434/v1" },
  custom: { model: "", baseUrl: "http://localhost:1234/v1" },
};

document.getElementById("cfg-provider").addEventListener("change", (e) => {
  const p = e.target.value;
  const def = providerDefaults[p];
  if (!def) return;
  document.getElementById("cfg-baseurl").value = def.baseUrl || "";
  if (def.model) document.getElementById("cfg-model").value = def.model;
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
    document.getElementById("setup-voice").value = currentConfig.voice?.tts_voice || "en-US-JennyNeural";
    document.getElementById("setup-wake-phrases").value = (currentConfig.voice?.wake_phrases || []).join(", ");
    document.getElementById("setup-y-offset").value = currentConfig.ui?.notch_y_offset ?? 6;
  }
  showSetupStep(1);
  const ol = await invoke("detect_ollama");
  const hint = document.getElementById("setup-ollama-hint");
  if (ol.ok && ol.models.length) {
    hint.textContent = `Local Ollama detected: ${ol.models.slice(0, 3).join(", ")}`;
    hint.className = "setup-status ok";
  }
}

document.querySelectorAll("#setup-provider-cards .p-card").forEach((b) => {
  b.addEventListener("click", () => selectSetupProvider(b.dataset.provider));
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
document.getElementById("btn-setup-preview-voice").addEventListener("click", () => {
  invoke("test_voice", { ttsVoice: document.getElementById("setup-voice").value });
});

document.getElementById("btn-setup-test").addEventListener("click", async () => {
  const st = document.getElementById("setup-conn-status");
  st.textContent = "Testing...";
  st.className = "setup-status";
  const res = await invoke("test_connection", {
    payload: {
      provider: setupProvider,
      model: document.getElementById("setup-model").value.trim() || providerDefaults[setupProvider]?.model || "",
      api_key: document.getElementById("setup-apikey").value.trim(),
      base_url: document.getElementById("setup-baseurl").value.trim(),
      temperature: 0.4,
      max_tool_steps: 8,
    },
  });
  st.textContent = res.ok ? "Connected!" : res.error || "Failed";
  st.className = res.ok ? "setup-status ok" : "setup-status err";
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
  currentConfig.llm.model = document.getElementById("setup-model").value.trim() || providerDefaults[setupProvider]?.model || "";
  currentConfig.llm.api_key = document.getElementById("setup-apikey").value.trim();
  currentConfig.llm.base_url = document.getElementById("setup-baseurl").value.trim();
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

init();
