/**
 * Behavioral Node VM tests for Tauri 2 native drag-and-drop in photo_doc.js.
 * Verifies:
 *  1. Document workspace drag enter/over/leave highlights #doc-dropzone & #doc-view
 *  2. Dropping a .md file in Document workspace invokes load_text_document and renders it
 *  3. Dropping a .pdf file in Document workspace opens it via __hyPdfReader.openFromPath
 *  4. Failed PDF drop restores #doc-dropzone when no document is active
 *  5. Photo workspace drag enter/drop invokes load_local_photo_bytes and passes File into loadPhotoFile
 *  6. Photo workspace rejects .svg drop without calling backend
 *  7. Drops are ignored while in Dictionary workspace or when Settings modal is open
 */

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import vm from "node:vm";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const html = fs.readFileSync(path.join(root, "ui", "index.html"), "utf8");
const photoDocJs = fs.readFileSync(path.join(root, "ui", "photo_doc.js"), "utf8");

class MockElement {
  constructor(tag, id = "") {
    this.tagName = tag.toUpperCase();
    this.id = id;
    this.className = "";
    this.textContent = "";
    this.value = "";
    this.title = "";
    this.type = "";
    this.src = "";
    this.disabled = false;
    this.checked = false;
    this.children = [];
    this.attributes = new Map();
    this.dataset = {};
    this.style = {};
    this.listeners = new Map();
    this.classList = {
      add: (...cls) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        cls.forEach((c) => set.add(c));
        this.className = [...set].join(" ");
      },
      remove: (...cls) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        cls.forEach((c) => set.delete(c));
        this.className = [...set].join(" ");
      },
      toggle: (c, force) => {
        const set = new Set(this.className.split(/\s+/).filter(Boolean));
        const has = set.has(c);
        const on = force === undefined ? !has : Boolean(force);
        if (on) set.add(c);
        else set.delete(c);
        this.className = [...set].join(" ");
      },
      contains: (c) => this.className.split(/\s+/).includes(c),
    };
  }
  get childElementCount() {
    return this.children.length;
  }
  append(...nodes) {
    for (const n of nodes) this.children.push(n);
  }
  replaceChildren(...nodes) {
    this.children = [...nodes];
  }
  setAttribute(k, v) {
    this.attributes.set(k, String(v));
  }
  removeAttribute(k) {
    this.attributes.delete(k);
  }
  getAttribute(k) {
    return this.attributes.get(k);
  }
  addEventListener(ev, fn) {
    if (!this.listeners.has(ev)) this.listeners.set(ev, []);
    this.listeners.get(ev).push(fn);
  }
  querySelector() {
    return null;
  }
  querySelectorAll() {
    return [];
  }
  contains(other) {
    return other === this || this.children.includes(other);
  }
  click() {
    const fns = this.listeners.get("click") || [];
    for (const fn of fns) fn({ target: this, preventDefault() {}, stopPropagation() {} });
  }
}

// Create mock elements for all IDs present in index.html
const byId = new Map();
for (const m of html.matchAll(/\bid="([^"]+)"/g)) {
  const id = m[1];
  const el = new MockElement("div", id);
  if (id === "settings-modal" || id === "photo-view" || id === "doc-view" || id === "doc-error-bar" || id === "doc-reader") {
    el.classList.add("hidden");
  }
  byId.set(id, el);
}

const invokes = [];
let pdfActive = false;
let pdfOpenShouldFail = false;
const pdfOpenedPaths = [];
let nativeDragHandler = null;
const loadedPhotoFiles = [];
const copiedTexts = [];
let translationResult = { status: "ok", provenance: "ocr-apple-vision", profile_name: "Apple Vision", model: "offline-ocr", cached: false, source_text: "你好", segments: [{ source: "你好", translation: "", kind: "paragraph", line_break: true }], message: "Online translation timed out." };

