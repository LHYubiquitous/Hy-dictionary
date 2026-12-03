# Brand Icon Assets (`logo_a2`)

Original, name-agnostic structured-entry icon (`Word → Sentence → Translation`). Safe for future project renames and public repository publication.

## Visual Specification & Color Tokens

- **Primary gradient (deep burgundy)**:
  - Top: `#7E1322` (`--brand-top`)
  - Bottom: `#4D0913` (`--brand-bottom`)
- **Foreground hierarchy**:
  - Primary (`Aa`, headword, sentence line): `#FFFFFF` (`--brand-fg`)
  - Secondary (phonetic/meta label, translation block): `rgba(255, 255, 255, 0.5)` (`--brand-fg-muted`)

## Directory Layout

- `logo_a2/macos/`: Apple HIG `824×824` squircle with subtle drop shadow (`AppIcon.icns`, `AppIcon_1024.png`, `AppIcon.iconset/`). Bound to `app/src-tauri/icons/icon.icns`.
- `logo_a2/windows/`: `940×940` full taskbar ratio, transparent background, no outer shadow (`AppIcon.ico` containing `16/32/48/64/128/256`, `AppIcon_1024.png`). Bound to `app/src-tauri/icons/icon.ico` and Windows Store `Square*Logo.png` / `StoreLogo.png`.
- `logo_a2/png/`: Transparent-background full-bleed PNGs (`16`–`1024`). Used for window/tray/WebView/About/Favicon (`app/ui/assets/logo-{32,128,256}.png`, `app/src-tauri/icons/{32x32,128x128,128x128@2x,icon}.png`).
- `logo_a2/logo_a2.svg`: `1024×1024` vector source. **Cross-platform note**: `Aa` is a `<text>` node referencing `Avenir Next Bold`. Always use the pre-rendered PNG/ICO files on Windows WebView/browsers (or convert text to outlines before SVG rendering).
