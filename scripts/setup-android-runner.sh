#!/usr/bin/env bash
# Explicit, project-local Android SDK bootstrap for disposable GitHub runners.
# No dependency on the runner image's preinstalled Android tools.
set -euo pipefail
[[ "${GITHUB_ACTIONS:-}" == true && "$(uname -s)" == Linux ]] || {
  echo "This script is for GitHub-hosted Linux runners only" >&2; exit 2;
}
mode="${1:-build}"
case "$mode" in build|emulator) ;; *) echo "Usage: $0 [build|emulator]" >&2; exit 2;; esac
: "${RUNNER_TEMP:?Missing RUNNER_TEMP}" "${GITHUB_ENV:?Missing GITHUB_ENV}" "${GITHUB_PATH:?Missing GITHUB_PATH}"
command -v java >/dev/null
java -version
sdk="$RUNNER_TEMP/ex-mail-android-sdk"
tools="$sdk/cmdline-tools/latest"
archive=commandlinetools-linux-16111833_latest.zip
# Google repository2-1.xml archive SHA-1, verified during the first native build.
sha1=e025545c62a8e64c7559119566a569fb1dec5f60
tmp=$(mktemp -d "$RUNNER_TEMP/ex-mail-sdk-bootstrap.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
mkdir -p "$sdk/cmdline-tools"
if [[ ! -x "$tools/bin/sdkmanager" ]]; then
  curl --fail --location --silent --show-error --retry 3 --retry-delay 2 \
    --connect-timeout 15 --max-time 300 \
    "https://dl.google.com/android/repository/$archive" -o "$tmp/$archive"
  printf '%s  %s\n' "$sha1" "$tmp/$archive" | sha1sum -c -
  unzip -q "$tmp/$archive" -d "$tmp/unpacked"
  test -x "$tmp/unpacked/cmdline-tools/bin/sdkmanager"
  test ! -e "$tools"
  mv "$tmp/unpacked/cmdline-tools" "$tools"
fi
export ANDROID_HOME="$sdk" ANDROID_SDK_ROOT="$sdk"
export PATH="$tools/bin:$sdk/platform-tools:$sdk/emulator:$PATH"
manager="$tools/bin/sdkmanager"
"$manager" --version
packages=('platforms;android-37.0' 'build-tools;37.0.0' 'ndk;27.2.12479018' 'platform-tools')
if [[ "$mode" == emulator ]]; then
  packages+=('emulator' 'system-images;android-35;google_apis;x86_64')
fi
# Use the official package manager to register exact packages and their licenses.
# The current tool accepts package installs directly; yes also supports an
# interactive license prompt. Only sdkmanager's status decides success.
(
  set +o pipefail
  yes | "$manager" --sdk_root="$sdk" --install "${packages[@]}"
)
test -s "$sdk/licenses/android-sdk-license"
test -s "$sdk/platforms/android-37.0/android.jar"
test -x "$sdk/build-tools/37.0.0/apksigner"
test -x "$sdk/platform-tools/adb"
ndk="$sdk/ndk/27.2.12479018"
test -x "$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang"
if [[ "$mode" == emulator ]]; then
  test -x "$sdk/emulator/emulator"
  test -x "$tools/bin/avdmanager"
  test -s "$sdk/system-images/android-35/google_apis/x86_64/system.img"
fi
{
  echo "ANDROID_HOME=$sdk"
  echo "ANDROID_SDK_ROOT=$sdk"
  echo "NDK_HOME=$ndk"
  echo "ANDROID_NDK_HOME=$ndk"
} >> "$GITHUB_ENV"
{
  echo "$tools/bin"
  echo "$sdk/platform-tools"
  echo "$sdk/emulator"
} >> "$GITHUB_PATH"
"$sdk/platform-tools/adb" version
df -h "$sdk"
echo "EX Mail Android SDK ready ($mode)"
