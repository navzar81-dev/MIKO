/* ============================================================================
   MIKO Transparent Click-Through AR Screen Overlay Controller (v1.8.0)
   60 FPS smoothed rendering for head-tracked face pills & static annotations.
   ============================================================================ */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const svgEl = document.getElementById("overlay-svg");
const layerEl = document.getElementById("overlay-layer");
const facesEl = document.getElementById("faces-layer");
const hudEl = document.getElementById("overlay-hud");
const hudTextEl = document.getElementById("overlay-hud-text");

let currentAnnotations = [];
let targetFaces = new Map(); // track_id -> target { x, y, w, h, name, subtitle, show_box }
let smoothFaces = new Map(); // track_id -> { x, y, w, h, el, frameEl }
let trackingActive = false;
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
  return "#34d399";
}

function renderAnnotations() {
  if (!layerEl || !svgEl) return;
  const now = Date.now();
  currentAnnotations = currentAnnotations.filter((it) => !it.expires_at_ms || it.expires_at_ms > now);

  layerEl.innerHTML = "";
  // Keep <defs> in SVG, clear lines
  Array.from(svgEl.querySelectorAll("line, text")).forEach((n) => n.remove());

  for (const item of currentAnnotations) {
    const color = sanitizeColor(item.color);
    const kind = String(item.kind || "badge").toLowerCase();
    const px = normToPxX(item.x);
    const py = normToPxY(item.y);

    if (kind === "arrow") {
      const x2 = normToPxX(item.x2 ?? item.x);
      const y2 = normToPxY(item.y2 ?? item.y);
      const line = document.createElementNS("http://www.w3.org/2000/svg", "line");
      line.setAttribute("x1", String(px));
      line.setAttribute("y1", String(py));
      line.setAttribute("x2", String(x2));
      line.setAttribute("y2", String(y2));
      line.setAttribute("stroke", color);
      line.setAttribute("stroke-width", "3.5");
      line.setAttribute("stroke-linecap", "round");
      line.setAttribute("marker-end", "url(#ar-arrowhead)");
      svgEl.appendChild(line);

      if (item.text) {
        const badge = document.createElement("div");
        badge.className = "ar-badge";
        badge.style.setProperty("--ar-color", color);
        badge.style.left = `${px}px`;
        badge.style.top = `${Math.max(36, py - 8)}px`;
        const t = document.createElement("div");
        t.className = "ar-badge-title";
        t.textContent = item.text;
        badge.appendChild(t);
        layerEl.appendChild(badge);
      }
    } else if (kind === "box") {
      const bw = Math.max(24, normToPxX(item.w || 120));
      const bh = Math.max(24, normToPxY(item.h || 80));
      const box = document.createElement("div");
      box.className = "ar-box";
      box.style.setProperty("--ar-color", color);
      box.style.left = `${px}px`;
      box.style.top = `${py}px`;
      box.style.width = `${bw}px`;
      box.style.height = `${bh}px`;
      if (item.text) {
        const lbl = document.createElement("div");
        lbl.className = "ar-box-label";
        lbl.textContent = item.text;
        box.appendChild(lbl);
      }
      layerEl.appendChild(box);
    } else if (kind === "circle") {
      const d = Math.max(36, normToPxX(item.w || 80));
      const c = document.createElement("div");
      c.className = "ar-circle";
      c.style.setProperty("--ar-color", color);
      c.style.left = `${px}px`;
      c.style.top = `${py}px`;
      c.style.width = `${d}px`;
      c.style.height = `${d}px`;
      layerEl.appendChild(c);
      if (item.text) {
        const badge = document.createElement("div");
        badge.className = "ar-badge";
        badge.style.setProperty("--ar-color", color);
        badge.style.left = `${px}px`;
        badge.style.top = `${Math.max(36, py - d / 2 - 8)}px`;
        const t = document.createElement("div");
        t.className = "ar-badge-title";
        t.textContent = item.text;
        badge.appendChild(t);
        layerEl.appendChild(badge);
      }
    } else if (kind === "text") {
      const div = document.createElement("div");
      div.className = "ar-text";
      div.style.setProperty("--ar-color", color);
      div.style.left = `${px}px`;
      div.style.top = `${py}px`;
      div.textContent = item.text || "";
      layerEl.appendChild(div);
    } else {
      // Default: floating glassmorphism badge
      const badge = document.createElement("div");
      badge.className = "ar-badge";
      badge.style.setProperty("--ar-color", color);
      badge.style.left = `${px}px`;
      badge.style.top = `${py}px`;
      const t = document.createElement("div");
      t.className = "ar-badge-title";
      t.textContent = item.text || "";
      badge.appendChild(t);
      if (item.subtitle) {
        const sub = document.createElement("div");
        sub.className = "ar-badge-sub";
        sub.textContent = item.subtitle;
        badge.appendChild(sub);
      }
      layerEl.appendChild(badge);
    }
  }
  syncHud();
}

