# Header probe

Requires Python 3.11+ and no third-party packages. From this directory:

```sh
python -m unittest -v test_mdict_header.py
python mdict_header.py path/to/dictionary.mdx path/to/dictionary.mdd
```

The probe checks bounded UTF-16LE XML header parsing and Adler-32 integrity and prints a small metadata summary. It does **not** decode keys, records, redirects, styles or MDD resources. Do not commit sample dictionaries or copied entry text.

For the optional local streaming experiment, install `mdtta==2.0.2` in a project-local ignored `.venv`, then run `python probes/local_mdtta_probe.py <local-sample-dir>` from the repository root. The directory must contain one paired MDX/MDD stem. The script prints only counts, timings, byte lengths and short SHA-256 prefixes. It does not implement indexed lookup or safe rendering. Never run it against a sample you are not authorized to inspect, and never commit its input or extracted content.

For the pinned Rust experiment, install Rust 1.97.1 with `CARGO_HOME` and `RUSTUP_HOME` pointing inside ignored `.tools`, then run `cargo build --manifest-path probes/rust_mdict_probe/Cargo.toml --release --locked` with `CARGO_TARGET_DIR` also inside `.tools`. Run the resulting `rust_mdict_probe` executable with `<local-sample-dir> <ignored-scratch-dir> build`, followed by a separate invocation with the same paths and `verify`. The second invocation verifies and deletes the private key-index sidecar; if it fails, delete only that known sidecar from the ignored scratch directory. The probe checks exact lookup, one duplicate group, one redirect target, 100 selected queries, two damaged headers, CSS/image retrieval, and cross-process index reopening. It prints no dictionary payload or resource key.

The same executable accepts `. <ignored-scratch-dir> synthetic` to generate its own redistributable MDX and check source-change index rejection, a corrupted zlib record, and the record materialization limit. CI runs this synthetic mode only. A CI pass does not validate the private sample or its macOS behavior.
Synthetic mode also checks bounded redirect resolution for successful, missing, cyclic, over-depth and malformed targets. It creates original MDD resources and checks exact/missing lookup, corrupt resource rejection and materialized-size limits. Real-sample mode reports aggregate redirect outcomes for 100 records from the first 2,000 physical entries without printing keys or targets.

For a corpus-spanning deterministic sample, run the same executable with `<local-sample-dir> .tools redirect-audit`. It selects 512 equally spaced physical positions and reports only aggregate redirect outcomes and read errors. It does not print commercial headwords, targets, or definitions.

`redirect-audit-all` applies the same eight-hop resolver to every physical entry and emits only aggregate counts. It also distinguishes a missing direct target from a later hop and counts duplicate source headwords for missing cases. It can take over a minute on the local sample. A missing result remains an unresolved compatibility case; the mode never prints dictionary-derived text.

`resource-audit` checks every paired MDD resource and reports aggregate CSS UTF-8 status, image extension/basic signature agreement, audio count, decoded byte totals, and read errors. Its SVG signature check accepts only a leading `<svg` after whitespace; aggregate diagnostics classify other SVG-shaped text without accepting it. It does not render or print resource content.

`entry_adapter.py` is a separate Phase 0 data-contract prototype. Run `python -m unittest -v test_entry_adapter.py` from `probes`. It recognizes only the original `hy-fixture-v1` XHTML fixture schema; fields carry `dictionary-authored` provenance and source identity, while the exact raw source remains available as escaped text. The complex raw fixture, unsupported schema, extra tags, malformed input and oversized input all fall back to raw-only. This is not a general MDX HTML adapter or a browser security proof.

`raw_renderer/host.html` is a browser-only source-text fallback probe. Serve `probes` on localhost with `python -m http.server 8765 --bind 127.0.0.1 --directory probes`, then open `/raw_renderer/host.html?fixture=complex` or `?fixture=structured`. The host uses an exact fixture allowlist and assigns markup to `textContent`. It does not interpret dictionary HTML or resolve media and links. Browser observations and limits are recorded in `RESEARCH.md`.

`translation_provider.py` is an opt-in offline English→Chinese boundary. It reads text from stdin, requires `--enable`, and needs a separately installed Argos English→Chinese model and MiniSBD English model under `.tools`; neither model is committed. For an original sentence, run `"The small blue robot opened the library door." | .tools/argos-venv/Scripts/python.exe probes/translation_provider.py --enable --model-root .tools` on Windows. The result preserves source text, marks translation provenance, and returns disabled, invalid-input, missing-model, timeout, or provider-error states without exposing provider stderr. Run `python -m unittest -v test_translation_provider.py` from `probes` for dependency-free boundary tests. This is a research prototype, not a selected shipping provider; model and dependency licenses need review.

`resource_policy.py` is a same-source MDD key resolver prototype. It returns an allowlisted resource key only after rejecting external schemes, UNC paths, query/fragment, encoded traversal, double encoding, control characters and unknown source IDs. Run `python -m unittest -v test_resource_policy.py` from `probes`. The policy does not read resources, sanitize CSS/SVG, or connect to the browser renderer yet.
