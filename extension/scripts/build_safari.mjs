#!/usr/bin/env node
/**
 * Safari Web Extension (macOS & iOS) Xcode wrapper builder (EXT-06).
 *
 * Requires full Xcode on macOS (or `macos-latest` GitHub Actions runner) for
 * `xcrun safari-web-extension-converter` and `xcodebuild`.
 *
 * Usage:
 *   node extension/scripts/build_safari.mjs [--verify-xcodebuild] [--out <dir>] [--macos-only]
 */

import fs from "node:fs";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

import { EXT_ROOT, buildAll } from "./build.mjs";

const APP_NAME = "Hy-dictionary for Safari";
const BUNDLE_ID = "dev.hy.dictionary.safari";

export function parseArgs(argv) {
  const opts = {
    verifyXcodebuild: false,
    macosOnly: false,
    outDir: path.join(EXT_ROOT, "dist", "safari-xcode"),
  };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--verify-xcodebuild") opts.verifyXcodebuild = true;
    else if (arg === "--macos-only") opts.macosOnly = true;
    else if (arg === "--out" && argv[i + 1]) {
      opts.outDir = path.resolve(argv[++i]);
    }
  }
  return opts;
}

export function findSafariConverter() {
  if (process.platform !== "darwin") {
    return { available: false, reason: `Unsupported OS (${process.platform}); macOS + Xcode required.` };
  }
  const probe = spawnSync("xcrun", ["--find", "safari-web-extension-converter"], {
    encoding: "utf8",
  });
  if (probe.status !== 0) {
    return {
      available: false,
      reason:
        (probe.stderr || probe.stdout || "safari-web-extension-converter not found").trim() +
        " — install full Xcode and select it with `sudo xcode-select -s /Applications/Xcode.app/Contents/Developer`.",
    };
  }
  return { available: true, toolPath: probe.stdout.trim() };
}

export function buildConverterArgs({ safariWebExtDir, outDir, macosOnly = false }) {
  const args = [
    "safari-web-extension-converter",
    "--no-open",
    "--no-prompt",
    "--force",
    "--swift",
    "--app-name",
    APP_NAME,
    "--bundle-identifier",
    BUNDLE_ID,
    "--project-location",
    outDir,
  ];
  if (macosOnly) args.push("--macos-only");
  args.push(safariWebExtDir);
  return args;
}

function run() {
  const opts = parseArgs(process.argv.slice(2));
  const built = buildAll();

  const converter = findSafariConverter();
  if (!converter.available) {
    console.error(`Safari Web Extension conversion skipped: ${converter.reason}`);
    console.error(
      `Safari-compatible MV3 bundle is ready at: ${path.relative(process.cwd(), built.safariDir)}`
    );
    process.exit(2);
  }

  fs.rmSync(opts.outDir, { recursive: true, force: true });
  fs.mkdirSync(opts.outDir, { recursive: true });

  const converterArgs = buildConverterArgs({
    safariWebExtDir: built.safariDir,
    outDir: opts.outDir,
    macosOnly: opts.macosOnly,
  });
  console.log(`Running: xcrun ${converterArgs.join(" ")}`);
  execFileSync("xcrun", converterArgs, { stdio: "inherit" });

  const projectDir = path.join(opts.outDir, APP_NAME);
  const xcodeproj = path.join(projectDir, `${APP_NAME}.xcodeproj`);
  if (!fs.existsSync(xcodeproj)) {
    throw new Error(`Expected generated Xcode project at ${xcodeproj}`);
  }
  console.log(`Generated Safari Web Extension Xcode project: ${path.relative(process.cwd(), xcodeproj)}`);

  if (opts.verifyXcodebuild) {
    const scheme = opts.macosOnly ? APP_NAME : `${APP_NAME} (macOS)`;
    const buildArgs = [
      "-project",
      xcodeproj,
      "-scheme",
      scheme,
      "-configuration",
      "Release",
      "CODE_SIGNING_ALLOWED=NO",
      "build",
    ];
    console.log(`Running: xcodebuild ${buildArgs.join(" ")}`);
    execFileSync("xcodebuild", buildArgs, { stdio: "inherit" });
    console.log(`xcodebuild verified cleanly for scheme "${scheme}".`);
  }
}

const isDirectRun =
  process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isDirectRun) {
  run();
}
