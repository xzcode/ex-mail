#!/usr/bin/env bash
# Run only on an isolated GitHub-hosted Android emulator with a fresh app install.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true ]] || { echo "Hosted-runner smoke only"; exit 2; }
apk="$(realpath "$1")"
serial="${ANDROID_SERIAL:-emulator-5554}"
[[ "$serial" == emulator-* ]] || { echo "Expected an emulator serial"; exit 2; }
adb_cmd=(adb -s "$serial")
package=com.xzcode.mailex
activity="$package/.MainActivity"
trap 'code=$?; if (( code != 0 )); then "${adb_cmd[@]}" logcat -d -t 500 > android-startup-failure.log 2>&1 || true; fi' EXIT
timeout 60s "${adb_cmd[@]}" wait-for-device
"${adb_cmd[@]}" shell getprop sys.boot_completed | grep -q 1
"${adb_cmd[@]}" logcat -c
timeout 120s "${adb_cmd[@]}" install -r "$apk"
"${adb_cmd[@]}" shell am force-stop "$package"
"${adb_cmd[@]}" shell am start -W -n "$activity" | tee android-startup.txt
grep -q '^Status: ok' android-startup.txt
for ((i=0;i<90;i++)); do
    pid=$("${adb_cmd[@]}" shell pidof "$package" | tr -d '\r' || true)
    if [[ "$pid" =~ ^[0-9]+$ ]]; then
        "${adb_cmd[@]}" logcat -d --pid="$pid" -s EXMailSmoke:I > android-ready.log
        if grep -q 'EX_MAIL_FRONTEND_READY' android-ready.log; then
            sleep 5
            [[ "$("${adb_cmd[@]}" shell pidof "$package" | tr -d '\r')" == "$pid" ]]
            grep -q 'mail.sqlite3' <<< "$("${adb_cmd[@]}" shell run-as "$package" find . -name mail.sqlite3)"
            grep -q 'vault.key' <<< "$("${adb_cmd[@]}" shell run-as "$package" find . -name vault.key)"
            "${adb_cmd[@]}" exec-out screencap -p > android-startup.png
            echo "EX Mail Android startup, native IPC and storage initialization passed"
            exit 0
        fi
    fi
    sleep 2
done
"${adb_cmd[@]}" logcat -d -t 500 > android-startup-failure.log
exit 1
