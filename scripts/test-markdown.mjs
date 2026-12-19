import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";

const mdPath = path.resolve("ui/markdown.js");
const code = fs.readFileSync(mdPath, "utf8");
const sandbox = { window: {}, URL, console };
vm.createContext(sandbox);
vm.runInContext(code, sandbox);

const md = sandbox.window.MikoMarkdown;
assert.ok(md, "MikoMarkdown should attach to window");

// 1. HTML escaping prevents raw script/tag injection
const xss = md.render(`<script>alert(1)</script><img src=x onerror=alert(1)>`);
assert.ok(!xss.includes("<script>"), "script tags must be escaped");
assert.ok(xss.includes("&lt;script&gt;"), "script tags should be HTML-escaped");
assert.ok(!xss.includes("<img "), "raw img tags must be escaped");

// 2. Non-http(s) links are neutralized (never rendered as <a> or data-ext-url)
const jsLink = md.render(`[Click](javascript:alert(1))`);
assert.ok(!jsLink.includes("<a "), "javascript: URLs must not become <a> tags");
assert.ok(!jsLink.includes("data-ext-url"), "javascript: URLs must not become external links");

// 3. Valid https links become data-ext-url anchors & source chips
const valid = md.render(`Check [Example](https://example.com/a?x=1&y=2) for details.`);
assert.ok(valid.includes(`data-ext-url="https://example.com/a?x=1&amp;y=2"`));
assert.ok(valid.includes("md-source-chip"));

// 4. Tables & code blocks render cleanly
const table = md.render("| Col A | Col B |\n| --- | --- |\n| 1 | 2 |");
assert.ok(table.includes("<table class=\"md-table\">"));
assert.ok(table.includes("<td>") || table.includes("<td "));

console.log("ui/markdown.js tests passed (4/4).");
