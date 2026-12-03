#!/usr/bin/env python3
"""Stage only four verified desktop installers from this workflow run."""
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path

version = os.environ["VERSION"]
source = Path("desktop-artifacts")
output = Path("release-files")
platforms = {
    "windows-x64": "exe",
    "macos-arm64": "dmg",
    "macos-x64": "dmg",
    "linux-x64": "deb",
}
expected_dirs = {"EX-Mail-" + p for p in platforms}
assert {p.name for p in source.iterdir()} == expected_dirs, "Unexpected or missing artifacts"
output.mkdir(exist_ok=False)
assets = []
for platform, ext in platforms.items():
    directory = source / ("EX-Mail-" + platform)
    name = f"EX-Mail-{version}-{platform}.{ext}"
    original = directory / name
    checksum = directory / "SHA256SUMS.txt"
    assert {p.name for p in directory.iterdir()} == {name, checksum.name}, platform
    assert original.is_file() and not original.is_symlink() and original.stat().st_size > 0
    digest = hashlib.sha256(original.read_bytes()).hexdigest()
    assert checksum.read_text().strip() == f"{digest}  {name}", name
    if ext == "deb":
        for field, expected in (("Package", "ex-mail"), ("Version", version), ("Architecture", "amd64")):
            actual = subprocess.check_output(["dpkg-deb", "-f", str(original), field], text=True).strip()
            assert actual == expected, (field, actual, expected)
    shutil.copyfile(original, output / name)
    assets.append({"name": name, "platform": platform, "bytes": original.stat().st_size, "sha256": digest})
(output / "SHA256SUMS.txt").write_text("".join(f"{a['sha256']}  {a['name']}\n" for a in assets))
brand = json.loads(Path("assets/ex-brand/source.json").read_text())
manifest = {
    "product": "EX Mail",
    "version": version,
    "channel": "preview",
    "source_commit": os.environ["GITHUB_SHA"],
    "workflow_run": os.environ["GITHUB_RUN_ID"],
    "workflow_attempt": os.environ["GITHUB_RUN_ATTEMPT"],
    "brand_revision": brand["revision"],
    "brand_commit": brand["commit"],
    "assets": assets,
    "limitations": [
        "Windows installer is not Authenticode signed.",
        "macOS installers are ad-hoc signed, not notarized.",
        "Preview only; actual provider and full desktop GUI acceptance remain incomplete.",
        "Android and iOS are not part of this desktop preview.",
    ],
}
(output / "build-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n")
Path("release-notes.md").write_text(f"""# EX Mail {version} Preview

Renamed EX Mail desktop client with the pinned EX Brand revision {brand['revision']}.

## Downloads
- Windows x64: EXE
- macOS Apple Silicon: DMG
- macOS Intel: DMG
- Linux x64: DEB

All four installers were built and checked in the same GitHub Actions run.
Core tests, desktop package checks, Linux loopback TLS and startup checks are part of the build gate.
Existing application identifiers and persisted data formats are retained.

This is a preview. Windows is unsigned; macOS is ad-hoc signed and not notarized.
Use a test mailbox first and back up data before upgrading. Real provider acceptance and
full Windows/macOS runtime testing are not complete. Android and iOS are not included.

Source: `{os.environ['GITHUB_SHA']}`.
Build: https://github.com/{os.environ['GITHUB_REPOSITORY']}/actions/runs/{os.environ['GITHUB_RUN_ID']}.
See SHA256SUMS.txt and build-manifest.json for verification.
""")
print("Staged and verified four installers plus checksum and build manifest")
