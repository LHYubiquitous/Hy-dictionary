# Feature Plan — German Adaptation (DE ↔ ZH / EN) Across Desktop, Mobile, OCR & Browser Extension

> **Branch:** `feat/multilang-de` (worktree `.tools/wt-multilang-de`, stacked on `feat/multilang-ru-zh` `974ac8a`)  
> **Why stacked on `feat/multilang-ru-zh`:** Reuses the complete multilingual architecture (`DetectedLang`, `resolve_lang_pair`, Google Free / DeepL / MyMemory / AI / Local LLM routing, streaming Argos pack download progress bar, pure-Rust `core/src/dsl.rs` reader, and UI language pickers) with zero merge conflicts.  
> **Owned scope:** German language detection, lemmatization, translation providers & offline Argos DE packs, Apple Vision `de-DE` OCR, VLM prompt, UI target-language options (`app/ui/` + `extension/`), and optional open-source DE–ZH dictionary builder (`scripts/build_de_zh_dict.py`). Do **not** touch `miniprogram/` or `Settings → Dictionaries` open-pack store (`feat/open-dict-packs`).  
> **Guardrails:** Desktop remains offline-first (D-003); dictionary AI supplements remain strictly manual-only (D-03); zero `innerHTML` in `photo_doc.js`, `pdf_reader.js`, and `extension/src/`; never commit private or generated dictionary binaries; audit any newly added dataset/model license in `LICENSE_AUDIT.md`.

---

## 1. Key Technical Difference vs Russian (Important!)

Unlike Russian (Cyrillic script `U+0400..U+04FF`), **German shares the Latin alphabet with English**. Do **not** rely on script range alone:

- **German detection heuristic (`detect_language` in `app/src-tauri/src/translate.rs` and `detectScriptLang` / `detectTextLang` in `extension/src/{api,shared}.js`):**
  - Strong signal: German diacritics/ligature (`ä`, `ö`, `ü`, `Ä`, `Ö`, `Ü`, `ß`).
  - Secondary signal (for ASCII-only German sentences without umlauts, e.g. `"Ich habe das Buch nicht gelesen."`): score high-frequency German function words (`der`, `die`, `das`, `und`, `ist`, `sind`, `nicht`, `mit`, `auf`, `für`, `von`, `zu`, `den`, `dem`, `des`, `ein`, `eine`, `einen`, `einem`, `einer`, `ich`, `wir`, `sie`, `auch`, `aber`, `oder`, `wenn`, `dass`, `wird`, `werden`, `haben`, `sein`, `kann`, `muss`, `wurde`, `sehr`, `noch`, `schon`, `hier`, `heute`, `diese`, `dieser`, `dieses`, `durch`, `unter`, `zwischen`) vs high-frequency English stopwords (`the`, `and`, `is`, `are`, `that`, `with`, `this`, `from`, `have`, `has`, `for`, `not`, `you`, `your`, `they`, `their`, `would`, `could`, `should`, `about`, `into`, `which`).
  - Guardrail: short English loanwords with umlauts (e.g. `naïve`, `über`, `café`) or predominantly English sentences containing one German proper noun must still classify as `En`.
  - Keep exact `DetectedLang::De` routing:
    - `target == "auto"`: `De → zh`, `En → zh`, `Ru → zh`, `Zh → settings.foreign_target_lang` (now supporting `"en" | "ru" | "de"`).
    - Explicit `target == "de"`: translates `zh`/`en`/`ru` → `de`.

---

## 2. Milestones & Concrete File Touchpoints

### `DE-01` — German Script/Language Detection, Lemmatization & Lookup (`core/src/`)

