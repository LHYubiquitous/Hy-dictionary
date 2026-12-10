# Feature Plan — Browser Extension Page Adaptation (EdStem/Iframe/Shadow DOM), Bilingual Style Customization & RU↔ZH Support

> **Branch:** `feat/ext-edstem-styles` (worktree `.tools/wt-ext-edstem`)  
> **Owned scope (zero-conflict boundary):** `extension/**` only (do not edit `core/`, `app/`, or `miniprogram/`).  
> **Guardrails:** Zero `innerHTML` anywhere in `extension/src/`; closed Shadow DOM (`mode: "closed"`) for extension UI; zero direct `fetch` in content scripts (route all network calls via `background.js`); dictionary `Ask AI` stays strictly manual-only (D-03).

## 1. Problems Solved

1. **Embedded & modern SPA page compatibility (EdStem `edstem.org`, Canvas/LTI, Docs, Web Components):**
   - Add `"all_frames": true` and `"match_about_blank": true` to `extension/manifest.json` so `content.js` runs inside embedded `<iframe>`s (slides, problem frames, code/doc embeds, `srcdoc`/`about:blank`).
   - Show the floating `Aa` ball and toast **only in the top frame** (`window === window.top`); keep selection lookup working inside every frame, and coordinate full-page translate/restore across **all frames in the active tab** via `background.js` (`chrome.tabs.sendMessage` / frame broadcast) + `window.postMessage` fallback.
   - Upgrade `collectPageBlocks()` to:
     - Traverse open Shadow DOM roots (`node.shadowRoot`).
     - Handle `display: contents` wrappers without discarding descendants due to zero bounding rect.
     - Preserve direct text nodes in mixed containers (blocks containing both direct prose text and child block elements) by wrapping/targeting cleanly or translating inline prose runs rather than dropping them.
     - Cleanly strip duplicate KaTeX/MathJax hidden MathML text (`extractCleanBlockText` removes `.katex-mathml`, `.MJX_Assistive_MathML`, `mjx-assistive-mml`, `annotation`) so math-heavy pages (EdStem/Wikipedia/arXiv) extract clean readable text.
     - Keep `MutationObserver` active even when the initial scan finds 0 blocks (for async-rendered SPAs and top frames whose main content lives in iframes).
     - Support nested scrollable panes (like EdStem's split dashboard/thread scroll container) cleanly with `IntersectionObserver` + eager translation for visible/newly mutated blocks.

2. **Bilingual Translation Display Customization (live-applied, no re-translation needed):**
   - Persist `immersiveStyle` preferences in `chrome.storage.local` (synced via `HY_GET_PUBLIC_CONFIG` / `HY_UPDATE_UI_PREFS` and live `storage.onChanged`):
     - `preset`: `"left-bar"` (default) | `"plain"` (borderless clean text) | `"card"` (soft tinted background card) | `"underline"` (subtle dashed/dotted accent underline) | `"blur-hover"` (learning mode: blurred until hover)
     - `fontFamily`: `"inherit"` | `"sans"` | `"serif"` | `"mono"`
     - `fontSize`: number percentage `80`..`130` (default `95`)
     - `color`: `"auto"` | `"crimson"` (`#7e1322`) | `"blue"` (`#2563eb`) | `"green"` (`#15803d`) | `"amber"` (`#b45309`) | `"muted"` | `"custom"` + `customColor` (`#rrggbb`)
     - `opacity`: `60`..`100` (default `92`)
   - Expose full controls + live preview in **Options (`extension/src/options/`)** AND quick controls (preset, font size `A−`/`A+`, color swatches) inside the **`Aa` floating mini-settings panel** in `content.js`.
   - Changing any style immediately updates all injected `[data-hy-tr-block="1"]` elements across all frames without re-calling translation APIs.

3. **Russian ↔ Chinese (`RU ↔ ZH`) & Multilingual Support in Extension:**
   - Add Cyrillic script detection (`isPrimarilyRussian` / `detectScriptLang`) in `shared.js` and `api.js`.
   - Extend target language options (`auto`, `zh`, `en`, `ru`) across Options, Popup, Side Panel (including Photo Translate), and `Aa` floating settings panel.
   - Update `translateStandalone` (MyMemory `ru|zh-CN` / `zh-CN|ru`, DeepL `RU` / `ZH`, AI/Custom prompts) and `isTranslatableParagraph` so Russian paragraphs are properly detected and translated to Chinese (and Chinese to Russian when `targetLang === "ru"`).

## 2. Milestones & Acceptance

| ID | Milestone | Acceptance |
| --- | --- | --- |
| `EX-01` | Multi-frame + Shadow DOM + EdStem/KaTeX DOM collector | `manifest.json` enables `all_frames` + `match_about_blank`; `background.js` fans out toggle/status across all frames; unit tests verify open Shadow DOM, `display: contents`, KaTeX hidden MathML stripping, mixed text+block nodes, and SPA late-arrival blocks. |
| `EX-02` | Live bilingual style customization | `immersiveStyle` persists and live-updates `[data-hy-tr-block="1"]` for all 5 presets (`left-bar`, `plain`, `card`, `underline`, `blur-hover`), font family, font size (`80%..130%`), and color swatches/custom hex in both Options and `Aa` panel. |
| `EX-03` | Russian ↔ Chinese extension support | Cyrillic detection + `ru` target option across `api.js`, `shared.js`, `content.js`, `options`, `sidepanel`; unit tests verify RU→ZH and ZH→RU routing for MyMemory, DeepL, and AI standalone providers. |
| `EX-04` | Build & test verification | `node extension/scripts/build.mjs` succeeds (Chromium unpacked + `.zip` + Safari WebExt); `node --test extension/scripts/test.mjs` passes 100% including zero-`innerHTML` security audit. |
