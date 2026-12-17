/* ============================================================================
   MIKO Floating Draggable AR Status Dock Controller (v1.9.4)
   Syncs with OverlayManager, auto-fits window size to pill, supports smooth
   drag anywhere on screen with persisted position & double-click reset.
   ============================================================================ */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const pillEl = document.getElementById("hud-pill");
const modeEl = document.getElementById("hud-mode-pill");
const privateEl = document.getElementById("hud-private-pill");
const visionEl = document.getElementById("hud-vision-pill");
const textEl = document.getElementById("hud-text");
const closeBtn = document.getElementById("hud-close");

const THEME_PALETTES = {
  obsidian: { accent: "#34d399", glow: "rgba(52,211,153,0.38)",  bg: "linear-gradient(155deg,#1e293b,#090d16)", eye: "#e0f2fe" },
  sapphire: { accent: "#60a5fa", glow: "rgba(96,165,250,0.42)",  bg: "linear-gradient(155deg,#1e3a8a,#0f172a)", eye: "#dbeafe" },
  cobalt:   { accent: "#60a5fa", glow: "rgba(96,165,250,0.42)",  bg: "linear-gradient(155deg,#1e3a8a,#0f172a)", eye: "#dbeafe" },
  emerald:  { accent: "#10b981", glow: "rgba(16,185,129,0.42)",  bg: "linear-gradient(155deg,#065f46,#022c22)", eye: "#a7f3d0" },
  pearl:    { accent: "#38bdf8", glow: "rgba(56,189,248,0.38)",  bg: "linear-gradient(155deg,#f8fafc,#cbd5e1)", eye: "#0f172a" },
  titanium: { accent: "#94a3b8", glow: "rgba(148,163,184,0.38)", bg: "linear-gradient(155deg,#e2e8f0,#94a3b8)", eye: "#0f172a" },
  amethyst: { accent: "#a78bfa", glow: "rgba(167,139,250,0.42)", bg: "linear-gradient(155deg,#4c1d95,#1e1b4b)", eye: "#ede9fe" },
  violet:   { accent: "#a78bfa", glow: "rgba(167,139,250,0.42)", bg: "linear-gradient(155deg,#4c1d95,#1e1b4b)", eye: "#ede9fe" },
  coral:    { accent: "#fb7185", glow: "rgba(251,113,133,0.42)", bg: "linear-gradient(155deg,#9f1239,#4c0519)", eye: "#ffe4e6" },
  crimson:  { accent: "#fb7185", glow: "rgba(251,113,133,0.42)", bg: "linear-gradient(155deg,#881337,#4c0519)", eye: "#ffe4e6" },
  copper:   { accent: "#fbbf24", glow: "rgba(251,191,36,0.42)",  bg: "linear-gradient(155deg,#78350f,#451a03)", eye: "#fef3c7" },
  amber:    { accent: "#fbbf24", glow: "rgba(251,191,36,0.42)",  bg: "linear-gradient(155deg,#78350f,#451a03)", eye: "#fef3c7" },
  teal:     { accent: "#22d3ee", glow: "rgba(34,211,238,0.42)",  bg: "linear-gradient(155deg,#115e59,#042f2e)", eye: "#cffafe" },
  sakura:   { accent: "#f472b6", glow: "rgba(244,114,182,0.42)", bg: "linear-gradient(155deg,#fce7f3,#fbcfe8)", eye: "#831843" },
  cyber:    { accent: "#c084fc", glow: "rgba(192,132,252,0.44)", bg: "linear-gradient(155deg,#3b0764,#020617)", eye: "#f3e8ff" },
  midnight: { accent: "#818cf8", glow: "rgba(129,140,248,0.42)", bg: "linear-gradient(155deg,#1e1b4b,#020617)", eye: "#e0e7ff" },
  sage:     { accent: "#6ee7b7", glow: "rgba(110,231,183,0.38)", bg: "linear-gradient(155deg,#14532d,#052e16)", eye: "#dcfce7" },
  arctic:   { accent: "#22d3ee", glow: "rgba(34,211,238,0.42)",  bg: "linear-gradient(155deg,#ecfeff,#cffafe)", eye: "#164e63" },
};

let lastW = 0;
let lastH = 0;
let fitQueued = false;

function applyThemePalette(themeName) {
  const pal = THEME_PALETTES[String(themeName || "obsidian").toLowerCase()] || THEME_PALETTES.obsidian;
  document.documentElement.style.setProperty("--miko-accent", pal.accent);
  document.documentElement.style.setProperty("--miko-glow", pal.glow);
  document.documentElement.style.setProperty("--miko-orb-bg", pal.bg);
  document.documentElement.style.setProperty("--miko-eye", pal.eye);
}