- **`core/src/language.rs`:**
  - Add German normalization & candidate generation (without breaking existing English/Russian tests; exact matches always outrank inflections):
    - `ß` ↔ `ss` equivalence (`Straße` ↔ `Strasse`, `große` ↔ `grosse`, `heißt` ↔ `heisst`).
    - Umlaut ASCII fallback (`ae`/`oe`/`ue` ↔ `ä`/`ö`/`ü` only as lower-priority candidates when diacritic-free input is typed).
    - **German noun capitalization**: generate capitalized base candidate (`haus` → `Haus`) plus plural/case de-inflection (`häuser` → `Haus`, `bücher` → `Buch`, `kinder` → `Kind`, `frauen` → `Frau`, `studenten` → `Student`, `autos` → `Auto`, genitive `-s`/`-es`, dative plural `-n`).
    - **German verbs**: regular endings (`-e`, `-st`, `-t`, `-en`, `-te`, `-test`, `-ten`, `-tet`), `Partizip II` (`ge-...-t` / `ge-...-en`, e.g. `gemacht` → `machen`, `gelesen` → `lesen`), common separable-prefix `Partizip II` (`aufgemacht` → `aufmachen`, `angekommen` → `ankommen`), and high-frequency irregular/modal verbs (`sein`, `haben`, `werden`, `können`, `müssen`, `dürfen`, `sollen`, `wollen`, `mögen`, `gehen`, `kommen`, `sehen`, `geben`, `nehmen`, `sprechen`, `lesen`, `schreiben`, `fahren`, `wissen`, `denken`, `bringen`, `stehen`, `finden`, `bleiben`, `liegen`, `trinken`, `essen`, `schlafen`, `helfen`, `halten`, `lassen`, `laufen`, `tragen`, `treffen`).
    - **German adjective declensions**: `-e`, `-en`, `-er`, `-es`, `-em` (`guten`/`guter`/`gutes`/`gutem` → `gut`) + key irregular comparatives/superlatives (`besser`/`besten` → `gut`, `mehr`/`meisten` → `viel`, `größer`/`größten` → `groß`).
- **`core/src/sentence.rs`:**
  - Ensure German multi-word sentences & punctuated clauses (including German quotes `„…“` / `«…»` and abbreviations like `z. B.`, `d. h.`, `u. a.`, `Dr.`, `Nr.`, `bzw.`) classify accurately as sentences while single German words (including compound nouns like `Geschwindigkeitsbegrenzung`) stay dictionary lookups.
- **`core/src/structured.rs` & `core/src/dsl.rs`:**
  - Verify German dictionary entries (MDX & DSL, including gender tags `m`/`f`/`n`, `der`/`die`/`das`, umlaut headwords) extract cleanly into `Structured` view.

### `DE-02` — Multilingual Translation Providers & Offline Argos DE Packs (`app/src-tauri/src/`)

- **`app/src-tauri/src/translate.rs`:**
  - Add `DetectedLang::De` (`"de"`) and extend `normalize_target_lang` / `normalize_foreign_target_lang` to accept `"de"`.
  - Update all provider mappers:
    - `lang_display_name("de")` → `"German (Deutsch)"`
    - `deepl_target_lang("de")` → `"DE"` (note: DeepL supports `DE` ↔ `ZH` / `EN` / `RU` natively)
    - `mymemory_lang_code("de")` → `"de"` (`de|zh-CN`, `zh-CN|de`, `de|en`, `en|de`)
    - `google_translate_lang_pair` → `"de"`
    - `libretranslate_lang_pair` → `"de"`
    - `openai_translate_system_prompt` → `"German (Deutsch)"`
  - **Offline Argos German packs (Desktop):**
    - Verify official `https://argos-net.com/v1/` package URLs & exact version strings for `translate-de_en-*.argosmodel` and `translate-en_de-*.argosmodel` (check HTTP 200 and record in `LICENSE_AUDIT.md` / `STATUS.md`).
    - Extend `ArgosInstalledPacks` (`de_en`, `en_de`), `argos_pivot_steps` (`de ↔ en` direct, `de ↔ zh` via `en` pivot, `de ↔ ru` via `en` pivot), and the streaming download installer (`install_offline_model` / `remove_offline_model` pack selector) so users can optionally install German offline packs with the existing real-time progress bar.
- **`app/src-tauri/src/doc_translate.rs` & `app/src-tauri/src/ai.rs` & `app/src-tauri/src/bridge.rs`:**
  - Ensure sentence splitting respects German abbreviations (`z.B.`, `d.h.`, `bzw.`, `u.a.`, `ca.`, `Dr.`, `Prof.`), document/photo cache keys include `"de"`, and loopback bridge `/v1/translate` + `/v1/vision` pass `"de"` cleanly.

### `DE-03` — Photo OCR & Desktop/Mobile UI (`app/src-tauri/src/` + `app/ui/`)

- **`app/src-tauri/src/macos_vision_ocr.m`:**
  - Add `@"de-DE"` to `request.recognitionLanguages`: `@[@"en-US", @"zh-Hans", @"zh-Hant", @"ru-RU", @"de-DE"]`.
