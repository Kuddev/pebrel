from __future__ import annotations

import json
import plistlib
import re
import subprocess
import sys
import tempfile
import unittest
from types import SimpleNamespace
from unittest.mock import Mock, patch
import zipfile
from pathlib import Path

SCRIPTS_DIR = Path(__file__).resolve().parents[2]
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

from conformance.harness import (  # noqa: E402
    ApiFailure,
    ConformanceError,
    ResolvedApp,
    compare_reports,
    find_last_line_match,
    filter_flat,
    flatten,
    normalize_path,
    normalize_text,
    shell_category,
    SkipCase,
)
from conformance.macos_launch import capture_screenshot, verify_app_locale


class ProcessQueryDiagnosticsTests(unittest.TestCase):
    def test_reports_only_allowlisted_process_query_categories(self):
        for details, category in [
            ({"root_pid": 0}, "root_unavailable"),
            ({"reason": "shell process 73921 is no longer present"}, "root_missing"),
            ({"reason": "empty Darwin process snapshot"}, "snapshot_empty"),
            ({"reason": "incomplete Darwin process list"}, "snapshot_incomplete"),
            ({"reason": "invalid Darwin process count"}, "snapshot_failed"),
            ({"reason": "could not launch ps: Process probe exceeded its time or output limit"}, "probe_limit"),
            ({"reason": "could not launch ps: /private/path"}, "probe_failed"),
            ({"reason": "unrecognized private command"}, "unknown"),
            (None, "unknown"),
        ]:
            with self.subTest(category=category):
                error = ApiFailure("pane.procs", {
                    "code": "process_query_failed", "message": "private text", "details": details,
                })
                self.assertEqual(str(error), f"pane.procs: process_query_failed: failed to read the pane process tree ({category})")
        other = ApiFailure("pane.procs", {"code": "remote_process_unavailable", "message": "remote"})
        self.assertEqual(str(other), "pane.procs: remote_process_unavailable: remote")


@unittest.skipUnless(sys.platform in {"darwin", "linux"}, "requires Unix sh and locale")
class InstalledLocaleTests(unittest.TestCase):
    def test_inferred_lang_allows_child_override_but_inferred_lc_all_does_not(self) -> None:
        utf8 = "en_US.UTF-8" if sys.platform == "darwin" else "C.UTF-8"
        env = {"LANG": utf8}

        def exec_child(method, params):
            self.assertEqual(method, "pane.exec")
            result = subprocess.run(params['argv'], env=env, capture_output=True, text=True, check=False)
            return {"success": result.returncode == 0, "exit_code": result.returncode, "stdout": result.stdout}

        ctx = SimpleNamespace(window_id=1, pane_id=1, api=exec_child)
        observation = verify_app_locale(ctx)
        self.assertEqual(observation['lang_c'], observation['lc_all_c'])
        env['LC_ALL'] = utf8
        with self.assertRaisesRegex(ConformanceError, "installed app locale override failed"):
            verify_app_locale(ctx)


class BootReadinessTests(unittest.TestCase):
    def context(self, outputs):
        from conformance.harness import ConformanceContext, PROTOCOL_NAME, PROTOCOL_VERSION

        pane = {"id": 1, "cwd": r"C:\fixture"}
        tab = {"panes": [pane]}
        snapshot = {"protocol_version": PROTOCOL_VERSION, "windows": [{"tabs": [tab]}]}
        context = SimpleNamespace(
            snapshot=lambda: snapshot, refresh_targets=lambda value: None,
            window_id=1, pane_id=1, startup_ms=10, startup_timeout=4,
            description={"protocol": PROTOCOL_NAME, "protocol_version": PROTOCOL_VERSION,
                         "capabilities": ["runtime.snapshot", "window.close", "tab.new",
                                          "tab.rename", "pane.split", "pane.resize", "pane.prompt",
                                          "pane.paste", "pane.read", "pane.procs", "pane.send_key"]},
            detect_shell=lambda: "powershell", api=lambda *args: {"processes": [{"pid": 42}]},
            tab_for_pane=lambda *args: tab, read=Mock(side_effect=outputs),
        )
        context.poll = ConformanceContext.poll.__get__(context)
        return context

    def test_runtime_discovery_alone_does_not_finish_cold_shell_boot(self):
        from conformance.cases.boot import run

        context = self.context([{"text": ""}, {"text": " \n"}, {"text": "PS C:\\fixture> "}])
        with patch("time.sleep"), patch("time.monotonic", side_effect=range(20)):
            result = run(context)
        self.assertEqual(context.read.call_count, 3)
        self.assertTrue(result["default_tab_present"])
        self.assertGreater(result["startup_ms"], context.startup_ms)

    def test_silent_shell_fails_boot_instead_of_being_marked_ready(self):
        from conformance.cases.boot import run

        context = self.context(None)
        context.read.side_effect = None
        context.read.return_value = {"text": ""}
        with patch("time.sleep"), patch("time.monotonic", side_effect=range(20)):
            with self.assertRaisesRegex(ConformanceError, "did not render initial output"):
                run(context)


