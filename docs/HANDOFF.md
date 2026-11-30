# Handoff — Mail EX v0.1.0 preview published

Repository: xzcode/mail-ex, master. The published v0.1.0 maintenance branch is `release/v0.1.0`; master contains later compose fixes and must not be used to build additional v0.1.0 assets. Public pre-release: https://github.com/xzcode/mail-ex/releases/tag/v0.1.0. Release ID 460455442, tag v0.1.0, exact application source 21f26bf23c7ebd3c51c3fae953fd87e2fb382ad3.

Verified assets:
- Linux x86-64 optimized DEB: 8,839,336 bytes, SHA-256 08e5f49b161678f4d70abf61703fdc5642d0437bb6e1a3eaa1d71038385a2731; extracted binary real IPC smoke passed.
- Windows x64 NSIS EXE: 5,314,961 bytes, SHA-256 aac7cc375dc678c608d0b0a4419ef8d96f02c950738928aa00bdee83ccc8ec7d; hosted CI job succeeded, archive digest and PE header verified.
- SHA256SUMS.txt and build-manifest.json uploaded. Release is a preview, not an assertion of production quality. No formal signing certificate.

Next priorities:
1. Run the corrected manual workflow on `release/v0.1.0`, platforms=macos. See https://github.com/xzcode/mail-ex/actions/workflows/desktop-packages.yml. The previous direct dispatch was blocked; do not bypass that restriction. Existing run 45981417804 uses the older DMG verification. ARM64 DMG was created but the job failed after the temporary .app was removed. Workflow-only fix 31d1684 validates the mounted DMG. The Intel job was still running at the last check. Do not publish failed artifacts. Verify the new application tree matches v0.1.0 (excluding docs and workflow), exact workflow revision, SHA-256, and embedded app code signature. Add verified macOS assets to existing preview with updated manifest/checksums only after evidence. Do not create another release with the same tag.
2. Actual Windows/macOS installation and UI interactions, system tray/notifications, attachment dialog, data-location switch/restart, scheduled delivery; approved provider test mailboxes for OAuth/IMAP/SMTP. No real external sending without explicit direction.
3. Remaining functional enhancements documented in ROADMAP: threading, attachment filters, incremental sync, folder management, encrypted backup and CalDAV discovery/write/recurrence. Review imap-proto compatibility warning.

Tokyo workspace: /app/agent/mail-ex-validation, m9-native-work and m9-native-target; m9-release-final.log and m9-release-smoke.log are passing final Linux logs. Staged release files and checksums in m9-release-staging. Existing publisher helper refuses overwriting an existing release; do not rerun it for v0.1.0. All tracked source hashes verified. Final core regression passed 17 unit and 2 loopback TLS tests. Do not touch unrelated projects. See BUILD_EVIDENCE.md.

## Desktop maintenance — 2026-11-29

- `2038f341c70dcaa967b29c6d09bac244d37d6ec0`: caller-bound native compose close command; center the compose window. Existing v0.1.0 packages are unchanged and have the original compose-close issue.
- Native optimized Linux build passed. Isolated, network-disabled Xvfb/Openbox UI regression passed: fixture account creation, draft autosave with exact SQLite subject/body/recipient, quit protection with an editor open, Save draft closes editor, saved draft retained, reopening restores data, repeated opening reuses the same window XID, normal quit/relaunch, dark theme and compact density restored after process restart.
- Dirty close with autosave disabled reproduced loss of unsaved edits without a visible confirmation; previously saved data remained intact. `d7e743c719ff9767e044b10b3b7ca136b5c06e34` adds a local in-app three-choice confirmation for editor close and main quit (continue editing/discard/save and close), pauses autosave while confirmation is open, and preserves the prompt on save error. Frontend build passed; native optimized rebuild and interactive verification of this second fix are pending at this checkpoint. Do not claim the new confirmation is verified until actual UI/SQLite checks pass.
- Workspace `/app/agent/mail-ex-validation/m9-compose-fix-work`, source marker `.source-revision`, output `/app/agent/mail-ex-validation/m9-native-target/release/mail-ex`, log `m9-close-confirm-build.log`. Test only disposable containers using fixture `fixture@example.invalid` and `--network none`. The prior interaction container was stopped after a clean quit.
- Next patch release should use a new version (v0.1.1), synchronized app/package metadata and actual newly verified platform artifacts. Never overwrite the released v0.1.0 binaries. Windows/macOS native interactions and external provider checks remain pending. Automatic macOS workflow dispatch was previously blocked; use manual workflow, not a bypass.

## v0.1.1 release preparation — 2026-11-29

All three explicit dirty-close options passed native Linux UI/SQLite regression for `d7e743c`; main quit passed. Exact log: `/app/agent/mail-ex-validation/m9-close-confirm-verified.log`. Desktop version bumped to 0.1.1; core version unchanged. Rebuild and bundle the exact versioned commit, check DEB metadata/ELF dependencies and run extracted package smoke before uploading. Use `release/v0.1.1` for the corrected manual desktop workflow; keep v0.1.0 artifacts unchanged. Linux is the first candidate; Windows/macOS remain unverified for the patch. No v0.1.1 publication is implied by the version bump.

## v0.1.1 Linux preview publication — 2026-11-30

- Published pre-release https://github.com/xzcode/mail-ex/releases/tag/v0.1.1 (release ID 462778302); tag resolved to exact commit `9da3b22a8c31d92bdbd7b865fdbfd0cd003f5162`. Old v0.1.0 assets unchanged.
- `Mail-EX-0.1.1-linux-x86_64.deb`: 8,847,094 bytes; SHA-256 `6b6014708550263daaff86ce8ece768eea1aaee0abb9697be9c74654b1ea7fce`. Uploaded alongside SHA256SUMS.txt and build-manifest.json. Asset names, byte counts and available digests checked before publication.
- Build: locked offline optimized native Rust compilation (2m29s), TypeScript and Vite, Tauri DEB bundling. Exact tracked source hashes checked. Package metadata mail-ex/0.1.1/amd64; dynamic libraries resolved in Debian build environment. Non-root, network-isolated extracted binary Xvfb startup reported MAIL_EX_RELEASE_FRONTEND_READY and passed IPC smoke. AT-SPI bus warning in isolated test environment; no functional startup failure. Log: `/app/agent/mail-ex-validation/m9-v011-verify.log`.
- Draft-close regression previously passed on same app code before version-only bump. No real provider login/send or full target-machine install/runtime test claimed. Windows/macOS 0.1.1 remain pending. Use existing manual workflow on `release/v0.1.1` for desktop builds, verify exact source and assets before adding; do not overwrite or relabel old binaries. Prior automatic macOS dispatch restriction remains.
