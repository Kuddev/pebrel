from __future__ import annotations

from pathlib import Path
import re
import tempfile
import unittest
import zipfile

from scripts.stable_release import (
    STABLE_SHA256_PLACEHOLDER,
    StableReleaseError,
    expected_asset_names,
    render_notes,
    validate_assets,
    validate_changelog,
    validate_notes,
    verify_release,
)
from scripts.preview_release import sha256
from scripts.preview_release import MIN_ASSET_SIZE
from scripts.ci_plan import plan_matrices


VERSION = "1.6.0"


def write_fake_asset(path: Path) -> None:
    if path.suffix == ".apk":
        with zipfile.ZipFile(path, "w") as apk:
            apk.writestr("AndroidManifest.xml", "fixture")
            apk.writestr("classes.dex", b"fixture" + b"\0" * MIN_ASSET_SIZE)
        return
    if path.suffix == ".exe":
        header = b"MZ" + b"\0" * 6
    elif path.suffix == ".zip":
        header = b"PK\x03\x04" + b"\0" * 4
    elif path.name.endswith(".AppImage"):
        header = b"\x7fELF\x02\x01\x01\0"
    elif path.suffix == ".deb":
        header = b"!<arch>\n"
    elif path.name.endswith(".tar.gz"):
        header = b"\x1f\x8b\x08\0\0\0\0\0"
    elif path.suffix == ".dmg":
        header = b"\0" * 8
    else:
        raise AssertionError(path)
    path.write_bytes(header + b"\0" * (MIN_ASSET_SIZE - len(header)))
    if path.suffix == ".dmg":
        with path.open("r+b") as stream:
            stream.seek(-512, 2)
            stream.write(b"koly")


def notes(checksum_placeholder: bool = True) -> str:
    checksum = STABLE_SHA256_PLACEHOLDER if checksum_placeholder else "0" * 64
    return f"""# Pebrel {VERSION}

## English

### Added
- A stable package set.

## 中文

### 新增
- 稳定版安装包集合。

## Contributors

<a href=\"https://github.com/Kuddev\"><img src=\"https://github.com/Kuddev.png?size=96\" width=\"64\" height=\"64\" alt=\"@Kuddev avatar\"></a>

## SHA256

{checksum}
"""