function scheduleFitWindow() {
  if (fitQueued || !pillEl) return;
  fitQueued = true;
  requestAnimationFrame(() => {
    fitQueued = false;
    const rect = pillEl.getBoundingClientRect();
    const w = Math.ceil(rect.width) + 10;
    const h = Math.ceil(rect.height) + 10;
    if (Math.abs(w - lastW) > 1 || Math.abs(h - lastH) > 1) {
      lastW = w;
      lastH = h;
      invoke("resize_hud", { width: w, height: h }).catch(() => {});
    }
  });
}

function applyOverlayPayload(payload) {
  if (!payload || typeof payload !== "object") return;
  const h = payload.hud && typeof payload.hud === "object" ? payload.hud : {};
  const mode = String(h.mode || "drive");
  const trackingActive = Boolean(payload.tracking);
  const faces = Array.isArray(payload.faces) ? payload.faces : [];

  applyThemePalette(h.pill_theme);

  if (modeEl) {
    const modeLabel =
      mode === "guide" ? "Guide" :
      mode === "dry_run" ? "Dry-Run" :
      mode === "background" ? "Background" : "Drive";
    modeEl.textContent = modeLabel;
    modeEl.className = `hud-mode-pill mode-${mode}`;
  }
  if (privateEl) {
    privateEl.classList.toggle("hidden", !h.private_mode);
    privateEl.textContent = h.private_app ? `🔒 ${h.private_app}` : "🔒 Private";
  }
  if (visionEl) {
    visionEl.classList.toggle("hidden", !h.live_vision);
  }
  if (textEl) {
    if (h.step_text) {
      textEl.textContent = h.step_text;
    } else if (trackingActive) {
      const n = faces.length;
      textEl.textContent = `Tracking ${n} ${n === 1 ? "person" : "people"}`;
    } else if (mode === "guide") {
      textEl.textContent = "Guide Mode";
    } else if (mode === "dry_run") {
      textEl.textContent = "Dry-Run Preview";
    } else if (h.live_vision) {
      textEl.textContent = "Watching screen";
    } else {
      textEl.textContent = "MIKO AR Active";
    }
  }

  scheduleFitWindow();
}

// Smooth pointer-capture dragging anywhere on screen
let dragging = false;
let didMove = false;
let lastScreenX = 0;
let lastScreenY = 0;
let accumX = 0;
let accumY = 0;

if (pillEl) {
  pillEl.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    if (e.target && e.target.closest("#hud-close")) return;
    dragging = true;
    didMove = false;
    lastScreenX = e.screenX;
    lastScreenY = e.screenY;
    accumX = 0;
    accumY = 0;
    try {
      pillEl.setPointerCapture(e.pointerId);
    } catch (_) {}
  });

  pillEl.addEventListener("pointermove", (e) => {
    if (!dragging) return;
    const dx = e.screenX - lastScreenX;
    const dy = e.screenY - lastScreenY;
    lastScreenX = e.screenX;
    lastScreenY = e.screenY;
    accumX += Math.abs(dx);
    accumY += Math.abs(dy);
    if (accumX > 3 || accumY > 3) {
      didMove = true;
      pillEl.classList.add("dragging");
    }
    if (didMove && (dx !== 0 || dy !== 0)) {
      invoke("move_hud_by", { dx, dy }).catch(() => {});
    }
  });

  const endDrag = (e) => {
    if (!dragging) return;
    dragging = false;
    pillEl.classList.remove("dragging");
    try {
      pillEl.releasePointerCapture(e.pointerId);
    } catch (_) {}
    if (didMove) {
      didMove = false;
      invoke("save_hud_position").catch(() => {});
    }
  };

  pillEl.addEventListener("pointerup", endDrag);
  pillEl.addEventListener("pointercancel", endDrag);

  pillEl.addEventListener("dblclick", (e) => {
    if (e.target && e.target.closest("#hud-close")) return;
    invoke("reset_hud_position").catch(() => {});
  });
}

if (closeBtn) {
  closeBtn.addEventListener("pointerdown", (e) => e.stopPropagation());
  closeBtn.addEventListener("click", (e) => {
    e.stopPropagation();
    invoke("clear_screen_overlay").catch(() => {});
  });
}

async function init() {
  await listen("overlay-update", (ev) => {
    applyOverlayPayload(ev.payload);
  });
  try {
    const initial = await invoke("get_overlay_state");
    applyOverlayPayload(initial);
  } catch (_) {
    scheduleFitWindow();
  }
}

init();
