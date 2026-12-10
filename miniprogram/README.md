# Hy-dictionary — WeChat Mini Program (Route A: CloudBase / 免域名)

Hy-dictionary's WeChat Mini Program edition built on **WeChat CloudBase (微信云开发)** so **no ICP-registered custom domain is required**.

## Architecture & Guardrails

- **Main package size:** Strictly `<= 2 MB` (actual footprint ~55 KB including brand icons and `<150 KB` offline `starter_sample.json`). No commercial `.mdx` / `.mdd` files are bundled.
- **Zero client-side third-party API calls:** Client pages never call `wx.request` to external providers. All external translation and VLM calls run strictly inside CloudBase cloud functions (`cloudfunctions/`).
- **Secrets strictly in CloudBase env vars:** API keys (`DEEPL_API_KEY`, `TENCENT_SECRET_ID`, `TENCENT_SECRET_KEY`, `AI_API_KEY`, etc.) are never hardcoded or committed to Git.
- **Manual-only AI (D-03):** Searching a word or hitting an empty result never auto-invokes AI. AI Supplement runs only after an explicit tap on **Ask AI**, displays `AI Supplement · Not dictionary text`, and can be toggled off server-side via `ENABLE_AI_SUPPLEMENT=false` for WeChat public review compliance.
- **Open-source dictionary licensing:** Cloud DB collections are designed strictly for openly licensed datasets (**ECDICT · MIT**, **CC-CEDICT · CC BY-SA 4.0**, and openly licensed domain CSV glossaries) with attribution shown in the UI.

## Directory Layout

```text
miniprogram/
├── project.config.json            # WeChat DevTools config (replace YOUR_WECHAT_APPID)
├── cloudfunctions/
│   ├── dictLookup/                # Cloud DB lookup (ECDICT / CC-CEDICT / domain) + manual-only Ask AI
│   ├── translateText/             # EN / RU / ZH translation (DeepL / Tencent TMT / MyMemory / AI)
│   └── photoTranslate/            # Compressed photo base64/fileID -> VLM bilingual segments
├── miniprogram/
│   ├── app.js / app.json / app.wxss
│   ├── assets/                    # Brand logo & tabBar PNG icons
│   ├── data/starter_sample.json   # Compact offline starter sample for instant local demo
│   ├── utils/                     # lang.js, storage.js, cloud.js
│   └── pages/
│       ├── index/                 # Search (EN ↔ ZH, RU ↔ ZH) + structured/raw cards + manual Ask AI
│       ├── photo/                 # Auto-translate on capture/pick + Bilingual|Source|Translation + tap lookup
│       ├── history/               # Local search history & saved vocabulary list
│       └── settings/              # Target language, provider, font size, AI toggle, CloudBase status
├── scripts/
│   ├── convert_ecdict_to_jsonl.mjs # Converts ECDICT / CC-CEDICT / CSV glossaries to CloudBase JSONL
│   └── verify_package.mjs          # Validates package size, JSON configs, syntax & guardrails
└── tests/                         # Local Node unit tests (`node --test`)
```

---

## Step 1: Import into WeChat DevTools (Instant Local Demo)

1. Install and open **WeChat DevTools (微信开发者工具)**.
2. Click **Import Project (导入项目)** and select the `miniprogram/` directory (the folder containing `project.config.json`).
3. Replace `YOUR_WECHAT_APPID` in `project.config.json` (or in DevTools Project Settings) with your Mini Program AppID (or use **Test Account / 测试号** for local preview).
4. Even before enabling CloudBase, you can immediately search sample words (`run`, `went`, `back out of`, `algorithm`, `ephemeral`, `словарь`, `алгоритм`, `算法`) powered by the built-in offline `starter_sample.json`.

---

## Step 2: Create CloudBase Environment & Deploy Cloud Functions

