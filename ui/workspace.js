/* ============================================================================
   MIKO Detachable Workspace Window Controller (v1.7.0)
   Live-synced with MIKO's Rust core via miko-event + workspace IPC commands.
   ============================================================================ */

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

const wsMain = document.getElementById("ws-main");
const messagesEl = document.getElementById("ws-messages");
const wsTaskPanelEl = document.getElementById("ws-task-panel");
const taskPanel = window.MikoTaskPanel
  ? window.MikoTaskPanel.create({
      container: wsTaskPanelEl,
      variant: "workspace",
      onStop: () => invoke("stop_task"),
      onClear: () => invoke("clear_task_list"),
    })
  : null;
const toolBarEl = document.getElementById("ws-tool-bar");
const toolTextEl = document.getElementById("ws-tool-text");
const inputEl = document.getElementById("ws-input");
const sendBtn = document.getElementById("btn-ws-send");
const stopBtn = document.getElementById("btn-ws-stop");
const micBtn = document.getElementById("btn-ws-mic");
const statusDot = document.getElementById("ws-status-dot");
const modelBadge = document.getElementById("ws-model-badge");
const statePill = document.getElementById("ws-state-pill");

const autoOpenChk = document.getElementById("ws-auto-open");
const pinBtn = document.getElementById("btn-ws-pin");
const canvasToggleBtn = document.getElementById("btn-ws-canvas-toggle");
const themeBtn = document.getElementById("btn-ws-theme");
const clearBtn = document.getElementById("btn-ws-clear");
const dashBtn = document.getElementById("btn-ws-dashboard");

const canvasTitleEl = document.getElementById("ws-canvas-title");
const canvasMetaEl = document.getElementById("ws-canvas-meta");
const canvasEmptyEl = document.getElementById("ws-canvas-empty");
const canvasBodyEl = document.getElementById("ws-canvas-body");
const canvasIframeEl = document.getElementById("ws-canvas-iframe");
const canvasDocEl = document.getElementById("ws-canvas-doc");
const canvasRawEl = document.getElementById("ws-canvas-raw");
const viewPreviewBtn = document.getElementById("btn-view-preview");
const viewRenderedBtn = document.getElementById("btn-view-rendered");
const viewRawBtn = document.getElementById("btn-view-raw");
const openPreviewBrowserBtn = document.getElementById("btn-open-preview-browser");
const saveHtmlBtn = document.getElementById("btn-save-html");
const copyRichBtn = document.getElementById("btn-copy-rich");
const copyMdBtn = document.getElementById("btn-copy-md");
const saveMdBtn = document.getElementById("btn-save-md");
const sendWordBtn = document.getElementById("btn-send-word");
const toastEl = document.getElementById("ws-toast");

let themeMode = "dark";
let ttsEnabled = true;
let isBusy = false;
let isPinned = false;
let canvasVisible = true;
let canvasViewMode = "rendered";
let activeArtifact = null;
let streamingBubble = null;
let toastTimer = null;
let lastPromptSent = "";

function showToast(msg, isError = false) {
  if (!toastEl) return;
  toastEl.textContent = msg;
  toastEl.classList.remove("hidden", "err");
  if (isError) toastEl.classList.add("err");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => toastEl.classList.add("hidden"), 2800);
}

function applyTheme(mode) {
  themeMode = mode === "light" ? "light" : "dark";
  document.body.classList.toggle("theme-light", themeMode === "light");
  if (themeBtn) themeBtn.textContent = themeMode === "light" ? "Light" : "Dark";
}

function syncBusy(busy, label) {
  isBusy = Boolean(busy);
  statusDot?.classList.toggle("busy", isBusy);
  if (statePill && label) statePill.textContent = label;
  if (sendBtn) {
    sendBtn.textContent = isBusy ? "Stop" : "Send";
    sendBtn.classList.toggle("danger", isBusy);
    sendBtn.classList.toggle("primary", !isBusy);
  }
}