const sandbox = {
  console,
  setTimeout,
  clearTimeout,
  setInterval,
  clearInterval,
  Uint8Array,
  ArrayBuffer,
  File: class MockFile {
    constructor(parts, name, opts = {}) {
      this.parts = parts;
      this.name = name;
      this.type = opts.type || "";
    }
  },
  FileReader: class MockFileReader {
    readAsDataURL(file) {
      loadedPhotoFiles.push(file);
      this.result = "data:image/png;base64,iVBORw0KGgo=";
      if (this.onload) this.onload();
    }
  },
  Image: class MockImage {
    set src(_) {
      this.naturalWidth = 100;
      this.naturalHeight = 80;
      if (this.onload) this.onload();
    }
  },
  localStorage: {
    getItem: () => null,
    setItem: () => {},
  },
  document: {
    body: new MockElement("body"),
    getElementById: (id) => {
      if (!byId.has(id)) byId.set(id, new MockElement("div", id));
      return byId.get(id);
    },
    createElement: (tag) => {
      const el = new MockElement(tag);
      if (tag === "canvas") {
        el.getContext = () => ({
          fillStyle: "",
          fillRect() {},
          drawImage() {},
        });
        el.toDataURL = () => "data:image/jpeg;base64,/9j/4AAQSkZJRg==";
      }
      return el;
    },
    createTextNode: (t) => ({ textContent: String(t) }),
    addEventListener: () => {},
  },
  window: null,
};
sandbox.window = sandbox;

sandbox.__hyUi = {
  invoke: async (cmd, args) => {
    invokes.push({ cmd, args });
    if (cmd === "load_text_document") {
      if (args.path.endsWith(".bad")) {
        throw new Error("Unsupported file format '.bad'. Supported: .pdf, .md, .markdown, .txt, .html, .htm.");
      }
      return {
        title: path.basename(args.path),
        format: "markdown",
        doc_hash: "0123456789abcdef",
        blocks: [
          { id: 0, kind: "paragraph", level: 0, prefix: "", lang: "", text: "Hello dropped doc.", rows: [], translatable: true, hash: "aaaa" },
        ],
        translatable_count: 1,
        cached_translations: {},
        engine_sig: "test",
        warning: null,
      };
    }
    if (cmd === "load_local_photo_bytes") {
      return new Uint8Array([0x89, 0x50, 0x4e, 0x47]).buffer;
    }
    if (cmd === "translate_photo") {
      return { status: "ok", segments: [], source_text: "", provenance: "ocr-apple-vision", profile_name: "Apple Vision", model: "local", cached: false };
    }
    if (cmd === "recognize_photo") {
      return { status: "ok", provenance: "ocr-apple-vision", profile_name: "Apple Vision", model: "offline-ocr", cached: false, detected_lang: "zh", source_text: "你好", segments: [{ source: "你好", translation: "", kind: "paragraph", line_break: true }], message: null };
    }
    if (cmd === "translate_ocr_photo") return translationResult;
    return null;
  },
  copyText: async (value) => { copiedTexts.push(value); return true; },
  appendClickableText: (el, text) => { el.textContent += text; },
  hidePopover: () => {},
  openSettings: () => {},
  getAiConfig: () => ({ profiles: [], active_profile_id: "" }),
};

sandbox.__hyPdfReader = {
  isActive: () => pdfActive,
  close: () => { pdfActive = false; },
  openFromPath: async (p) => {
    pdfOpenedPaths.push(p);
    if (pdfOpenShouldFail) {
      pdfActive = false;
      sandbox.__hyPhotoDoc.showDocError("Open PDF failed: bad header");
      return;
    }
    pdfActive = true;
  },
};

sandbox.__TAURI__ = {
  webviewWindow: {
    getCurrentWebviewWindow: () => ({
      onDragDropEvent: async (cb) => {
        nativeDragHandler = cb;
        return () => {};
      },
    }),
  },
};

vm.runInNewContext(photoDocJs, sandbox, { filename: "photo_doc.js" });

assert.equal(typeof nativeDragHandler, "function", "Must register Tauri native onDragDropEvent handler");

const docOpenBtn = byId.get("doc-open");
const photoOpenBtn = byId.get("photo-open");
const docDropzone = byId.get("doc-dropzone");
const docView = byId.get("doc-view");
const docTitle = byId.get("doc-title");
const docErrorBar = byId.get("doc-error-bar");
const docErrorText = byId.get("doc-error-text");
const photoDropzone = byId.get("photo-dropzone");
const photoStatus = byId.get("photo-status");
const settingsModal = byId.get("settings-modal");

// 1. Dictionary workspace ignores drops
nativeDragHandler({ payload: { type: "enter", paths: ["/tmp/a.md"] } });
assert.equal(docDropzone.classList.contains("drag-over"), false);
nativeDragHandler({ payload: { type: "drop", paths: ["/tmp/a.md"] } });
assert.equal(invokes.length, 0, "Drops in dictionary workspace must be ignored");

