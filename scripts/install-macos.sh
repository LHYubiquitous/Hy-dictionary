#!/bin/sh
set -eu

# Hy-dictionary macOS (Apple Silicon) one-line installer.
# Downloads the official GitHub Release DMG via curl (avoiding browser quarantine),
# verifies SHA-256 against SHA256SUMS.txt, and installs Hy-dictionary.app cleanly.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/LHYubiquitous/Hy-dictionary/main/scripts/install-macos.sh | sh
#
# Optional environment variables:
#   HY_VERSION=v0.1.1         Pin a specific release tag (default: latest release)
#   HY_INSTALL_DIR=<dir>      Override install directory (default: /Applications, fallback: ~/Applications)
#   HY_REPO=owner/repo        Override GitHub repository (default: LHYubiquitous/Hy-dictionary)
#   HY_DMG_PATH=<file.dmg>    Install from a local DMG file (for offline install / testing)
#   HY_SHA256_PATH=<file>     Optional SHA256SUMS.txt path when using HY_DMG_PATH

REPO="${HY_REPO:-LHYubiquitous/Hy-dictionary}"
APP_NAME="Hy-dictionary.app"
REQUESTED_VERSION="${HY_VERSION:-}"
LOCAL_DMG="${HY_DMG_PATH:-}"
LOCAL_SHA256="${HY_SHA256_PATH:-}"
INSTALL_DIR="${HY_INSTALL_DIR:-/Applications}"

log() {
  printf '%s\n' "$*"
}

fail() {
  printf 'Error: %s\n' "$*" >&2
  exit 1
}

if [ "$(uname -s)" != "Darwin" ]; then
  fail "This installer is for macOS only."
fi

ARCH="$(uname -m)"
if [ "$ARCH" != "arm64" ]; then
  fail "Prebuilt macOS releases currently target Apple Silicon (arm64 / M1-M4); detected: $ARCH."
fi

TMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/hy-dictionary-install.XXXXXX")"
MOUNT_DIR="$TMP_DIR/mnt"
mkdir -p "$MOUNT_DIR"

cleanup() {
  if [ -d "$MOUNT_DIR" ]; then
    hdiutil detach "$MOUNT_DIR" -quiet >/dev/null 2>&1 || hdiutil detach "$MOUNT_DIR" -force -quiet >/dev/null 2>&1 || true
  fi
  rm -rf "$TMP_DIR"
}
trap cleanup EXIT INT TERM

if [ -n "$LOCAL_DMG" ]; then
  [ -f "$LOCAL_DMG" ] || fail "Local DMG not found: $LOCAL_DMG"
  DMG_FILE="$LOCAL_DMG"
  DMG_BASENAME="$(basename "$DMG_FILE")"
  if [ -n "$LOCAL_SHA256" ]; then
    [ -f "$LOCAL_SHA256" ] || fail "Checksum file not found: $LOCAL_SHA256"
    SHA_FILE="$LOCAL_SHA256"
  else
    SHA_FILE=""
  fi
else
  if [ -n "$REQUESTED_VERSION" ]; then
    TAG="$REQUESTED_VERSION"
  else
    log "Resolving latest Hy-dictionary release..."
    FINAL_URL="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/$REPO/releases/latest")" || fail "Could not resolve latest release from GitHub."
    TAG="${FINAL_URL##*/}"
    case "$TAG" in
      v*) ;;
      *) fail "Unexpected release tag resolved from $FINAL_URL. Set HY_VERSION=vX.Y.Z explicitly." ;;
    esac
  fi

  VERSION="${TAG#v}"
  DMG_BASENAME="Hy-dictionary_${VERSION}_aarch64.dmg"
  BASE_URL="https://github.com/$REPO/releases/download/$TAG"
  DMG_FILE="$TMP_DIR/$DMG_BASENAME"
  SHA_FILE="$TMP_DIR/SHA256SUMS.txt"

  log "Downloading $DMG_BASENAME ($TAG)..."
  curl -fL --progress-bar "$BASE_URL/$DMG_BASENAME" -o "$DMG_FILE" || fail "Failed to download $BASE_URL/$DMG_BASENAME"

  log "Downloading SHA256SUMS.txt..."
  curl -fsSL "$BASE_URL/SHA256SUMS.txt" -o "$SHA_FILE" || fail "Failed to download $BASE_URL/SHA256SUMS.txt"
fi

if [ -n "$SHA_FILE" ]; then
  EXPECTED_HASH="$(awk -v target="$DMG_BASENAME" '
    {
      name = $2
      sub(/^\*/, "", name)
      if (name == target) {
        print tolower($1)
        exit
      }
    }
  ' "$SHA_FILE")"

  [ -n "$EXPECTED_HASH" ] || fail "Could not find $DMG_BASENAME in SHA256SUMS.txt."
  ACTUAL_HASH="$(shasum -a 256 "$DMG_FILE" | awk '{print tolower($1)}')"
  if [ "$ACTUAL_HASH" != "$EXPECTED_HASH" ]; then
    fail "SHA-256 mismatch for $DMG_BASENAME (expected $EXPECTED_HASH, got $ACTUAL_HASH)."
  fi
  log "SHA-256 checksum verified."
fi

if [ ! -d "$INSTALL_DIR" ]; then
  mkdir -p "$INSTALL_DIR" 2>/dev/null || fail "Cannot create install directory: $INSTALL_DIR"
fi

if [ ! -w "$INSTALL_DIR" ]; then
  if [ -z "${HY_INSTALL_DIR:-}" ]; then
    INSTALL_DIR="$HOME/Applications"
    mkdir -p "$INSTALL_DIR" || fail "Cannot create fallback install directory: $INSTALL_DIR"
    log "/Applications is not writable without admin privileges; installing into $INSTALL_DIR instead."
  else
    fail "Install directory is not writable: $INSTALL_DIR"
  fi
fi

log "Mounting disk image..."
hdiutil attach "$DMG_FILE" -nobrowse -readonly -mountpoint "$MOUNT_DIR" -quiet || fail "Failed to mount $DMG_FILE"

SRC_APP="$MOUNT_DIR/$APP_NAME"
[ -d "$SRC_APP" ] || fail "$APP_NAME not found inside $DMG_BASENAME."

STAGING_APP="$TMP_DIR/$APP_NAME"
TARGET_APP="$INSTALL_DIR/$APP_NAME"

log "Installing $APP_NAME to $INSTALL_DIR..."
ditto "$SRC_APP" "$STAGING_APP"
xattr -cr "$STAGING_APP"

if [ -e "$TARGET_APP" ]; then
  rm -rf "$TARGET_APP" || fail "Could not replace existing $TARGET_APP. Quit Hy-dictionary if it is currently running and retry."
fi

mv "$STAGING_APP" "$TARGET_APP"
xattr -cr "$TARGET_APP"

# Older releases built before CI ad-hoc bundle signing had linker-only Mach-O signatures.
# Only re-sign if verification fails AND Command Line Tools are already installed (avoid triggering CLT popup).
if xcode-select -p >/dev/null 2>&1; then
  if ! codesign --verify --deep --strict "$TARGET_APP" >/dev/null 2>&1; then
    codesign --force --deep --sign - "$TARGET_APP" >/dev/null 2>&1 || true
  fi
fi

log ""
log "Installed successfully: $TARGET_APP"
log "已安装完成：$TARGET_APP"
log "Open it from Applications or run: open \"$TARGET_APP\""