function clearStreaming() {
  if (streamingBubble) {
    streamingBubble.remove();
    streamingBubble = null;
  }
}

function renderArtifact(artifact) {
  const hasHtml = Boolean(artifact && artifact.html && artifact.preview_url);
  const hasMd = Boolean(artifact && artifact.markdown && String(artifact.markdown).trim());
  if (!artifact || (!hasHtml && !hasMd)) {
    activeArtifact = null;
    canvasEmptyEl?.classList.remove("hidden");
    canvasIframeEl?.classList.add("hidden");
    if (canvasIframeEl) canvasIframeEl.src = "about:blank";
    canvasBodyEl?.classList.remove("preview-active");
    canvasDocEl?.classList.add("hidden");
    canvasRawEl?.classList.add("hidden");
    viewPreviewBtn?.classList.add("hidden");
    openPreviewBrowserBtn?.classList.add("hidden");
    saveHtmlBtn?.classList.add("hidden");
    viewRenderedBtn?.classList.remove("hidden");
    if (viewRenderedBtn) viewRenderedBtn.textContent = "Rendered";
    if (viewRawBtn) viewRawBtn.textContent = "Raw";
    if (canvasTitleEl) canvasTitleEl.textContent = "Research & Report Canvas";
    if (canvasMetaEl) canvasMetaEl.textContent = "Select any response or ask MIKO to research a topic";
    return;
  }

  activeArtifact = artifact;
  if (!canvasVisible) {
    canvasVisible = true;
    wsMain?.classList.remove("canvas-hidden");
    canvasToggleBtn?.classList.add("active");
  }

  const title = artifact.title || (hasHtml ? "MIKO Live Preview" : "MIKO Report");
  const md = String(artifact.markdown || "");
  const html = String(artifact.html || "");
  const sources = !hasHtml && window.MikoMarkdown ? window.MikoMarkdown.extractSources(md) : [];
  const metaParts = [];
  if (hasHtml) {
    metaParts.push("Interactive HTML");
    if (artifact.file_path) metaParts.push("Saved locally");
  } else {
    const words = md.trim().split(/\s+/).filter(Boolean).length;
    metaParts.push(`${words} words`);
    if (sources.length) metaParts.push(`${sources.length} source${sources.length === 1 ? "" : "s"}`);
  }
  if (Array.isArray(artifact.steps) && artifact.steps.length) {
    metaParts.push(`${artifact.steps.length} tool step${artifact.steps.length === 1 ? "" : "s"}`);
  }

  if (canvasTitleEl) canvasTitleEl.textContent = title;
  if (canvasMetaEl) canvasMetaEl.textContent = metaParts.join(" · ");

  canvasEmptyEl?.classList.add("hidden");
  if (hasHtml) {
    viewPreviewBtn?.classList.remove("hidden");
    openPreviewBrowserBtn?.classList.remove("hidden");
    saveHtmlBtn?.classList.remove("hidden");
    viewRenderedBtn?.classList.toggle("hidden", !hasMd);
    if (viewRenderedBtn) viewRenderedBtn.textContent = "Notes";
    if (viewRawBtn) viewRawBtn.textContent = "HTML";
    if (canvasIframeEl) canvasIframeEl.src = artifact.preview_url;
    if (canvasDocEl && window.MikoMarkdown && hasMd) {
      canvasDocEl.innerHTML = window.MikoMarkdown.render(md);
      window.MikoMarkdown.bindInteractions(canvasDocEl, invoke);
    }
    if (canvasRawEl) {
      canvasRawEl.textContent = html;
    }
    canvasViewMode = "preview";
  } else {
    viewPreviewBtn?.classList.add("hidden");
    openPreviewBrowserBtn?.classList.add("hidden");
    saveHtmlBtn?.classList.add("hidden");
    if (canvasIframeEl) canvasIframeEl.src = "about:blank";
    viewRenderedBtn?.classList.remove("hidden");
    if (viewRenderedBtn) viewRenderedBtn.textContent = "Rendered";
    if (viewRawBtn) viewRawBtn.textContent = "Raw";
    if (canvasDocEl && window.MikoMarkdown) {
      canvasDocEl.innerHTML = window.MikoMarkdown.render(md);
      window.MikoMarkdown.bindInteractions(canvasDocEl, invoke);
    }
    if (canvasRawEl) {
      canvasRawEl.textContent = md;
    }
    if (canvasViewMode === "preview") canvasViewMode = "rendered";
  }
  applyCanvasViewMode();
}

