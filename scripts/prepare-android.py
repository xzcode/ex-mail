#!/usr/bin/env python3
"""Apply the narrowly scoped native attachment bridge to Tauri's generated app."""
from pathlib import Path
import shutil
import re
import sys
import xml.etree.ElementTree as ET

NS = "http://schemas.android.com/apk/res/android"
A = lambda name: f"{{{NS}}}{name}"
AUTHORITY = '$' + '{applicationId}.mail-ex-share'

def prepare(app: Path, source: Path) -> None:
    manifest = app / "src/main/AndroidManifest.xml"
    tree = ET.parse(manifest)
    root = tree.getroot()
    application = root.find("application")
    if application is None:
        raise ValueError("Generated Android manifest has no application")
    if not any(x.get(A("name")) == "android.permission.INTERNET" for x in root.findall("uses-permission")):
        # Permissions precede application for predictable manifest merging.
        node = ET.Element("uses-permission", {A("name"): "android.permission.INTERNET"})
        root.insert(list(root).index(application), node)
    application.set(A("allowBackup"), "false")
    providers = [p for p in application.findall("provider") if p.get(A("authorities")) == AUTHORITY]
    if len(providers) > 1:
        raise ValueError("Duplicate EX Mail share providers")
    provider = providers[0] if providers else ET.SubElement(application, "provider")
    provider.set(A("name"), "com.xzcode.mailex.AttachmentFileProvider")
    provider.set(A("authorities"), AUTHORITY)
    provider.set(A("exported"), "false")
    provider.set(A("grantUriPermissions"), "true")
    for item in list(provider):
        if item.tag == "meta-data" and item.get(A("name")) == "android.support.FILE_PROVIDER_PATHS":
            provider.remove(item)
    ET.SubElement(provider, "meta-data", {A("name"): "android.support.FILE_PROVIDER_PATHS", A("resource"): "@xml/mail_ex_share_paths"})
    ET.register_namespace("android", NS)
    tree.write(manifest, encoding="utf-8", xml_declaration=True)

    xml = app / "src/main/res/xml/mail_ex_share_paths.xml"
    xml.parent.mkdir(parents=True, exist_ok=True)
    paths = ET.Element("paths")
    ET.SubElement(paths, "cache-path", {"name": "attachments", "path": "mail-ex-share/"})
    ET.ElementTree(paths).write(xml, encoding="utf-8", xml_declaration=True)
    gradle = app / "build.gradle.kts"
    build = gradle.read_text()
    dependency = '    implementation("androidx.core:core:1.13.1") // EX Mail attachment provider'
    if dependency not in build:
        build, count = re.subn(r"(?m)^(dependencies\s*\{)\s*$", lambda m: m.group(1) + "\n" + dependency, build, count=1)
        if count != 1:
            raise ValueError("Generated app has no Gradle dependencies block")
        gradle.write_text(build)
    kotlin = app / "src/main/java/com/xzcode/mailex/AttachmentSharePlugin.kt"
    kotlin.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(source, kotlin)

if __name__ == "__main__":
    root = Path(__file__).resolve().parent.parent
    app = Path(sys.argv[1]) if len(sys.argv) > 1 else root / "src-tauri/gen/android/app"
    prepare(app, root / "mobile/android/AttachmentSharePlugin.kt")
