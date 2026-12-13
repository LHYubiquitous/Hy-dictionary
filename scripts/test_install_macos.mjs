import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import http from "node:http";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const installerPath = path.join(repoRoot, "scripts", "install-macos.sh");
execFileSync("sh", ["-n", installerPath]);

const dmg = Buffer.from("mock desktop DMG");
const checksum = createHash("sha256").update(dmg).digest("hex");
const requests = [];
let latestTag = "v0.3.3-mobile";
const desktopAssets = [
  {
    url: "https://api.github.com/repos/LHYubiquitous/Hy-dictionary/releases/assets/10",
    name: "SHA256SUMS.txt",
    label: null,
    uploader: { login: "release-bot", id: 1 },
    browser_download_url:
      "https://github.com/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/SHA256SUMS.txt",
  },
  {
    url: "https://api.github.com/repos/LHYubiquitous/Hy-dictionary/releases/assets/11",
    name: "Hy-dictionary_0.3.1_aarch64.dmg",
    label: null,
    uploader: { login: "release-bot", id: 1 },
    browser_download_url:
      "https://github.com/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/Hy-dictionary_0.3.1_aarch64.dmg",
  },
];
const releases = [
  {
    url: "https://api.github.com/repos/LHYubiquitous/Hy-dictionary/releases/3",
    tag_name: "v0.3.3-mobile",
    draft: false,
    prerelease: false,
    body: 'Release notes mention the text "assets": but do not define an assets field.',
    assets: [
      {
        name: "Hy-dictionary-0.3.3-android-arm64-release.apk",
        browser_download_url: "https://example.test/mobile.apk",
      },
      { name: "SHA256SUMS.txt", browser_download_url: "https://example.test/mobile-sums.txt" },
    ],
  },
  {
    url: "https://api.github.com/repos/LHYubiquitous/Hy-dictionary/releases/1",
    tag_name: "v0.3.1",
    draft: false,
    prerelease: false,
    body: "Desktop release notes.",
    assets: desktopAssets,
  },
];

const server = http.createServer((request, response) => {
  requests.push({ method: request.method, url: request.url });
  if (request.url === "/LHYubiquitous/Hy-dictionary/releases/latest") {
    response.writeHead(302, {
      Location: `/LHYubiquitous/Hy-dictionary/releases/tag/${latestTag}`,
    });
    response.end();
    return;
  }
  if (request.url === `/LHYubiquitous/Hy-dictionary/releases/tag/${latestTag}`) {
    response.writeHead(200);
    response.end();
    return;
  }
  if (request.url === "/repos/LHYubiquitous/Hy-dictionary/releases?per_page=20") {
    response.writeHead(200, { "Content-Type": "application/json" });
    response.end(JSON.stringify(releases));
    return;
  }
  if (
    request.url ===
    "/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/Hy-dictionary_0.3.1_aarch64.dmg"
  ) {
    response.writeHead(200);
    response.end(dmg);
    return;
  }
  if (
    request.url ===
    "/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/SHA256SUMS.txt"
  ) {
    response.writeHead(200);
    response.end(`${checksum}  Hy-dictionary_0.3.1_aarch64.dmg\n`);
    return;
  }
  response.writeHead(404);
  response.end("not found");
});

const tempRoot = fs.mkdtempSync(path.join(os.tmpdir(), "hy-installer-test-"));
const binDir = path.join(tempRoot, "bin");
const tmpDir = path.join(tempRoot, "tmp");
fs.mkdirSync(binDir);
fs.mkdirSync(tmpDir);

const curlShim = `#!/usr/bin/env node
const fs = require("node:fs");
const http = require("node:http");

const args = process.argv.slice(2);
let outputPath = "";
let writeOut = "";
let method = "GET";
let url = "";
for (let index = 0; index < args.length; index += 1) {
  if (args[index] === "-o") outputPath = args[++index];
  else if (args[index] === "-w") writeOut = args[++index];
  else if (args[index] === "-I") method = "HEAD";
  else if (args[index].startsWith("-") && args[index].includes("I")) method = "HEAD";
  else if (args[index].startsWith("http")) url = args[index];
}

function request(currentUrl, redirects = 0) {
  const parsed = new URL(currentUrl);
  const localUrl = new URL(parsed.pathname + parsed.search, process.env.MOCK_SERVER_URL);
  return new Promise((resolve, reject) => {
    const req = http.request(localUrl, { method }, (response) => {
      if (response.statusCode >= 300 && response.statusCode < 400 && response.headers.location) {
        response.resume();
        if (redirects >= 5) return reject(new Error("too many redirects"));
        return resolve(request(new URL(response.headers.location, currentUrl).toString(), redirects + 1));
      }
      const chunks = [];
      response.on("data", (chunk) => chunks.push(chunk));
      response.on("end", () =>
        resolve({
          status: response.statusCode ?? 0,
          body: Buffer.concat(chunks),
          effectiveUrl: currentUrl,
        })
      );
    });
    req.on("error", reject);
    req.setTimeout(5000, () => req.destroy(new Error("mock request timed out: " + localUrl.href)));
    req.end();
  });
}

(async () => {
  try {
    const result = await request(url);
    if (args.some((arg) => arg.startsWith("-") && arg.includes("f")) && result.status >= 400) {
      process.exitCode = 22;
    } else if (outputPath && outputPath !== "/dev/null") {
      fs.writeFileSync(outputPath, result.body);
    } else if (!outputPath && !writeOut) {
      process.stdout.write(result.body);
    }
    if (writeOut.includes("%{url_effective}")) {
      process.stdout.write(result.effectiveUrl);
    }
  } catch (error) {
    console.error(error.message);
    process.exitCode = 7;
  }
})();
`;