function applyCanvasViewMode() {
  if (!activeArtifact) return;
  const hasHtml = Boolean(activeArtifact.html && activeArtifact.preview_url);
  if (!hasHtml && canvasViewMode === "preview") {
    canvasViewMode = "rendered";
  }
  const isPreview = hasHtml && canvasViewMode === "preview";
  const isRaw = canvasViewMode === "raw";
  const isRendered = !isPreview && !isRaw;

  canvasBodyEl?.classList.toggle("preview-active", isPreview);
  canvasIframeEl?.classList.toggle("hidden", !isPreview);
  canvasDocEl?.classList.toggle("hidden", !isRendered);
  canvasRawEl?.classList.toggle("hidden", !isRaw);

  viewPreviewBtn?.classList.toggle("active", isPreview);
  viewRenderedBtn?.classList.toggle("active", isRendered);
  viewRawBtn?.classList.toggle("active", isRaw);
}

function appendChatMessage(role, text, meta = {}) {
  if (!messagesEl) return;
  if (window.MikoMarkdown) {
    window.MikoMarkdown.bindInteractions(messagesEl, invoke);
  }

  const wrap = document.createElement("div");
  wrap.className = `ws-msg-wrap ${role}`;

  if (role === "assistant" && Array.isArray(meta.steps) && meta.steps.length > 0) {
    const det = document.createElement("details");
    det.className = "ws-steps";
    const sum = document.createElement("summary");
    sum.textContent = `${meta.steps.length} step${meta.steps.length === 1 ? "" : "s"} completed`;
    det.appendChild(sum);
    const ul = document.createElement("ul");
    for (const s of meta.steps) {
      const li = document.createElement("li");
      li.textContent = String(s).replace(/_/g, " ");
      ul.appendChild(li);
    }
    det.appendChild(ul);
    wrap.appendChild(det);
  }

  const msg = document.createElement("div");
  msg.className = `ws-msg ${role}`;
  if (role === "assistant" && window.MikoMarkdown) {
    msg.innerHTML = window.MikoMarkdown.render(text);
  } else {
    msg.textContent = text;
  }
  wrap.appendChild(msg);

  if (role === "assistant") {
    const actions = document.createElement("div");
    actions.className = "ws-msg-actions";

    const openBtn = document.createElement("button");
    openBtn.type = "button";
    const isRich = Boolean(meta.rich) || (window.MikoMarkdown && window.MikoMarkdown.isRichReport(text));
    openBtn.className = isRich ? "ws-mini-btn accent" : "ws-mini-btn";
    openBtn.textContent = "Open in Canvas";
    openBtn.addEventListener("click", () => {
      renderArtifact({
        title: (meta.prompt || lastPromptSent || "MIKO Report").slice(0, 72),
        prompt: meta.prompt || lastPromptSent || "",
        markdown: text,
        steps: Array.isArray(meta.steps) ? meta.steps : [],
      });
    });

    const copyBtn = document.createElement("button");
    copyBtn.type = "button";
    copyBtn.className = "ws-mini-btn";
    copyBtn.textContent = "Copy";
    copyBtn.addEventListener("click", async () => {
      try {
        await navigator.clipboard.writeText(text);
        showToast("Copied Markdown to clipboard");
      } catch (err) {
        showToast(`Copy failed: ${err}`, true);
      }
    });

    actions.appendChild(openBtn);
    actions.appendChild(copyBtn);
    wrap.appendChild(actions);
  }

  messagesEl.appendChild(wrap);
  messagesEl.scrollTop = messagesEl.scrollHeight;
}