class NormalizationTests(unittest.TestCase):
    def test_normalize_path_handles_drive_and_posix_paths(self) -> None:
        self.assertEqual(normalize_path(r"C:\Users\Test\nebula"), "/c/Users/Test/nebula")
        self.assertEqual(normalize_path("/tmp//nebula/"), "/tmp/nebula")
        self.assertEqual(normalize_path("/"), "/")

    def test_normalize_text_unifies_newlines_and_trailing_space(self) -> None:
        self.assertEqual(normalize_text("alpha  \r\nbeta\r\n\r\n"), "alpha\nbeta")

    def test_shell_category_accepts_paths_and_labels(self) -> None:
        self.assertEqual(shell_category(r"C:\Windows\System32\WindowsPowerShell.exe"), "powershell")
        self.assertEqual(shell_category("/bin/zsh"), "zsh")
        self.assertEqual(shell_category("Nushell"), "nu")
        self.assertIsNone(shell_category("unknown-shell"))

    def test_line_match_accepts_output_attached_to_a_wrapped_command(self) -> None:
        text = (
            "❯ Write-Output ('NEBULA_COLS_2_' + "
            "$Host.UI.RawUI.WindowSNEBULA_COLS_2_57\n❯"
        )
        match = find_last_line_match(re.compile(r"NEBULA_COLS_2_(\d+)"), text)
        self.assertIsNotNone(match)
        assert match is not None
        self.assertEqual(match.group(1), "57")


class ComparisonTests(unittest.TestCase):
    def test_new_ssh_capability_cannot_remain_silently_skipped(self) -> None:
        from conformance.cases.ssh_loop import run

        with self.assertRaises(SkipCase):
            run(SimpleNamespace(description={"capabilities": []}))
        with self.assertRaises(ConformanceError):
            run(SimpleNamespace(description={"capabilities": ["ssh.open"]}))

    def test_flatten_and_filter_apply_glob_rules(self) -> None:
        flat = flatten({"cases": {"boot": {"status": "passed", "duration_ms": 4}}})
        self.assertEqual(
            filter_flat(flat, ["cases.*.duration_ms"]),
            {"cases.boot.status": "passed"},
        )

    def test_cross_platform_whitelist_ignores_only_documented_fields(self) -> None:
        first = {
            "schema_version": 1,
            "platform": "windows-x86_64",
            "cases": {
                "boot": {"status": "passed", "shell_category": "powershell"},
                "echo": {"status": "passed", "tail_contains_marker": True},
                "ssh_loop": {"status": "skipped", "reason": "missing"},
            },
            "summary": {"total": 3, "passed": 2, "failed": 0, "skipped": 1},
        }
        second = json.loads(json.dumps(first))
        second["platform"] = "linux-x86_64"
        second["cases"]["boot"]["shell_category"] = "bash"
        second["cases"]["ssh_loop"] = {"status": "passed"}
        second["summary"]["passed"] = 3
        second["summary"]["skipped"] = 0

        with tempfile.TemporaryDirectory() as directory:
            golden = Path(directory)
            (golden / "whitelist.json").write_text(
                json.dumps(
                    {
                        "volatile": {},
                        "cross_platform": {
                            "platform": "identity",
                            "cases.boot.shell_category": "default shell",
                            "cases.ssh_loop.*": "optional",
                            "summary.passed": "optional",
                            "summary.skipped": "optional",
                        },
                    }
                ),
                encoding="utf-8",
            )
            self.assertEqual(compare_reports([first, second], golden), [])
            second["cases"]["echo"]["tail_contains_marker"] = False
            errors = compare_reports([first, second], golden)
            self.assertTrue(any("tail_contains_marker" in error for error in errors))

    def test_platform_golden_serves_every_architecture_of_a_family(self) -> None:
        from conformance.harness import compare_platform_golden, stable_flat

        report = {
            "schema_version": 1,
            "platform": "windows-x86_64",
            "cases": {"boot": {"status": "passed", "duration_ms": 3}},
            "summary": {"total": 1, "passed": 1, "failed": 0, "skipped": 0},
        }
        with tempfile.TemporaryDirectory() as directory:
            golden = Path(directory)
            (golden / "whitelist.json").write_text(
                json.dumps({"volatile": {"cases.*.duration_ms": "timing"}, "cross_platform": {}}),
                encoding="utf-8",
            )
            expected = stable_flat(report, golden)
            self.assertEqual(expected["platform"], "windows")
            (golden / "windows.json").write_text(json.dumps(expected), encoding="utf-8")
            arm64 = json.loads(json.dumps(report))
            arm64["platform"] = "windows-aarch64"
            self.assertEqual(compare_platform_golden(arm64, golden), [])
            arm64["cases"]["boot"]["status"] = "failed"
            self.assertTrue(compare_platform_golden(arm64, golden))


