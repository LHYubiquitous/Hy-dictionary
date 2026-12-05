import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const htmlPath = path.join(root, "ui", "index.html");
const jsPath = path.join(root, "ui", "app.js");
const cssPath = path.join(root, "ui", "style.css");

execFileSync(process.execPath, ["--check", jsPath], { stdio: "inherit" });

const html = fs.readFileSync(htmlPath, "utf8");
const js = fs.readFileSync(jsPath, "utf8");
const css = fs.readFileSync(cssPath, "utf8");

if (!html.includes("viewport-fit=cover")) {
  console.error("index.html is missing viewport-fit=cover meta tag for mobile safe areas.");
  process.exit(1);
}
for (const token of ["safe-area-inset-top", "safe-area-inset-bottom", "@media (max-width: 720px)"]) {
  if (!css.includes(token)) {
    console.error(`style.css is missing required responsive mobile token: ${token}`);
    process.exit(1);
  }
}

const htmlIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]));
const jsIds = [...js.matchAll(/getElementById\(["']([^"']+)["']\)/g)].map((m) => m[1]);
const missing = [...new Set(jsIds)].filter((id) => !htmlIds.has(id));

if (missing.length > 0) {
  console.error("Missing DOM IDs referenced by app.js:", missing);
  process.exit(1);
}

console.log(`UI syntax OK; verified ${new Set(jsIds).size} DOM ID bindings and mobile responsive tokens.`);
