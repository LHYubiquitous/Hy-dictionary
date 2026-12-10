# Feature Plan — WeChat Mini Program (Route A: WeChat CloudBase / 免域名)

> **Branch:** `feat/wechat-miniprogram` (worktree `.tools/wt-miniprogram`)  
> **Owned scope (zero-conflict boundary):** `miniprogram/**` only (do not edit `core/`, `app/`, or `extension/`).  
> **Chosen architecture (confirmed 2026-12-10):** **Route A — WeChat CloudBase (微信云开发)** so zero ICP-registered domain is required; cloud functions handle full open-source dictionary lookup, multilingual translation (EN/RU/ZH), and optional VLM photo translation.

## 1. Platform Constraints & Guardrails

- **Package size budget:** Main package strictly **<= 2 MB** (subpackages total <= 20 MB). No bundled commercial MDX/MDD files.
- **No direct third-party API calls from client:** All external translation / VLM API calls run exclusively inside CloudBase cloud functions (`cloudfunctions/`), with API keys stored strictly in CloudBase environment variables (never hardcoded or committed to Git).
- **Manual-only AI (D-03):** Dictionary lookup never auto-invokes AI; AI Supplement runs only after explicit tap on `Ask AI` (and can be feature-flagged off for public WeChat review compliance).
- **Open-source data licensing:** Cloud database dictionary collections use strictly MIT / CC-licensed open datasets (ECDICT MIT, CC-CEDICT CC BY-SA 4.0, domain CSV glossaries) with visible attribution.

## 2. Project Structure (`miniprogram/`)

```text
miniprogram/
├── project.config.json          # WeChat DevTools config (placeholder AppID, CloudBase root)
├── cloudfunctions/
│   ├── dictLookup/              # Cloud DB lookup (ECDICT + domain packs) + fallback formatting
│   ├── translateText/           # Multilingual EN/RU/ZH translation (DeepL / MyMemory / Tencent TMT / AI)
│   └── photoTranslate/          # Accepts compressed image fileID/base64 -> OCR/VLM bilingual segments
├── miniprogram/
│   ├── app.js / app.json / app.wxss   # CloudBase init, brand crimson theme (#7E1322), tabBar
│   ├── utils/
│   │   ├── lang.js              # Script detection (CJK / Cyrillic / Latin) & shared formatting
│   │   └── storage.js           # Local search history & user language/style prefs
│   ├── pages/
│   │   ├── index/               # Search word / phrase / sentence (EN ↔ ZH, RU ↔ ZH) + structured cards + manual Ask AI
│   │   ├── photo/               # wx.chooseMedia camera/album -> auto-translate on upload -> bilingual view + tap-to-lookup
│   │   ├── history/             # Local history & saved vocabulary list
│   │   └── settings/            # Target language (EN/RU/ZH), translation provider, display font size, CloudBase status
│   └── data/
│       └── starter_sample.json  # Tiny (<150 KB) offline fallback word sample for instant local demo
└── README.md                    # Step-by-step WeChat DevTools import, CloudBase setup, env vars & ECDICT DB import guide
```

## 3. Milestones & Acceptance

| ID | Milestone | Acceptance |
| --- | --- | --- |
| `WX-01` | Mini Program scaffold + CloudBase config | Valid `app.json` / `project.config.json` / tabBar pages (`Search`, `Photo`, `History`, `Settings`) with Hy-dictionary crimson design system and offline starter fallback. |
| `WX-02` | Search & Multilingual Translation (`EN/RU/ZH`) | `pages/index` handles word lookup + sentence bilingual translation + manual-only `Ask AI`; `cloudfunctions/dictLookup` & `translateText` unit-tested locally in Node (`node --test`). |
| `WX-03` | Auto-Translate Photo Page | `pages/photo` uses `wx.chooseMedia` + canvas compression, auto-translates immediately on pick/capture, auto-refreshes on target language switch, and supports `Bilingual | Source | Translation` + copy. |
| `WX-04` | CloudBase deployment & testing docs | `miniprogram/README.md` documents CloudBase env creation, env-var secrets (`DEEPL_API_KEY`, `AI_BASE_URL`, `AI_API_KEY`, `AI_MODEL`), ECDICT JSONL import into Cloud DB, and Experience-version testing on iPhone/Android WeChat. |
