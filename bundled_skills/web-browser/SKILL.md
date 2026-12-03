---
name: web-browser
description: Browse live websites, render JavaScript pages, click links, and read full web content.
---

# Live Web Browser Skill

When the user asks to search, read, or interact with a live website:
1. Use `browser_open` with `visible=true` if the user wants to see the browser, or `visible=false` (default) to read fast in the background.
2. Use `browser_click` and `browser_type` to navigate, search inside a site, or open articles.
3. Use `browser_read` to re-read the current page after dynamic updates, and `browser_close` when finished.
