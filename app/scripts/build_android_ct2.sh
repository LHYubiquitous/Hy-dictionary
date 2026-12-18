#!/usr/bin/env bash
set -euo pipefail

# Cross-compiles libhy_ct2.so (CTranslate2 v4.5.0 + SentencePiece v0.2.0 + Hy JNI bridge)
# for Android arm64-v8a using Android NDK CMake toolchain and installs it into Tauri's
# generated Android jniLibs/arm64-v8a directory.
#
# Licenses: CTranslate2 (MIT), Ruy (Apache-2.0), SentencePiece (Apache-2.0).

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
CPP_DIR="$APP_ROOT/mobile/android/cpp"

CT2_VERSION="${CT2_VERSION:-v4.5.0}"
SPM_VERSION="${SPM_VERSION:-v0.2.0}"
ANDROID_ABI="${ANDROID_ABI:-arm64-v8a}"
ANDROID_PLATFORM="${ANDROID_PLATFORM:-android-24}"
CACHE_ROOT="${HY_CT2_CACHE_DIR:-$APP_ROOT/../.tools/android-ct2-cache}"
OUT_DIR="${HY_CT2_OUT_DIR:-$APP_ROOT/src-tauri/gen/android/app/src/main/jniLibs/$ANDROID_ABI}"

NDK_DIR="${ANDROID_NDK_HOME:-${NDK_HOME:-}}"
if [ -z "$NDK_DIR" ] || [ ! -d "$NDK_DIR" ]; then
  echo "Error: ANDROID_NDK_HOME or NDK_HOME must point to Android NDK (e.g. ndk/27.2.12479018)" >&2
  exit 1
fi

TOOLCHAIN_FILE="$NDK_DIR/build/cmake/android.toolchain.cmake"
if [ ! -f "$TOOLCHAIN_FILE" ]; then
  echo "Error: Android CMake toolchain not found at $TOOLCHAIN_FILE" >&2
  exit 1
fi

mkdir -p "$CACHE_ROOT" "$OUT_DIR"

PREBUILT_SO="$CACHE_ROOT/prebuilt-${CT2_VERSION}-${SPM_VERSION}-${ANDROID_ABI}/libhy_ct2.so"
PREBUILT_CPP_SO="$CACHE_ROOT/prebuilt-${CT2_VERSION}-${SPM_VERSION}-${ANDROID_ABI}/libc++_shared.so"

# Compute hash of our JNI source + CMakeLists so cached .so invalidates on edits
if command -v sha256sum >/dev/null 2>&1; then
  SRC_HASH="$(cat "$CPP_DIR/hy_ct2_jni.cpp" "$CPP_DIR/CMakeLists.txt" | sha256sum | awk '{print $1}')"
else
  SRC_HASH="$(cat "$CPP_DIR/hy_ct2_jni.cpp" "$CPP_DIR/CMakeLists.txt" | shasum -a 256 | awk '{print $1}')"
fi
HASH_FILE="$CACHE_ROOT/prebuilt-${CT2_VERSION}-${SPM_VERSION}-${ANDROID_ABI}/src.sha256"

if [ -f "$PREBUILT_SO" ] && [ -f "$HASH_FILE" ] && [ "$(cat "$HASH_FILE")" = "$SRC_HASH" ]; then
  echo "Reusing cached Android native CTranslate2 library ($PREBUILT_SO)"
  cp -f "$PREBUILT_SO" "$OUT_DIR/libhy_ct2.so"
  if [ -f "$PREBUILT_CPP_SO" ]; then
    cp -f "$PREBUILT_CPP_SO" "$OUT_DIR/libc++_shared.so"
  fi
  ls -lh "$OUT_DIR"
  exit 0
fi

SRC_ROOT="$CACHE_ROOT/src"
BUILD_DIR="$CACHE_ROOT/build-${CT2_VERSION}-${SPM_VERSION}-${ANDROID_ABI}"
CT2_DIR="$SRC_ROOT/CTranslate2-${CT2_VERSION}"
SPM_DIR="$SRC_ROOT/sentencepiece-${SPM_VERSION}"

mkdir -p "$SRC_ROOT"

if [ ! -d "$CT2_DIR/.git" ]; then
  echo "Cloning OpenNMT/CTranslate2 ($CT2_VERSION) with submodules..."
  rm -rf "$CT2_DIR"
  git clone --depth 1 --branch "$CT2_VERSION" --recurse-submodules --shallow-submodules \
    https://github.com/OpenNMT/CTranslate2.git "$CT2_DIR"
