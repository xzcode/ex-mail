#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import tempfile
import unittest
import xml.etree.ElementTree as ET

script = Path(__file__).resolve().with_name("prepare-android.py")
spec = importlib.util.spec_from_file_location("prepare_android", script)
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)

class AndroidPreparation(unittest.TestCase):
    def test_repeat_and_restricted_scope(self):
        with tempfile.TemporaryDirectory() as directory:
            app = Path(directory) / "app"
            manifest = app / "src/main/AndroidManifest.xml"
            manifest.parent.mkdir(parents=True)
            manifest.write_text(f'<manifest xmlns:android="{module.NS}"><application android:label="Mail EX" /></manifest>')
            (app / "build.gradle.kts").write_text("dependencies {\n}\n")
            source = script.parent.parent / "mobile/android/AttachmentSharePlugin.kt"
            module.prepare(app, source)
            first = manifest.read_bytes()
            module.prepare(app, source)
            self.assertEqual(first, manifest.read_bytes())
            self.assertEqual((app / "build.gradle.kts").read_text().count("Mail EX attachment provider"),1)
            tree = ET.parse(manifest)
            providers = tree.findall("application/provider")
            self.assertEqual(len(providers), 1)
            provider = providers[0]
            self.assertEqual(provider.get(module.A("exported")), "false")
            self.assertEqual(provider.get(module.A("grantUriPermissions")), "true")
            self.assertEqual(tree.find("application").get(module.A("allowBackup")), "false")
            paths = ET.parse(app / "src/main/res/xml/mail_ex_share_paths.xml").getroot()
            self.assertEqual([(p.tag,p.get("path")) for p in paths], [("cache-path","mail-ex-share/")])
            self.assertEqual((app / "src/main/java/com/xzcode/mailex/AttachmentSharePlugin.kt").read_bytes(),source.read_bytes())

if __name__ == "__main__":
    unittest.main()