// 2. Switch to Document workspace -> enter/over/leave highlights dropzone & view
docOpenBtn.click();
assert.equal(sandbox.__hyPhotoDoc.getActiveWorkspace(), "doc");
nativeDragHandler({ payload: { type: "enter", paths: ["/tmp/readme.md"] } });
assert.equal(docDropzone.classList.contains("drag-over"), true);
assert.equal(docView.classList.contains("drag-over"), true);
nativeDragHandler({ payload: { type: "leave" } });
assert.equal(docDropzone.classList.contains("drag-over"), false);
assert.equal(docView.classList.contains("drag-over"), false);

// 3. Drop .md file -> invokes load_text_document and renders title
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/notes.md"] } });
await new Promise((r) => setTimeout(r, 15));
assert.equal(invokes.length, 1);
assert.equal(invokes[0].cmd, "load_text_document");
assert.equal(invokes[0].args.path, "/Users/test/notes.md");
assert.equal(docTitle.textContent, "notes.md");
assert.equal(docDropzone.classList.contains("hidden"), true);

// 4. Drop unsupported file -> displays error banner
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/archive.bad"] } });
await new Promise((r) => setTimeout(r, 15));
assert.equal(docErrorBar.classList.contains("hidden"), false);
assert.match(docErrorText.textContent, /Unsupported file format/);

// 5. Drop failed PDF when no doc active -> restores docDropzone
pdfOpenShouldFail = true;
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/broken.pdf"] } });
await new Promise((r) => setTimeout(r, 15));
assert.deepEqual(pdfOpenedPaths, ["/Users/test/broken.pdf"]);
assert.equal(docDropzone.classList.contains("hidden"), false, "Failed PDF drop must restore dropzone");

// 6. Drop valid PDF -> opens via __hyPdfReader.openFromPath
pdfOpenShouldFail = false;
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/paper.pdf"] } });
await new Promise((r) => setTimeout(r, 15));
assert.deepEqual(pdfOpenedPaths, ["/Users/test/broken.pdf", "/Users/test/paper.pdf"]);
assert.equal(docDropzone.classList.contains("hidden"), true);

// 7. Settings modal open -> drops ignored
settingsModal.classList.remove("hidden");
const beforeModalInvokes = invokes.length;
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/ignored.md"] } });
await new Promise((r) => setTimeout(r, 15));
assert.equal(invokes.length, beforeModalInvokes, "Drops must be ignored while Settings modal is open");
settingsModal.classList.add("hidden");

// 8. Switch to Photo workspace -> enter highlights photoDropzone; drop .png loads via load_local_photo_bytes
photoOpenBtn.click();
assert.equal(sandbox.__hyPhotoDoc.getActiveWorkspace(), "photo");
nativeDragHandler({ payload: { type: "enter", paths: ["/Users/test/shot.png"] } });
assert.equal(photoDropzone.classList.contains("drag-over"), true);
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/shot.png"] } });
await new Promise((r) => setTimeout(r, 15));
assert.equal(photoDropzone.classList.contains("drag-over"), false);
assert.ok(invokes.some((i) => i.cmd === "load_local_photo_bytes" && i.args.path === "/Users/test/shot.png"));
assert.equal(loadedPhotoFiles.length, 1);
assert.equal(loadedPhotoFiles[0].name, "shot.png");
assert.equal(loadedPhotoFiles[0].type, "image/png");
assert.match(photoStatus.textContent, /Image ready/);
assert.equal(invokes.some((i) => i.cmd === "recognize_photo"), false, "Photo upload must wait for explicit action");

// Native OCR is surfaced before translation, and failed translation retains copyable source.
sandbox.__hyPhotoDoc.syncPlatformInfo({ os: "ios", is_mobile: true, has_native_ocr: true });
byId.get("photo-lang").value = "ru";
const firstTranslation = translationResult;
let finishFirstTranslation;
translationResult = new Promise((resolve) => { finishFirstTranslation = resolve; });
byId.get("photo-run-btn").click();
await new Promise((r) => setTimeout(r, 15));
assert.ok(invokes.some((i) => i.cmd === "recognize_photo"));
assert.ok(invokes.some((i) => i.cmd === "translate_ocr_photo"));
assert.equal(byId.get("photo-copy-src").disabled, false);
assert.match(photoStatus.textContent, /OCR complete.*Translating/);
assert.equal(byId.get("photo-output").children[0].children[0].textContent, "你好", "OCR must render before translation settles");
finishFirstTranslation({ ...firstTranslation, detected_lang: "zh" });
await new Promise((r) => setTimeout(r, 15));

