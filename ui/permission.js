const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const cardEl = document.getElementById("perm-card");
const badgeEl = document.getElementById("perm-risk-badge");
const titleEl = document.getElementById("perm-title");
const msgEl = document.getElementById("perm-message");
const detailsEl = document.getElementById("perm-details");
const okBtn = document.getElementById("btn-ok");
const alwaysAllowBtn = document.getElementById("btn-always-allow");
const cancelBtn = document.getElementById("btn-cancel");

let activeRequestId = null;
let responded = false;

const RISK_LABELS = {
  safe: "Safe · Read-Only",
  moderate: "App Control",
  critical: "Critical · System Change",
};

function applyTheme(mode) {
  document.body.classList.toggle("theme-light", mode === "light");
}

function renderRequest(payload) {
  if (!payload) return;
  activeRequestId = payload.request_id;
  responded = false;
  applyTheme(payload.theme_mode || "dark");

  const risk = ["safe", "moderate", "critical"].includes(payload.risk)
    ? payload.risk
    : "moderate";
  cardEl.className = `perm-card risk-${risk}`;
  badgeEl.textContent = RISK_LABELS[risk];
  titleEl.textContent = payload.title || "Confirm Action";
  msgEl.textContent = payload.message || "MIKO is asking for permission to continue.";
  detailsEl.textContent = payload.details || "";
  okBtn.focus();
}

async function sendDecision(approved, alwaysAllow = false) {
  if (responded || activeRequestId === null) return;
  responded = true;
  const reqId = activeRequestId;
  activeRequestId = null;
  await invoke("respond_permission", {
    requestId: reqId,
    approved: Boolean(approved),
    alwaysAllow: Boolean(alwaysAllow),
  });
}

okBtn.addEventListener("click", () => sendDecision(true, false));
alwaysAllowBtn?.addEventListener("click", () => sendDecision(true, true));
cancelBtn.addEventListener("click", () => sendDecision(false, false));

window.addEventListener("keydown", (e) => {
  if (e.key === "Enter") {
    e.preventDefault();
    sendDecision(true);
  } else if (e.key === "Escape") {
    e.preventDefault();
    sendDecision(false);
  }
});

listen("permission-request", (e) => renderRequest(e.payload));
listen("miko-event", (e) => {
  if (e.payload?.event === "theme_changed") applyTheme(e.payload.data);
});

(async () => {
  const pending = await invoke("get_pending_permission");
  if (pending) renderRequest(pending);
})();

window.addEventListener("focus", async () => {
  if (activeRequestId === null) {
    try {
      const pending = await invoke("get_pending_permission");
      if (pending) renderRequest(pending);
    } catch (_) {}
  }
});
