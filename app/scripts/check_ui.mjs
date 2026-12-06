import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const htmlPath = path.join(root, "ui", "index.html");
const jsFiles = [
  path.join(root, "ui", "app.js"),
  path.join(root, "ui", "photo_doc.js"),
  path.join(root, "ui", "pdf_reader.js"),
];

for (const jsPath of jsFiles) {
  execFileSync(process.execPath, ["--check", jsPath], { stdio: "inherit" });
}

const html = fs.readFileSync(htmlPath, "utf8");
const htmlIds = new Set([...html.matchAll(/\bid="([^"]+)"/g)].map((m) => m[1]));

const allIds = new Set();
const missing = [];
for (const jsPath of jsFiles) {
  const js = fs.readFileSync(jsPath, "utf8");
  const ids = [...js.matchAll(/getElementById\(["']([^"']+)["']\)/g)].map((m) => m[1]);
  for (const id of ids) {
    allIds.add(id);
    if (!htmlIds.has(id)) {
      missing.push(`${path.basename(jsPath)}:#${id}`);
    }
  }
  if ((path.basename(jsPath) === "photo_doc.js" || path.basename(jsPath) === "pdf_reader.js") && /\.innerHTML\b/.test(js)) {
    console.error(`Security audit failed: ${path.basename(jsPath)} must not use innerHTML`);
    process.exit(1);
  }
}

if (missing.length > 0) {
  console.error("Missing DOM IDs referenced by UI scripts:", missing);
  process.exit(1);
}

console.log(`UI syntax OK; verified ${allIds.size} DOM ID bindings across ${jsFiles.length} scripts.`);