class StableReleaseTests(unittest.TestCase):
    def release_job_runs(
        self, workflow: str, job: str, results: dict[str, str], include_android: str,
        *, include_ios: str = "false", cancelled: bool = False, windows_only: bool = False,
        event: str = "workflow_dispatch", publish: bool = False, ref_type: str = "tag",
    ) -> bool:
        section = workflow.split(f"\n  {job}:\n", 1)[1]
        guard = section.split("if:", 1)[1].split("\n    needs:", 1)[0]
        expression = guard.split("${{", 1)[1].split("}}", 1)[0]
        # 读取实际工作流条件，覆盖跳过依赖的传播及失败拒绝，而非只检查固定字串。
        self.assertIn("!cancelled()", expression)
        values = {
            "cancelled()": repr(cancelled), "inputs.windows_only": repr(windows_only),
            "inputs.publish": repr(publish), "github.event_name": repr(event),
            "github.ref_type": repr(ref_type),
            "needs.prepare.outputs.include_android": repr(include_android),
            "needs.prepare.outputs.include_ios": repr(include_ios),
            "needs.ios.result": repr(results.get("ios", "skipped")),
        }
        values.update({f"needs.{name}.result": repr(value) for name, value in results.items()})
        for name, value in values.items():
            expression = expression.replace(name, value)
        expression = re.sub(r"(?<!['\w])true(?!['\w])", "True", expression)
        expression = re.sub(r"!(?!=)", "not ", expression).replace("&&", " and ").replace("||", " or ")
        return bool(eval(" ".join(expression.split()), {"__builtins__": {}}, {}))

    def assert_release_native_gate(self, workflow: str) -> None:
        self.assertIn("\n  native-tests:\n", workflow)
        native = workflow.split("\n  native-tests:\n", 1)[1].split("\n  prepare:\n", 1)[0]
        self.assertIn("if: ${{ !inputs.windows_only }}", native)
        self.assertIn("uses: ./.github/workflows/linux-lua.yml", native)
        self.assertIn("with:\n      release_validation: true", native)
        self.assertIn("actions: read", native)
        self.assertNotIn("continue-on-error", native)
        publish = workflow.split("\n  publish:\n", 1)[1]
        self.assertIn("needs: [prepare, native-tests, aggregate]", publish)
        self.assertNotIn("always()", publish)

    def test_stable_workflow_requires_same_commit_native_tests_before_publication(self) -> None:
        # tag 可以直接指向尚未进入 main 的发布提交；main 的历史绿灯不覆盖它。
        # 复用同一套原生测试，并与打包并行；发布必须等待两者成功。
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assert_release_native_gate(workflow)
        shared = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        # Platform coverage comes from the event plan, not literal runner names
        # in YAML. Verify both the consumer wiring and the full caller matrices.
        for output in ("native_matrix", "check_matrix"):
            self.assertIn(f"fromJSON(needs.lint.outputs.{output})", shared)
        self.assertIn("runs-on: ${{ matrix.os }}", shared)
        self.assertIn('release_validation:', shared)
        self.assertIn('--release-validation "${{ inputs.release_validation || false }}"', shared)
        self.assertIn('- runner: macos-26-intel', workflow)
        for event in ("push", "workflow_call", "workflow_dispatch"):
            with self.subTest(event=event):
                native, release = plan_matrices(event, {}, release_validation=True)
                self.assertCountEqual(
                    [row["os"] for row in native],
                    ["ubuntu-24.04", "windows-2022", "windows-11-arm", "macos-26", "macos-26-intel"],
                )
                self.assertCountEqual(
                    [row["os"] for row in release], ["macos-26", "macos-26-intel"],
                )
        for trigger in ("pull_request:", "merge_group:", "branches: [main]"):
            self.assertIn(trigger, shared)
        self.assertIn("run: python scripts/ci_native_tests.py", shared)
        self.assertIn("cargo check --locked --workspace --release", shared)
        self.assertIn("tools/i18n-contract/Cargo.toml", shared)
        self.assertNotIn("continue-on-error", shared)
        aggregate = workflow.split("\n  aggregate:\n", 1)[1].split("\n  publish:\n", 1)[0]
        self.assertIn("needs: [prepare, linux, macos, windows, windows-arm64, android, ios]", aggregate)
        self.assertIn("--verify-evidence", aggregate)
        self.assertIn("windows_arm64=True", aggregate)
        arm = workflow.split("\n  windows-arm64:\n", 1)[1].split("\n  aggregate:\n", 1)[0]
        for required in ("runs-on: windows-11-arm", "host: aarch64-pc-windows-msvc",
                         "-Architecture arm64", "windows-arm64-report.json",
                         "scripts/build-windows-product.ps1", "scripts/build-installer.ps1",
                         "windows-arm64-setup.exe", "--platform windows-aarch64"):
            self.assertIn(required, arm)
        self.assertNotIn("continue-on-error", arm)
        self.assertNotIn("always()", aggregate)

    def test_release_native_gate_rejects_unvalidated_tag_publication(self) -> None:
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        mutations = (
            ("needs: [prepare, native-tests, aggregate]", "needs: [prepare, aggregate]"),
            ("uses: ./.github/workflows/linux-lua.yml", "uses: ./unrelated.yml"),
            ("release_validation: true", "release_validation: false"),
            ("  native-tests:\n    if: ${{ !inputs.windows_only }}", "  native-tests:\n    if: false"),
            ("  native-tests:\n", "  native-tests:\n    continue-on-error: true\n"),
        )
        for original, replacement in mutations:
            with self.subTest(mutation=replacement):
                self.assertIn(original, workflow)
                with self.assertRaises(AssertionError):
                    self.assert_release_native_gate(workflow.replace(original, replacement, 1))

    def test_optional_android_keeps_desktop_aggregation_and_publication_fail_closed(self) -> None:
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertIn("include_android: ${{ steps.metadata.outputs.include_android }}", workflow)
        self.assertIn('name.endswith(".apk") for name in expected_asset_names(version)', workflow)
        desktop = dict.fromkeys(("prepare", "linux", "macos", "windows", "windows-arm64"), "success")
        results = {**desktop, "android": "skipped"}
        self.assertTrue(self.release_job_runs(workflow, "aggregate", results, "false"))
        self.assertTrue(self.release_job_runs(workflow, "aggregate", {**results, "android": "success"}, "true"))
        for include, status in (("true", "skipped"), ("true", "failure"), ("false", "failure"),
                                ("false", "success"), ("", "skipped"), ("invalid", "skipped")):
            with self.subTest(include=include, android=status):
                self.assertFalse(self.release_job_runs(workflow, "aggregate", {**results, "android": status}, include))
        for job in desktop:
            for status in ("failure", "skipped", "cancelled"):
                with self.subTest(job=job, status=status):
                    self.assertFalse(self.release_job_runs(workflow, "aggregate", {**results, job: status}, "false"))
        self.assertFalse(self.release_job_runs(workflow, "aggregate", results, "false", cancelled=True))
        self.assertFalse(self.release_job_runs(workflow, "aggregate", results, "false", windows_only=True))
        verified = dict.fromkeys(("prepare", "native-tests", "aggregate"), "success")
        self.assertTrue(self.release_job_runs(workflow, "publish", verified, "false", publish=True))
        self.assertTrue(self.release_job_runs(workflow, "publish", verified, "false", event="push"))
        self.assertFalse(self.release_job_runs(workflow, "publish", verified, "false"))
        for job in verified:
            for status in ("failure", "skipped", "cancelled"):
                with self.subTest(publication_dependency=job, status=status):
                    self.assertFalse(self.release_job_runs(workflow, "publish", {**verified, job: status}, "false", publish=True))
        self.assertFalse(self.release_job_runs(workflow, "publish", verified, "false", event="push", ref_type="branch"))
        self.assertTrue(self.release_job_runs(workflow, "publish", verified, "false", event="push", ref_type="branch", publish=True))
        self.assertFalse(self.release_job_runs(workflow, "publish", verified, "false", publish=True, cancelled=True))
        self.assertFalse(self.release_job_runs(workflow, "publish", verified, "false", publish=True, windows_only=True))

    def test_ios_preview_requires_both_mobile_packages_and_native_success(self) -> None:
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        ios = (root / ".github/workflows/ios.yml").read_text(encoding="utf-8")
        self.assertIn("uses: ./.github/workflows/ios.yml", workflow)
        self.assertIn('name.endswith(".ipa") for name in expected_asset_names(version)', workflow)
        self.assertIn('"${ios_assets[@]}"', workflow)
        self.assertIn('needs.ios.outputs.package_sha256', workflow)
        self.assertIn('sha256sum --check --strict', workflow)
        self.assertIn("workflow_call:", ios)
        for required in ('stable-package-ios', 'xcodebuild test', 'xcodebuild archive',
                         'codesign --verify --strict', 'audit_ipa.py --adhoc',
                         'git rev-parse HEAD', 'aarch64-apple-ios-sim', 'aarch64-apple-ios'):
            self.assertIn(required, ios)
        self.assertNotIn('continue-on-error', ios)
        passed = dict.fromkeys(("prepare", "linux", "macos", "windows", "windows-arm64", "android", "ios"), "success")
        for include, status, expected in (("true", "success", True), ("true", "skipped", False),
                                          ("true", "failure", False), ("true", "cancelled", False),
                                          ("false", "skipped", True), ("false", "success", False),
                                          ("", "skipped", False), ("invalid", "failure", False)):
            with self.subTest(include=include, ios=status):
                self.assertEqual(self.release_job_runs(workflow, "aggregate", {**passed, "ios": status},
                                                       "true", include_ios=include), expected)
        for job in passed:
            with self.subTest(failed=job):
                self.assertFalse(self.release_job_runs(workflow, "aggregate", {**passed, job: "failure"},
                                                       "true", include_ios="true"))
        self.assertFalse(self.release_job_runs(workflow, "aggregate", passed, "true", include_ios="true",
                                               windows_only=True))

    def test_ios_manifest_keeps_history_and_rejects_invalid_device_package(self) -> None:
        for historical in ("2.2.2", "2.6.8", "2.6.81"):
            self.assertFalse(any(name.endswith(".ipa") for name in expected_asset_names(historical)))
        for version in ("2.6.82", "2.7.0", "3.0.0"):
            ipa = f"Pebrel-v{version}-ios-arm64-preview.ipa"
            names = expected_asset_names(version)
            self.assertEqual([name for name in names if name.endswith(".ipa")], [ipa])
            self.assertIn(f"Pebrel-v{version}-android-universal-preview.apk", names)
            self.assertIn(f"Pebrel-v{version}-macos-x64-preview.dmg", names)
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in names:
                if name != ipa:
                    write_fake_asset(root / name)
            with self.assertRaisesRegex(StableReleaseError, "missing: .*ipa"):
                validate_assets(root, version)
            with zipfile.ZipFile(root / ipa, "w") as archive:
                archive.writestr("Payload/Pebrel.app/Pebrel", b"not an iOS build" + bytes(MIN_ASSET_SIZE))
            with self.assertRaisesRegex(StableReleaseError, "iOS"):
                validate_assets(root, version)

    def test_native_packagers_expose_stable_channel_without_preview_id(self) -> None:
        root = Path(__file__).resolve().parents[2]
        linux = (root / "scripts/package-linux.sh").read_text(encoding="utf-8")
        macos = (root / "scripts/package-macos.sh").read_text(encoding="utf-8")
        for source in (linux, macos):
            self.assertIn('--channel', source)
            self.assertIn('channel" == "stable"', source)
            self.assertIn('stable packages must not include --preview-id', source)
        self.assertIn('asset_architecture="x64"', linux)
        self.assertIn('asset_architecture="x64"', macos)
        self.assertIn('asset_architecture="arm64"', macos)

    def test_expected_assets_use_stable_public_names(self) -> None:
        names = expected_asset_names(VERSION)
        self.assertIn("Pebrel-v1.6.0-linux-x64-preview.AppImage", names)
        self.assertIn("Pebrel-v1.6.0-macos-arm64-preview.dmg", names)
        self.assertIn("Pebrel-v1.6.0-macos-x64-preview.dmg", names)
        self.assertIn("Pebrel-v1.6.0-windows-x64-setup.exe", names)
        self.assertIn("NebulaTerminal-1.6.0-windows-x64-setup.exe", names)
        self.assertEqual(len(names), 8)

    def test_stable_manifest_rejects_prerelease_versions(self) -> None:
        with self.assertRaisesRegex(StableReleaseError, "invalid stable version"):
            expected_asset_names("1.6.0-rc.1")

    def test_17_and_later_assets_use_only_pebrel_installer(self) -> None:
        for version in ("1.7.0", "1.7.1", "1.9.0", "1.9.1", "1.9.2", "1.10.0", "2.0.0"):
            with self.subTest(version=version):
                names = expected_asset_names(version)
                parsed = tuple(map(int, version.split('.')))
                self.assertEqual(len(names), 10 if parsed >= (2, 0, 0) else 9 if parsed >= (1, 9, 2) else 8 if parsed >= (1, 9, 0) else 7)
                self.assertIn(f"Pebrel-v{version}-windows-x64-setup.exe", names)
                self.assertNotIn(f"NebulaTerminal-{version}-windows-x64-setup.exe", names)

    def test_19_requires_native_windows_arm64_without_changing_historical_assets(self) -> None:
        self.assertNotIn("Pebrel-v1.8.2-windows-arm64.zip", expected_asset_names("1.8.2"))
        version = "1.9.0"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(version):
                write_fake_asset(root / name)
            self.assertEqual(len(validate_assets(root, version)), 8)
            (root / "Pebrel-v1.9.0-windows-arm64.zip").unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing: Pebrel-v1.9.0-windows-arm64.zip"):
                validate_assets(root, version)

    def test_20_requires_valid_android_apk_without_changing_historical_assets(self) -> None:
        for version in ("1.9.0", "1.9.1", "1.9.2", "1.10.0"):
            self.assertFalse(any(name.endswith(".apk") for name in expected_asset_names(version)))
        version = "2.0.0"
        name = "Pebrel-v2.0.0-android-universal-preview.apk"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for asset in expected_asset_names(version):
                write_fake_asset(root / asset)
            self.assertEqual(len(validate_assets(root, version)), 10)
            (root / name).unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing: " + name):
                validate_assets(root, version)
            (root / name).write_bytes(b"PK\x03\x04" + b"x" * MIN_ASSET_SIZE)
            with self.assertRaisesRegex(StableReleaseError, "invalid ZIP structure"):
                validate_assets(root, version)
            with zipfile.ZipFile(root / name, "w") as apk:
                apk.writestr("not-an-app", b"x" * MIN_ASSET_SIZE)
            with self.assertRaisesRegex(StableReleaseError, "manifest or DEX"):
                validate_assets(root, version)

    def test_offline_relay_is_required_for_future_releases_not_existing_211_assets(self) -> None:
        self.assertFalse(any("relay-manual" in name for name in expected_asset_names("2.1.1")))
        version = "2.1.2"
        name = f"Pebrel-v{version}-relay-manual.tar.gz"
        self.assertIn(name, expected_asset_names(version))
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for asset in expected_asset_names(version):
                write_fake_asset(root / asset)
            self.assertEqual(len(validate_assets(root, version)), 11)
            (root / name).unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing:"):
                validate_assets(root, version)

    def test_222_desktop_manifest_keeps_historical_and_future_mobile_contracts(self) -> None:
        version = "2.2.2"
        expected = (
            f"Pebrel-v{version}-linux-x64-preview.AppImage",
            f"Pebrel-v{version}-linux-x64-preview.deb",
            f"Pebrel-v{version}-linux-x64-preview.tar.gz",
            f"Pebrel-v{version}-macos-arm64-preview.dmg",
            f"Pebrel-v{version}-macos-x64-preview.dmg",
            f"Pebrel-v{version}-windows-x64.zip",
            f"Pebrel-v{version}-windows-x64-setup.exe",
            f"Pebrel-v{version}-windows-arm64.zip",
            f"Pebrel-v{version}-windows-arm64-setup.exe",
        )
        self.assertEqual(expected_asset_names(version), expected)
        for mobile_version in ("2.0.0", "2.1.1", "2.1.2", "2.2.1", "2.2.3"):
            with self.subTest(mobile_version=mobile_version):
                self.assertIn(f"Pebrel-v{mobile_version}-android-universal-preview.apk", expected_asset_names(mobile_version))
                self.assertEqual(
                    f"Pebrel-v{mobile_version}-relay-manual.tar.gz" in expected_asset_names(mobile_version),
                    tuple(map(int, mobile_version.split("."))) >= (2, 1, 2),
                )
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected:
                write_fake_asset(root / name)
            self.assertEqual(len(validate_assets(root, version)), 9)
            for unexpected in (f"Pebrel-v{version}-android-universal-preview.apk", f"Pebrel-v{version}-relay-manual.tar.gz"):
                write_fake_asset(root / unexpected)
                with self.assertRaisesRegex(StableReleaseError, "unexpected:"):
                    validate_assets(root, version)
                (root / unexpected).unlink()
            (root / expected[-1]).unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing:"):
                validate_assets(root, version)

    def test_222_notes_reject_unpublished_android_and_relay_hashes(self) -> None:
        version = "2.2.2"
        checksums = "\n".join(f"- `{name}`: `PENDING FINAL BUILD`" for name in expected_asset_names(version))
        source = notes().replace(VERSION, version).replace(STABLE_SHA256_PLACEHOLDER, checksums)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "notes.md"
            path.write_text(source, encoding="utf-8")
            validate_notes(path, version)
            for unexpected in (f"Pebrel-v{version}-android-universal-preview.apk", f"Pebrel-v{version}-relay-manual.tar.gz"):
                path.write_text(source + f"\n- `{unexpected}`: `PENDING FINAL BUILD`\n", encoding="utf-8")
                with self.assertRaisesRegex(StableReleaseError, "SHA256 asset names differ"):
                    validate_notes(path, version)

    def test_post_191_requires_native_windows_arm64_installer(self) -> None:
        for version in ("1.9.0", "1.9.1"):
            with self.subTest(historical_version=version):
                self.assertNotIn(
                    f"Pebrel-v{version}-windows-arm64-setup.exe",
                    expected_asset_names(version),
                )
        for version in ("1.9.2", "1.10.0", "2.0.0"):
            with self.subTest(version=version):
                self.assertIn(
                    f"Pebrel-v{version}-windows-arm64-setup.exe",
                    expected_asset_names(version),
                )
        version = "1.9.2"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(version):
                write_fake_asset(root / name)
            self.assertEqual(len(validate_assets(root, version)), 9)
            (root / f"Pebrel-v{version}-windows-arm64-setup.exe").unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing: Pebrel-v1.9.2-windows-arm64-setup.exe"):
                validate_assets(root, version)

    def test_17_assets_reject_retired_alias_and_missing_installer(self) -> None:
        version = "1.7.0"
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(version):
                if name.startswith("Pebrel-"):
                    write_fake_asset(root / name)
            self.assertEqual(len(validate_assets(root, version)), 7)
            legacy = root / "NebulaTerminal-1.7.0-windows-x64-setup.exe"
            write_fake_asset(legacy)
            with self.assertRaisesRegex(StableReleaseError, "unexpected: NebulaTerminal"):
                validate_assets(root, version)
            legacy.unlink()
            (root / "Pebrel-v1.7.0-windows-x64-setup.exe").unlink()
            with self.assertRaisesRegex(StableReleaseError, "missing: Pebrel-v1.7.0-windows-x64-setup.exe"):
                validate_assets(root, version)

    def test_17_notes_require_only_current_asset_names(self) -> None:
        version = "1.7.0"
        checksums = "\n".join(
            f"- `{name}`: `PENDING FINAL BUILD`"
            for name in expected_asset_names(version) if name.startswith("Pebrel-")
        )
        body = notes().replace(VERSION, version).replace(STABLE_SHA256_PLACEHOLDER, checksums)
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "v1.7.0.md"
            source.write_text(body, encoding="utf-8")
            self.assertEqual(validate_notes(source, version), body)
            source.write_text(
                body + "- `NebulaTerminal-1.7.0-windows-x64-setup.exe`: `PENDING FINAL BUILD`\n",
                encoding="utf-8",
            )
            with self.assertRaisesRegex(StableReleaseError, "unexpected: NebulaTerminal"):
                validate_notes(source, version)

    def test_complete_assets_require_identical_legacy_installer(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(VERSION):
                write_fake_asset(root / name)
            self.assertEqual(len(validate_assets(root, VERSION)), 8)
            legacy = root / "NebulaTerminal-1.6.0-windows-x64-setup.exe"
            legacy.write_bytes(legacy.read_bytes()[:-1] + b"x")
            with self.assertRaisesRegex(StableReleaseError, "byte-identical"):
                validate_assets(root, VERSION)

    def test_asset_magic_is_checked(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(VERSION):
                write_fake_asset(root / name)
            (root / "Pebrel-v1.6.0-linux-x64-preview.AppImage").write_bytes(b"bad" + b"\0" * MIN_ASSET_SIZE)
            with self.assertRaisesRegex(StableReleaseError, "ELF"):
                validate_assets(root, VERSION)

    def test_notes_require_bilingual_categories_and_contributor_link(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "v1.6.0.md"
            source.write_text(notes(), encoding="utf-8")
            self.assertEqual(validate_notes(source, VERSION), notes())
            source.write_text(notes().replace("https://github.com/Kuddev", "https://example.invalid"), encoding="utf-8")
            with self.assertRaisesRegex(StableReleaseError, "GitHub links"):
                validate_notes(source, VERSION)

    def test_new_notes_require_the_category_verb_in_each_english_entry(self) -> None:
        version = "2.5.0"
        body = notes().replace(VERSION, version, 1).replace(
            "### Added\n- A stable package set.",
            "- Desktop downloads are Preview builds.\n\n"
            "### Added\n- Added a package set.\n  - Includes a portable ZIP.\n\n"
            "### Fixed\n- Fixed startup.\n- Fixed file imports.\n\n"
            "### Improved\n- Improved terminal completion.",
        ).replace(
            "- 稳定版安装包集合。",
            "- 新增安装包集合。\n\n### 修复\n- 修复启动和文件导入。\n\n"
            "### 改进\n- 改进终端补全。",
        )
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "v2.5.0.md"
            source.write_text(body, encoding="utf-8")
            self.assertEqual(validate_notes(source, version), body)
            invalid_entries = (
                ("Added a package set.", "A package set.", "Added"),
                ("Fixed file imports.", "Added file imports.", "Fixed"),
                ("Improved terminal completion.", "Improvedness of completion.", "Improved"),
            )
            for before, after, verb in invalid_entries:
                with self.subTest(verb=verb):
                    source.write_text(body.replace(before, after), encoding="utf-8")
                    with self.assertRaisesRegex(StableReleaseError, f"start with {verb}"):
                        validate_notes(source, version)
            source.write_text(body.replace("- Improved terminal completion.", ""), encoding="utf-8")
            with self.assertRaisesRegex(StableReleaseError, "top-level list under Improved"):
                validate_notes(source, version)

    def test_notes_allow_no_pr_contributors_but_keep_section_contracts(self) -> None:
        before, rest = notes().split("## Contributors\n", 1)
        contributor_body, after = rest.split("## SHA256\n", 1)
        without_contributors = before + "## SHA256\n" + after
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "notes.md"
            source.write_text(without_contributors, encoding="utf-8")
            self.assertEqual(validate_notes(source, VERSION), without_contributors)
            invalid = (
                (before + "## Contributors\n\n## SHA256\n" + after, "GitHub links"),
                (notes().replace("## Contributors", "## Contributors\n\n## Contributors"), "at most one"),
                (without_contributors + "\n## Contributors\n" + contributor_body, "out of order"),
                (without_contributors.replace("### 新增", "### 修复"), "matching bilingual"),
                (without_contributors.replace("## 中文", "## Chinese"), "require one"),
            )
            for body, error in invalid:
                with self.subTest(error=error):
                    source.write_text(body, encoding="utf-8")
                    with self.assertRaisesRegex(StableReleaseError, error):
                        validate_notes(source, VERSION)

    def test_changelog_must_list_the_same_stable_asset_names(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            source = Path(directory) / "CHANGELOG.md"
            source.write_text(
                "## 1.6.0 - 2026-09-07\n\n"
                + "\n".join(f"- `{name}`: `PENDING FINAL BUILD`" for name in expected_asset_names(VERSION))
                + "\n",
                encoding="utf-8",
            )
            self.assertTrue(validate_changelog(source, VERSION))
            source.write_text(source.read_text(encoding="utf-8").replace("Pebrel-v1.6.0", "Pebrel-1.6.0"), encoding="utf-8")
            with self.assertRaisesRegex(StableReleaseError, "missing stable asset"):
                validate_changelog(source, VERSION)

    def test_render_notes_replaces_placeholder_with_all_hashes(self) -> None:
        rendered = render_notes(notes(), "a" * 64 + "  Pebrel-v1.6.0-windows-x64.zip\n")
        self.assertNotIn(STABLE_SHA256_PLACEHOLDER, rendered)
        self.assertIn("a" * 64 + "  Pebrel-v1.6.0-windows-x64.zip", rendered)

    def test_render_notes_replaces_pending_named_entries(self) -> None:
        source = notes().replace(STABLE_SHA256_PLACEHOLDER, "- `Pebrel-v1.6.0-windows-x64.zip`: `PENDING FINAL BUILD`")
        rendered = render_notes(source, "a" * 64 + "  Pebrel-v1.6.0-windows-x64.zip\n")
        self.assertIn("`Pebrel-v1.6.0-windows-x64.zip`: `" + "a" * 64, rendered)

    def test_render_notes_rejects_stale_explicit_hashes(self) -> None:
        with self.assertRaisesRegex(StableReleaseError, "stale or incomplete"):
            render_notes(notes(False), "a" * 64 + "  Pebrel-v1.6.0-windows-x64.zip\n")

    def test_remote_release_verification_checks_all_assets_and_notes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in expected_asset_names(VERSION):
                write_fake_asset(root / name)
            (root / "SHA256SUMS").write_text("checksums\n", encoding="utf-8")
            release_notes = notes().replace(STABLE_SHA256_PLACEHOLDER, "rendered checksums")
            (root / "RELEASE_NOTES.md").write_text(release_notes, encoding="utf-8")
            names = [*expected_asset_names(VERSION), "SHA256SUMS"]
            metadata = {
                "name": "Pebrel 1.6.0",
                "tag_name": "v1.6.0",
                "draft": False,
                "prerelease": False,
                "body": release_notes,
                "assets": [
                    {
                        "name": name,
                        "label": "",
                        "state": "uploaded",
                        "size": (root / name).stat().st_size,
                        "digest": f"sha256:{sha256(root / name)}",
                    }
                    for name in names
                ],
            }
            verify_release(metadata, root, VERSION, "a" * 40, "a" * 40)
            metadata["body"] = release_notes.replace("\n", "\r\n")
            verify_release(metadata, root, VERSION, "a" * 40, "a" * 40)
            metadata["assets"][0]["label"] = "wrong"
            with self.assertRaisesRegex(StableReleaseError, "label"):
                verify_release(metadata, root, VERSION, "a" * 40, "a" * 40)


if __name__ == "__main__":
    unittest.main()
