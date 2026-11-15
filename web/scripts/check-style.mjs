// Conventions gate for the Eden design language (docs: working/site-redesign-plan-2026-11-15.md §2).
// Fails the build on: a non-zero border-radius, blur(, backdrop-filter, a transition other than none,
// or a hex colour not defined in eden.css's :root. Run by `npm run build`; `--selftest` plants violations.
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..", "src");
const cssPath = join(root, "ui", "eden.css");

function allowedHex(css) {
  const m = css.match(/:root\s*{([\s\S]*?)\n}/);
  return new Set((m ? m[1].match(/#[0-9a-fA-F]{3,8}\b/g) : []).map(h => h.toLowerCase()));
}

export function check(name, text, allowed, isCss) {
  const bad = [];
  const lines = text.split("\n");
  let inRoot = false;
  lines.forEach((line, i) => {
    if (isCss && /^:root\s*{/.test(line)) inRoot = true;
    const code = line.replace(/\/\*.*?\*\//g, "");
    const at = msg => bad.push(`${name}:${i + 1}: ${msg}: ${line.trim()}`);
    for (const m of code.matchAll(/border-?radius\s*:\s*([^;}]+)/gi))
      if (!/^\s*0(px)?\s*$/.test(m[1])) at("non-zero border-radius");
    if (/blur\(/.test(code)) at("blur()");
    if (/backdrop-filter/.test(code)) at("backdrop-filter");
    for (const m of code.matchAll(/transition\s*:\s*([^;}]+)/gi))
      if (m[1].trim() !== "none") at("transition");
    if (!inRoot) for (const m of code.matchAll(/#[0-9a-fA-F]{3,8}\b/g))
      if (!allowed.has(m[0].toLowerCase())) at(`hex ${m[0]} not defined in :root`);
    if (isCss && inRoot && /^}/.test(line)) inRoot = false;
  });
  return bad;
}

function walk(dir) {
  return readdirSync(dir).flatMap(f => {
    const p = join(dir, f);
    if (f === "wasm" || f === "lib" || f === "assets") return [];
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

const css = readFileSync(cssPath, "utf8");
const allowed = allowedHex(css);

if (process.argv.includes("--selftest")) {
  const planted = ".x { border-radius: 4px; }\n.y { transition: all 1s; filter: blur(2px); color: #123456; }";
  const found = check("planted", planted, allowed, true);
  if (found.length < 4) { console.error("selftest: expected >=4 violations, got", found); process.exit(1); }
  console.log(`selftest ok (${found.length} violations caught)`);
  process.exit(0);
}

// Everything under src/ except the wasm bundle and lib/ (the orientation glyph SVG palette) is held to the gate.
const files = walk(root).filter(f => /\.(css|tsx?)$/.test(f));
const bad = files.flatMap(f => check(f.slice(root.length - 3), readFileSync(f, "utf8"), allowed, f.endsWith(".css")));
if (bad.length) { console.error(bad.join("\n")); process.exit(1); }
console.log(`check-style ok (${files.length} files)`);
