/* ============================================================================
   MIKO Shared Safe Markdown Renderer (v1.7.0)
   Zero-dependency, strict HTML-escaped renderer shared by the compact Bento
   Drawer and the detachable MIKO Workspace window.
   ============================================================================ */

(function (global) {
  "use strict";

  function escapeHtml(str) {
    return String(str == null ? "" : str)
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;")
      .replace(/'/g, "&#39;");
  }

  function sanitizeUrl(raw) {
    if (!raw) return null;
    const trimmed = String(raw).trim();
    if (/^https?:\/\/[^\s<>"]+$/i.test(trimmed)) {
      return trimmed;
    }
    return null;
  }

  function hostFromUrl(url) {
    try {
      return new URL(url).hostname.replace(/^www\./i, "");
    } catch {
      return url.replace(/^https?:\/\//i, "").split("/")[0] || url;
    }
  }

  function extractSources(md) {
    const text = String(md || "");
    // Strip fenced code blocks so code examples don't pollute sources
    const cleaned = text.replace(/```[\s\S]*?```/g, "");
    const seen = new Set();
    const out = [];

    // 1. Markdown links [Label](https://...)
    const mdLinkRe = /\[([^\]]{1,120})\]\((https?:\/\/[^\s)]+)\)/gi;
    let m;
    while ((m = mdLinkRe.exec(cleaned)) !== null) {
      const url = sanitizeUrl(m[2].replace(/[.,;:!?]+$/, ""));
      if (!url || seen.has(url)) continue;
      seen.add(url);
      const label = m[1].trim() || hostFromUrl(url);
      out.push({ label, url, host: hostFromUrl(url) });
    }

    // 2. Bare URLs
    const bareRe = /(^|[\s(>])(https?:\/\/[^\s<>")\]]+)/gi;
    while ((m = bareRe.exec(cleaned)) !== null) {
      const url = sanitizeUrl(m[2].replace(/[.,;:!?]+$/, ""));
      if (!url || seen.has(url)) continue;
      seen.add(url);
      const host = hostFromUrl(url);
      out.push({ label: host, url, host });
    }

    return out;
  }

  function isRichReport(md) {
    const text = String(md || "").trim();
    if (!text) return false;
    if (text.length >= 650) return true;
    if (/^\|.+\|\s*\n\|[\s:|-]+\|/m.test(text)) return true;
    if (/```[\s\S]{40,}?```/.test(text)) return true;
    const headings = (text.match(/^#{1,3}\s+\S/gm) || []).length;
    if (headings >= 2 && text.length >= 260) return true;
    return false;
  }

  function renderInline(rawText) {
    // 1. Protect inline code spans first
    const codeSpans = [];
    let s = String(rawText || "").replace(/`([^`\n]+)`/g, (_, code) => {
      const idx = codeSpans.length;
      codeSpans.push(`<code>${escapeHtml(code)}</code>`);
      return `\u0000CODE${idx}\u0000`;
    });

    // 2. Protect markdown links [label](url)
    const links = [];
    s = s.replace(/\[([^\]]+)\]\((https?:\/\/[^\s)]+)\)/gi, (_, label, rawUrl) => {
      const url = sanitizeUrl(rawUrl);
      if (!url) return escapeHtml(label);
      const idx = links.length;
      links.push(
        `<a class="md-link" href="#" data-ext-url="${escapeHtml(url)}" title="${escapeHtml(url)}">${escapeHtml(label)}</a>`
      );
      return `\u0000LINK${idx}\u0000`;
    });

    // 3. Escape all remaining raw HTML
    s = escapeHtml(s);

    // 4. Bare URLs
    s = s.replace(/(^|[\s(])(https?:\/\/[^\s<")]+)/gi, (full, prefix, rawUrl) => {
      const cleanUrl = rawUrl.replace(/[.,;:!?]+$/, "");
      const trailing = rawUrl.slice(cleanUrl.length);
      const url = sanitizeUrl(cleanUrl);
      if (!url) return full;
      const host = hostFromUrl(url);
      return `${prefix}<a class="md-link" href="#" data-ext-url="${escapeHtml(url)}" title="${escapeHtml(url)}">${escapeHtml(host)}</a>${trailing}`;
    });

    // 5. Bold, italic, strikethrough
    s = s.replace(/\*\*([^*\n]+?)\*\*/g, "<strong>$1</strong>");
    s = s.replace(/__([^_\n]+?)__/g, "<strong>$1</strong>");
    s = s.replace(/(^|[^\w*])\*([^*\n]+?)\*(?!\w)/g, "$1<em>$2</em>");
    s = s.replace(/~~([^~\n]+?)~~/g, "<del>$1</del>");

    // 6. Restore links & inline code
    s = s.replace(/\u0000LINK(\d+)\u0000/g, (_, i) => links[Number(i)] || "");
    s = s.replace(/\u0000CODE(\d+)\u0000/g, (_, i) => codeSpans[Number(i)] || "");

    return s;
  }

  function isTableSeparator(line) {
    const t = line.trim();
    if (!t.includes("|") && !t.includes("-")) return false;
    return /^\|?\s*:?-{2,}:?\s*(\|\s*:?-{2,}:?\s*)+\|?$/.test(t);
  }

  function parseTableRow(line) {
    let t = line.trim();
    if (t.startsWith("|")) t = t.slice(1);
    if (t.endsWith("|")) t = t.slice(0, -1);
    return t.split("|").map((c) => c.trim());
  }

  function parseAlignments(sepLine) {
    return parseTableRow(sepLine).map((cell) => {
      const left = cell.startsWith(":");
      const right = cell.endsWith(":");
      if (left && right) return "center";
      if (right) return "right";
      return "left";
    });
  }

  function render(md, options) {
    const opts = options || {};
    const showSources = opts.showSources !== false;
    const text = String(md == null ? "" : md).replace(/\r\n/g, "\n");
    if (!text.trim()) return "";

    const lines = text.split("\n");
    const html = [];
    let i = 0;

    while (i < lines.length) {
      const line = lines[i];
      const trimmed = line.trim();

      // Blank line
      if (!trimmed) {
        i++;
        continue;
      }

      // Fenced code block ```lang
      const fenceMatch = trimmed.match(/^```([\w.+-]*)\s*$/);
      if (fenceMatch) {
        const lang = fenceMatch[1] || "code";
        const codeLines = [];
        i++;
        while (i < lines.length && !lines[i].trim().startsWith("```")) {
          codeLines.push(lines[i]);
          i++;
        }
        if (i < lines.length) i++; // consume closing ```
        const rawCode = codeLines.join("\n");
        html.push(
          `<div class="md-code-block">` +
            `<div class="md-code-head">` +
              `<span class="md-code-lang">${escapeHtml(lang)}</span>` +
              `<button type="button" class="md-code-copy" data-code-copy="1">Copy</button>` +
            `</div>` +
            `<pre><code>${escapeHtml(rawCode)}</code></pre>` +
          `</div>`
        );
        continue;
      }

      // Headings (# .. ####)
      const hMatch = trimmed.match(/^(#{1,4})\s+(.+?)\s*#*$/);
      if (hMatch) {
        const level = hMatch[1].length;
        html.push(`<h${level} class="md-h${level}">${renderInline(hMatch[2])}</h${level}>`);
        i++;
        continue;
      }

      // Horizontal rule
      if (/^([-*_])\1{2,}\s*$/.test(trimmed)) {
        html.push(`<hr class="md-hr" />`);
        i++;
        continue;
      }

      // Pipe table (header row + separator row)
      if (
        line.includes("|") &&
        i + 1 < lines.length &&
        isTableSeparator(lines[i + 1])
      ) {
        const headers = parseTableRow(line);
        const aligns = parseAlignments(lines[i + 1]);
        i += 2;
        const rows = [];
        while (i < lines.length && lines[i].trim() && lines[i].includes("|")) {
          rows.push(parseTableRow(lines[i]));
          i++;
        }
        const thHtml = headers
          .map((h, idx) => {
            const align = aligns[idx] || "left";
            return `<th style="text-align:${align}">${renderInline(h)}</th>`;
          })
          .join("");
        const bodyHtml = rows
          .map((row) => {
            const tds = headers
              .map((_, idx) => {
                const align = aligns[idx] || "left";
                return `<td style="text-align:${align}">${renderInline(row[idx] || "")}</td>`;
              })
              .join("");
            return `<tr>${tds}</tr>`;
          })
          .join("");
        html.push(
          `<div class="md-table-wrap"><table class="md-table"><thead><tr>${thHtml}</tr></thead><tbody>${bodyHtml}</tbody></table></div>`
        );
        continue;
      }

      // Blockquote
      if (/^>\s?/.test(trimmed)) {
        const qLines = [];
        while (i < lines.length && /^>\s?/.test(lines[i].trim())) {
          qLines.push(lines[i].trim().replace(/^>\s?/, ""));
          i++;
        }
        html.push(
          `<blockquote class="md-quote">${qLines.map(renderInline).join("<br>")}</blockquote>`
        );
        continue;
      }

      // Unordered list
      if (/^[-*•]\s+/.test(trimmed)) {
        const items = [];
        while (i < lines.length && /^\s*[-*•]\s+/.test(lines[i])) {
          const itemText = lines[i].replace(/^\s*[-*•]\s+/, "");
          items.push(`<li>${renderInline(itemText)}</li>`);
          i++;
        }
        html.push(`<ul class="md-list md-ul">${items.join("")}</ul>`);
        continue;
      }

      // Ordered list
      if (/^\d+[.)]\s+/.test(trimmed)) {
        const items = [];
        while (i < lines.length && /^\s*\d+[.)]\s+/.test(lines[i])) {
          const itemText = lines[i].replace(/^\s*\d+[.)]\s+/, "");
          items.push(`<li>${renderInline(itemText)}</li>`);
          i++;
        }
        html.push(`<ol class="md-list md-ol">${items.join("")}</ol>`);
        continue;
      }

      // Paragraph (accumulate consecutive non-block lines)
      const pLines = [];
      while (i < lines.length) {
        const cur = lines[i];
        const ct = cur.trim();
        if (
          !ct ||
          ct.startsWith("```") ||
          /^#{1,4}\s+/.test(ct) ||
          /^([-*_])\1{2,}\s*$/.test(ct) ||
          /^>\s?/.test(ct) ||
          /^[-*•]\s+/.test(ct) ||
          /^\d+[.)]\s+/.test(ct) ||
          (cur.includes("|") && i + 1 < lines.length && isTableSeparator(lines[i + 1]))
        ) {
          break;
        }
        pLines.push(cur);
        i++;
      }
      if (pLines.length) {
        html.push(`<p class="md-p">${pLines.map(renderInline).join("<br>")}</p>`);
      } else {
        // Defensive advance
        html.push(`<p class="md-p">${renderInline(line)}</p>`);
        i++;
      }
    }

    if (showSources) {
      const sources = extractSources(text);
      if (sources.length > 0) {
        const chips = sources
          .slice(0, 8)
          .map(
            (s) =>
              `<button type="button" class="md-source-chip" data-ext-url="${escapeHtml(s.url)}" title="${escapeHtml(s.url)}">` +
                `<span class="md-source-dot"></span>` +
                `<span class="md-source-label">${escapeHtml(s.host)}</span>` +
              `</button>`
          )
          .join("");
        html.push(`<div class="md-sources-bar">${chips}</div>`);
      }
    }

    return `<div class="md-body">${html.join("")}</div>`;
  }

  function bindInteractions(containerEl, invokeFn) {
    if (!containerEl || containerEl.dataset.mdBound === "1") return;
    containerEl.dataset.mdBound = "1";

    containerEl.addEventListener("click", async (e) => {
      const linkEl = e.target.closest("[data-ext-url]");
      if (linkEl) {
        e.preventDefault();
        e.stopPropagation();
        const url = linkEl.getAttribute("data-ext-url");
        if (url && typeof invokeFn === "function") {
          try {
            await invokeFn("open_external_url", { url });
          } catch (err) {
            console.warn("open_external_url failed:", err);
          }
        }
        return;
      }

      const copyBtn = e.target.closest("[data-code-copy]");
      if (copyBtn) {
        e.preventDefault();
        e.stopPropagation();
        const block = copyBtn.closest(".md-code-block");
        const codeEl = block ? block.querySelector("pre code") : null;
        const text = codeEl ? codeEl.textContent || "" : "";
        try {
          await navigator.clipboard.writeText(text);
          const orig = copyBtn.textContent;
          copyBtn.textContent = "Copied";
          copyBtn.classList.add("copied");
          setTimeout(() => {
            copyBtn.textContent = orig || "Copy";
            copyBtn.classList.remove("copied");
          }, 1600);
        } catch (err) {
          console.warn("Code copy failed:", err);
        }
      }
    });
  }

  global.MikoMarkdown = {
    escapeHtml,
    extractSources,
    isRichReport,
    render,
    bindInteractions,
  };
})(window);
