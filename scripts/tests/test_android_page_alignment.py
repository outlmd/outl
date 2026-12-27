#!/usr/bin/env python3
"""Tests for `crates/outl-mobile/scripts/android-apk-page-alignment.py`.

A false pass here ships an app that dies on open on every 16 KB device, and a
false failure turns a release red for nothing.
The archives are built by hand, APK-shaped and AAB-shaped, so the suite runs
with a stock Python and no Android toolchain.

Run: python3 scripts/tests/test_android_page_alignment.py
"""

import importlib.util
import os
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
SCRIPT = os.path.join(
    HERE, "..", "..", "crates", "outl-mobile", "scripts", "android-apk-page-alignment.py"
)

spec = importlib.util.spec_from_file_location("android_apk_page_alignment", SCRIPT)
check = importlib.util.module_from_spec(spec)
spec.loader.exec_module(check)

PAGE = 16 * 1024
PT_LOAD = 1
APK_LIB = "lib/arm64-v8a/libx.so"
AAB_LIB = "base/lib/arm64-v8a/libx.so"


def elf64(p_align):
    """A little-endian ELF64 holding one PT_LOAD aligned to `p_align`."""
    ident = b"\x7fELF" + bytes([2, 1, 1]) + b"\0" * 9
    header = ident + struct.pack(
        "<HHIQQQIHHHHHH", 3, 0xB7, 1, 0, 64, 0, 0, 64, 56, 1, 0, 0, 0
    )
    segment = struct.pack("<IIQQQQQQ", PT_LOAD, 5, 0, 0, 0, 0, 0, p_align)
    return header + segment


class PageAlignmentTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()

    def tearDown(self):
        self.tmp.cleanup()

    def archive(self, filename, member, blob, aligned=True):
        """Store `blob` uncompressed, with its payload on or off a page boundary."""
        path = os.path.join(self.tmp.name, filename)
        info = zipfile.ZipInfo(member)
        info.compress_type = zipfile.ZIP_STORED
        # The payload starts after the 30-byte local header, the name and the
        # extra field, so padding the extra field places it, as zipalign does.
        padding = PAGE - 30 - len(member)
        if not aligned:
            padding += 4
        info.extra = struct.pack("<HH", 0xD935, padding - 4) + b"\0" * (padding - 4)
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr(info, blob)
        with zipfile.ZipFile(path) as archive:
            offset = check.payload_offset(path, archive.getinfo(member))
        self.assertEqual(offset % PAGE == 0, aligned)
        return path

    def test_apk_with_good_alignment_passes(self):
        path = self.archive("app.apk", APK_LIB, elf64(PAGE))
        self.assertEqual(check.check(path), [])

    def test_apk_with_4k_segments_fails(self):
        path = self.archive("app.apk", APK_LIB, elf64(4096))
        failures = check.check(path)
        self.assertEqual(len(failures), 1)
        self.assertIn("LOAD segment aligned to 4096", failures[0])

    def test_apk_with_misaligned_zip_offset_fails(self):
        path = self.archive("app.apk", APK_LIB, elf64(PAGE), aligned=False)
        failures = check.check(path)
        self.assertEqual(len(failures), 1)
        self.assertIn("stored at zip offset", failures[0])

    def test_aab_with_good_alignment_passes(self):
        path = self.archive("app.aab", AAB_LIB, elf64(PAGE))
        self.assertEqual(check.check(path), [])

    def test_aab_with_4k_segments_fails(self):
        path = self.archive("app.aab", AAB_LIB, elf64(4096))
        failures = check.check(path)
        self.assertEqual(len(failures), 1)
        self.assertIn(AAB_LIB, failures[0])
        self.assertIn("LOAD segment aligned to 4096", failures[0])

    def test_aab_ignores_the_zip_offset(self):
        path = self.archive("app.aab", AAB_LIB, elf64(PAGE), aligned=False)
        self.assertEqual(check.check(path), [])

    def test_aab_is_recognised_by_layout_without_the_suffix(self):
        path = self.archive("bundle.zip", AAB_LIB, elf64(PAGE), aligned=False)
        self.assertEqual(check.check(path), [])

    def test_archive_with_no_library_fails(self):
        for filename, member in (
            ("app.apk", "classes.dex"),
            ("app.aab", "base/dex/classes.dex"),
        ):
            with self.subTest(filename=filename):
                path = self.archive(filename, member, b"dex")
                failures = check.check(path)
                self.assertEqual(len(failures), 1)
                self.assertIn("no native libraries", failures[0])

    def test_library_outside_either_layout_fails(self):
        for filename in ("app.apk", "app.aab"):
            with self.subTest(filename=filename):
                path = self.archive(filename, "assets/libx.so", elf64(PAGE))
                failures = check.check(path)
                self.assertEqual(len(failures), 1)
                self.assertIn("no 64-bit native libraries", failures[0])

    def test_exit_code_and_message_name_the_format(self):
        for filename, member, subject in (
            ("app.apk", APK_LIB, "this APK crashes"),
            ("app.aab", AAB_LIB, "from this AAB crash"),
        ):
            with self.subTest(filename=filename):
                path = self.archive(filename, member, elf64(4096))
                done = subprocess.run(
                    [sys.executable, SCRIPT, path], capture_output=True, text=True, check=False,
                )
                self.assertNotEqual(done.returncode, 0)
                self.assertIn("::error::16 KB page alignment", done.stdout)
                self.assertIn(subject, done.stderr)


if __name__ == "__main__":
    unittest.main(verbosity=2)
