/* ============================================================================
   MIKO Animated AR Working Window v2 Controller (v1.9.0)
   60 FPS Bezier Mini-MIKO Flight, Reticles, Curved Arrows, Pen/Marker Ink,
   Step Badges, Frosted Cards, Working Aura, Privacy Shields & Head Tracking.
   ============================================================================ */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const auraEl = document.getElementById("aura-layer");
const svgEl = document.getElementById("overlay-svg");
const layerEl = document.getElementById("overlay-layer");
const privacyEl = document.getElementById("privacy-layer");
const facesEl = document.getElementById("faces-layer");
const flightEl = document.getElementById("flight-layer");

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

let currentAnnotations = [];
let targetFaces = new Map();
let smoothFaces = new Map();
let activeFlights = new Map(); // id -> { ev, startTs, durationMs, orbEl, trailEls, landed, rippleEl, bubbleEl }
let seenFlightIds = new Set();
let trackingActive = false;
let currentAura = null;
let currentPasswordShields = [];
let currentHud = { mode: "drive", private_mode: false, private_app: "", live_vision: false, step_text: "", pill_theme: "obsidian" };
let rafRunning = false;

async function ensureClickThrough() {
  try {
    const winApi = window.__TAURI__?.window;
    if (winApi?.getCurrentWindow) {
      await winApi.getCurrentWindow().setIgnoreCursorEvents(true);
    }
  } catch (_) {}
}

function normToPxX(nx) {
  return (Number(nx || 0) / 1000) * window.innerWidth;
}

function normToPxY(ny) {
  return (Number(ny || 0) / 1000) * window.innerHeight;
}

