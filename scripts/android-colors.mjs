// The Android app's colors, from the desktop's: ui/clak.css is the only place to change one.
//
//     node scripts/android-colors.mjs            writes android/app/src/main/res/values*/colors.xml
//     node scripts/android-colors.mjs --check    fails if they aren't up to date (CI)

import { readFileSync, writeFileSync } from "node:fs";

const css = readFileSync(new URL("../ui/clak.css", import.meta.url), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
const res = new URL("../android/app/src/main/res/", import.meta.url);

/** The ones the app uses: its lint refuses the others. */
const NAMES = [
  "accent", "accent-text", "text", "quiet", "solid", "card", "stroke", "subtle", "caution", "caution-bg", "danger", "ok",
];

function variables(block) {
  if (!block) throw new Error("ui/clak.css: a :root block is missing");
  return new Map([...block.matchAll(/--([\w-]+):\s*([^;]+);/g)].map(([, name, value]) => [name, value.trim()]));
}

const light = variables(css.match(/^:root\s*\{([^}]*)\}/m)?.[1]);
const dark = variables(css.match(/@media \(prefers-color-scheme: dark\)\s*\{\s*:root\s*\{([^}]*)\}/)?.[1]);

const byte = (n) => Math.round(n).toString(16).padStart(2, "0").toUpperCase();

/** A CSS color as Android writes it, #AARRGGBB; of the system's accent, Clak's own. */
function android(name, value) {
  const own = value?.match(/^var\(--[\w-]+,\s*(.+)\)$/)?.[1] ?? value ?? "";
  const hex = own.match(/^#([0-9a-f]{3}|[0-9a-f]{6})$/i)?.[1];
  if (hex) return `#FF${(hex.length === 3 ? hex.replace(/./g, "$&$&") : hex).toUpperCase()}`;
  const rgba = own.match(/^rgba\((\d+),\s*(\d+),\s*(\d+),\s*([\d.]+)\)$/);
  if (rgba) return `#${byte(rgba[4] * 255)}${byte(+rgba[1])}${byte(+rgba[2])}${byte(+rgba[3])}`;
  throw new Error(`ui/clak.css: --${name} is not a color this script reads: ${value}`);
}

const file = (colors) => `<?xml version="1.0" encoding="utf-8"?>
<!-- Written by scripts/android-colors.mjs from ui/clak.css: change the colors there. -->
<resources>
${NAMES.map((name) => `    <color name="${name.replaceAll("-", "_")}">${android(name, colors.get(name))}</color>`).join("\n")}
</resources>
`;

let stale = false;
for (const [folder, colors] of [["values", light], ["values-night", dark]]) {
  const path = new URL(`${folder}/colors.xml`, res);
  const text = file(colors);
  if (!process.argv.includes("--check")) {
    writeFileSync(path, text);
  } else if (readFileSync(path, "utf8") !== text) {
    console.error(`android/app/src/main/res/${folder}/colors.xml is not up to date: run node scripts/android-colors.mjs`);
    stale = true;
  }
}
if (stale) process.exit(1);