async function sendFromWorkspace(rawText) {
  const text = String(rawText ?? inputEl?.value ?? "").trim();
  if (!text) return;
  if (inputEl && rawText == null) inputEl.value = "";
  lastPromptSent = text;
  appendChatMessage("user", text);
  try {
    await invoke("send_prompt", { text, speak: ttsEnabled, source: "workspace" });
  } catch (err) {
    appendChatMessage("error", String(err));
  }
}

async function hydrateWorkspace() {
  try {
    const st = await invoke("get_workspace_state");
    applyTheme(st.theme_mode || "dark");
    ttsEnabled = Boolean(st.tts_enabled ?? true);
    if (autoOpenChk) autoOpenChk.checked = st.auto_open_workspace !== false;
    const shortModel = String(st.model || "").split("/").pop() || st.model || "ready";
    if (modelBadge) {
      modelBadge.textContent = shortModel;
      modelBadge.title = `${st.provider || ""}:${st.model || ""}`;
    }

    if (messagesEl) {
      messagesEl.innerHTML = "";
      const hist = Array.isArray(st.history) ? st.history : [];
      if (hist.length === 0) {
        appendChatMessage("assistant", "Welcome to **MIKO Workspace**. Ask a research question, request a comparison table, or pop out any response from the floating drawer.");
      } else {
        for (const row of hist) {
          if (row.role === "user" || row.role === "assistant") {
            appendChatMessage(row.role, row.content || "");
          }
        }
      }
    }

    if (st.artifact && (st.artifact.html || st.artifact.markdown)) {
      renderArtifact(st.artifact);
    }
    if (st.task_list && taskPanel) {
      taskPanel.update(st.task_list);
    }
  } catch (err) {
    console.error("Workspace hydrate error:", err);
  }
}

// Live event bridge from MIKO core
listen("miko-event", (e) => {
  const { event, data } = e.payload || {};
  if (event === "state") {
    const s = data?.state || "idle";
    const busy = s === "thinking" || s === "acting" || s === "speaking";
    const labelMap = {
      idle: "Ready",
      listening: "Listening",
      thinking: "Thinking...",
      acting: "Running tools...",
      speaking: "Speaking...",
    };
    syncBusy(busy, labelMap[s] || s);
    if (s === "idle") {
      toolBarEl?.classList.add("hidden");
      clearStreaming();
    }
  } else if (event === "conversation_mode") {
    micBtn?.classList.toggle("active", Boolean(data?.active));
  } else if (event === "user_transcript" && data?.text) {
    lastPromptSent = data.text;
    appendChatMessage("user", data.text);
  } else if (event === "user_prompt_synced" && data?.text && data?.source !== "workspace") {
    lastPromptSent = data.text;
    appendChatMessage("user", data.text);
  } else if (event === "tool_call" && data?.name) {
    clearStreaming();
    if (toolTextEl) toolTextEl.textContent = `Running ${String(data.name).replace(/_/g, " ")}...`;
    toolBarEl?.classList.remove("hidden");
  } else if (event === "reply_chunk" && data?.text) {
    toolBarEl?.classList.add("hidden");
    if (!streamingBubble) {
      streamingBubble = document.createElement("div");
      streamingBubble.className = "ws-msg assistant streaming";
      messagesEl?.appendChild(streamingBubble);
    }
    streamingBubble.textContent = data.text;
    if (messagesEl) messagesEl.scrollTop = messagesEl.scrollHeight;
  } else if (event === "reply" && data?.text) {
    toolBarEl?.classList.add("hidden");
    clearStreaming();
    appendChatMessage("assistant", data.text, {
      prompt: data.prompt || lastPromptSent,
      steps: Array.isArray(data.steps) ? data.steps : [],
      rich: Boolean(data.rich),
    });
  } else if (event === "workspace_artifact" && data && (data.html || data.markdown)) {
    renderArtifact(data);
  } else if (event === "task_list_updated") {
    taskPanel?.update(data);
  } else if (event === "task_stopped") {
    syncBusy(false, "Stopped");
    toolBarEl?.classList.add("hidden");
    clearStreaming();
  } else if (event === "error" && data?.message) {
    toolBarEl?.classList.add("hidden");
    clearStreaming();
    appendChatMessage("error", data.message);
  } else if (event === "theme_changed") {
    applyTheme(data);
  } else if (event === "config_updated" && data) {
    applyTheme(data.ui?.theme_mode || "dark");
    ttsEnabled = Boolean(data.voice?.tts_enabled ?? true);
    if (autoOpenChk) autoOpenChk.checked = data.ui?.auto_open_workspace !== false;
    const shortModel = String(data.llm?.model || "").split("/").pop() || data.llm?.model || "";
    if (modelBadge && shortModel) modelBadge.textContent = shortModel;
  }
});