fi

# Android Bionic defines __linux__ but lacks glibc's pthread_setaffinity_np used in thread_pool.cc.
if [ -f "$CT2_DIR/src/thread_pool.cc" ] && ! grep -q 'defined(__ANDROID__)' "$CT2_DIR/src/thread_pool.cc"; then
  echo "Patching CTranslate2 src/thread_pool.cc for Android Bionic (no pthread_setaffinity_np)..."
  python3 - "$CT2_DIR/src/thread_pool.cc" <<'PYEOF'
import sys
p = sys.argv[1]
src = open(p, "r", encoding="utf-8").read()
old = "#if !defined(__linux__) || defined(_OPENMP)"
new = "#if !defined(__linux__) || defined(__ANDROID__) || defined(_OPENMP)"
if old not in src:
    raise SystemExit("Expected __linux__ guard not found in CTranslate2 src/thread_pool.cc")
open(p, "w", encoding="utf-8").write(src.replace(old, new, 1))
PYEOF
fi

if [ ! -d "$SPM_DIR/.git" ]; then
  echo "Cloning google/sentencepiece ($SPM_VERSION)..."
  rm -rf "$SPM_DIR"
  git clone --depth 1 --branch "$SPM_VERSION" \
    https://github.com/google/sentencepiece.git "$SPM_DIR"
fi

GENERATOR_ARGS=(-G "Unix Makefiles")
if command -v ninja >/dev/null 2>&1; then
  GENERATOR_ARGS=(-G Ninja)
fi

echo "Configuring CMake for $ANDROID_ABI ($ANDROID_PLATFORM)..."
cmake -S "$CPP_DIR" -B "$BUILD_DIR" \
  "${GENERATOR_ARGS[@]}" \
  -DCMAKE_TOOLCHAIN_FILE="$TOOLCHAIN_FILE" \
  -DCMAKE_POLICY_VERSION_MINIMUM=3.5 \
  -DCMAKE_POSITION_INDEPENDENT_CODE=ON \
  -DCMAKE_C_FLAGS="-fPIC" \
  -DCMAKE_CXX_FLAGS="-fPIC" \
  -DANDROID_ABI="$ANDROID_ABI" \
  -DANDROID_PLATFORM="$ANDROID_PLATFORM" \
  -DANDROID_STL=c++_shared \
  -DCMAKE_BUILD_TYPE=Release \
  -DCT2_SOURCE_DIR="$CT2_DIR" \
  -DSPM_SOURCE_DIR="$SPM_DIR"

JOBS="$(nproc 2>/dev/null || sysctl -n hw.ncpu 2>/dev/null || echo 4)"
echo "Building libhy_ct2.so with $JOBS jobs..."
cmake --build "$BUILD_DIR" --target hy_ct2 -j "$JOBS"

BUILT_SO="$BUILD_DIR/libhy_ct2.so"
if [ ! -f "$BUILT_SO" ]; then
  echo "Error: expected $BUILT_SO was not generated" >&2
  exit 1
fi

# Strip debug symbols to keep APK compact
LLVM_STRIP="$(find "$NDK_DIR/toolchains/llvm/prebuilt" -name llvm-strip -type f | head -n 1 || true)"
if [ -n "$LLVM_STRIP" ]; then
  "$LLVM_STRIP" --strip-unneeded "$BUILT_SO"
fi

LIBCPP_SO="$(find "$NDK_DIR/toolchains/llvm/prebuilt" -path "*/aarch64-linux-android/libc++_shared.so" -type f | head -n 1 || true)"

PREBUILT_DIR="$(dirname "$PREBUILT_SO")"
mkdir -p "$PREBUILT_DIR"
cp -f "$BUILT_SO" "$PREBUILT_SO"
if [ -n "$LIBCPP_SO" ] && [ -f "$LIBCPP_SO" ]; then
  cp -f "$LIBCPP_SO" "$PREBUILT_CPP_SO"
  cp -f "$LIBCPP_SO" "$OUT_DIR/libc++_shared.so"
fi
echo "$SRC_HASH" > "$HASH_FILE"

cp -f "$BUILT_SO" "$OUT_DIR/libhy_ct2.so"
echo "Installed Android native CTranslate2 library to $OUT_DIR:"
ls -lh "$OUT_DIR"
