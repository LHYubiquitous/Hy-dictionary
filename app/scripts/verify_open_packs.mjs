#!/usr/bin/env node
/**
 * Live catalog audit: every pack in the embedded open_packs_manifest.json must be reachable over
 * plain HTTPS with a plain GET (the same request shape as the mobile client), match its pinned
 * SHA-256 and size, and be a gzip stream when the filename says so.
 *
 *   node app/scripts/verify_open_packs.mjs [--offline]   # --offline: schema checks only
 *
 * The mutable official CC-CEDICT export is intentionally not byte-pinned (see dict_packs.rs);
 * it is checked for reachability, gzip validity and a CC-CEDICT header instead.
 */
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));
const manifestPath = path.resolve(here, "../src-tauri/resources/open_packs_manifest.json");
const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
const offline = process.argv.includes("--offline");

let failures = 0;
const fail = (id, msg) => {
  failures += 1;
  console.log(`FAIL ${id}: ${msg}`);
};

const seen = new Set();
for (const p of manifest.packs) {
  if (seen.has(p.id)) fail(p.id, "duplicate id");
  seen.add(p.id);
  if (!/^[a-z0-9][a-z0-9-]*$/.test(p.id)) fail(p.id, "invalid id");
  // The official CC-CEDICT export is mutable and validated by content, not by a byte pin.
  if (p.id !== "cc-cedict" && !/^[0-9a-f]{64}$/.test(p.sha256 || "")) fail(p.id, "sha256 is not 64 hex chars");
  if (!String(p.download_url || "").startsWith("https://")) fail(p.id, "download_url is not https");
  if (!Number.isInteger(p.size_bytes) || p.size_bytes <= 0) fail(p.id, "size_bytes missing");
}
console.log(`catalog_revision=${manifest.catalog_revision} packs=${manifest.packs.length}`);

if (!offline) {
  for (const p of manifest.packs) {
    const started = Date.now();
    try {
      const res = await fetch(p.download_url, { redirect: "follow", signal: AbortSignal.timeout(300_000) });
      if (!res.ok) {
        fail(p.id, `HTTP ${res.status}`);
        continue;
      }
      const buf = Buffer.from(await res.arrayBuffer());
      const sha = crypto.createHash("sha256").update(buf).digest("hex");
      const mutable = p.id === "cc-cedict";
      const shaOk = sha === p.sha256;
      const sizeOk = buf.length === p.size_bytes;
      let note = "";
      if (p.filename.endsWith(".gz")) {
        try {
          const txt = zlib.gunzipSync(buf).toString("utf8");
          note = ` gunzip=ok lines=${txt.split("\n").length}`;
          if (mutable && !/CC-CEDICT/.test(txt.slice(0, 4000))) fail(p.id, "missing CC-CEDICT header");
        } catch (e) {
          fail(p.id, `gzip invalid: ${e.message}`);
        }
      }
      const verdict = shaOk && sizeOk ? "OK" : mutable ? "OK(mutable, validated by content)" : "MISMATCH";
      if (verdict === "MISMATCH") fail(p.id, `sha=${sha} size=${buf.length}`);
      console.log(
        `${verdict.padEnd(8)} ${p.id.padEnd(18)} ${String(buf.length).padStart(10)} B  sha256=${sha.slice(0, 12)}…${note} (${Date.now() - started} ms)`
      );
    } catch (e) {
      fail(p.id, `${e.name}: ${e.message}`);
    }
  }
}

if (failures) {
  console.log(`${failures} failure(s)`);
  process.exit(1);
}
console.log("all packs verified");
