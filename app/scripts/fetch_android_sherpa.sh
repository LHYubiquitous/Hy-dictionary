#!/usr/bin/env bash
set -euo pipefail

# Fetches the pinned prebuilt Sherpa-ONNX Android AAR (with ONNX Runtime statically linked)
# and extracts ONLY the arm64-v8a native JNI library + Kotlin/Java wrapper JAR into Tauri's
# generated Android project.
#
# Licenses:
# - k2-fsa/sherpa-onnx v2.0.4: Apache-2.0
# - microsoft/onnxruntime (statically linked): MIT
#
# APK size delta (arm64-v8a only): ~10 MB compressed (libsherpa-onnx-jni.so + classes.jar).
# No ASR or VAD model weights are bundled into the repository or APK.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"

SHERPA_VERSION="${SHERPA_VERSION:-2.0.4}"
ANDROID_ABI="${ANDROID_ABI:-arm64-v8a}"
AAR_FILENAME="sherpa-onnx-static-link-onnxruntime-${SHERPA_VERSION}.aar"
AAR_URL="${HY_SHERPA_AAR_URL:-https://github.com/k2-fsa/sherpa-onnx/releases/download/v${SHERPA_VERSION}/${AAR_FILENAME}}"
EXPECTED_SHA256="${HY_SHERPA_AAR_SHA256:-0a8a733aeec4da28f0a22375606ee1c7d8b9c7125babd707a9a0d4e3a3975087}"

CACHE_ROOT="${HY_SHERPA_CACHE_DIR:-$APP_ROOT/../.tools/sherpa-onnx-cache}"
AAR_PATH="$CACHE_ROOT/$AAR_FILENAME"

JNI_OUT_DIR="${HY_SHERPA_JNI_OUT_DIR:-$APP_ROOT/src-tauri/gen/android/app/src/main/jniLibs/$ANDROID_ABI}"
LIBS_OUT_DIR="${HY_SHERPA_LIBS_OUT_DIR:-$APP_ROOT/src-tauri/gen/android/app/libs}"

sha256_file() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

mkdir -p "$CACHE_ROOT" "$JNI_OUT_DIR" "$LIBS_OUT_DIR"

NEED_DOWNLOAD=1
if [ -f "$AAR_PATH" ]; then
  ACTUAL_SHA="$(sha256_file "$AAR_PATH")"
  if [ "$ACTUAL_SHA" = "$EXPECTED_SHA256" ]; then
    echo "Reusing verified cached Sherpa-ONNX AAR: $AAR_PATH"
    NEED_DOWNLOAD=0
  else
    echo "Cached Sherpa-ONNX AAR SHA-256 mismatch (got $ACTUAL_SHA); re-downloading..." >&2
    rm -f "$AAR_PATH"
  fi
fi

if [ "$NEED_DOWNLOAD" -eq 1 ]; then
  TMP_AAR="${AAR_PATH}.part"
  rm -f "$TMP_AAR"
  echo "Downloading Sherpa-ONNX Android AAR v${SHERPA_VERSION}..."
  curl -fSL --retry 3 --retry-delay 2 --connect-timeout 20 -o "$TMP_AAR" "$AAR_URL"
  ACTUAL_SHA="$(sha256_file "$TMP_AAR")"
  if [ "$ACTUAL_SHA" != "$EXPECTED_SHA256" ]; then
    rm -f "$TMP_AAR"
    echo "Error: Sherpa-ONNX AAR SHA-256 mismatch!" >&2
    echo "  Expected: $EXPECTED_SHA256" >&2
    echo "  Actual:   $ACTUAL_SHA" >&2
    exit 1
  fi
  mv -f "$TMP_AAR" "$AAR_PATH"
  echo "Verified Sherpa-ONNX AAR SHA-256: $ACTUAL_SHA"
fi

TMP_EXTRACT="$(mktemp -d)"
trap 'rm -rf "$TMP_EXTRACT"' EXIT

unzip -oq "$AAR_PATH" "classes.jar" "jni/${ANDROID_ABI}/libsherpa-onnx-jni.so" -d "$TMP_EXTRACT"

if [ ! -f "$TMP_EXTRACT/classes.jar" ] || [ ! -f "$TMP_EXTRACT/jni/${ANDROID_ABI}/libsherpa-onnx-jni.so" ]; then
  echo "Error: Sherpa-ONNX AAR missing expected classes.jar or jni/${ANDROID_ABI}/libsherpa-onnx-jni.so" >&2
  exit 1
fi

# Remove older sherpa-onnx-*.jar versions if upgrading
rm -f "$LIBS_OUT_DIR"/sherpa-onnx-*.jar
cp -f "$TMP_EXTRACT/classes.jar" "$LIBS_OUT_DIR/sherpa-onnx-${SHERPA_VERSION}.jar"
cp -f "$TMP_EXTRACT/jni/${ANDROID_ABI}/libsherpa-onnx-jni.so" "$JNI_OUT_DIR/libsherpa-onnx-jni.so"

echo "Installed Sherpa-ONNX Android runtime (${ANDROID_ABI}):"
ls -lh "$LIBS_OUT_DIR/sherpa-onnx-${SHERPA_VERSION}.jar" "$JNI_OUT_DIR/libsherpa-onnx-jni.so"
