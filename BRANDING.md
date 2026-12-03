# MIKO — Branding & Color System Guide

**Design Identity:** **Nordic Slate & Sage**  
**Applies To:** MIKO Desktop App ([styles.css](ui/styles.css), [dashboard.css](ui/dashboard.css)), Website, Marketing Videos, Icons & Future UI Screens.

MIKO's visual language balances calm, low-glare **Nordic Slate** surfaces with crisp **Sage** interactive accents and luminous state rings on the glossy 3D Two-Eyes mascot.

---

## 1. Core Dark Mode Palette *(Default)*

| Role | Token | Hex / Value | Usage |
|---|---|---|---|
| **App Background** | `--bg-app` | `#12161c` | Main Dashboard & Website canvas |
| **Sidebar / Deep Slate** | `--bg-sidebar` | `#0e1217` | Navigation sidebar, deep framing |
| **Floating Drawer Surface** | `--bg-surface` | `rgba(18, 22, 28, 0.97)` | Translucent floating MIKO drawer |
| **Nav Sticky Glass** | `--bg-nav` | `rgba(18, 22, 28, 0.82)` | Top navigation bar backdrop |
| **Card Surface** | `--bg-card` | `#181e26` | Dashboard cards, Bento tiles, video band |
| **Elevated Surface** | `--bg-elevated` | `#1a2029` | Nested pills, bot message bubbles |
| **Input Field** | `--bg-input` | `#11161d` / `#131820` | Text inputs, selects, prompt bar |
| **Subtle Border** | `--border` | `rgba(148, 163, 184, 0.16)` | 1px card & divider borders |
| **Primary Text** | `--text-primary` | `#edf2f7` | Headings, body copy, labels |
| **Muted Text** | `--text-muted` | `#94a3b8` | Subtitles, metadata, timestamps |
| **Brand Accent (Primary Sage)** | `--accent` | `#10b981` | Primary CTAs, active buttons, highlights |
| **Accent Soft Fill** | `--accent-soft` | `rgba(52, 211, 153, 0.14)` | Active nav items, Allow/Connected badges |
| **Accent Border Glow** | `--accent-border` | `rgba(52, 211, 153, 0.45)` | Focused controls, active pill outlines |
| **Accent Text** | `--accent-text` | `#a7f3d0` | Text inside Sage pills & active tabs |

---

## 2. Core Light Mode Palette

| Role | Token | Hex / Value | Usage |
|---|---|---|---|
| **App Background** | `--bg-app` | `#f4f6f8` | Light Dashboard & Website canvas |
| **Sidebar Surface** | `--bg-sidebar` | `#ebeff3` | Light navigation sidebar |
| **Floating Drawer Surface** | `--bg-surface` | `rgba(246, 248, 250, 0.98)` | Light floating drawer |
| **Nav Sticky Glass** | `--bg-nav` | `rgba(244, 246, 248, 0.86)` | Light top navigation bar |
| **Card / Input Surface** | `--bg-card` / `--bg-input` | `#ffffff` | Pure white cards, inputs, bot bubbles |
| **Subtle Border** | `--border` | `rgba(15, 23, 42, 0.12)` | Light divider lines |
| **Primary Text** | `--text-primary` | `#0f172a` | High-contrast Slate ink |
| **Muted Text** | `--text-muted` | `#475569` | Secondary labels & metadata |
| **Brand Accent (Emerald Sage)** | `--accent` | `#059669` | Primary CTAs & active controls |
| **Accent Soft Fill** | `--accent-soft` | `rgba(5, 150, 105, 0.12)` | Light active pill fill |
| **Accent Border** | `--accent-border` | `rgba(5, 150, 105, 0.45)` | Active Light Mode borders |
| **Accent Text** | `--accent-text` | `#065f46` | Deep Sage text in Light badges |

---

## 3. 3D Two-Eyes Mascot & Live Orbiting States

The floating MIKO pill keeps a dark obsidian glossy shell in both Dark and Light modes so its **orbiting state ring** and **glowing eyes** stay legible over any wallpaper.

### Pill Shell Hardware Gradient
* **Body Radial Gradient:** `radial-gradient(circle at 50% 18%, #252b36 0%, #12161e 55%, #090b10 100%)`
* **Top Gloss Reflection:** `linear-gradient(180deg, rgba(255, 255, 255, 0.26) 0%, rgba(255, 255, 255, 0) 100%)`
* **Idle Rim Border:** `rgba(255, 255, 255, 0.14)`

### Live State Colors (`--orbit-color`)

