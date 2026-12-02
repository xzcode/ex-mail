#!/usr/bin/env bash
# Static checks for an EX Mail debug APK; no device or real mailbox is used.
set -euo pipefail
apk="$(realpath "$1")"
abi="$2"
case "$abi" in arm64-v8a|x86_64) ;; *) echo "Unsupported ABI"; exit 2;; esac
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}"
bt="$sdk/build-tools/37.0.0"
"$bt/aapt2" dump badging "$apk" > apk-badging.txt
grep -q "package: name='com.xzcode.mailex'" apk-badging.txt
grep -q "application-label:'EX Mail'" apk-badging.txt
grep -q "minSdkVersion:'24'" apk-badging.txt
grep -q "native-code: '$abi'" apk-badging.txt
"$bt/apksigner" verify --verbose "$apk"
"$bt/zipalign" -c -P 16 4 "$apk"
python3 - "$apk" "$abi" <<'PY'
import sys,zipfile
with zipfile.ZipFile(sys.argv[1]) as z:
    assert z.testzip() is None
    abi=sys.argv[2]
    libs=[n for n in z.namelist() if n.startswith("lib/") and n.endswith(".so")]
    assert libs == [f"lib/{abi}/libmail_ex_lib.so"], libs
    native=z.read(libs[0])
    assert native[:4]==b"\x7fELF" and native[4]==2 and native[18:20]==(183 if abi=="arm64-v8a" else 62).to_bytes(2,"little")
    assert any(b"AttachmentSharePlugin" in z.read(n) for n in z.namelist() if n.startswith("classes") and n.endswith(".dex"))
    print("Native ABI and attachment bridge verified")
PY
sha256sum "$apk"
