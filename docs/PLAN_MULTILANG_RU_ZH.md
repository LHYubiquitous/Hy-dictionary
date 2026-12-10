# Feature Plan — Multilingual Translation & OCR (Priority: Russian ↔ Chinese)

> **Branch:** `feat/multilang-ru-zh` (worktree `.tools/wt-multilang`)  
> **Owned scope:** `app/src-tauri/src/translate.rs`, `app/src-tauri/src/vision.rs`, `app/src-tauri/src/macos_vision_ocr.m`, `core/src/sentence.rs`, language-selection UI controls in `app/ui/{index.html,app.js,photo_doc.js,popup.js}` (avoid touching `Settings → Dictionaries` and `core/src/catalog.rs` owned by Track 3).  
> **Guardrails:** Desktop remains offline-first by default (D-003); AI stays manual-only for dictionary supplements (D-03); keep Windows, macOS, Linux, iOS, and Android compiling cleanly; audit any new dependency/model licenses in `LICENSE_AUDIT.md`.

## 1. Product Scope

1. **Unified Language Detection & Target Language Model (`translate.rs`, `core/src/sentence.rs`):**
   - Replace binary `is_primarily_chinese(text)` routing with a clean `DetectedLang` (`Zh`, `En`, `Ru`, `Other`) using Unicode script ratios (CJK `\u{4E00}..\u{9FFF}`, Cyrillic `\u{0400}..\u{04FF}`, Latin).
   - Add persistent `default_target_lang` / `foreign_target_lang` in `TranslationSettings` (default: Chinese ↔ English; user-switchable to **Russian `ru`** and extensible to `ja` / `ko` / `fr` / `de` / `es`).
   - Auto-routing rule when `target_lang == "auto"`:
     - Detected `Ru` → translate to `Zh` (Simplified Chinese).
     - Detected `En` → translate to `Zh`.
     - Detected `Zh` → translate to configured foreign target (`en` by default, or `ru` when user selects `ZH ↔ RU` mode).
   - Explicit target override (`zh` / `en` / `ru`) works in Sentence panel, Photo Translate, Document/PDF Translate, and Copy Popup.
   - Update `core/src/sentence.rs` (`is_sentence_query`) to recognize Cyrillic multi-word sentences cleanly while keeping single Russian words as dictionary lookups.

2. **Translation Providers (RU ↔ ZH / EN):**
   - **DeepL API:** map `zh` → `ZH`, `en` → `EN`, `ru` → `RU` (auto-detect source language).
   - **MyMemory:** map `langpair` dynamically (`ru|zh-CN`, `zh-CN|ru`, `en|zh-CN`, `zh-CN|en`, `ru|en`, `en|ru`).
   - **AI Profile (Reuse) & Local LLM (Ollama/LM Studio):** parameterize system prompt with detected source & target language names (`Simplified Chinese`, `English`, `Russian (Русский)`).
   - **Offline Argos (Desktop):** extend offline package manager in `translate.rs` & `Settings → Translation` to optionally install `translate-ru_en-1_9.argosmodel` and `translate-en_ru-1_9.argosmodel` (verifying official `argos-net.com` URLs + license terms). Argos natively supports offline pivot translation `ru → en → zh` and `zh → en → ru` with zero internet access once installed.

3. **Photo OCR & VLM (Russian Support):**
   - **macOS / iOS Apple Vision (`macos_vision_ocr.m`):** add `@"ru-RU"` to `request.recognitionLanguages` alongside `@"en-US"`, `@"zh-Hans"`, `@"zh-Hant"`.
   - **Windows WinRT OCR (`vision.rs`):** verify user-profile language fallback picks installed Russian/English/Chinese OCR packs cleanly.
   - **VLM Photo Translate (`vision.rs`, `photo_doc.js`):** add `<option value="ru">→ Русский (俄语)</option>` to `#photo-lang` and pass explicit target instructions for Russian.

4. **UI Integration (`app/ui/`):**
   - Add compact target-language selector (`Auto` / `→ 中文` / `→ EN` / `→ RU 俄语`) in Sentence translation bar, `Settings → Translation` (preferred foreign language for Chinese input), and Photo Translate (`#photo-lang`).
   - Ensure translation cache keys include resolved `(src, tgt)` so switching target language never returns stale cached results.

## 2. Milestones & Acceptance

| ID | Milestone | Acceptance |
| --- | --- | --- |
| `ML-01` | Script detection & multilingual routing (`translate.rs`, `core/src/sentence.rs`) | Unit tests cover Cyrillic/CJK/Latin detection, `RU→ZH`, `ZH→RU`, `RU→EN`, cache-key isolation, and Russian sentence vs single-word classification. |
| `ML-02` | Providers + offline Argos RU pack support | DeepL, MyMemory, AI Profile, Local LLM, and Argos pivot script generate correct language pairs; Argos status reports EN↔ZH and optional RU packs independently. |
| `ML-03` | Apple Vision `ru-RU` OCR + UI selectors | `macos_vision_ocr.m` compiles and recognizes rendered Cyrillic PNG text on macOS; `#photo-lang` and Sentence/Settings language pickers pass `check_ui.mjs`. |
| `ML-04` | Verification | `cargo test` in `core/` and `app/src-tauri/`, `node app/scripts/check_ui.mjs`, and macOS `tauri build --bundles app` pass; Windows/Mobile status explicitly noted in `STATUS.md`. |
