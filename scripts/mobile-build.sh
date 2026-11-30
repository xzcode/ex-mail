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
    npm run tauri -- android init --ci
    python3 - <<'PY'
from pathlib import Path
import xml.etree.ElementTree as ET
p=Path("src-tauri/gen/android/app/src/main/AndroidManifest.xml")
ns="http://schemas.android.com/apk/res/android"
ET.register_namespace("android",ns)
tree=ET.parse(p)
root=tree.getroot()
if not any(x.get(f"{{{ns}}}name")=="android.permission.INTERNET" for x in root.findall("uses-permission")):
    ET.SubElement(root,"uses-permission",{f"{{{ns}}}name":"android.permission.INTERNET"})
app=root.find("application")
if app is None: raise RuntimeError("Generated Android manifest has no application")
app.set(f"{{{ns}}}allowBackup","false")
tree.write(p,encoding="utf-8",xml_declaration=True)
PY
    npm run tauri -- android build --ci --debug --apk --target "$target"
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
