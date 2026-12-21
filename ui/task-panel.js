/* ============================================================================
   MIKO Live Task Command Center Panel (Shared by Workspace & Bento Drawer)
   Renders explicit multi-task checklists or auto-tracked tool steps with
   pulsing/flickering live elapsed timers, checkmarks, Stop, and Dismiss.
   ============================================================================ */

(function () {
  function esc(s) {
    return String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function fmtMs(ms) {
    const totalSec = Math.max(0, Math.floor((Number(ms) || 0) / 1000));
    const mins = String(Math.floor(totalSec / 60)).padStart(2, "0");
    const secs = String(totalSec % 60).padStart(2, "0");
    return `${mins}:${secs}`;
  }

  function checkIconSvg() {
    return `<svg class="tp-ico-check" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="10" cy="10" r="8" stroke-opacity="0.35"/><path d="M6.4 10.2l2.4 2.4 4.8-5.1"/></svg>`;
  }

  function crossIconSvg() {
    return `<svg class="tp-ico-fail" viewBox="0 0 20 20" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><circle cx="10" cy="10" r="8" stroke-opacity="0.35"/><path d="M7.2 7.2l5.6 5.6M12.8 7.2l-5.6 5.6"/></svg>`;
  }

  function create(opts) {
    const container = opts?.container;
    const variant = opts?.variant || "workspace";
    const onStop = typeof opts?.onStop === "function" ? opts.onStop : () => {};
    const onClear = typeof opts?.onClear === "function" ? opts.onClear : () => {};

    let snapshot = null;
    let lastRunId = -1;
    let collapsed = false;
    let dismissedRunId = -1;
    let tickTimer = null;

    function stopTicker() {
      if (tickTimer !== null) {
        clearInterval(tickTimer);
        tickTimer = null;
      }
    }

    function computeElapsedMs(task, now) {
      if (task.status === "running" && task.started_at_ms) {
        return Math.max(0, now - Number(task.started_at_ms));
      }
      if (typeof task.duration_ms === "number") {
        return Math.max(0, task.duration_ms);
      }
      if (task.started_at_ms && task.finished_at_ms) {
        return Math.max(0, Number(task.finished_at_ms) - Number(task.started_at_ms));
      }
      return 0;
    }

    function computeTotalMs(snap, now) {
      if (!snap || !snap.started_at_ms) return 0;
      const anyRunning = (snap.tasks || []).some((t) => t.status === "running");
      if (!anyRunning && snap.finished_at_ms) {
        return Math.max(0, Number(snap.finished_at_ms) - Number(snap.started_at_ms));
      }
      return Math.max(0, now - Number(snap.started_at_ms));
    }

    function shouldShow(snap) {
      if (!snap || !Array.isArray(snap.tasks) || snap.tasks.length === 0) return false;
      if (snap.run_id && snap.run_id === dismissedRunId) return false;
      const anyRunning = snap.tasks.some((t) => t.status === "running");
      if (snap.mode === "planned" || anyRunning || snap.tasks.length >= 2) return true;
      // Single quick auto-tracked action: hide once finished under 1.5s to avoid drawer clutter.
      const only = snap.tasks[0];
      const dur = typeof only.duration_ms === "number" ? only.duration_ms : 0;
      return dur >= 1500;
    }

    function updateLiveTimers() {
      if (!container || !snapshot) return;
      const now = Date.now();
      const totalEl = container.querySelector(".tp-total-time");
      if (totalEl) totalEl.textContent = fmtMs(computeTotalMs(snapshot, now));
      container.querySelectorAll("[data-task-timer-id]").forEach((el) => {
        const id = el.getAttribute("data-task-timer-id");
        const task = (snapshot.tasks || []).find((t) => t.id === id);
        if (task) el.textContent = fmtMs(computeElapsedMs(task, now));
      });
    }

    function render() {
      if (!container) return;
      if (!shouldShow(snapshot)) {
        stopTicker();
        container.classList.add("hidden");
        container.innerHTML = "";
        return;
      }

      const now = Date.now();
      const tasks = snapshot.tasks || [];
      const total = tasks.length;
      const done = tasks.filter((t) => t.status === "done").length;
      const running = tasks.filter((t) => t.status === "running").length;
      const anyRunning = running > 0;
      const pct = total > 0 ? Math.round((done / total) * 100) : 0;
      const totalMs = computeTotalMs(snapshot, now);

      container.classList.remove("hidden");
      container.classList.toggle("tp-running", anyRunning);
      container.classList.toggle("tp-collapsed", collapsed);
      container.classList.toggle("compact", variant === "drawer");

      const rowsHtml = collapsed
        ? ""
        : `<div class="tp-list">${tasks
            .map((t) => {
              const ms = computeElapsedMs(t, now);
              const detailHtml =
                t.status === "running" && t.detail
                  ? `<div class="tp-detail">${esc(t.detail)}</div>`
                  : "";
              if (t.status === "done") {
                return `<div class="tp-row done">
                  <div class="tp-row-left">${checkIconSvg()}<span class="tp-title">${esc(t.title)}</span></div>
                  <span class="tp-time done">${fmtMs(ms)}</span>
                </div>`;
              }
              if (t.status === "running") {
                return `<div class="tp-row running">
                  <div class="tp-row-left">
                    <span class="tp-ring"><span class="tp-dot pulse"></span></span>
                    <div class="tp-text-col"><span class="tp-title">${esc(t.title)}</span>${detailHtml}</div>
                  </div>
                  <span class="tp-timer-pill">
                    <span class="tp-flicker">●</span>
                    <span data-task-timer-id="${esc(t.id)}">${fmtMs(ms)}</span>
                  </span>
                </div>`;
              }
              if (t.status === "failed" || t.status === "stopped") {
                const label = t.status === "failed" ? "Failed" : "Stopped";
                return `<div class="tp-row ${t.status}">
                  <div class="tp-row-left">${crossIconSvg()}<span class="tp-title">${esc(t.title)}</span></div>
                  <span class="tp-time fail">${label}${ms > 0 ? ` · ${fmtMs(ms)}` : ""}</span>
                </div>`;
              }
              return `<div class="tp-row queued">
                <div class="tp-row-left"><span class="tp-hollow"></span><span class="tp-title">${esc(t.title)}</span></div>
                <span class="tp-time queued">Queued</span>
              </div>`;
            })
            .join("")}</div>`;

      const statusLabel = anyRunning
        ? `Tasks · ${done}/${total} done`
        : done === total && total > 0
        ? `All ${total} tasks done`
        : `Tasks · ${done}/${total} done`;

      const actionBtn = anyRunning
        ? `<button type="button" class="tp-action stop" title="Stop running tasks (Esc)">Stop</button>`
        : `<button type="button" class="tp-action dismiss" title="Dismiss task list">×</button>`;

      container.innerHTML = `
        <div class="tp-head" role="button" tabindex="0" aria-expanded="${String(!collapsed)}">
          <div class="tp-head-left">
            <span class="tp-chev">${collapsed ? "▸" : "▾"}</span>
            ${anyRunning ? `<span class="tp-dot pulse"></span>` : done === total ? checkIconSvg() : ""}
            <span class="tp-head-title">${esc(statusLabel)}</span>
          </div>
          <div class="tp-head-right">
            <span class="tp-total-wrap${anyRunning ? " live" : ""}">
              ${anyRunning ? `<span class="tp-flicker">●</span>` : ""}
              <span class="tp-total-time">${fmtMs(totalMs)}</span>
            </span>
            ${actionBtn}
          </div>
        </div>
        <div class="tp-bar"><div class="tp-bar-fill${anyRunning ? " live" : ""}" style="width:${pct}%"></div></div>
        ${rowsHtml}
      `;

      const headEl = container.querySelector(".tp-head");
      const toggleCollapse = () => {
        collapsed = !collapsed;
        render();
      };
      headEl?.addEventListener("click", (e) => {
        if (e.target?.closest(".tp-action")) return;
        toggleCollapse();
      });
      headEl?.addEventListener("keydown", (e) => {
        if (e.key === "Enter" || e.key === " ") {
          e.preventDefault();
          toggleCollapse();
        }
      });

      container.querySelector(".tp-action.stop")?.addEventListener("click", (e) => {
        e.stopPropagation();
        onStop();
      });
      container.querySelector(".tp-action.dismiss")?.addEventListener("click", (e) => {
        e.stopPropagation();
        if (snapshot?.run_id) dismissedRunId = snapshot.run_id;
        onClear();
        snapshot = null;
        render();
      });

      if (anyRunning) {
        if (tickTimer === null) {
          tickTimer = setInterval(updateLiveTimers, 1000);
        }
      } else {
        stopTicker();
      }
    }

    return {
      update(nextSnap) {
        if (!nextSnap || !Array.isArray(nextSnap.tasks) || nextSnap.tasks.length === 0) {
          snapshot = null;
          render();
          return;
        }
        if (nextSnap.run_id && nextSnap.run_id !== lastRunId) {
          lastRunId = nextSnap.run_id;
          collapsed = false;
          dismissedRunId = -1;
        }
        snapshot = nextSnap;
        render();
      },
      clear() {
        snapshot = null;
        dismissedRunId = -1;
        render();
      },
    };
  }

  window.MikoTaskPanel = { create };
})();
