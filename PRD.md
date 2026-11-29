# Hy-dictionary — Phase 0 scope

Baseline: [CrossPlatform_Dictionary_PRD_v0.2.md](CrossPlatform_Dictionary_PRD_v0.2.md). This file sharpens its execution criteria without changing its five fixed product decisions.

## Product acceptance for Desktop MVP

The same source tree produces Windows and macOS applications. An imported, legally held MDX and paired MDD can be indexed, searched and safely displayed offline. The search entry handles words, inflected forms, phrases, and sentences. A sentence can be translated through an explicitly enabled provider, and its original text remains available for click-through lookup. Dictionary output retains source identity and all available raw content. AI never runs automatically.

## Phase 0 exit gate

- A real, locally supplied MDX/MDD pair has been tested for metadata, exact lookup (`run`, `went`, `back out of` where present), duplicate entries, `@@@LINK` redirects, CSS/image/audio resources, corrupted-input handling, and index reopen behavior. Record unsupported cases rather than guessing.
- A small structured-entry fixture and a complex raw-entry fixture demonstrate that extraction never silently replaces the original. The fixtures must be independently redistributable; no Oxford-derived text in Git.
- A documented comparison selects a framework and parser after executable tests. Windows and macOS build smoke tests must be separately evidenced; lacking a Mac is an open gate.
- A translation provider prototype exercises English→Chinese with offline/online status, opt-in, timeout, and provider error states; costs and terms are documented.
- Security review covers untrusted dictionary HTML, resource access, archive/decompression limits, external navigation, API-key storage, and data provenance.
- Phase 1 tasks each have an owner-independent command, acceptance check, and platform result field.

Passing header inspection alone does not pass the MDX/MDD gate. Phase 1 begins only when the above gates are met or a recorded decision explicitly narrows a gate with the user's agreement.

## First-run defaults to confirm in Phase 0

Local dictionaries are enabled after import. Online translation is disabled until configured and enabled with a visible data-transfer notice. AI is disabled until manually configured and triggered. The app ships without a commercial dictionary. Missing source fields are shown as unavailable, never invented.