function syncHud() {
  const hasAny = trackingActive || currentAnnotations.length > 0 || targetFaces.size > 0;
  hudEl?.classList.toggle("hidden", !hasAny);
  if (hudTextEl) {
    if (trackingActive) {
      const n = targetFaces.size;
      hudTextEl.textContent = `MIKO Live Face Overlay (${n} ${n === 1 ? "person" : "people"}) · Say "clear screen" to hide`;
    } else {
      hudTextEl.textContent = `MIKO Screen Overlay · Say "clear screen" or press Esc`;
    }
  }
}

function applyFaceFrameLoop() {
  if (smoothFaces.size === 0 && targetFaces.size === 0) {
    rafRunning = false;
    return;
  }
  rafRunning = true;
  const lerp = 0.36;

  // Remove stale DOM nodes
  for (const [id, st] of smoothFaces.entries()) {
    if (!targetFaces.has(id)) {
      st.el.remove();
      if (st.frameEl) st.frameEl.remove();
      smoothFaces.delete(id);
    }
  }

  for (const [id, tgt] of targetFaces.entries()) {
    const tx = normToPxX(tgt.x + tgt.w / 2);
    const ty = Math.max(54, normToPxY(tgt.y));
    const tw = normToPxX(tgt.w);
    const th = normToPxY(tgt.h);
    const bx = normToPxX(tgt.x);
    const by = normToPxY(tgt.y);

    let st = smoothFaces.get(id);
    if (!st) {
      const el = document.createElement("div");
      el.className = "ar-face-tag";
      const pill = document.createElement("div");
      pill.className = "ar-face-pill";
      const nameEl = document.createElement("div");
      nameEl.className = "ar-face-name";
      const subEl = document.createElement("div");
      subEl.className = "ar-face-sub";
      pill.appendChild(nameEl);
      pill.appendChild(subEl);
      el.appendChild(pill);
      facesEl?.appendChild(el);

      const frameEl = document.createElement("div");
      frameEl.className = "ar-face-frame hidden";
      facesEl?.appendChild(frameEl);

      st = { x: tx, y: ty, bx, by, bw: tw, bh: th, el, nameEl, subEl, frameEl };
      smoothFaces.set(id, st);
    }

    st.x += (tx - st.x) * lerp;
    st.y += (ty - st.y) * lerp;
    st.bx += (bx - st.bx) * lerp;
    st.by += (by - st.by) * lerp;
    st.bw += (tw - st.bw) * lerp;
    st.bh += (th - st.bh) * lerp;

    st.el.style.transform = `translate3d(${st.x.toFixed(1)}px, ${st.y.toFixed(1)}px, 0)`;
    st.nameEl.textContent = tgt.name || `Person ${id}`;
    st.subEl.textContent = tgt.subtitle || "";
    st.subEl.classList.toggle("hidden", !tgt.subtitle);

    if (tgt.show_box) {
      st.frameEl.classList.remove("hidden");
      st.frameEl.style.left = `${st.bx.toFixed(1)}px`;
      st.frameEl.style.top = `${st.by.toFixed(1)}px`;
      st.frameEl.style.width = `${st.bw.toFixed(1)}px`;
      st.frameEl.style.height = `${st.bh.toFixed(1)}px`;
    } else {
      st.frameEl.classList.add("hidden");
    }
  }

  requestAnimationFrame(applyFaceFrameLoop);
}

function applyOverlayPayload(payload) {
  if (!payload) return;
  trackingActive = Boolean(payload.tracking);
  if (Array.isArray(payload.annotations)) {
    currentAnnotations = payload.annotations;
    renderAnnotations();
  }
  if (Array.isArray(payload.faces)) {
    const nextMap = new Map();
    for (const f of payload.faces) {
      nextMap.set(f.track_id, f);
    }
    targetFaces = nextMap;
    if (!rafRunning && (targetFaces.size > 0 || smoothFaces.size > 0)) {
      requestAnimationFrame(applyFaceFrameLoop);
    }
  }
  syncHud();
}

listen("overlay-update", (e) => applyOverlayPayload(e.payload));

setInterval(() => {
  if (currentAnnotations.some((a) => a.expires_at_ms && a.expires_at_ms <= Date.now())) {
    renderAnnotations();
  }
}, 500);

(async () => {
  await ensureClickThrough();
  try {
    const st = await invoke("get_overlay_state");
    applyOverlayPayload(st);
  } catch (_) {}
})();