1. In WeChat DevTools toolbar, click **CloudBase (云开发)** and create a CloudBase environment (e.g. `hy-dict-prod-xxxx`).
2. Copy your **Environment ID (环境 ID)**:
   - Either paste it in the Mini Program's **Settings → CloudBase Environment ID** for quick testing, or set `DEFAULT_CLOUD_ENV` in `miniprogram/miniprogram/app.js` before publishing.
3. Right-click each folder inside `cloudfunctions/` and choose **Upload and Deploy: Install dependencies in the cloud (上传并部署：云端安装依赖)**:
   - `cloudfunctions/dictLookup`
   - `cloudfunctions/translateText`
   - `cloudfunctions/photoTranslate`
4. Open **Settings → Test CloudBase Connection** inside the Mini Program simulator; status should switch to **Connected**.

---

## Step 3: Configure CloudBase Environment Variables (Secrets)

In the **CloudBase Console → Cloud Functions → Function Configuration → Environment Variables**, configure the following keys (never commit real keys to Git):

| Cloud Function | Variable | Required? | Description |
| --- | --- | --- | --- |
| `translateText` | `DEEPL_API_KEY` | Optional | DeepL Free (`...:fx`) or Pro API key; auto-detects Free vs Pro endpoint. |
| `translateText` | `TENCENT_SECRET_ID` / `TENCENT_SECRET_KEY` | Optional | Tencent Cloud Machine Translation (TMT) credentials (`TENCENT_REGION` defaults to `ap-guangzhou`). |
| `translateText` | `MYMEMORY_EMAIL` | Optional | Contact email for higher MyMemory free daily quota (works without key as fallback). |
| `translateText` | `AI_BASE_URL` / `AI_API_KEY` / `AI_MODEL` | Optional | OpenAI-compatible endpoint if user selects `AI Model` provider. |
| `dictLookup` | `AI_BASE_URL` / `AI_API_KEY` / `AI_MODEL` | Optional | OpenAI-compatible endpoint used **only** when user taps **Ask AI**. |
| `dictLookup` | `ENABLE_AI_SUPPLEMENT` | Optional | Set `false` to disable server-side **Ask AI** completely (recommended if WeChat public review restricts AIGC for personal accounts). |
| `dictLookup` | `DICT_COLLECTION_ECDICT` / `DICT_COLLECTION_CEDICT` / `DICT_COLLECTION_DOMAIN` | Optional | Override default Cloud DB collection names (`dict_ecdict`, `dict_cedict`, `dict_domain`). |
| `photoTranslate` | `VLM_BASE_URL` / `VLM_API_KEY` / `VLM_MODEL` | Required for Photo | Vision-capable OpenAI-compatible model (falls back to `AI_BASE_URL` / `AI_API_KEY` / `AI_MODEL` if unset). |
| `photoTranslate` | `ENABLE_PHOTO_VLM` | Optional | Set `false` to disable Photo VLM cleanly server-side. |

> **Timeout recommendation:** In CloudBase Console, set function timeout to **20s** for `dictLookup` / `translateText` and **45s** for `photoTranslate`.

---

## Step 4: Convert & Import Open-Source Dictionaries (ECDICT / CC-CEDICT) into Cloud DB

All dictionary data imported to CloudBase must be openly licensed. Never upload commercial MDX/MDD derivatives.

### 4.1 Convert ECDICT (MIT) to CloudBase JSONL

Download `ecdict.csv` from `skywind3000/ECDICT` (MIT License) locally (outside Git), then run:

```bash
cd miniprogram

# Core exam + high-frequency subset (faster import, smaller Cloud DB storage):
node scripts/convert_ecdict_to_jsonl.mjs \
  --format ecdict \
  --input /path/to/ecdict.csv \
  --output /tmp/dict_ecdict_core.jsonl \
  --tags-only

# Or full ~770k ECDICT:
node scripts/convert_ecdict_to_jsonl.mjs \
  --format ecdict \
  --input /path/to/ecdict.csv \
  --output /tmp/dict_ecdict_full.jsonl
```