assert.match(byId.get("photo-output").children[0].children[0].textContent, /OCR succeeded/);
assert.match(byId.get("photo-output").children[0].children[0].textContent, /iOS has no Chinese → Russian on-device translation pack/);
byId.get("photo-copy-src").click();
await new Promise((r) => setTimeout(r, 1));
assert.equal(copiedTexts.at(-1), "你好", "OCR text must remain copyable after translation failure");
translationResult = { ...firstTranslation, detected_lang: "zh", message: null, segments: [{ source: "你好", translation: "Привет", kind: "paragraph", line_break: true }] };
const ocrCount = invokes.filter((i) => i.cmd === "recognize_photo").length;
byId.get("photo-output").children[0].children[1].children[1].click();
await new Promise((r) => setTimeout(r, 15));
assert.equal(invokes.filter((i) => i.cmd === "recognize_photo").length, ocrCount, "Retry translation must reuse OCR");
assert.equal(byId.get("photo-copy-src").disabled, false);
assert.equal(byId.get("photo-output").children[0].children[1].children[0].textContent, "Привет");

// A stalled online provider stops the visible wait and preserves the OCR result.
translationResult = new Promise(() => {});
sandbox.setTimeout = (fn, ms) => setTimeout(fn, ms >= 35000 ? 20 : ms);
byId.get("photo-run-btn").click();
await new Promise((r) => setTimeout(r, 1));
assert.match(photoStatus.textContent, /Translating recognized text/i);
assert.equal(byId.get("photo-stop-btn").classList.contains("hidden"), false);
await new Promise((r) => setTimeout(r, 30));
assert.match(photoStatus.textContent, /translation unavailable/i);
assert.equal(byId.get("photo-copy-src").disabled, false);
assert.equal(byId.get("photo-stop-btn").classList.contains("hidden"), true);
assert.match(byId.get("photo-output").children[0].children[0].textContent, /timed out/i);
byId.get("photo-copy-src").click();
await new Promise((r) => setTimeout(r, 1));
assert.equal(copiedTexts.at(-1), "你好", "OCR text must remain copyable after visible timeout");

// Stop waiting must release the stalled request so Retry starts a new translation.
translationResult = new Promise(() => {});
byId.get("photo-run-btn").click();
await new Promise((r) => setTimeout(r, 1));
assert.equal(byId.get("photo-stop-btn").classList.contains("hidden"), false);
byId.get("photo-stop-btn").click();
assert.match(photoStatus.textContent, /Stopped waiting/);
assert.equal(byId.get("photo-copy-src").disabled, false);
byId.get("photo-copy-src").click();
await new Promise((r) => setTimeout(r, 1));
assert.equal(copiedTexts.at(-1), "你好");
const beforeRetry = invokes.filter((i) => i.cmd === "translate_ocr_photo").length;
translationResult = { status: "ok", provenance: "ocr-apple-vision", profile_name: "Apple Vision", model: "online", cached: false, source_text: "你好", segments: [{ source: "你好", translation: "Привет", kind: "paragraph", line_break: true }], message: null };
byId.get("photo-run-btn").click();
await new Promise((r) => setTimeout(r, 15));
assert.equal(invokes.filter((i) => i.cmd === "translate_ocr_photo").length, beforeRetry + 1, "Retry after Stop waiting must start a new translation");
assert.equal(invokes.filter((i) => i.cmd === "recognize_photo").length, ocrCount, "Retry must reuse existing OCR text");
assert.match(photoStatus.textContent, /1 segments/);

// 9. Drop .svg in Photo workspace -> rejected locally without calling backend
const invokesBeforeSvg = invokes.length;
nativeDragHandler({ payload: { type: "drop", paths: ["/Users/test/icon.svg"] } });
await new Promise((r) => setTimeout(r, 15));
assert.equal(invokes.length, invokesBeforeSvg);
assert.match(photoStatus.textContent, /SVG images are not supported/);

console.log("Native drag-and-drop and photo stage scenarios passed.");
