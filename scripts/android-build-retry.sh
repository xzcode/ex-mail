#!/usr/bin/env bash
# Hosted-runner Android packaging retry. Retry only explicit Maven/Gradle
# rate limiting, preserving successful compilation and dependency caches.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true ]] || { echo "Hosted runner only" >&2; exit 2; }
target="${1:?Android target required}"
case "$target" in aarch64|x86_64|armv7|i686) ;; *) exit 2;; esac
mkdir -p android-build-logs
for attempt in 1 2 3; do
  log="android-build-logs/attempt-$attempt.log"
  echo "EX Mail Android $target packaging: attempt $attempt/3"
  if npm run tauri -- android build --ci --debug --apk --target "$target" 2>&1 | tee "$log"; then
    exit 0
  else
    code=$?
  fi
  if ! grep -Eqi 'Received status code 429|HTTP[^[:alnum:]]+429|429[[:space:]:]+Too Many Requests' "$log"; then
    echo "Build failed for a reason other than HTTP 429; not retrying." >&2
    exit "$code"
  fi
  if [[ "$attempt" == 3 ]]; then
    echo "HTTP 429 persisted after three attempts." >&2
    exit "$code"
  fi
  delay=$((60 * attempt))
  echo "Dependency service is rate limiting requests; waiting ${delay}s before retrying."
  sleep "$delay"
done
