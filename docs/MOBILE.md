# EX Mail — Android / iOS development

Status: Android ARM64 debug package built and statically verified; device startup, real provider acceptance, production signing, and iOS builds remain pending.

## Architecture and stages

Shared Vue 3 / TypeScript views, Rust core, SQLite FTS5 and Tauri IPC remain the single source of mail state and protocol behavior. Desktop uses independent native windows and tray; mobile uses one main webview. The handset layout provides full-screen folder navigation, cached list, reader and compose/draft screens, five bottom navigation destinations, phone-safe margins and larger controls. Desktop windows below 950 CSS px also use the compact layout. Desktop identifier stays unchanged; mobile platform overrides use com.xzcode.mailex.

| Stage | Scope | Status |
| --- | --- | --- |
| M10-A | Cooperative IMAP/POP3 progress and cancel, duplicate-sync guard | source implemented; core and loopback verified |
| M10-B1 | Mobile native entry, compact UI, foreground password/app-password flow, desktop capability boundaries | source implemented; mobile native compile/runtime pending |
| M10-B2 | Android ARM64 / x86_64 build, device install, native back/keyboard/resume and TLS trust tests | ARM64 debug APK built; runner/emulator and device acceptance pending |
| M10-B3 | iOS simulator/device, key protection/backup policy, system lifecycle and safe areas | pending |
| M10-B4 | Provider-approved mobile OAuth redirect/PKCE, document picker/share sheet, attachment save, encrypted backup | pending |
| M10-B5 | OS-compliant background sync, notifications, reliable scheduling and optional encrypted device sync | pending |

No EX Mail cloud account or credential transfer is required. Accounts and cached data remain per device. Existing desktop OAuth loopback/browser flow, system tray, independent windows, filesystem-based import/export and backup relocation are intentionally unavailable on native mobile until adapters exist. Foreground compose attachment selection and safe previews share existing UI but require device verification. No assertion of background IDLE, guaranteed scheduled delivery, push, OAuth, biometric access or app-store readiness. Android vendored OpenSSL requires validating CA roots and rejection of invalid certificates on actual devices; never disable TLS validation.

## Debug builds

Set up Node, Rust, JDK, Android SDK/build-tools/NDK (Android), or Xcode and CocoaPods (iOS), per https://v2.tauri.app/start/prerequisites/. Run npm ci first.

    bash scripts/mobile-build.sh android aarch64
    bash scripts/mobile-build.sh android x86_64
    bash scripts/mobile-build.sh ios

The script initializes native projects with the locked Tauri CLI and selects the NDK, disables Android automatic backup in the generated manifest, and checks tracked lockfiles in a Git checkout. Android debug APK is an internal artifact, not a release. iOS simulator target requires macOS; device distribution requires authorized signing and provisioning. Check iOS app data backup exclusion before production. Manual CI is not proof of success until actual jobs and artifacts are checked.

## Acceptance

- Native launch, trusted/invalid TLS endpoints, account creation, offline list/read, draft restoration, local protocol fixture.
- Touch navigation, rotation, keyboard, back, accessibility, safe areas, attachment selection; preserve desktop multiwindow behavior.
- OS suspend/resume, network transitions, scheduler interruption, no duplicate SMTP delivery or credential logging.
- Actual providers only with approved test mailbox and explicit authorization; no insecure TLS fallback.

## 2026-11-30 follow-up

The shared folder-management UI and persistent IMAP UID checkpoints are now implemented and pass local TLS protocol tests and Linux builds. These changes are available to the mobile entry but have not been tested on native devices. Android SDK/NDK not found on the four inspected Linux hosts (Tokyo, Guangzhou, Shanghai, Seoul); no mobile Actions runs recorded. Run the existing [manual Mobile preview builds workflow](https://github.com/xzcode/ex-mail/actions/workflows/mobile-packages.yml) for Android ARM64 or iOS, with actual artifact and device validation before publication. Do not bypass dispatch restrictions. Schema v10 is not backward-readable by earlier builds; keep backups.

## Shared batch updates

The shared mutation engine now reuses IMAP connections during batch operations, supports cooperative cancellation/progress and preserves mapped MOVE labels. Desktop-only IMAP IDLE listener is intentionally unavailable on native mobile until lifecycle/suspend/resume support is tested. No Android or iOS artifact has been built yet.

## Native document bridge — 2026-11-30

| Capability | Android source | iOS source |
| --- | --- | --- |
| Import EML, MBOX, CSV, JSON, ICS | implemented | implemented |
| Save attachment and export EML/MBOX/CSV/JSON/ICS | implemented via native document picker | disabled pending a filled-document export adapter |
| Share selected attachment | implemented via native chooser | pending |
| Native mobile OAuth, background scheduling, encrypted backup/restore | pending | pending |

All mobile entries above refer to source only; actual native builds and runtime acceptance remain outstanding. On Android, run the repository mobile build script so the generated project receives the Kotlin share plugin, restricted FileProvider, AndroidX core dependency and backup-disabled manifest. Do not directly run a generated Android app without preparation. The chooser opens only after user action, exposes the selected attachment in a private cache ticket with temporary read permission, and does not imply delivery; shares older than 24 hours are eligible for pruning on subsequent startup/transfer. Imports use private staging and release iOS scoped file access. No broad filesystem IPC or storage permission is added.

Shanghai host bootstrap path: /app/agent/mail-ex-mobile-build. Google SDK metadata, Rust, Maven and npm endpoint probes succeeded; GitHub timed out; Docker JDK dependencies timed out. Finish the independent environment with actual JDK, SDK, NDK and Rust targets or manually run the existing mobile workflow. Verify device-side trusted/untrusted TLS, document provider cancellation, binary content, chooser recipient grants, platform lifecycle and backup exclusions. iOS exporter must pass actual populated-file acceptance rather than exporting an empty placeholder. v0.1.2 Linux candidate exists but no mobile installation package is verified.

## EX Mail rename / hosted validation

The 0.1.2 ARM64 debug candidate (historical filename Mail-EX-0.1.2-android-arm64-debug.apk) passed packaging, signature and static resource checks before the rename. Historical entries above refer to their recorded dates. Use GitHub-hosted runners for new build and test evidence; do not re-label or overwrite existing assets. Keep `com.xzcode.mailex` and existing storage identifiers. Android debug packages are not production signed. iOS native build remains outstanding.