class ArchiveSafetyTests(unittest.TestCase):
    def test_new_portable_package_resolves_only_the_product_executable(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "Pebrel-v1.6.0-windows-x64.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr("pebrel.exe", b"MZfixture")
                output.writestr("runtime/pebrel-hook.exe", b"MZhelper")
                output.writestr("runtime/OpenConsole.exe", b"MZhost")
            app = ResolvedApp(archive)
            try:
                self.assertEqual(app.executable.name, "pebrel.exe")
                self.assertEqual(app.executable.read_bytes(), b"MZfixture")
            finally:
                app.close()

    def test_duplicate_product_binaries_remain_ambiguous(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "pebrel.exe").write_bytes(b"MZnew")
            (root / "nebula.exe").write_bytes(b"MZold")
            with self.assertRaisesRegex(ConformanceError, "2 product executables"):
                ResolvedApp(root)

    def test_macos_bundle_resolves_declared_executable_and_rejects_other_paths(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve() / "Pebrel Preview.app"
            binary = root / "Contents" / "MacOS" / "pebrel"
            binary.parent.mkdir(parents=True)
            binary.write_bytes(b"fixture")
            info = root / "Contents" / "Info.plist"
            info.write_bytes(plistlib.dumps({"CFBundleExecutable": "pebrel"}))
            app = ResolvedApp(root)
            self.assertEqual(app.executable, binary)
            app.close()
            info.write_bytes(plistlib.dumps({"CFBundleExecutable": "../elsewhere"}))
            with self.assertRaisesRegex(ConformanceError, "unexpected app executable"):
                ResolvedApp(root)

    def test_zip_member_cannot_escape_extraction_root(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            archive = root / "bad.zip"
            with zipfile.ZipFile(archive, "w") as output:
                output.writestr("../outside/nebula", "not an executable")
            with self.assertRaisesRegex(ConformanceError, "escapes extraction root"):
                ResolvedApp(archive)
            self.assertFalse((root.parent / "outside" / "nebula").exists())


class LaunchCaptureTests(unittest.TestCase):
    def test_screenshot_requires_success_and_a_nonempty_file(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            destination = root / "capture.png"
            with (root / "capture.log").open("wb") as log, patch(
                "conformance.macos_launch.subprocess.run", return_value=SimpleNamespace(returncode=0),
            ):
                self.assertEqual(capture_screenshot(destination, log), "unavailable")
                destination.write_bytes(b"")
                self.assertEqual(capture_screenshot(destination, log), "unavailable")
                destination.write_bytes(b"screenshot")
                self.assertEqual(capture_screenshot(destination, log), "captured")

    def test_screenshot_failure_does_not_fail_the_launch_test(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            destination = root / "capture.png"
            destination.write_bytes(b"partial")
            with (root / "capture.log").open("wb") as log, patch(
                "conformance.macos_launch.subprocess.run", return_value=SimpleNamespace(returncode=1),
            ):
                self.assertEqual(capture_screenshot(destination, log), "unavailable")

    def test_screenshot_errors_do_not_fail_the_launch_test(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with (root / "capture.log").open("wb") as log:
                for error in (OSError("capture unavailable"), subprocess.TimeoutExpired("screencapture", 15)):
                    with self.subTest(error=error), patch(
                        "conformance.macos_launch.subprocess.run", side_effect=error,
                    ):
                        self.assertEqual(capture_screenshot(root / "capture.png", log), "unavailable")


if __name__ == "__main__":
    unittest.main()