### 4.2 Convert CC-CEDICT (CC BY-SA 4.0) or Domain CSV Glossaries

```bash
# CC-CEDICT (cedict_ts.u8)
node scripts/convert_ecdict_to_jsonl.mjs \
  --format cedict \
  --input /path/to/cedict_ts.u8 \
  --output /tmp/dict_cedict.jsonl

# Domain glossary CSV (columns: headword,translation,definition,domain,phonetic,pos)
node scripts/convert_ecdict_to_jsonl.mjs \
  --format glossary \
  --input /path/to/cs_terms.csv \
  --output /tmp/dict_domain.jsonl \
  --source "CS Open Glossary" \
  --license "MIT"
```

### 4.3 Import into CloudBase Database & Create Indexes

1. Open **CloudBase Console → Database (数据库)** and create collections:
   - `dict_ecdict`
   - `dict_cedict`
   - `dict_domain`
2. For each collection, click **Import (导入)**, select **JSON Lines (JSON Lines / `.jsonl`)**, and upload the generated file.
3. **Critical for fast lookup (<100 ms):** Open **Index Management (索引管理)** on each collection and add a non-unique ascending index on:
   - `word_lower` (ascending)
   - `word` (ascending)
4. Set collection permission to **Cloud Function Only (仅创建者及云函数可读写)** so client devices cannot dump the database directly.

---

## Step 5: Testing on iPhone & Android WeChat (体验版 / Experience Version)

1. Run local automated tests and package guardrails before upload:
   ```bash
   cd miniprogram
   node --test tests/*.test.mjs
   node scripts/verify_package.mjs
   ```
2. In WeChat DevTools, click **Upload (上传)** with a version tag (e.g. `0.1.0`).
3. Log in to [WeChat Mini Program Admin Console (mp.weixin.qq.com)](https://mp.weixin.qq.com/):
   - Go to **Management → Version Management (版本管理)**.
   - Promote the uploaded development version to **Experience Version (体验版)**.
   - Add test accounts under **Member Management → Experience Members (体验成员)**.
4. Scan the Experience Version QR code on both **iPhone** and **Android** WeChat and verify:
   - [ ] **Search (`EN ↔ ZH`, `RU ↔ ZH`)**: word lookup (`run`, `went`, `back out of`, `словарь`), `Structured | Raw` toggle, Star/Save to Vocabulary, sentence bilingual translation + tap-to-lookup.
   - [ ] **Manual-only AI (D-03)**: searching an unknown word does **not** trigger AI; tapping **Ask AI** calls CloudBase and displays `AI Supplement · Not dictionary text`.
   - [ ] **Photo Translate**: **Take Photo** & **Choose Album** both compress via Canvas 2D and auto-translate immediately; switching target language (`Auto / 中文 / EN / RU`) auto-refreshes; `Bilingual | Source | Translation` toggle, tap-to-lookup bottom sheet, and Copy all work.
   - [ ] **History & Settings**: history persists across restart, font size (`Small / Medium / Large`) updates all tabs, and CloudBase connection check reports **Connected**.

### Public WeChat Review & Privacy Guide Note

- **Privacy Declaration (`用户隐私保护指引`):** In `mp.weixin.qq.com → Settings → Service Content Declaration`, declare **Album / Camera (`选中的照片或视频信息`)** (for `wx.chooseMedia` in Photo Translate) and **Clipboard (`剪切板`)** (for Copy buttons), otherwise real-device Experience / Release builds may block `wx.chooseMedia`.
- **Personal vs Enterprise AIGC Review:** Personal WeChat Mini Program accounts may face review restrictions on generative AI features. If submitting for public review without enterprise AIGC qualification:
  - Set `ENABLE_AI_SUPPLEMENT=false` in `dictLookup` CloudBase env vars (the client automatically hides the **Ask AI** card based on the server flag).
  - Optionally set `ENABLE_PHOTO_VLM=false` in `photoTranslate` or switch to standard OCR + machine translation.