function sanitizeColor(c) {
  const s = String(c || "").trim();
  if (/^#[0-9a-fA-F]{3,8}$/.test(s) || /^[a-zA-Z]{3,20}$/.test(s)) return s;
  return THEME_PALETTES[currentHud.pill_theme]?.accent || "#34d399";
}

function applyBgTone(el, bgTone, bgBusy) {
  if (!el) return;
  const tone = String(bgTone || "").toLowerCase() === "dark" ? "dark" : "light";
  el.dataset.bg = tone;
  if (bgBusy) {
    el.dataset.busy = "true";
  } else {
    delete el.dataset.busy;
  }
}

function applyAdaptiveColors(el, item, color) {
  el.style.setProperty("--ar-color", color);
  if (item.adapted_text_color) {
    el.style.setProperty("--ar-adapted-color", sanitizeColor(item.adapted_text_color));
  }
  if (item.adapted_accent_on_light) {
    el.style.setProperty("--ar-accent-light", sanitizeColor(item.adapted_accent_on_light));
  }
  if (item.adapted_accent_on_dark) {
    el.style.setProperty("--ar-accent-dark", sanitizeColor(item.adapted_accent_on_dark));
  }
}

function contrastInkForHex(hex) {
  const m = String(hex || "").trim().match(/^#([0-9a-fA-F]{6})$/);
  if (!m) return "#06131a";
  const v = parseInt(m[1], 16);
  const r = ((v >> 16) & 255) / 255;
  const g = ((v >> 8) & 255) / 255;
  const b = (v & 255) / 255;
  const lin = (c) => (c <= 0.04045 ? c / 12.92 : Math.pow((c + 0.055) / 1.055, 2.4));
  const luma = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
  return luma >= 0.179 ? "#06131a" : "#f8fafc";
}

function applyThemePalette(themeName) {
  const pal = THEME_PALETTES[String(themeName || "obsidian").toLowerCase()] || THEME_PALETTES.obsidian;
  document.documentElement.style.setProperty("--miko-accent", pal.accent);
  document.documentElement.style.setProperty("--miko-glow", pal.glow);
  document.documentElement.style.setProperty("--miko-orb-bg", pal.bg);
  document.documentElement.style.setProperty("--miko-eye", pal.eye);
}

function createMikoMark() {
  const mark = document.createElement("span");
  mark.className = "miko-micro-mark";
  mark.innerHTML = "<span></span><span></span>";
  return mark;
}

function easeInOutCubic(u) {
  return u < 0.5 ? 4 * u * u * u : 1 - Math.pow(-2 * u + 2, 3) / 2;
}

function planBezier(sx, sy, tx, ty) {
  const dx = tx - sx;
  const dy = ty - sy;
  const d = Math.max(1, Math.hypot(dx, dy));
  const midX = (sx + tx) * 0.5;
  const midY = (sy + ty) * 0.5;
  let nx = -dy / d;
  let ny = dx / d;
  if (ny > 0 || (ny === 0 && nx > 0)) {
    nx = -nx;
    ny = -ny;
  }
  const lift = Math.min(180, Math.max(40, d * 0.24));
  return {
    sx, sy,
    cx: midX + nx * lift,
    cy: midY + ny * lift,
    tx, ty,
    durationMs: Math.min(620, Math.max(260, d * 0.55)),
  };
}

function evalBezier(b, e) {
  const a = (1 - e) * (1 - e);
  const k = 2 * (1 - e) * e;
  const c = e * e;
  return {
    x: a * b.sx + k * b.cx + c * b.tx,
    y: a * b.sy + k * b.cy + c * b.ty,
    dx: 2 * (1 - e) * (b.cx - b.sx) + 2 * e * (b.tx - b.cx),
    dy: 2 * (1 - e) * (b.cy - b.sy) + 2 * e * (b.ty - b.cy),
  };
}

function spawnFlight(ev) {
  if (!flightEl || seenFlightIds.has(ev.id)) return;
  seenFlightIds.add(ev.id);
  if (seenFlightIds.size > 80) {
    const first = seenFlightIds.values().next().value;
    seenFlightIds.delete(first);
  }

  const sx = normToPxX(ev.from_x);
  const sy = normToPxY(ev.from_y);
  const tx = normToPxX(ev.to_x);
  const ty = normToPxY(ev.to_y);
  const bezier = planBezier(sx, sy, tx, ty);

  const orb = document.createElement("div");
  orb.className = "flight-orb";
  orb.innerHTML = '<span class="flight-orb-eye"></span><span class="flight-orb-eye"></span>';
  flightEl.appendChild(orb);

  const trailEls = [];
  for (let i = 0; i < 6; i++) {
    const dot = document.createElement("div");
    dot.className = "flight-trail-dot";
    const size = Math.max(3, 8 - i);
    dot.style.width = `${size}px`;
    dot.style.height = `${size}px`;
    dot.style.opacity = "0";
    flightEl.appendChild(dot);
    trailEls.push(dot);
  }

  activeFlights.set(ev.id, {
    ev,
    bezier,
    startTs: performance.now(),
    orbEl: orb,
    trailEls,
    landed: false,
    rippleEl: null,
    bubbleEl: null,
  });
  ensureRaf();
}

function renderAura() {
  if (!auraEl) return;
  auraEl.innerHTML = "";
  const now = Date.now();
  if (!currentAura || (currentAura.expires_at_ms && currentAura.expires_at_ms <= now)) {
    currentAura = null;
    return;
  }
  const [nx, ny, nw, nh] = currentAura.rect || [0, 0, 0, 0];
  if (nw <= 2 || nh <= 2) return;
  const el = document.createElement("div");
  el.className = "ar-aura"
    + (currentAura.private_lock ? " private-lock" : "")
    + (currentAura.spotlight ? " spotlight" : "");
  el.style.left = `${normToPxX(nx)}px`;
  el.style.top = `${normToPxY(ny)}px`;
  el.style.width = `${normToPxX(nw)}px`;
  el.style.height = `${normToPxY(nh)}px`;
  if (currentAura.title) {
    const tag = document.createElement("div");
    tag.className = "ar-aura-tag";
    applyBgTone(tag, currentAura.bg_tone, false);
    tag.appendChild(createMikoMark());
    const txt = document.createElement("span");
    txt.textContent = currentAura.private_lock ? `🔒 Private: ${currentAura.title}` : currentAura.title;
    tag.appendChild(txt);
    el.appendChild(tag);
  }
  auraEl.appendChild(el);
}

function renderPrivacyShields() {
  if (!privacyEl) return;
  privacyEl.innerHTML = "";
  for (const r of currentPasswordShields) {
    const [nx, ny, nw, nh] = r;
    const sh = document.createElement("div");
    sh.className = "ar-pwd-shield";
    sh.style.left = `${normToPxX(nx)}px`;
    sh.style.top = `${normToPxY(ny)}px`;
    sh.style.minWidth = `${Math.max(140, normToPxX(nw))}px`;
    sh.style.height = `${Math.max(26, normToPxY(nh))}px`;
    sh.textContent = "🔒 Password hidden from AI";
    privacyEl.appendChild(sh);
  }
}

function placeCardSmart(x, y, w, h) {
  const cardW = 272;
  const cardH = 110;
  let left = x + w + 14;
  let top = y;
  if (left + cardW > window.innerWidth - 12) {
    left = Math.max(12, x - cardW - 14);
  }
  if (left < 12 || (left < x + w && left + cardW > x)) {
    left = Math.min(window.innerWidth - cardW - 12, Math.max(12, x));
    top = y + h + 14;
  }
  if (top + cardH > window.innerHeight - 12) {
    top = Math.max(12, y - cardH - 14);
  }
  return { left, top };
}

function renderAnnotations() {
  if (!layerEl || !svgEl) return;
  const now = Date.now();
  currentAnnotations = currentAnnotations.filter((it) => !it.expires_at_ms || it.expires_at_ms > now);

  layerEl.innerHTML = "";
  Array.from(svgEl.querySelectorAll("line, path, text")).forEach((n) => n.remove());

  for (const item of currentAnnotations) {
    const color = sanitizeColor(item.color);
    const kind = String(item.kind || "badge").toLowerCase();
    const px = normToPxX(item.x);
    const py = normToPxY(item.y);

    if (kind === "arrow") {
      const x2 = normToPxX(item.x2 ?? item.x);
      const y2 = normToPxY(item.y2 ?? item.y);
      const b = planBezier(px, py, x2, y2);
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      const d = `M ${px.toFixed(1)} ${py.toFixed(1)} Q ${b.cx.toFixed(1)} ${b.cy.toFixed(1)} ${x2.toFixed(1)} ${y2.toFixed(1)}`;
      const arrowStroke = (item.bg_tone === "light" && item.adapted_accent_on_light)
        ? sanitizeColor(item.adapted_accent_on_light)
        : color;
      path.setAttribute("d", d);
      path.setAttribute("stroke", arrowStroke);
      path.setAttribute("stroke-width", "3.5");
      path.setAttribute("marker-end", "url(#ar-arrowhead)");
      path.setAttribute("class", "ar-svg-draw");
      path.style.filter = item.bg_tone === "light"
        ? "drop-shadow(0 1px 3px rgba(15,23,42,0.42))"
        : "drop-shadow(0 0 6px rgba(0,0,0,0.72))";
      const estLen = Math.max(60, Math.hypot(x2 - px, y2 - py) * 1.35);
      path.style.strokeDasharray = `${estLen}`;
      path.style.strokeDashoffset = `${estLen}`;
      svgEl.appendChild(path);

      if (item.text) {
        const badge = document.createElement("div");
        badge.className = "ar-badge";
        applyAdaptiveColors(badge, item, color);
        applyBgTone(badge, item.bg_tone, item.bg_busy);
        badge.style.left = `${px}px`;
        badge.style.top = `${Math.max(42, py - 10)}px`;
        badge.appendChild(createMikoMark());
        const col = document.createElement("div");
        col.className = "ar-badge-col";
        const t = document.createElement("div");
        t.className = "ar-badge-title";
        t.textContent = item.text;
        col.appendChild(t);
        badge.appendChild(col);
        layerEl.appendChild(badge);
      }
    } else if (kind === "pen" || kind === "marker") {
      const pts = Array.isArray(item.points) && item.points.length >= 2
        ? item.points.map((p) => [normToPxX(p[0]), normToPxY(p[1])])
        : [[px, py], [normToPxX(item.x2 ?? item.x + 120), normToPxY(item.y2 ?? item.y)]];
      let d = `M ${pts[0][0].toFixed(1)} ${pts[0][1].toFixed(1)}`;
      let len = 0;
      for (let i = 1; i < pts.length; i++) {
        d += ` L ${pts[i][0].toFixed(1)} ${pts[i][1].toFixed(1)}`;
        len += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]);
      }
      const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
      path.setAttribute("d", d);
      path.setAttribute("stroke", color);
      path.setAttribute("stroke-width", kind === "marker" ? "22" : "4");
      path.setAttribute("class", kind === "marker" ? "ar-svg-marker" : "ar-svg-draw");
      const dash = Math.max(40, len + 20);
      path.style.strokeDasharray = `${dash}`;
      path.style.strokeDashoffset = `${dash}`;
      svgEl.appendChild(path);
    } else if (kind === "reticle" || kind === "dry_run") {
      const bw = Math.max(32, normToPxX(item.w || 120));
      const bh = Math.max(28, normToPxY(item.h || 60));
      const retColor = kind === "dry_run" ? "#fbbf24" : color;
      const ret = document.createElement("div");
      ret.className = "ar-reticle" + (kind === "dry_run" ? " dry-run" : "");
      applyAdaptiveColors(ret, item, retColor);
      applyBgTone(ret, item.bg_tone, item.bg_busy);
      ret.style.left = `${px}px`;
      ret.style.top = `${py}px`;
      ret.style.width = `${bw}px`;
      ret.style.height = `${bh}px`;
      ret.innerHTML = '<span class="rc tl"></span><span class="rc tr"></span><span class="rc bl"></span><span class="rc br"></span>';
      if (item.text) {
        const lbl = document.createElement("div");
        lbl.className = "ar-box-label";
        applyAdaptiveColors(lbl, item, retColor);
        applyBgTone(lbl, item.bg_tone, item.bg_busy);
        lbl.appendChild(createMikoMark());
        const sp = document.createElement("span");
        sp.textContent = item.text;
        lbl.appendChild(sp);
        ret.appendChild(lbl);
      }
      layerEl.appendChild(ret);
    } else if (kind === "step") {
      const wrap = document.createElement("div");
      wrap.className = "ar-step-wrap";
      applyAdaptiveColors(wrap, item, color);
      wrap.style.setProperty("--ar-disc-ink", contrastInkForHex(color));
      wrap.style.left = `${px}px`;
      wrap.style.top = `${py}px`;
      const disc = document.createElement("div");
      disc.className = "ar-step-disc";
      disc.textContent = String(item.step_num || 1);
      wrap.appendChild(disc);
      if (item.text) {
        const pill = document.createElement("div");
        pill.className = "ar-step-pill";
        applyAdaptiveColors(pill, item, color);
        applyBgTone(pill, item.bg_tone, item.bg_busy);
        pill.appendChild(createMikoMark());
        const sp = document.createElement("span");
        sp.textContent = item.text;
        pill.appendChild(sp);
        wrap.appendChild(pill);
      }
      layerEl.appendChild(wrap);
    } else if (kind === "card") {
      const bw = normToPxX(item.w || 40);
      const bh = normToPxY(item.h || 40);
      const pos = placeCardSmart(px, py, bw, bh);
      const card = document.createElement("div");
      card.className = "ar-card";
      applyAdaptiveColors(card, item, color);
      applyBgTone(card, item.bg_tone, item.bg_busy);
      card.style.left = `${pos.left}px`;
      card.style.top = `${pos.top}px`;
      const head = document.createElement("div");
      head.className = "ar-card-head";
      head.appendChild(createMikoMark());
      const hTxt = document.createElement("span");
      hTxt.textContent = item.step_num ? `MIKO Guide · Step ${item.step_num}` : "MIKO Guide";
      head.appendChild(hTxt);
      card.appendChild(head);
      const body = document.createElement("div");
      body.className = "ar-card-body";
      body.textContent = item.text || "";
      card.appendChild(body);
      if (item.subtitle) {
        const sub = document.createElement("div");
        sub.className = "ar-card-sub";
        sub.textContent = item.subtitle;
        card.appendChild(sub);
      }
      layerEl.appendChild(card);
    } else if (kind === "box") {
      const bw = Math.max(24, normToPxX(item.w || 120));
      const bh = Math.max(24, normToPxY(item.h || 80));
      const box = document.createElement("div");
      box.className = "ar-box";
      applyAdaptiveColors(box, item, color);
      applyBgTone(box, item.bg_tone, item.bg_busy);
      box.style.left = `${px}px`;
      box.style.top = `${py}px`;
      box.style.width = `${bw}px`;
      box.style.height = `${bh}px`;
      if (item.text) {
        const lbl = document.createElement("div");
        lbl.className = "ar-box-label";
        applyAdaptiveColors(lbl, item, color);
        applyBgTone(lbl, item.bg_tone, item.bg_busy);
        lbl.appendChild(createMikoMark());
        const sp = document.createElement("span");
        sp.textContent = item.text;
        lbl.appendChild(sp);
        box.appendChild(lbl);
      }
      layerEl.appendChild(box);
    } else if (kind === "circle") {
      const d = Math.max(36, normToPxX(item.w || 80));
      const c = document.createElement("div");
      c.className = "ar-circle";
      applyAdaptiveColors(c, item, color);
      applyBgTone(c, item.bg_tone, item.bg_busy);
      c.style.left = `${px}px`;
      c.style.top = `${py}px`;
      c.style.width = `${d}px`;
      c.style.height = `${d}px`;
      layerEl.appendChild(c);
      if (item.text) {
        const badge = document.createElement("div");
        badge.className = "ar-badge";
        applyAdaptiveColors(badge, item, color);
        applyBgTone(badge, item.bg_tone, item.bg_busy);
        badge.style.left = `${px}px`;
        badge.style.top = `${Math.max(36, py - d / 2 - 8)}px`;
        badge.appendChild(createMikoMark());
        const col = document.createElement("div");
        col.className = "ar-badge-col";
        const t = document.createElement("div");
        t.className = "ar-badge-title";
        t.textContent = item.text;
        col.appendChild(t);
        badge.appendChild(col);
        layerEl.appendChild(badge);
      }
    } else if (kind === "text") {
      const el = document.createElement("div");
      el.className = "ar-text";
      applyAdaptiveColors(el, item, color);
      applyBgTone(el, item.bg_tone, item.bg_busy);
      el.style.left = `${px}px`;
      el.style.top = `${py}px`;
      el.textContent = item.text || "";
      layerEl.appendChild(el);
    } else {
      const badge = document.createElement("div");
      badge.className = "ar-badge";
      applyAdaptiveColors(badge, item, color);
      applyBgTone(badge, item.bg_tone, item.bg_busy);
      badge.style.left = `${px}px`;
      badge.style.top = `${py}px`;
      badge.appendChild(createMikoMark());
      const col = document.createElement("div");
      col.className = "ar-badge-col";
      const t = document.createElement("div");
      t.className = "ar-badge-title";
      t.textContent = item.text || "MIKO";
      col.appendChild(t);
      if (item.subtitle) {
        const s = document.createElement("div");
        s.className = "ar-badge-sub";
        s.textContent = item.subtitle;
        col.appendChild(s);
      }
      badge.appendChild(col);
      layerEl.appendChild(badge);
    }
  }
}

