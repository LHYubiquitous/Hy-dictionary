#!/usr/bin/env bash
set -euo pipefail

# Verify macOS .app or .dmg code signature integrity for Hy-dictionary.
# Prevents shipping a linker-only bundle with unbound Info.plist or missing Sealed Resources.

usage() {
  cat <<'EOF'
Usage:
  verify_macos_bundle.sh --app <path/to/Hy-dictionary.app> [--expected-id <id>] [--require-notarized]
  verify_macos_bundle.sh --dmg <path/to/Hy-dictionary.dmg> [--app-name <Hy-dictionary.app>] [--expected-id <id>] [--require-notarized]
EOF
}

APP_PATH=""
DMG_PATH=""
APP_NAME="Hy-dictionary.app"
EXPECTED_ID="dev.hy.dictionary"
REQUIRE_NOTARIZED=0
MOUNT_DIR=""

while [ "$#" -gt 0 ]; do
  case "$1" in
    --app)
      APP_PATH="${2:-}"
      shift 2
      ;;
    --dmg)
      DMG_PATH="${2:-}"
      shift 2
      ;;
    --app-name)
      APP_NAME="${2:-}"
      shift 2
      ;;
    --expected-id)
      EXPECTED_ID="${2:-}"
      shift 2
      ;;
    --require-notarized)
      REQUIRE_NOTARIZED=1
      shift
      ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown argument: $1" >&2
      usage >&2
      exit 2
      ;;
  esac
done

if [ -z "$APP_PATH" ] && [ -z "$DMG_PATH" ]; then
  echo "Error: specify --app or --dmg." >&2
  usage >&2
  exit 2
fi

if [ -n "$APP_PATH" ] && [ -n "$DMG_PATH" ]; then
  echo "Error: specify only one of --app or --dmg." >&2
  exit 2
fi

cleanup() {
  if [ -n "$MOUNT_DIR" ] && [ -d "$MOUNT_DIR" ]; then
    hdiutil detach "$MOUNT_DIR" -quiet >/dev/null 2>&1 || hdiutil detach "$MOUNT_DIR" -force -quiet >/dev/null 2>&1 || true
    rmdir "$MOUNT_DIR" >/dev/null 2>&1 || true
  fi
}
trap cleanup EXIT

if [ -n "$DMG_PATH" ]; then
  if [ ! -f "$DMG_PATH" ]; then
    echo "Error: DMG not found: $DMG_PATH" >&2
    exit 1
  fi
  echo "Verifying DMG integrity: $DMG_PATH"
  hdiutil verify "$DMG_PATH"

  MOUNT_DIR="$(mktemp -d "${TMPDIR:-/tmp}/hy-dmg-verify.XXXXXX")"
  hdiutil attach "$DMG_PATH" -nobrowse -readonly -mountpoint "$MOUNT_DIR" -quiet
  APP_PATH="$MOUNT_DIR/$APP_NAME"
fi

if [ ! -d "$APP_PATH" ]; then
  echo "Error: app bundle not found: $APP_PATH" >&2
  exit 1
fi

echo "Verifying code signature: $APP_PATH"
codesign --verify --deep --strict --verbose=4 "$APP_PATH"

SIGN_INFO="$(codesign -dvvv "$APP_PATH" 2>&1)"
echo "$SIGN_INFO"

if ! printf '%s\n' "$SIGN_INFO" | grep -Fq "Identifier=$EXPECTED_ID"; then
  echo "Error: expected Identifier=$EXPECTED_ID in codesign output." >&2
  exit 1
fi

if printf '%s\n' "$SIGN_INFO" | grep -Fq "linker-signed"; then
  echo "Error: bundle is still linker-signed instead of properly bundle-signed." >&2
  exit 1
fi

if printf '%s\n' "$SIGN_INFO" | grep -Fq "Info.plist=not bound"; then
  echo "Error: Info.plist is not bound in code signature." >&2
  exit 1
fi

if ! printf '%s\n' "$SIGN_INFO" | grep -Fq "Sealed Resources version="; then
  echo "Error: Sealed Resources missing from code signature." >&2
  exit 1
fi

if [ "$REQUIRE_NOTARIZED" -eq 1 ]; then
  echo "Verifying Gatekeeper & notarization status..."
  spctl --assess --type execute --verbose=4 "$APP_PATH"
  if [ -n "$DMG_PATH" ]; then
    xcrun stapler validate "$DMG_PATH"
  else
    xcrun stapler validate "$APP_PATH"
  fi
fi

echo "OK: macOS bundle signature verified ($EXPECTED_ID)."
