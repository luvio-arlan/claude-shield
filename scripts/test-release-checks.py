#!/usr/bin/env python3
"""Check the release rules against local fixtures only."""

from io import BytesIO
from pathlib import Path
import stat
import tempfile
import unittest
from unittest.mock import patch
import warnings
import zipfile

from release_checks import check_archive, check_size, check_layout, check_update_key
from garden_guard.security_rules import _check_local_links
from garden_guard import common, rust_rules


class ReleaseChecks(unittest.TestCase):
    def test_gate_checks_follow_the_runtime_modules(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in ("proxy_gate.rs", "gate_policy.rs", "gate_lifecycle.rs", "fs_atomic.rs"):
                (root / name).write_bytes(common.core_file(name).read_bytes())
            with patch.object(common, "CORE_SRC_DIR", root):
                errors = []
                rust_rules.check_gate_control_atomicity(errors)
                self.assertEqual(errors, [])
                for name, before, after, code in (
                    ("gate_lifecycle.rs", "accept_error_backoff().await", "yield_now().await", "GATE_ACCEPT_BACKOFF"),
                    ("proxy_gate.rs", "rt.set_mode_async(", "rt.set_mode(", "NO_SYNC_FS_IN_GATE_IPC"),
                ):
                    with self.subTest(check=code):
                        path = root / name
                        original = path.read_text()
                        path.write_text(original.replace(before, after, 1))
                        errors = []
                        rust_rules.check_gate_control_atomicity(errors)
                        path.write_text(original)
                        self.assertTrue(any(f"[{code}]" in error for error in errors), errors)

    def test_missing_or_wrong_publisher_key_stops_packaging(self):
        with self.assertRaises(ValueError):
            check_update_key(b"unexpected publisher")
        source = Path(__file__).resolve().parents[1] / "app/Sources/State/UpdateStatement.swift"
        key = source.read_bytes().split(b'static let publisherKey = "')[1].split(b'"')[0]
        check_update_key(b"binary" + key + b"\0")

    def test_update_limit_is_inclusive(self):
        check_size("ZIP", 42, 42)
        for n in (0, 43):
            with self.assertRaises(ValueError):
                check_size("ZIP", n, 42)

    def test_archive_contents(self):
        prefix = "Claude Shield.app/Contents/"
        name = prefix + "Resources/city-0.heic"
        app = prefix + "MacOS/ClaudeShield"
        files = {name: b"art", app: b"exe"}

        def check(entries, symlink=None, wrong_mode=False, duplicate=False, flags=0):
            buf = BytesIO()
            with zipfile.ZipFile(buf, "w") as package:
                for path, data in entries.items():
                    info = zipfile.ZipInfo(path)
                    mode = stat.S_IFLNK if path == symlink else stat.S_IFREG
                    info.external_attr = (mode | flags | (0o755 if path == app or wrong_mode else 0o644)) << 16
                    package.writestr(info, data)
                if duplicate:
                    with warnings.catch_warnings():
                        warnings.filterwarnings("ignore", message="Duplicate name:")
                        package.writestr(name, files[name])
            with zipfile.ZipFile(buf) as package:
                check_archive(package, {name: b"art", app: None}, {app})

        check(files)
        for bad in ({app: b"exe"}, {**files, name: b"bad"}, {**files, app: b""},
                    {**files, prefix + "private.log": b"data"}, {**files, "../file": b"extra"}):
            with self.assertRaises(ValueError):
                check(bad)
        with self.assertRaises(ValueError):
            check(files, symlink=name)
        with self.assertRaisesRegex(ValueError, "permissions"):
            check(files, wrong_mode=True)
        with self.assertRaisesRegex(ValueError, "Duplicate"):
            check(files, duplicate=True)
        for mode in (0o4000, 0o2000, 0o020, 0o002):
            with self.assertRaisesRegex(ValueError, "permissions"):
                check(files, flags=mode)

    def test_extracted_packages(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            app = root / "Claude Shield.app"
            app.mkdir(mode=0o755)
            binary = app / "binary"
            binary.write_bytes(b"data")
            binary.chmod(0o755)
            expected = {app.name: stat.S_IFDIR | stat.S_IXUSR, f"{app.name}/binary": stat.S_IFREG | stat.S_IXUSR}
            check_layout(root, expected, mounted=False)
            with self.assertRaises(ValueError):
                check_layout(root, expected, mounted=True)
            (root / "Applications").symlink_to("/Applications")
            check_layout(root, expected, mounted=True)
            with self.assertRaises(ValueError):
                check_layout(root, expected, mounted=False)
            binary.chmod(0o644)
            with self.assertRaises(ValueError):
                check_layout(root, expected, mounted=True)
            binary.chmod(0o755)
            (root / ".private").write_bytes(b"log")
            with self.assertRaises(ValueError):
                check_layout(root, expected, mounted=True)
            (root / ".private").unlink()
            binary.unlink()
            binary.symlink_to("unknown")
            with self.assertRaises(ValueError):
                check_layout(root, expected, mounted=True)

    def test_document_links_instead_of_length(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            intro = root / "README.md"
            guide = root / "docs/guide.md"
            guide.parent.mkdir()
            guide.write_text("# 版本核验\n" + "中文说明\n" * 3000, encoding="utf-8")
            intro.write_text('[说明](docs/guide.md#版本核验)\n<img src="docs/guide.md">\n'
                             '~~~sh\n[示例](invalid)\n~~~\n', encoding="utf-8")
            errors = []
            _check_local_links(root, [intro, guide], errors)
            self.assertEqual([], errors)
            intro.write_text('[说明](docs/guide.md#不存在)\n<img src="missing.jpg">', encoding="utf-8")
            _check_local_links(root, [intro], errors)
            self.assertEqual(2, len(errors))


if __name__ == "__main__":
    unittest.main()
