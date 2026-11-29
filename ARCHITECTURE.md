# Architecture draft

The core transports typed results; it never assumes that HTML implies a structured sense model.

```text
Search UI → Query router → Dictionary catalog → MDict reader → Source records
          ↘ Translation provider (explicitly enabled)     ↓
             ↘ AI provider (explicit button only)     Result assembler
                                                        ↓
                                          Structured UI + safe raw fallback
```

## Data contracts

- `Query`: original text, requested mode (`auto|word|phrase|sentence`), optional sentence context, cancellation token.
- `SourceRecord`: dictionary ID, stable source entry key and ordinal, source path identity, original raw markup reference, redirect target, resource namespace, load status.
- `Entry`: source record reference, headword, array of POS groups and senses, pronunciations, examples, related expressions, provenance per field, extraction confidence. An empty structured body is valid when only raw is reliable.
- `Translation`: input, language pair, provider ID, translated text, provenance, consent status, errors.
- `AISupplement`: task ID, model/provider, generated fields and validation errors. It is never merged into dictionary-authored `Sense` fields.
- `Result`: source groups in user priority order; lookup membership and display membership remain separate. Hidden sections remain in storage.

## Boundaries

1. Import opens user-selected paths and creates a catalog row; parser/index runs off the UI thread. A changed size/mtime prompts index verification; a content fingerprint guards stale indexes.
2. Parser treats the dictionary as untrusted binary: bounded header, block size, decompression ratio, count, recursion and redirect depth. Distinct duplicate key ordinals stay addressable.
3. Adapter extracts fields only for a known schema with test coverage. Every record retains raw payload access. Unknown schemas show raw content without claiming sense completeness.
4. Raw renderer uses an isolated document context with no script execution, no arbitrary network or local-file access, constrained CSS and app-mediated `dict-resource:`/internal links. Resource paths are normalized within that dictionary and MIME checked. External links need an explicit action.
5. Translation is a separate provider. Online providers start disabled; requests are cancelled on query replacement and never logged with text by default. An offline implementation may be offered after model size/license checks.
6. AI configuration and credentials are stored through OS secret storage; user action alone opens the AI task path. Structured output is validated before rendering.

## Storage

SQLite is a candidate for catalog/index/cache. Persist source ID, file fingerprint, parser/index schema version and per-entry ordinals. Keep raw dictionary bytes in user-owned files; do not copy a commercial corpus into the application database or repository. Exported configuration excludes keys and dictionary bytes.

## Failure states

`missing_file`, `invalid_header`, `unsupported_variant`, `corrupt_block`, `resource_missing`, `index_stale`, `no_match`, `provider_disabled`, `offline`, `timeout`, `malformed_response`. Errors are scoped by source so one failing dictionary does not prevent others from returning.
