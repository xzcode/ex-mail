#!/usr/bin/env bash
# Build internal debug previews only. No credentials or release uploads.
set -eo pipefail
cd "$(dirname "$0")/.."
case "$1" in
  android)
    test -d "$ANDROID_HOME" || { echo "Set ANDROID_HOME to the Android SDK." >&2; exit 2; }
    NDK_HOME=$(printenv NDK_HOME || printenv ANDROID_NDK_HOME || true)
    if [[ -z "$NDK_HOME" ]]; then
      NDK_HOME=$(find "$ANDROID_HOME/ndk" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort -V | tail -1 || true)
    fi
    [[ -n "$NDK_HOME" && -d "$NDK_HOME/toolchains/llvm/prebuilt" ]] || { echo "Install the Android NDK." >&2; exit 2; }
    export NDK_HOME ANDROID_NDK_HOME="$NDK_HOME"
    llvm=$(find "$NDK_HOME/toolchains/llvm/prebuilt" -mindepth 1 -maxdepth 1 -type d | head -1)
    export PATH="$llvm/bin:$PATH"
    command -v java >/dev/null
    target="$2"; test -n "$target" || target=aarch64
    case "$target" in
      aarch64) rust_target=aarch64-linux-android ;;
      x86_64) rust_target=x86_64-linux-android ;;
      armv7) rust_target=armv7-linux-androideabi ;;
      i686) rust_target=i686-linux-android ;;
      *) echo "Unsupported Android ABI: $target" >&2; exit 2 ;;
    esac
    rustup target add "$rust_target"
    npm run tauri -- android init --ci --skip-targets-install
    python3 scripts/prepare-android.py
    # Tauri init generates template launcher icons. Derive Android resources
    # from the pinned EX Brand source without overwriting tracked desktop icons.
    (
      python3 - <<'PY'
import hashlib, json
from pathlib import Path
p = Path("src-tauri/icons/icon.png")
expected = json.loads(Path("assets/ex-brand/source.json").read_text())["files"][str(p)]["sha256"]
if hashlib.sha256(p.read_bytes()).hexdigest() != expected:
    raise SystemExit("EX Mail brand source hash mismatch")
PY
      icon_dir=$(mktemp -d)
      trap 'rm -rf "$icon_dir"' EXIT
      npm run tauri -- icon --output "$icon_dir" src-tauri/icons/icon.png
      test -f "$icon_dir/android/mipmap-mdpi/ic_launcher.png"
      cp -a "$icon_dir/android/." src-tauri/gen/android/app/src/main/res/
    )
    if [[ "${GITHUB_ACTIONS:-}" == true ]]; then
      bash scripts/android-build-retry.sh "$target"
    else
      npm run tauri -- android build --ci --debug --apk --target "$target"
    fi
    find src-tauri/gen/android/app/build/outputs/apk -type f -name '*.apk' -print
    ;;
  ios)
    [[ "$(uname -s)" == Darwin ]] || { echo "iOS requires macOS and Xcode." >&2; exit 2; }
    command -v xcodebuild >/dev/null
    command -v pod >/dev/null
    if [[ "$(uname -m)" == arm64 ]]; then
      target=aarch64-sim; rust_target=aarch64-apple-ios-sim
    else
      target=x86_64; rust_target=x86_64-apple-ios
    fi
    rustup target add aarch64-apple-ios "$rust_target"
    npm run tauri -- ios init --ci
    npm run tauri -- ios build --ci --debug --target "$target"
    ;;
  *) echo "Usage: scripts/mobile-build.sh android [aarch64|x86_64|armv7|i686] | ios" >&2; exit 2 ;;
esac
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  git diff --exit-code -- package-lock.json core/Cargo.lock src-tauri/Cargo.lock
fi
