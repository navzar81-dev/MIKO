---
name: visual-studio
description: Create studio-grade interactive HTML charts, rounded gradient bar graphs, KPI dashboards, infographics, and multi-slide visual presentations for MIKO Workspace Live Preview.
---

# MIKO Visual Studio

Design sleek, publication-grade interactive HTML5 visuals for MIKO Workspace Live Preview.

## Strict Visual Standards
1. **Nordic Slate & Sage Dark Glass Palette**
   - Page background: `radial-gradient(circle at 18% 20%, #102a2e 0%, #0b0f17 60%, #090d14 100%)`
   - Cards: `background: rgba(21, 27, 36, 0.88); border: 1px solid rgba(148, 163, 184, 0.16); border-radius: 14px;`
   - Typography: `"Segoe UI", system-ui, -apple-system, sans-serif`, text `#eef4f8`, muted `#94a3b8`, emerald accent `#34d399`, glacier blue `#38bdf8`, amber `#fbbf24`.
2. **KPI Summary Strip First**
   - Place a responsive 2–4 card KPI row above the main chart/visual (short uppercase label, bold `#34d399` or `#38bdf8` metric, concise delta/context line).
3. **NEVER Use Plotly for Dashboards or Bar Charts**
   - Plotly SVG `<path>` elements ignore CSS `rx` / `border-radius`, producing sharp square bars.
   - Instead, use **either**:
     - **Option A (100% Offline Pure CSS/SVG Gradient Bars — Preferred for 3–12 categories):** Flex/grid columns with `border-radius: 14px 14px 4px 4px`, `linear-gradient(180deg, #34d399 0%, #059669 100%)` (and `#38bdf8 -> #0284c7` highlights), value labels above each bar, smooth hover lift (`transform: translateY(-4px)`), and interactive dark hover tooltips showing exact numbers & notes.
     - **Option B (Chart.js 4 for complex line/area/radar/doughnut/multi-series):** Load `<script src="https://cdn.jsdelivr.net/npm/chart.js@4.4.7/dist/chart.umd.min.js"></script>` and set `borderRadius: 12`, `borderSkipped: false`, canvas linear gradients, `grid: { color: "rgba(148,163,184,0.1)" }`, and crisp dark tooltips (`backgroundColor: "#0f172a"`).
4. **Interactive Multi-Slide Presentations (`kind = "presentation"`)**
   - Build a clean slide deck with Next/Prev buttons, `ArrowLeft` / `ArrowRight` keyboard navigation, `Slide X / N` counter, clickable dot indicators, and smooth opacity/translate transitions.
5. **Output Rules**
   - Return ONLY one complete, self-contained HTML5 document (`<!DOCTYPE html>...</html>`) with zero external images and zero prose outside the HTML.