function ensureFaceElement(id, face) {
  let st = smoothFaces.get(id);
  const cx = normToPxX(face.x + face.w * 0.5);
  const topY = normToPxY(face.y);
  const fw = normToPxX(face.w);
  const fh = normToPxY(face.h);
  const fx = normToPxX(face.x);

  if (!st) {
    const tag = document.createElement("div");
    tag.className = "ar-face-tag";
    const pill = document.createElement("div");
    pill.className = "ar-face-pill";
    const nameEl = document.createElement("div");
    nameEl.className = "ar-face-name";
    const subEl = document.createElement("div");
    subEl.className = "ar-face-sub";
    pill.appendChild(nameEl);
    pill.appendChild(subEl);
    tag.appendChild(pill);
    facesEl.appendChild(tag);

    const frameEl = document.createElement("div");
    frameEl.className = "ar-face-frame hidden";
    facesEl.appendChild(frameEl);

    st = { cx, topY, fx, fy: topY, fw, fh, tag, pill, nameEl, subEl, frameEl };
    smoothFaces.set(id, st);
  }
  applyBgTone(st.pill, face.bg_tone, false);
  st.nameEl.textContent = face.name || `Person ${id}`;
  if (face.subtitle) {
    st.subEl.textContent = face.subtitle;
    st.subEl.classList.remove("hidden");
  } else {
    st.subEl.classList.add("hidden");
  }
  st.frameEl.classList.toggle("hidden", !face.show_box);
}