// Controls
sendBtn?.addEventListener("click", () => {
  if (isBusy) {
    invoke("stop_task");
  } else {
    sendFromWorkspace();
  }
});

stopBtn?.addEventListener("click", () => invoke("stop_task"));
micBtn?.addEventListener("click", () => invoke("toggle_conversation"));

inputEl?.addEventListener("keydown", (e) => {
  if (e.key === "Enter" && !e.shiftKey) {
    e.preventDefault();
    sendFromWorkspace();
  }
});

pinBtn?.addEventListener("click", async () => {
  isPinned = !isPinned;
  pinBtn.classList.toggle("active", isPinned);
  pinBtn.textContent = isPinned ? "Pinned" : "Pin";
  await invoke("set_workspace_always_on_top", { pinned: isPinned });
});

canvasToggleBtn?.addEventListener("click", () => {
  canvasVisible = !canvasVisible;
  wsMain?.classList.toggle("canvas-hidden", !canvasVisible);
  canvasToggleBtn.classList.toggle("active", canvasVisible);
});

themeBtn?.addEventListener("click", async () => {
  const next = themeMode === "dark" ? "light" : "dark";
  applyTheme(next);
  await invoke("set_theme", { mode: next });
  try {
    const cfg = await invoke("get_config");
    if (cfg?.ui) {
      cfg.ui.theme_mode = next;
      await invoke("update_config", { payload: cfg });
    }
  } catch (_) {}
});

autoOpenChk?.addEventListener("change", async () => {
  try {
    const cfg = await invoke("get_config");
    if (cfg?.ui) {
      cfg.ui.auto_open_workspace = Boolean(autoOpenChk.checked);
      await invoke("update_config", { payload: cfg });
      showToast(autoOpenChk.checked ? "Auto-open enabled for rich reports" : "Auto-open disabled");
    }
  } catch (err) {
    showToast(`Could not save setting: ${err}`, true);
  }
});

clearBtn?.addEventListener("click", async () => {
  if (messagesEl) messagesEl.innerHTML = "";
  renderArtifact(null);
  taskPanel?.clear();
  await invoke("clear_history");
  showToast("Conversation cleared");
});

dashBtn?.addEventListener("click", () => invoke("open_dashboard"));

viewPreviewBtn?.addEventListener("click", () => {
  canvasViewMode = "preview";
  applyCanvasViewMode();
});

viewRenderedBtn?.addEventListener("click", () => {
  canvasViewMode = "rendered";
  applyCanvasViewMode();
});

viewRawBtn?.addEventListener("click", () => {
  canvasViewMode = "raw";
  applyCanvasViewMode();
});

openPreviewBrowserBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.preview_url) return;
  try {
    await invoke("open_preview_in_browser", {
      url: activeArtifact.preview_url,
      useMikoBrowser: true,
    });
  } catch (err) {
    showToast(`Could not open fullscreen preview: ${err}`, true);
  }
});

saveHtmlBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.html) {
    showToast("No HTML preview open in Canvas yet", true);
    return;
  }
  try {
    const savedPath = await invoke("export_workspace_html", {
      title: activeArtifact.title || "MIKO Live Preview",
      html: activeArtifact.html,
    });
    showToast(`Saved HTML to ${savedPath}`);
  } catch (err) {
    showToast(`Save HTML failed: ${err}`, true);
  }
});

copyMdBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.markdown) {
    showToast("No report open in Canvas yet", true);
    return;
  }
  try {
    await navigator.clipboard.writeText(activeArtifact.markdown);
    showToast("Copied raw Markdown");
  } catch (err) {
    showToast(`Copy failed: ${err}`, true);
  }
});

copyRichBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.markdown || !canvasDocEl) {
    showToast("No report open in Canvas yet", true);
    return;
  }
  try {
    if (window.ClipboardItem && navigator.clipboard.write) {
      const htmlBlob = new Blob([canvasDocEl.innerHTML], { type: "text/html" });
      const textBlob = new Blob([canvasDocEl.innerText || activeArtifact.markdown], { type: "text/plain" });
      await navigator.clipboard.write([new ClipboardItem({ "text/html": htmlBlob, "text/plain": textBlob })]);
    } else {
      await navigator.clipboard.writeText(canvasDocEl.innerText || activeArtifact.markdown);
    }
    showToast("Copied formatted report (ready to paste into Docs/Word/Email)");
  } catch (err) {
    try {
      await navigator.clipboard.writeText(activeArtifact.markdown);
      showToast("Copied plain text");
    } catch (e2) {
      showToast(`Copy failed: ${e2}`, true);
    }
  }
});

saveMdBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.markdown) {
    showToast("No report open in Canvas yet", true);
    return;
  }
  try {
    const savedPath = await invoke("export_workspace_report", {
      title: activeArtifact.title || "MIKO Report",
      markdown: activeArtifact.markdown,
    });
    showToast(`Saved to ${savedPath}`);
  } catch (err) {
    showToast(`Save failed: ${err}`, true);
  }
});

sendWordBtn?.addEventListener("click", async () => {
  if (!activeArtifact?.markdown) {
    showToast("No report open in Canvas yet", true);
    return;
  }
  sendWordBtn.disabled = true;
  sendWordBtn.textContent = "Opening Word...";
  try {
    const msg = await invoke("send_report_to_word", {
      title: activeArtifact.title || "MIKO Report",
      content: activeArtifact.markdown,
    });
    showToast(msg || "Sent report to Microsoft Word");
  } catch (err) {
    showToast(`Word export failed: ${err}`, true);
  } finally {
    sendWordBtn.disabled = false;
    sendWordBtn.textContent = "Word";
  }
});

document.querySelectorAll(".ws-starter").forEach((btn) => {
  btn.addEventListener("click", () => {
    const prompt = btn.dataset.prompt || "";
    if (prompt) sendFromWorkspace(prompt);
  });
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape" && isBusy) {
    invoke("stop_task");
  }
});

window.addEventListener("focus", async () => {
  try {
    const st = await invoke("get_workspace_state");
    if (st.theme_mode) applyTheme(st.theme_mode);
    if (autoOpenChk) autoOpenChk.checked = st.auto_open_workspace !== false;
    if (
      st.artifact &&
      (st.artifact.html || st.artifact.markdown) &&
      (st.artifact.markdown !== activeArtifact?.markdown ||
        st.artifact.preview_url !== activeArtifact?.preview_url)
    ) {
      renderArtifact(st.artifact);
    }
    if (st.task_list && taskPanel) {
      taskPanel.update(st.task_list);
    }
  } catch (_) {}
});

hydrateWorkspace();
