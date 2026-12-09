// Checks the interface translations (src/lib/i18n): every text the code passes to t("...")
// is in every language, every language has the same keys as zh-CN (which also holds the texts
// the code translates through a variable, such as theme names), and every translation keeps
// the key's {placeholders}. Run: node scripts/i18n-check.mjs
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const dir = "src/lib/i18n";
const read = (lang) => {
  const out = {};
  for (const line of readFileSync(join(dir, `${lang}.ts`), "utf8").split(/\r?\n/)) {
    const m = line.match(/^  ("(?:[^"\\]|\\.)*"): (.*),$/);
    if (m) out[JSON.parse(m[1])] = JSON.parse(m[2]);
  }
  return out;
};
const walk = (d) => readdirSync(d).flatMap((f) => (statSync(join(d, f)).isDirectory() ? walk(join(d, f)) : [join(d, f)]));
const used = new Set();
for (const f of walk("src").filter((f) => /\.(svelte|ts)$/.test(f) && !f.includes("i18n")))
  for (const m of readFileSync(f, "utf8").matchAll(/\b(?:t|tr)\(\s*("(?:[^"\\]|\\.)*")/g)) used.add(JSON.parse(m[1]));

const ref = read("zh-CN");
const holes = (s) => [...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(",");
let bad = 0;
const say = (s) => (bad++, console.log(s));
for (const k of used) if (!(k in ref)) say(`zh-CN: missing "${k}" (used in the code)`);
for (const lang of readdirSync(dir).map((f) => f.replace(/\.ts$/, "")).filter((l) => l !== "en")) {
  const d = read(lang);
  for (const k of Object.keys(ref)) if (!(k in d)) say(`${lang}: missing "${k}"`);
  for (const [k, v] of Object.entries(d)) {
    if (!(k in ref)) say(`${lang}: "${k}" is not in zh-CN`);
    for (const form of typeof v === "string" ? [v] : Object.values(v))
      if (holes(form) !== holes(k)) say(`${lang}: "${k}" -> "${form}" changes the {placeholders}`);
  }
}
console.log(bad ? `${bad} problems` : `ok: ${Object.keys(ref).length} texts in every language`);
process.exit(bad ? 1 : 0);