function animationTick(nowTs) {
  // 1. Update smooth head-tracking tags
  const lerp = 0.28;
  for (const [id, st] of smoothFaces.entries()) {
    const tgt = targetFaces.get(id);
    if (!tgt) {
      st.tag.remove();
      st.frameEl.remove();
      smoothFaces.delete(id);
      continue;
    }
    const tcx = normToPxX(tgt.x + tgt.w * 0.5);
    const ttopY = Math.max(54, normToPxY(tgt.y));
    const tfx = normToPxX(tgt.x);
    const tfy = normToPxY(tgt.y);
    const tfw = normToPxX(tgt.w);
    const tfh = normToPxY(tgt.h);

    st.cx += (tcx - st.cx) * lerp;
    st.topY += (ttopY - st.topY) * lerp;
    st.fx += (tfx - st.fx) * lerp;
    st.fy += (tfy - st.fy) * lerp;
    st.fw += (tfw - st.fw) * lerp;
    st.fh += (tfh - st.fh) * lerp;

    st.tag.style.transform = `translate3d(${st.cx.toFixed(1)}px, ${st.topY.toFixed(1)}px, 0)`;
    if (tgt.show_box) {
      st.frameEl.style.left = `${st.fx.toFixed(1)}px`;
      st.frameEl.style.top = `${st.fy.toFixed(1)}px`;
      st.frameEl.style.width = `${st.fw.toFixed(1)}px`;
      st.frameEl.style.height = `${st.fh.toFixed(1)}px`;
    }
  }

  // 2. Update Flying Mini-MIKO Bezier flights
  for (const [id, fl] of activeFlights.entries()) {
    const elapsed = nowTs - fl.startTs;
    const dur = fl.bezier.durationMs;
    const u = Math.min(1, Math.max(0, elapsed / dur));
    const e = easeInOutCubic(u);
    const pos = evalBezier(fl.bezier, e);
    const w = Math.sin(Math.PI * u);
    const rawAngle = (Math.atan2(pos.dy, pos.dx) * 180) / Math.PI;
    const tilt = Math.max(-24, Math.min(24, rawAngle * 0.25 * w));
    const scale = 1 + 0.14 * w;

    if (u < 1) {
      fl.orbEl.style.transform = `translate3d(${pos.x.toFixed(1)}px, ${pos.y.toFixed(1)}px, 0) rotate(${tilt.toFixed(1)}deg) scale(${scale.toFixed(3)})`;
      fl.orbEl.style.opacity = "1";
      for (let i = 0; i < fl.trailEls.length; i++) {
        const tu = Math.max(0, (elapsed - (i + 1) * 28) / dur);
        if (tu <= 0) {
          fl.trailEls[i].style.opacity = "0";
          continue;
        }
        const tp = evalBezier(fl.bezier, easeInOutCubic(tu));
        fl.trailEls[i].style.transform = `translate3d(${tp.x.toFixed(1)}px, ${tp.y.toFixed(1)}px, 0)`;
        fl.trailEls[i].style.opacity = `${(0.55 * (1 - i / fl.trailEls.length)).toFixed(2)}`;
      }
    } else {
      fl.orbEl.style.transform = `translate3d(${fl.bezier.tx.toFixed(1)}px, ${fl.bezier.ty.toFixed(1)}px, 0) scale(1)`;
      fl.trailEls.forEach((d) => { d.style.opacity = "0"; });
      if (!fl.landed) {
        fl.landed = true;
        const rip = document.createElement("div");
        rip.className = "flight-ripple";
        rip.style.left = `${fl.bezier.tx}px`;
        rip.style.top = `${fl.bezier.ty}px`;
        flightEl.appendChild(rip);
        fl.rippleEl = rip;

        if (fl.ev.label) {
          const bub = document.createElement("div");
          bub.className = "flight-bubble" + (fl.ev.mode === "dry_run" ? " dry-run" : "");
          applyBgTone(bub, fl.ev.bg_tone, false);
          bub.style.left = `${fl.bezier.tx}px`;
          bub.style.top = `${Math.max(46, fl.bezier.ty)}px`;
          bub.appendChild(createMikoMark());
          const sp = document.createElement("span");
          sp.textContent = fl.ev.label;
          bub.appendChild(sp);
          flightEl.appendChild(bub);
          fl.bubbleEl = bub;
        }
      }
      const post = elapsed - dur;
      if (post > 1600) {
        const fade = Math.max(0, 1 - (post - 1600) / 400);
        fl.orbEl.style.opacity = fade.toFixed(2);
        if (fl.bubbleEl) fl.bubbleEl.style.opacity = fade.toFixed(2);
      }
      if (post > 2050) {
        fl.orbEl.remove();
        fl.trailEls.forEach((d) => d.remove());
        if (fl.rippleEl) fl.rippleEl.remove();
        if (fl.bubbleEl) fl.bubbleEl.remove();
        activeFlights.delete(id);
      }
    }
  }

  if (smoothFaces.size > 0 || activeFlights.size > 0) {
    requestAnimationFrame(animationTick);
  } else {
    rafRunning = false;
  }
}

