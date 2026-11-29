# Hy-dictionary agent handoff

Read `PRD.md`, `ROADMAP.md`, `DECISIONS.md`, and `STATUS.md` before making changes. The original V0.2 baseline is `CrossPlatform_Dictionary_PRD_v0.2.md`.

## Fixed product decisions

1. Windows and macOS are developed and tested together.
2. Structured entries are the primary UI; preserve a safe complete raw-entry fallback.
3. AI is called only after an explicit user action, including when no dictionary result exists.
4. The repository may later become public: audit code and data licenses and protect credentials now.
5. No automatic cross-device sync in the initial release.

Phase 0 precedes full application implementation. Do not mark MDX/MDD support or dual-platform verification complete without executable evidence. Keep private dictionaries and derivative content out of Git, logs, fixtures, and generated documentation. Do not commit credentials. Record every experiment with commands, platform, sample properties, observations, and limitations in `STATUS.md` or `RESEARCH.md`.

## Work rhythm

- Start by checking Git state and the latest 5-hour Codex usage window. Stop development below 20% remaining. If the usage API fails, ask the user for the current percentage before further development.
- Work in small, reviewable branches and commits. Update `STATUS.md` at every meaningful milestone with completed work, failed checks, blockers, and the next exact task.
- Before pushing, fetch the remote and reconcile its history; this local repository was prepared while GitHub access was unavailable. Never force-push.
- Keep Windows and macOS verification separate in reports. A Windows pass is not a macOS pass.
- Preserve the data-source boundary: parser output, dictionary-authored fields, translation, and AI supplements are distinct.

## Current handoff

See `STATUS.md`. The commercial sample is in a local ignored folder. GitHub SSH and `gh` access were blocked in the current sandbox; remote state has not been verified.