const writeExecutable = (name, contents) => {
  const filePath = path.join(binDir, name);
  fs.writeFileSync(filePath, contents);
  fs.chmodSync(filePath, 0o755);
};

writeExecutable("curl", curlShim);
writeExecutable("uname", '#!/bin/sh\ncase "$1" in -s) echo Darwin ;; -m) echo arm64 ;; *) exit 1 ;; esac\n');
writeExecutable(
  "hdiutil",
  '#!/bin/sh\nif [ "$1" = attach ]; then\n  while [ "$#" -gt 0 ]; do\n    if [ "$1" = -mountpoint ]; then mkdir -p "$2/Hy-dictionary.app"; exit 0; fi\n    shift\n  done\nfi\nexit 0\n'
);
writeExecutable("ditto", '#!/bin/sh\nexec /bin/cp -R "$1" "$2"\n');
writeExecutable("xattr", "#!/bin/sh\nexit 0\n");

const runInstaller = (overrides = {}) => {
  requests.length = 0;
  const env = {
    ...process.env,
    PATH: `${binDir}:${process.env.PATH}`,
    TMPDIR: tmpDir,
    HY_INSTALL_DIR: path.join(tempRoot, "Applications"),
    MOCK_SERVER_URL: `http://127.0.0.1:${server.address().port}`,
    ...overrides,
  };
  return new Promise((resolve, reject) => {
    const child = spawn("/bin/sh", [installerPath], { env });
    let stdout = "";
    let stderr = "";
    child.stdout.setEncoding("utf8").on("data", (chunk) => (stdout += chunk));
    child.stderr.setEncoding("utf8").on("data", (chunk) => (stderr += chunk));
    child.on("error", reject);
    child.on("close", (code) => {
      if (code === 0) resolve(stdout);
      else reject(new Error(`installer exited ${code}: ${stderr || stdout}`));
    });
  });
};

try {
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve));

  const latestOutput = await runInstaller();
  assert.match(latestOutput, /Downloading Hy-dictionary_0\.3\.1_aarch64\.dmg \(v0\.3\.1\)/);
  assert.match(latestOutput, /SHA-256 checksum verified/);
  assert.ok(
    requests.some(
      ({ url }) => url === "/repos/LHYubiquitous/Hy-dictionary/releases?per_page=20"
    ),
    "mobile latest release should trigger the releases API fallback"
  );
  assert.ok(
    requests.some(
      ({ url }) =>
        url ===
        "/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/Hy-dictionary_0.3.1_aarch64.dmg"
    ),
    "the selected DMG should be downloaded from the exact API asset URL"
  );
  assert.ok(
    requests.some(
      ({ url }) =>
        url === "/LHYubiquitous/Hy-dictionary/releases/download/v0.3.1/SHA256SUMS.txt"
    ),
    "the selected release checksum file should be downloaded from its API asset URL"
  );

  latestTag = "v0.3.4";
  const headFailureOutput = await runInstaller();
  assert.match(headFailureOutput, /Downloading Hy-dictionary_0\.3\.1_aarch64\.dmg \(v0\.3\.1\)/);
  assert.ok(
    requests.some(
      ({ method, url }) =>
        method === "HEAD" &&
        url ===
          "/LHYubiquitous/Hy-dictionary/releases/download/v0.3.4/Hy-dictionary_0.3.4_aarch64.dmg"
    ),
    "a latest release without the expected desktop DMG should trigger the API fallback"
  );

  await runInstaller({ HY_VERSION: "v0.3.1" });
  assert.ok(
    !requests.some(({ url }) => url.includes("/releases/latest") || url.includes("/repos/")),
    "explicit version pinning should not resolve latest or query the releases API"
  );

  const localDmg = path.join(tempRoot, "local.dmg");
  fs.writeFileSync(localDmg, dmg);
  await runInstaller({ HY_DMG_PATH: localDmg });
  assert.equal(requests.length, 0, "local DMG mode should not make release requests");
  console.log("macOS installer resolver tests passed");
} finally {
  await new Promise((resolve) => server.close(resolve));
  fs.rmSync(tempRoot, { recursive: true, force: true });
}