- **`app/src-tauri/src/vision.rs`:**
  - Add `"de"` target instruction (`"Translate all extracted text into natural German (Deutsch)."`) for VLM photo translation and update `"auto"` instruction to cover `EN / RU / DE → ZH` and `ZH → configured/EN`.
- **`app/ui/{index.html,app.js,photo_doc.js,pdf_reader.js,popup.html,popup.js}`:**
  - Add `DE 德语` (`value="de"`) to:
    - Sentence translation target-language selector
    - `Settings → Translation` preferred foreign target language for Chinese input
    - `Settings → Translation` Offline Argos optional language pack install/remove controls (German `DE ↔ EN/ZH`)
    - Photo Translate `#photo-lang` selector
    - Copy Popup target-language selector (if present)
  - Keep `node app/scripts/check_ui.mjs` passing with 0 missing DOM IDs and zero `innerHTML`.

### `DE-04` — Browser Extension German Support (`extension/`)

- **`extension/src/{api.js,shared.js,background.js,content.js}` + `options/` + `sidepanel/`:**
  - Add `"de"` to allowed `immersiveTargetLang` (`["auto", "zh", "en", "ru", "de"]`) and `hybridTranslatePhoto` `targetLang`.
  - Add German detection heuristic to `detectScriptLang` (or `detectTextLang`) and `resolveTranslationDirection` (`de → zh` on `auto`, `zh → de` when target is `"de"`, `de → en` when target is `"en"`).
  - Update `toMyMemoryCode("de") = "de"`, `toDeepLCode("de") = "DE"`, `langDisplayName("de") = "German (Deutsch)"`, and `isTranslatableParagraph` (`targetLang === "de"` skips already-German paragraphs).
  - Add `DE 德语` option to Options `#immersive-target`, `Aa` floating settings panel target row, and Side Panel `#photo-target-lang`.
  - Rebuild `extension/dist/{chromium,safari-webext}` + `.zip` and expand `extension/scripts/test.mjs`.

### `DE-05` — Optional Open-Source DE–ZH Dictionary Builder (`scripts/build_de_zh_dict.py`)

- Mirror `scripts/build_ru_zh_dict.py` using a verified permissively/CC-licensed open dataset (e.g. **HanDeDict** `CC BY-SA 2.0/3.0` or **kaikki.org German Wiktionary** `CC BY-SA 4.0`) to produce a local importable `.dsl`/`.dsl.dz` compatible with `core/src/dsl.rs`.
- Record exact upstream source URL and license in `LICENSE_AUDIT.md`. Keep all downloaded raw datasets and built `.dsl`/`.dsl.dz` files strictly ignored / outside Git.

---

## 3. Acceptance & Verification Checklist

| ID | Check | Requirement |
| --- | --- | --- |
| `V-01` | `core/` Rust tests | `cargo test --locked --offline --manifest-path core/Cargo.toml` passes including new German lemmatization (`ß↔ss`, noun capitalization/plurals, verb `ge-` Partizip II, irregulars, adjective endings) and German sentence splitting tests. |
| `V-02` | `app_lib` Rust tests | `cargo test --locked --offline --manifest-path app/src-tauri/Cargo.toml --lib` passes including German language detection (distinguishing DE vs EN cleanly), DeepL/MyMemory/Google/AI/Argos DE routing, and VLM `"de"` prompt tests. |
| `V-03` | macOS Apple Vision `de-DE` OCR | Live smoke test on a rendered German PNG containing `ä/ö/ü/ß` (e.g. `"Größe, Übung und Straße in München."`) recognizes exact characters cleanly. |
| `V-04` | UI & Extension checks | `node app/scripts/check_ui.mjs`, `node --check app/ui/popup.js`, `node app/scripts/test_mobile_overlays.mjs`, `node extension/scripts/build.mjs`, and `node --test extension/scripts/test.mjs` all pass (including new DE↔ZH extension tests). |
| `V-05` | Build & Status | macOS `tauri build --bundles app -- --locked --offline` succeeds; record executed commands, macOS results, and `NOT_RUN` platforms (Windows/Linux/iOS/Android) in `STATUS.md`; commit locally on `feat/multilang-de` (do not push until user requests). |
