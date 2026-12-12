from __future__ import annotations

import json
from pathlib import Path
import subprocess
import tempfile
import unittest

from scripts.release_source import ReleaseSourceError, validate_main_source, version_only


RC = "pebrel_app/windows/nebula.rc"
ISS = "scripts/installer.iss"
WINDOWS_FIXTURES = {
    RC: (b'IDI_ICON ICON "nebula.ico"\n1 VERSIONINFO\nFILEVERSION 2,5,0,0\n'
         b'PRODUCTVERSION 2,5,0,0\nFILEFLAGS 0x0L\nBEGIN\n'
         b'    VALUE "FileVersion", "2.5.0"\n    VALUE "ProductVersion", "2.5.0"\nEND\n'),
    ISS: (b'#ifndef AppVersion\n  #define AppVersion "2.5.0"\n#endif\n'
          b'#ifndef NumericVersion\n  #define NumericVersion "2.5.0.0"\n#endif\n'
          b'[Setup]\nAppVersion={#AppVersion}\nMinVersion=10.0.17763\n'),
}


class ReleaseSourceTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.repo = Path(temporary.name)
        self.git("init", "-q")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.write("app.rs", "fn fixed_dot() {}\n")
        self.write("Cargo.toml", '[package]\nname="fixture"\nversion="2.6.4"\n[dependencies.dep]\npath="dep"\nversion="2.6.4"\n')
        self.write("Cargo.lock", 'version=4\n[[package]]\nname="fixture"\nversion="2.6.4"\ndependencies=["dep 2.6.4"]\n[[package]]\nname="dep"\nversion="2.6.4"\n[[package]]\nname="external"\nversion="1.0.0"\nsource="registry+fixture"\nchecksum="same"\n')
        self.write("mobile/android/app/build.gradle.kts", 'versionCode = 1\nversionName = "2.6.4-preview"\n')
        for path, data in WINDOWS_FIXTURES.items():
            self.write(path, data.decode())
        self.commit("All reviewed main changes")
        self.main = self.git("rev-parse", "HEAD")
        self.git("update-ref", "refs/remotes/origin/main", self.main)
        self.batch = {"base": "v2.6.4", "main": self.main, "fixes": []}
        self.write("packaging/release-batch.json", json.dumps(self.batch))
        self.commit("Release evidence")

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo, text=True).strip()

    def write(self, path, text):
        path = self.repo / path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def commit(self, message):
        self.git("add", "--all")
        self.git("commit", "-qm", message)

    def test_complete_source_with_versions_and_bilingual_notes_is_valid(self):
        for name in ("Cargo.toml", "Cargo.lock", "mobile/android/app/build.gradle.kts"):
            path = self.repo / name
            path.write_text(path.read_text().replace("2.6.4", "2.6.5").replace("versionCode = 1", "versionCode = 2"))
        for name in WINDOWS_FIXTURES:
            path = self.repo / name
            path.write_bytes(path.read_bytes().replace(b'2,5,0,0', b'2,6,5,0').replace(b'2.5.0', b'2.6.5'))
        self.write("CHANGELOG.md", "2.6.5 bilingual release entry\n")
        self.write("docs/release-notes/v2.6.5.md", "Verified notes\n")
        self.commit("Prepare the release version and notes")
        self.assertEqual(validate_main_source(self.repo, require_current=True), self.main)

    def test_windows_numeric_versions_require_four_words(self):
        for path, old, sep in [(RC, b'2,5,0,0', b','), (ISS, b'2.5.0.0', b'.')]:
            before = WINDOWS_FIXTURES[path].replace(b'\n', b'\r\n')
            for value in (b'0.0.0.0', b'65535.65535.65535.65535'):
                self.assertTrue(version_only(path, before, before.replace(old, value.replace(b'.', sep))))
            for value in (b'65536.1.1.1', b'1.65536.1.1', b'1.1.65536.1', b'1.1.1.65536',
                          b'1.2.3', b'1.2.3.4.5', b'1.2.-1.0', b'02.6.5.0', b'1.2.3.x'):
                with self.subTest(path=path, value=value):
                    invalid = before.replace(old, value.replace(b'.', sep))
                    self.assertFalse(version_only(path, before, invalid))
                    self.assertFalse(version_only(path, invalid, before))

    def test_windows_allow_only_literal_version_values_at_exact_paths(self):
        for path, data in WINDOWS_FIXTURES.items():
            after = data.replace(b'"2.5.0"', b'"2.6.5-preview.1"')
            self.assertTrue(version_only(path, data, after))
            self.assertFalse(version_only('other/' + path, data, after))
            for value in (b'"2.6"', b'"2.6.5-01"', b'"release-version"', b'"{#Other}"',
                          b'"2.6.5" + "extra"', b'"2.6.5"\n#define Other 1'):
                with self.subTest(path=path, value=value):
                    self.assertFalse(version_only(path, data, data.replace(b'"2.5.0"', value)))
            self.assertFalse(version_only(path, data, after.replace(b'\n', b'\r\n')))
        for path, old, new in ((RC, b'nebula.ico', b'other.ico'), (RC, b'0x0L', b'0x1L'),
                               (RC, b'ProductVersion', b'ProductName'),
                               (ISS, b'10.0.17763', b'11.0.12345'),
                               (ISS, b'={#AppVersion}', b'={#NumericVersion}')):
            data = WINDOWS_FIXTURES[path]
            self.assertFalse(version_only(path, data, data.replace(old, new).replace(b'2.5.0', b'2.6.5')))
        for path, line in [(RC, b'FILEVERSION 2,5,0,0\n'), (ISS, b'  #define AppVersion "2.5.0"\n')]:
            data = WINDOWS_FIXTURES[path]
            self.assertFalse(version_only(path, data, data.replace(line, b'')))
            self.assertFalse(version_only(path, data, data + line))

    def test_invalid_package_versions_are_rejected_by_source_gate(self):
        for version in ('17', '"not-semver"', '"2.6"', '"02.6.5"', '"2.6.5-01"',
                        '"2.6.5+"', '"18446744073709551616.0.0"', '{workspace=false}'):
            with self.subTest(version=version):
                self.write("Cargo.toml", '[package]\nname="fixture"\nversion=' + version +
                           '\n[dependencies.dep]\npath="dep"\nversion="2.6.5"\n')
                self.commit("Invalid package version")
                with self.assertRaisesRegex(ReleaseSourceError, "Cargo.toml"):
                    validate_main_source(self.repo)

    def test_android_rejects_swapped_types_and_invalid_versions(self):
        for code, name in (('"9.9"', '7'), ('0', '"2.6.5-preview"'),
                           ('-1', '"2.6.5-preview"'), ('2', '"not-semver"'),
                           ('2', '"2.6.5-01"'), ('2', '"2.6.5" + suffix')):
            with self.subTest(code=code, name=name):
                self.write("mobile/android/app/build.gradle.kts",
                           f'versionCode = {code}\nversionName = {name}\n')
                self.commit("Invalid Android release metadata")
                with self.assertRaisesRegex(ReleaseSourceError, "build.gradle.kts"):
                    validate_main_source(self.repo)

    def test_cargo_inheritance_and_requirement_operators_are_preserved(self):
        before = b'[package]\nname="fixture"\nversion={workspace=true}\n[workspace.package]\nversion="2.6.4"\n'
        self.assertTrue(version_only("Cargo.toml", before, before.replace(b'2.6.4', b'2.6.5')))
        self.assertFalse(version_only("Cargo.toml", before, before.replace(b'{workspace=true}', b'"2.6.5"')))
        for operator in ("", "^", "~", "="):
            with self.subTest(operator=operator):
                before = f'[dependencies.dep]\npath="dep"\nversion="{operator}2.6.4"\n'.encode()
                self.assertTrue(version_only("Cargo.toml", before, before.replace(b'2.6.4', b'2.6.5')))
                for invalid in ('17', '"not-semver"', '"2.6.5-01"', '"*"', '"2.6"', '"<3.0.0"'):
                    after = f'[dependencies.dep]\npath="dep"\nversion={invalid}\n'.encode()
                    self.assertFalse(version_only("Cargo.toml", before, after), invalid)
                other_operator = "=" if operator != "=" else "^"
                after = f'[dependencies.dep]\npath="dep"\nversion="{other_operator}2.6.5"\n'.encode()
                self.assertFalse(version_only("Cargo.toml", before, after))
        before = b'[package]\nversion="2.6.4"\n[dependencies.dep]\npath="dep"\nversion=">=2.0, <3"\n'
        self.assertTrue(version_only("Cargo.toml", before, before.replace(b'2.6.4', b'2.6.5')))
        self.assertFalse(version_only("Cargo.toml", before, before.replace(b'<3', b'<4')))

    def test_toml_boolean_integer_and_float_values_are_not_interchangeable(self):
        for before, after in (
            (b'[dependencies.dep]\npath="dep"\ndefault-features=false\n',
             b'[dependencies.dep]\npath="dep"\ndefault-features=0\n'),
            (b'[package]\nversion={workspace=true}\n',
             b'[package]\nversion={workspace=1}\n'),
            (b'[package.metadata]\nvalue=1\n', b'[package.metadata]\nvalue=1.0\n'),
            (b'[package.metadata]\nvalue=[true]\n', b'[package.metadata]\nvalue=[1]\n'),
        ):
            with self.subTest(before=before, after=after):
                self.assertFalse(version_only("Cargo.toml", before, after))

    def test_lock_keeps_registry_dependency_with_same_name_distinct(self):
        before = (self.repo / "Cargo.lock").read_bytes() + (
            b'[[package]]\nname="dep"\nversion="1.0.0"\nsource="registry+fixture"\nchecksum="same"\n')
        self.assertTrue(version_only("Cargo.lock", before, before.replace(b'2.6.4', b'2.6.5')))
        self.assertFalse(version_only("Cargo.lock", before, before.replace(b'dep 2.6.4', b'dep 1.0.0')))
        self.assertFalse(version_only("Cargo.lock", before, before.replace(b'version="2.6.4"', b'version=17')))

    def test_ancestry_alone_cannot_hide_a_reverted_main_change(self):
        self.write("app.rs", "fn old_large_dot() {}\n")
        self.commit("Accidentally retain the old source while merging main")
        with self.assertRaisesRegex(ReleaseSourceError, "app.rs"):
            validate_main_source(self.repo)

    def test_disconnected_cherry_picks_do_not_count_as_complete_main(self):
        self.git("checkout", "--orphan", "old-stable")
        self.commit("Only selected fixes")
        with self.assertRaisesRegex(ReleaseSourceError, "omits the pinned main"):
            validate_main_source(self.repo, self.batch)

    def test_unknown_pin_or_pin_not_on_main_is_rejected(self):
        for pin in (None, "main", "a" * 40, self.git("rev-parse", "HEAD")):
            with self.subTest(pin=pin), self.assertRaises(ReleaseSourceError):
                validate_main_source(self.repo, {**self.batch, "main": pin})

    def test_dependency_edits_are_not_hidden_as_version_bumps(self):
        path = self.repo / "Cargo.toml"
        path.write_text(path.read_text().replace('path="dep"', 'path="replacement"'))
        self.commit("Changed dependency")
        with self.assertRaisesRegex(ReleaseSourceError, "Cargo.toml"):
            validate_main_source(self.repo)

    def test_external_lockfile_changes_are_not_release_metadata(self):
        path = self.repo / "Cargo.lock"
        path.write_text(path.read_text().replace('version="1.0.0"', 'version="1.1.0"'))
        self.commit("Changed external dependency")
        with self.assertRaisesRegex(ReleaseSourceError, "Cargo.lock"):
            validate_main_source(self.repo)

    def test_android_code_changes_are_not_version_updates(self):
        path = self.repo / "mobile/android/app/build.gradle.kts"
        path.write_text(path.read_text() + 'debuggable = true\n')
        self.commit("Changed Android build")
        with self.assertRaisesRegex(ReleaseSourceError, "build.gradle.kts"):
            validate_main_source(self.repo)

    def test_deletions_mode_changes_and_unrelated_docs_are_rejected(self):
        for change in ("delete", "mode", "docs"):
            with self.subTest(change=change):
                self.git("reset", "--hard", self.main)
                if change == "delete":
                    (self.repo / "app.rs").unlink()
                elif change == "mode":
                    self.git("update-index", "--chmod=+x", "app.rs")
                else:
                    self.write("docs/unreviewed.md", "unreviewed source boundary change")
                if change == "mode":
                    self.git("commit", "-qm", change)
                else:
                    self.commit(change)
                with self.assertRaises(ReleaseSourceError):
                    validate_main_source(self.repo, self.batch)

    def test_frozen_build_pin_survives_later_main_commits_but_new_build_must_refresh(self):
        candidate = self.git("rev-parse", "HEAD")
        self.write("later.rs", "new main change")
        self.commit("Next main change")
        self.git("update-ref", "refs/remotes/origin/main", self.git("rev-parse", "HEAD"))
        self.git("checkout", "-q", "--detach", candidate)
        self.assertEqual(validate_main_source(self.repo, expected_main=self.main), self.main)
        with self.assertRaisesRegex(ReleaseSourceError, "pin current main"):
            validate_main_source(self.repo, require_current=True)
        with self.assertRaisesRegex(ReleaseSourceError, "differs from the validated"):
            validate_main_source(self.repo, expected_main="b" * 40)

    def test_workflow_binds_prepared_source_to_publication(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text()
        prepare = workflow.split("\n  prepare:\n")[1].split("\n  linux:\n")[0]
        publish = workflow.split("\n  publish:\n")[1]
        self.assertIn("--require-current", prepare)
        self.assertIn("--expected-main", prepare)
        self.assertIn("needs.prepare.outputs.main_source", publish)
        self.assertIn('release_source.py --expected-main "$EXPECTED_MAIN"', publish)
        batch = (root / ".github/workflows/verified-release-batch.yml").read_text()
        self.assertIn("main_commit: ${{ needs.count.outputs.main_source }}", batch)