| Mascot State | Color Name | Hex Code | Meaning |
|---|---|---|---|
| **Idle** | Neutral Obsidian / White | `#ffffff` *(eyes)* · `rgba(255, 255, 255, 0.14)` *(rim)* | Awake & blinking gently |
| **Listening** | **Sage** | `#34d399` | Wake word active / capturing voice |
| **Thinking** | **Amber** | `#fbbf24` | LLM reasoning & planning |
| **Acting (Tools)** | **Warm Coral** | `#fb7185` | Running desktop tools / MCP actions |
| **Speaking** | **Glacier Sky** | `#38bdf8` | Playing Neural Voice reply |

---

## 4. Semantic, Chat & Audit Status Colors

| Semantic Role | Dark Mode | Light Mode | Used For |
|---|---|---|---|
| **User Chat Bubble Fill** | `rgba(16, 185, 129, 0.16)` | `rgba(5, 150, 105, 0.11)` | User prompt bubbles |
| **User Chat Bubble Border** | `rgba(52, 211, 153, 0.28)` | `rgba(5, 150, 105, 0.28)` | User prompt outline |
| **Bot Chat Bubble** | `#1a2029` | `#ffffff` | Assistant response bubble |
| **Warning / Highlight Fill** | `rgba(251, 191, 36, 0.14)` | `rgba(217, 119, 6, 0.12)` | Caution & intermediate badges |
| **Warning Text** | `#fde68a` | `#92400e` | Caution badge typography |
| **Danger / Block Fill** | `rgba(220, 38, 38, 0.15)`–`0.16` | `rgba(220, 38, 38, 0.10)` | Blocked actions, errors, delete buttons |
| **Danger Border** | `rgba(248, 113, 113, 0.35)` | `rgba(220, 38, 38, 0.30)` | Error & danger button borders |
| **Danger Text** | `#fecaca` | `#991b1b` | Blocked/error text |

---

## 5. Typography & Surface Geometry

* **Font Stack:** `"Segoe UI", system-ui, -apple-system, sans-serif`
* **Corner Radii:**
  * Floating Pill: `999px` (full capsule)
  * Drawer / Hero Showcase Cards: `14px` – `20px`
  * Dashboard Cards & List Items: `10px` – `12px`
  * Buttons & Inputs: `6px` – `8px`
  * Status Badges / Mode Pills: `999px`

---

## 6. Copy-Paste CSS Tokens

```css
:root {
  --bg-app: #12161c;
  --bg-sidebar: #0e1217;
  --bg-surface: rgba(18, 22, 28, 0.97);
  --bg-card: #181e26;
  --bg-elevated: #1a2029;
  --bg-input: #11161d;
  --border: rgba(148, 163, 184, 0.16);
  --text-primary: #edf2f7;
  --text-muted: #94a3b8;
  --accent: #10b981;
  --accent-soft: rgba(52, 211, 153, 0.14);
  --accent-border: rgba(52, 211, 153, 0.45);
  --accent-text: #a7f3d0;
  --warn-soft: rgba(251, 191, 36, 0.14);
  --warn-text: #fde68a;
  --danger-bg: rgba(220, 38, 38, 0.15);
  --danger-text: #fecaca;
}

body.theme-light {
  --bg-app: #f4f6f8;
  --bg-sidebar: #ebeff3;
  --bg-surface: rgba(246, 248, 250, 0.98);
  --bg-card: #ffffff;
  --bg-elevated: #ffffff;
  --bg-input: #ffffff;
  --border: rgba(15, 23, 42, 0.12);
  --text-primary: #0f172a;
  --text-muted: #475569;
  --accent: #059669;
  --accent-soft: rgba(5, 150, 105, 0.12);
  --accent-border: rgba(5, 150, 105, 0.45);
  --accent-text: #065f46;
  --warn-soft: rgba(217, 119, 6, 0.12);
  --warn-text: #92400e;
  --danger-bg: rgba(220, 38, 38, 0.1);
  --danger-text: #991b1b;
}
```

---

## 7. Quick Brand Rules (Do / Don't)

* **Do** keep dark mode backgrounds in the cool blue-slate family (`#0e1217`–`#1a2029`) rather than pure `#000000` flat black or warm grays.
* **Do** reserve `#34d399`, `#fbbf24`, `#fb7185`, and `#38bdf8` exclusively for mascot state lighting and matching status indicators so users learn MIKO's visual vocabulary instinctively.
* **Do** pair Sage fills (`--accent`) with crisp light `#edf2f7` or dark `#065f46` text depending on contrast.
* **Don't** introduce off-brand neon purples, magentas, or high-saturation backgrounds that clash with the calm Nordic Slate & Sage aesthetic.