function ensureRaf() {
  if (!rafRunning) {
    rafRunning = true;
    requestAnimationFrame(animationTick);
  }
}

function applyOverlayPayload(payload) {
  if (!payload || typeof payload !== "object") return;
  currentAnnotations = Array.isArray(payload.annotations) ? payload.annotations : [];
  trackingActive = Boolean(payload.tracking);
  currentAura = payload.aura || null;
  currentPasswordShields = Array.isArray(payload.password_shields) ? payload.password_shields : [];
  if (payload.hud && typeof payload.hud === "object") {
    currentHud = { ...currentHud, ...payload.hud };
    applyThemePalette(currentHud.pill_theme);
  }

  const incomingFlights = Array.isArray(payload.flights) ? payload.flights : [];
  for (const fl of incomingFlights) {
    spawnFlight(fl);
  }

  const incomingFaces = Array.isArray(payload.faces) ? payload.faces : [];
  const nextIds = new Set();
  for (const f of incomingFaces) {
    const id = Number(f.track_id || 0);
    if (!id) continue;
    nextIds.add(id);
    targetFaces.set(id, f);
    ensureFaceElement(id, f);
  }
  for (const existingId of Array.from(targetFaces.keys())) {
    if (!nextIds.has(existingId)) {
      targetFaces.delete(existingId);
    }
  }

  renderAura();
  renderPrivacyShields();
  renderAnnotations();
  if (smoothFaces.size > 0 || activeFlights.size > 0) {
    ensureRaf();
  }
}

setInterval(() => {
  const now = Date.now();
  if (currentAnnotations.some((a) => a.expires_at_ms && a.expires_at_ms <= now)) {
    renderAnnotations();
  }
  if (currentAura && currentAura.expires_at_ms && currentAura.expires_at_ms <= now) {
    renderAura();
  }
}, 400);

window.addEventListener("resize", () => {
  renderAura();
  renderPrivacyShields();
  renderAnnotations();
});

async function init() {
  await ensureClickThrough();
  await listen("overlay-update", (ev) => {
    applyOverlayPayload(ev.payload);
  });
  try {
    const initial = await invoke("get_overlay_state");
    applyOverlayPayload(initial);
  } catch (_) {}
}

init();
