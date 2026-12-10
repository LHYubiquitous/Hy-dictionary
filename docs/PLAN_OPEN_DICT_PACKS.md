# Feature Plan — Built-in Open-Source Starter Dictionary, Multi-Format Glossary Import & Domain Dictionary Packs

> **Branch:** `feat/open-dict-packs` (worktree `.tools/wt-open-dict`)  
> **Owned scope:** `core/src/**` (new dictionary format backends + unified source trait), `app/src-tauri/src/dict_packs.rs` + dictionary catalog wiring in `lib.rs`, `Settings → Dictionaries` UI in `app/ui/{index.html,app.js,style.css}` (avoid touching `translate.rs`, `vision.rs`, `extension/`, `miniprogram/`).  
> **License guardrail (CRITICAL):** The repository may become public. **NEVER** bundle commercial MDX/MDD data. Every bundled or downloadable open-source dictionary pack must have an explicit, verified license (`MIT`, `CC BY 4.0`, `CC BY-SA 4.0`, etc.) recorded in `LICENSE_AUDIT.md` with attribution and SHA-256 checksums.

## 1. Product Scope

1. **Unified Multi-Format Dictionary Engine in `hy-core`:**
   - Keep existing `.mdx` / `.mdd` support untouched and lossless.
   - Add a lightweight, fast, pure-Rust open dictionary backend supporting:
     - **Glossary / Domain Term Lists (`.csv`, `.tsv`, `.json`):** 2–4 columns (`headword`, `translation`, `definition`, `domain_or_note`, optional `phonetic`/`pos`). Immediately searchable as a first-class dictionary source (with priority, enable/disable, Top N, alias, and structured card display). Ideal for user-curated CS / Math / ML / Medical / Legal glossaries.
     - **StarDict (`.ifo` + `.idx` + `.dict` / `.dict.dz`):** Pure-Rust reader (reusing existing `flate2` gzip/zlib support for `.dict.dz`) unlocking the large ecosystem of genuinely open-source dictionaries (ECDICT StarDict, CC-CEDICT, Wiktionary/FreeDict packs).
     - **Compact Built-in Pack Format (`.hydict.json.gz` or indexed TSV-gz):** Fast load, tiny footprint (~2–4 MB gzipped for 30k–50k core entries), zero new heavy native C dependencies (works identically on macOS, Windows, Linux, iOS, and Android).

2. **Built-in Open-Source Starter Dictionary (Out-of-the-Box Lookup):**
   - Source: **ECDICT** (`skywind3000/ECDICT`, **MIT License**, attribution preserved in `LICENSE_AUDIT.md` and Settings UI).
   - Build a reproducible build script (`scripts/build_starter_dict.py` or `.mjs`) that filters ECDICT to a clean core starter pack (~35k–50k high-frequency + Oxford 3000 + CET4/6 + IELTS + TOEFL + GRE words, gzipped <= 4 MB) and bundles it as an app resource.
   - Auto-registered on first launch as a normal source (`Hy-Core Open English-Chinese · MIT`) at lowest default priority so any user-imported MDX dictionary automatically ranks above it, and users can disable, reorder, or remove it anytime.

3. **Open-Source & Domain Dictionary Pack Center (`Settings → Dictionaries → Get Open Dictionaries`):**
   - Curated JSON manifest (embedded fallback + optional remote refresh from GitHub Releases) listing verifiable open-source packs with: `id`, `name`, `domain` (`General`, `Computer Science`, `Math & Stats`, `AI / ML`, `Medicine`, `Finance`, `Law`, `Russian-Chinese`), `entry_count`, `size_bytes`, `license`, `attribution_url`, `download_url`, `sha256`.
   - One-click **Download & Install** (verified by SHA-256 before activation, atomic staging into `app_data_dir/dictionaries/packs/<id>/`, resumable/clean rollback on error) and **Uninstall** inside `Settings → Dictionaries`.
   - Initial pack catalog targets:
     - `ecdict-full` (ECDICT Full ~770k EN→ZH, MIT)
     - `cc-cedict` (CC-CEDICT ~120k ZH→EN, CC BY-SA 4.0)
     - Domain glossaries (`cs-terms`, `math-stats`, `ml-ai`, `ru-zh-core`) built via reproducible scripts from openly licensed sources (Wiktionary/Wikidata/CC-BY-SA/MIT) with exact license notices.

## 2. Milestones & Acceptance

| ID | Milestone | Acceptance |
| --- | --- | --- |
| `OD-01` | `hy-core` CSV/TSV/JSON glossary + StarDict reader | Unit tests in `core/` verify exact/inflection/case lookup, structured output, malformed-file rejection, and cross-platform atomic persistence for `.csv`/`.tsv`/`.json` and `.ifo`/`.idx`/`.dict.dz`. |
| `OD-02` | Built-in MIT starter dictionary (ECDICT core) | Reproducible pack builder + `LICENSE_AUDIT.md` entry; fresh app launch with zero user MDX files returns real structured bilingual entries for `run`, `algorithm`, `ephemeral`; user MDX ranks higher by default. |
| `OD-03` | Open Dictionary Pack Center (`dict_packs.rs` + UI) | Settings UI lists available general & domain packs with license/size badges, downloads with progress & SHA-256 verification, registers into catalog, and cleanly uninstalls. |
| `OD-04` | Verification | `cargo test` in `core/` and `app/src-tauri/`, `node app/scripts/check_ui.mjs`, and macOS bundle build pass; zero commercial dictionary data tracked in Git. |
