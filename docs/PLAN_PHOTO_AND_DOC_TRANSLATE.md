# Feature Plan — Photo Translation & Layout-Preserving Document Translation

> **Branch:** `feat/photo-doc-translate` (worktree `.tools/wt-photo-doc`)  
> **Target platforms:** macOS & Windows Desktop + iOS & Android Mobile (Linux deprioritized; keep CI compiling cleanly)  
> **License policy:** Keep permissive MIT / Apache-2.0 dependencies by default (revisit AGPL-3.0 only if an explicitly approved future PDF engine requires it). Package budget <= 200 MB.

## 1. Confirmed Product Scope & Priority Order

1. **Phase A (Current — MVP, Desktop + Mobile-ready UI):**
   - **Photo / Screenshot Translation (VLM route):** Paste image (`Cmd/Ctrl+V`), drag-and-drop, or pick/capture photo (`accept="image/*" capture="environment"`), client-side JPEG resize (max 1600 px), manual-only `Recognize & Translate` via user-configured OpenAI-compatible Vision AI profile (`vision.rs`), structured sentence-by-sentence bilingual output with clickable local MDict lookup.
   - **Document Import Translation (`.md`, `.markdown`, `.txt`, `.html`, `.htm`):** Pure-Rust layout-preserving block parser (`doc_translate.rs` — headings, paragraphs, blockquotes, nested lists, Markdown tables, non-translatable fenced code blocks & `<pre>`), abbreviation-aware sentence splitting with paragraph context, persistent per-document/per-block local cache (`doc_cache/<hash>.json`), explicit `Translate All` / per-block `Translate` / `Stop` controls, clickable MDict lookup on every word/phrase, and bilingual `.md` / `.html` export.
2. **Phase B (Next — Text-Based PDF Sync Bilingual Reader):**
   - Priority order: **macOS Desktop → Windows Desktop → Mobile (iOS/Android)**.
   - Architecture: `PDF.js` (Apache-2.0) renders original PDF 1:1 (preserving layout, figures, equations) alongside a synchronized sentence-by-sentence bilingual reading pane (split-view on desktop; toggle/sheet on mobile) with geometric column/line/hyphen merging, lazy page-by-page translation, persistent cache, and MDict lookup. No destructive in-place PDF binary rewriting.
3. **Phase C (Later — Native Offline OCR & Image Overlay):**
   - macOS/iOS `Vision.framework` (`VNRecognizeTextRequest`), Windows `Windows.Media.Ocr`, Android ML Kit Text Recognition v2 with bounding-box overlay view (`Original | Overlay | Bilingual`).
4. **Deferred / Low Priority:** DOCX, EPUB, scanned PDF OCR pipeline, Linux desktop support.

## 2. Guardrails Preserved

- **D-03 / Manual-Only AI & Opt-in Online Transfer:** Pasting/selecting an image or opening a document performs zero network calls. Translation/VLM runs only after explicit user action (`Recognize & Translate`, `Translate All`, or per-block `Translate`).
- **Data-Source Boundary:** Photo VLM output carries `provenance: "ai-vision"`, document translation carries `provenance: "translation"`, never merged into dictionary-authored fields.
- **Untrusted Input Safety:** Uploaded HTML/Markdown is parsed into typed blocks and rendered strictly with `textContent` / DOM builders (zero `innerHTML`, zero `<script>` execution); image data URLs are allowlisted (`image/jpeg`, `image/png`, `image/webp`) and size-bounded (<= 6 MiB encoded).
- **Mobile Mergeability:** New backend logic lives in isolated modules (`vision.rs`, `doc_translate.rs`) and frontend logic in `app/ui/photo_doc.js` so cherry-picking/merging onto `feat/mobile-ios-android` (switching `curl` helper to `crate::http`) is minimal.

## 3. Phase A Acceptance Criteria

| ID | Milestone | Acceptance |
| --- | --- | --- |
| `PD-01` | Rust `vision.rs` VLM photo backend | Rejects invalid MIME/oversized data URLs; unconfigured profile never hits network; parses JSON/fenced/plain-text `<think>`-stripped segments; caches by image hash + profile + lang. |
| `PD-02` | Rust `doc_translate.rs` parser, splitter, cache & exporter | Parses MD headings/lists/quotes/tables/code, TXT, and hostile HTML (scripts/styles stripped); splits sentences preserving abbreviations; caches translations per doc hash + engine; exports bilingual `.md` & `.html`. |
| `PD-03` | Desktop & Mobile-ready Photo/Doc UI (`photo_doc.js`) | Header entry points (`📷`, `📄`); paste/drop/pick image with preview; MD/TXT/HTML import, layout-preserving bilingual reader, progress/cancel, export, and clickable MDict preview popover (`Open in Tab ↗`). |
| `PD-04` | Verification & Packaging | `hy-core` tests pass, `app_lib` tests pass (including `vision` & `doc_translate` suites), `check_ui.mjs` passes across `app.js` + `photo_doc.js`, and macOS Tauri release bundle builds cleanly. |
