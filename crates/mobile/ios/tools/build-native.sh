#!/usr/bin/env bash
# Build `librhtn_ffi.a` and generate the UniFFI Swift bindings for the iOS shell
# and for macOS host `swift test` runs.
#
# Modes:
#   build-native.sh --host [--releasable|--fieldtest]
#       Build `librhtn_ffi.a` for the macOS host (`aarch64-apple-darwin`) and
#       write the generated Swift bindings + combined C modulemap into
#       `FuerosCore/` so `cd FuerosCore && swift test` runs with Command Line
#       Tools alone (no Xcode.app required).
#
#   build-native.sh [--releasable|--fieldtest]
#       Build `librhtn_ffi.a` for `aarch64-apple-ios` and `aarch64-apple-ios-sim`,
#       package `Frameworks/RhtnFFI.xcframework` via `xcodebuild`, and write
#       the generated Swift bindings into `FuerosCore/`. Requires Xcode.app.
set -euo pipefail

HERE="$(cd "$(dirname "$0")/.." && pwd)"
CRATES="$(cd "$HERE/../.." && pwd)"
CORE="$HERE/FuerosCore"

MODE="ios"
FLAVOUR="releasable"
FEATURES=""
JOBS="${RHTN_CARGO_JOBS:-8}"

while [ $# -gt 0 ]; do
  case "$1" in
    --host) MODE="host" ;;
    --ios) MODE="ios" ;;
    --fieldtest) FLAVOUR="fieldtest"; FEATURES="--no-default-features --features fieldtest" ;;
    --releasable) FLAVOUR="releasable"; FEATURES="" ;;
    *)
      echo "usage: $0 [--host|--ios] [--releasable|--fieldtest]" >&2
      exit 2
      ;;
  esac
  shift
done

GEN_TMP="$(mktemp -d)"
trap 'rm -rf "$GEN_TMP"' EXIT

cd "$CRATES"

# Always build host debug cdylib to drive `uniffi-bindgen` (same pattern as
# `crates/mobile/android/tools/build-native.sh`).
nice -n 10 cargo build -j "$JOBS" -q -p rhtn-ffi
nice -n 10 cargo run -j "$JOBS" -q -p rhtn-ffi --features cli --bin uniffi-bindgen -- \
  generate --library target/debug/librhtn_ffi.dylib --language swift \
  --out-dir "$GEN_TMP" --no-format

# Populate SwiftPM binding target and combined C FFI modulemap.
mkdir -p \
  "$CORE/Sources/FuerosFFI/include" \
  "$CORE/Sources/FuerosBindings" \
  "$CORE/Libs"

rm -f \
  "$CORE/Sources/FuerosFFI/include/"*.h \
  "$CORE/Sources/FuerosFFI/include/module.modulemap" \
  "$CORE/Sources/FuerosBindings/"*.swift

cp "$GEN_TMP"/*.h "$CORE/Sources/FuerosFFI/include/"
cat "$GEN_TMP"/*.modulemap > "$CORE/Sources/FuerosFFI/include/module.modulemap"
cp "$GEN_TMP"/*.swift "$CORE/Sources/FuerosBindings/"

if [ "$MODE" = "host" ]; then
  # Match Package.swift's `.macOS(.v14)` floor so `ld` emits no deployment-target
  # mismatch warnings when linking `librhtn_ffi.a` on newer macOS releases.
  # shellcheck disable=SC2086
  MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}" \
    nice -n 10 cargo build -j "$JOBS" -p rhtn-ffi --release $FEATURES
  cp "$CRATES/target/release/librhtn_ffi.a" "$CORE/Libs/librhtn_ffi.a"
  echo "host static library ($FLAVOUR) and Swift bindings written"
  exit 0
fi

# iOS device + simulator XCFramework (requires full Xcode.app).
if ! xcodebuild -version >/dev/null 2>&1; then
  echo "error: full Xcode.app is required for --ios XCFramework builds (use --host for macOS swift test)" >&2
  exit 1
fi

# shellcheck disable=SC2086
nice -n 10 cargo build -j "$JOBS" -p rhtn-ffi --target aarch64-apple-ios --release $FEATURES
# shellcheck disable=SC2086
nice -n 10 cargo build -j "$JOBS" -p rhtn-ffi --target aarch64-apple-ios-sim --release $FEATURES

rm -rf "$HERE/Frameworks/RhtnFFI.xcframework"
mkdir -p "$HERE/Frameworks"
xcodebuild -create-xcframework \
  -library "$CRATES/target/aarch64-apple-ios/release/librhtn_ffi.a" \
  -headers "$CORE/Sources/FuerosFFI/include" \
  -library "$CRATES/target/aarch64-apple-ios-sim/release/librhtn_ffi.a" \
  -headers "$CORE/Sources/FuerosFFI/include" \
  -output "$HERE/Frameworks/RhtnFFI.xcframework"

echo "iOS XCFramework ($FLAVOUR) and Swift bindings written"
