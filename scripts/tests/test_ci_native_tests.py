from __future__ import annotations

from fnmatch import fnmatchcase
import json
import os
import subprocess
import re
from pathlib import Path
import shutil
import sys
import tempfile
import textwrap
import tomllib
import unittest
from unittest.mock import patch

from scripts.ci_native_tests import main, native_commands
from scripts.stable_release import expected_asset_names


class NativeSuiteTests(unittest.TestCase):
    def test_required_lint_plans_runners_before_native_jobs(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        lint = workflow.split("\n  lint:\n", 1)[1].split("\n  native-tests:\n", 1)[0]
        self.assertIn("name: lint", lint)
        self.assertIn("Test CI contracts before matrix planning", lint)
        for contract in (
            "scripts.tests.test_ci_plan",
            "scripts.tests.test_ci_native_tests",
            "scripts.tests.test_stable_release",
            "scripts.tests.test_ci_cache",
            "scripts.tests.test_platform_cfg",
            "scripts.tests.test_pr_size_workflow",
        ):
            self.assertIn(contract, lint)
        self.assertIn("python scripts/ci_plan.py", lint)
        self.assertIn('--event-path "$GITHUB_EVENT_PATH"', lint)
        self.assertLess(
            lint.index("cargo fmt"),
            lint.index("Test CI contracts before matrix planning"),
        )
        self.assertLess(
            lint.index("Test CI contracts before matrix planning"),
            lint.index("python scripts/ci_plan.py"),
        )
        self.assertLess(
            lint.index("python3 scripts/check_platform_cfg.py"),
            lint.index("python scripts/ci_plan.py"),
        )
        platform_step = lint.split("Check platform cfg budget before native jobs", 1)[1].split("      - name:", 1)[0]
        self.assertNotIn("continue-on-error", platform_step)
        self.assertNotIn("--update", platform_step)
        for job, output, needs in (
            ("native-tests", "native_matrix", "needs: lint"),
            ("native-checks", "check_matrix", "needs: [lint, native-tests]"),
        ):
            body = workflow.split(f"\n  {job}:\n", 1)[1]
            body = re.split(r"\n  [a-z][a-z-]*:\n", body, maxsplit=1)[0]
            self.assertIn(needs, body)
            self.assertIn(f"fromJSON(needs.lint.outputs.{output})", body)
            self.assertNotIn("pull_request.draft", body)
            self.assertNotIn("matrix.tier", body)
        self.assertIn("cargo check --locked --workspace --release", workflow)
        # Native validation never needs to retain checkout credentials.
        checkouts = re.findall(r"- uses: actions/checkout@[^\n]+\n(.*?)(?=      - |\Z)",
                               workflow, re.S)
        self.assertTrue(checkouts)
        for checkout in checkouts:
            self.assertIn("persist-credentials: false", checkout)

    def test_packages_run_after_merge_or_manual_dispatch_not_for_prs(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/preview-packages.yml").read_text(encoding="utf-8")
        events = workflow.split("\non:\n", 1)[1].split("\nconcurrency:", 1)[0]
        triggers = set(re.findall(r"^  ([a-z_]+):", events, re.M))
        self.assertEqual(triggers, {"push", "workflow_dispatch"})
        push = re.search(r"^  push:(.*?)(?=^  [a-z_]+:|\Z)", events, re.M | re.S)
        self.assertIsNotNone(push)
        self.assertIn("branches: [main]", push.group(1))
        self.assertIn("paths:", push.group(1))
        self.assertIn("preview_macos_matrix(os.environ['GITHUB_EVENT_NAME'])", workflow)
        self.assertIn("include: ${{ fromJSON(needs.prepare.outputs.macos_matrix) }}", workflow)
        self.assertIn('if [[ "$GITHUB_EVENT_NAME" == push ]]; then\n            notes_args=(--development-check)', workflow)
        self.assertNotIn('runner: macos-26-intel', workflow)
        # Packaging still needs explicit dispatch to create a public release.
        self.assertIn("github.event_name == 'workflow_dispatch' && inputs.publish == true", workflow)
        stable = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        stable_events = stable.split("\non:\n", 1)[1].split("\nconcurrency:", 1)[0]
        self.assertEqual(set(re.findall(r"^  ([a-z_]+):", stable_events, re.M)),
                         {"push", "workflow_dispatch", "workflow_call"})
        self.assertIn('tags: ["v*.*.*"]', stable_events)

    def test_stable_rpm_is_installed_in_disposable_fedora_before_release_upload(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        prepare, rest = workflow.split("\n  prepare:\n", 1)[1].split("\n  linux:\n", 1)
        linux = rest.split("\n  macos:\n", 1)[0]
        aggregate, publish = rest.split("\n  aggregate:\n", 1)[1].split("\n  publish:\n", 1)
        self.assertIn('name for name in expected_asset_names(version) if name.endswith(".rpm")', prepare)
        self.assertIn('output.write(f"rpm_asset={rpm_asset}', prepare)
        self.assertIn("rpm_asset: ${{ steps.metadata.outputs.rpm_asset }}", prepare)
        install = linux.split("sudo apt-get install", 1)[1].split("\n      - ", 1)[0]
        for tool in ("rpm", "rpm2cpio", "cpio", "diffutils"):
            self.assertIn(tool, install.split())
        upload = linux.split("name: stable-package-linux-${{ matrix.asset_architecture }}", 1)[1].split("if-no-files-found:", 1)[0]
        self.assertIn("dist/*.rpm", upload)

        smoke = aggregate.split("--mark-platform-previews", 1)[1].split("Upload complete stable release set", 1)[0]
        self.assertIn("if: ${{ needs.prepare.outputs.rpm_asset != '' }}", smoke)
        for job in (linux, smoke, publish):
            self.assertIn("RPM_ASSET: ${{ needs.prepare.outputs.rpm_asset }}", job)
        self.assertNotIn("continue-on-error", smoke)
        self.assertIn("docker run --rm -i --env PACKAGE_VERSION", smoke)
        self.assertIn("src=$PWD/release-dist/$RPM_ASSET,dst=/tmp/pebrel.rpm,readonly", smoke)
        self.assertRegex(smoke, r"fedora:\d+ bash -euo pipefail <<'FEDORA'")
        container = smoke.split("<<'FEDORA'\n", 1)[1].split("\n          FEDORA", 1)[0]
        for command in ("dnf -y install /tmp/pebrel.rpm", "rpm -q", '"$PACKAGE_VERSION x86_64"',
                        "rpm -V pebrel", "test -x /usr/bin/pebrel-hook", "/usr/bin/pebrel --version",
                        'test "$version" = "$PACKAGE_VERSION"', "dnf -y remove pebrel",
                        "test ! -e /usr/bin/pebrel", "test ! -e /usr/bin/pebrel-hook"):
            self.assertIn(command, container)

    @unittest.skipUnless(os.name != "nt" and shutil.which("bash"), "POSIX release shell")
    def test_stable_build_and_release_commands_match_manifest_across_rpm_boundary(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        package = workflow.split("- name: Package stable Linux assets", 1)[1].split("\n      - ", 1)[0]
        build = package.split("export SOURCE_DATE_EPOCH\n", 1)[1]
        build = build.replace("bash scripts/package-linux.sh", r"printf '%s\n'")
        publish = workflow.split("\n  publish:\n", 1)[1]
        # Expand the workflow arrays offline, then match globs against the manifest in memory.
        script = publish[publish.index("android_assets=()"):publish.index('--target "$GITHUB_SHA"')]
        script = script.replace('gh release create "$tag"', r"printf '%s\n'")

        def arguments(source, env):
            return subprocess.run(
                [shutil.which("bash"), "-efc", source], env=env,
                capture_output=True, text=True, check=True,
            ).stdout.splitlines()

        for version in ("2.2.2", "2.7.2", "2.7.3", "2.7.10"):
            with self.subTest(version=version):
                names = expected_asset_names(version)
                env = {"PATH": "", "PACKAGE_VERSION": version, "LINUXDEPLOY": "linuxdeploy",
                       "INCLUDE_ANDROID": str(any(name.endswith(".apk") for name in names)).lower(),
                       "RPM_ASSET": next((name for name in names if name.endswith(".rpm")), ""),
                       "PACKAGE_ARCHITECTURE": "x64"}
                self.assertEqual(arguments(build, env).count("--with-rpm"), int(bool(env["RPM_ASSET"])))
                self.assertNotIn("--with-rpm", arguments(build, {**env, "PACKAGE_ARCHITECTURE": "arm64"}))
                expected = [f"release-dist/{name}" for name in (*names, "SHA256SUMS")]
                available = [*expected, "release-dist/RELEASE_NOTES.md"]
                actual = []
                for pattern in arguments(script, env):
                    actual.extend([name for name in available if fnmatchcase(name, pattern)] or [pattern])
                self.assertCountEqual(actual, expected)

    def test_every_pr_and_merge_group_runs_without_path_exclusions(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        events = workflow.split("\non:\n", 1)[1].split("\nconcurrency:", 1)[0]
        for event in ("pull_request", "merge_group"):
            declaration = re.search(rf"^  {event}:(.*?)(?=^  [a-z_]+:|\Z)", events, re.M | re.S)
            self.assertIsNotNone(declaration)
            self.assertNotIn("paths", declaration.group(1))
            self.assertNotIn("branches", declaration.group(1))
            if event == "pull_request":
                # Drafts and ready PRs share a path policy; readiness changes no source.
                self.assertIn("types: [opened, synchronize, reopened]", declaration.group(1))
                self.assertNotIn("ready_for_review", declaration.group(1))
            else:
                self.assertNotIn("types", declaration.group(1))
        self.assertIn("branches: [main]", events)
        self.assertNotIn("branches-ignore", events)
        self.assertNotIn("pull_request_target", workflow)
        self.assertNotIn("contents: write", workflow)
        self.assertIn("cancel-in-progress: ${{ github.event_name == 'pull_request'", workflow)

    def test_arm_job_requires_native_execution_and_matching_console_runtime(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        self.assertIn("windows-11-arm", workflow)
        self.assertIn("host: aarch64-pc-windows-msvc", workflow)
        self.assertIn("OSArchitecture -ne 'Arm64'", workflow)
        self.assertIn("-Architecture $architecture", workflow)
        self.assertLess(workflow.index("Prepare pinned Windows console runtime"),
                        workflow.index("Test complete workspace"))
        preview = (root / ".github/workflows/preview-packages.yml").read_text(encoding="utf-8")
        windows = preview.split("\n  windows:\n", 1)[1].split("\n  aggregate:", 1)[0]
        self.assertNotIn("prepare-windows-runtime.ps1", preview.split("\njobs:", 1)[1].split("\n  windows:", 1)[0])
        self.assertLess(windows.index("prepare-windows-runtime.ps1"),
                        windows.index("cargo test --locked --workspace"))
        self.assertIn("python scripts/conformance/windows_standard_user.py scripts/conformance/run.py", windows)

    def test_full_workspace_and_interactions_share_one_unfiltered_invocation(self):
        rust = [command for command in native_commands() if command[:2] == ["cargo", "test"]]
        self.assertEqual(len(rust), 1)
        command = rust[0]
        self.assertEqual(command[1], "test")
        self.assertIn("--locked", command)
        self.assertIn("--workspace", command)
        self.assertEqual(command[command.index("--features") + 1], "pebrel/gpui-test-support")
        self.assertNotIn("--exclude", command)
        self.assertNotIn("--lib", command)
        self.assertNotIn("--skip", command)
        self.assertNotIn("--", command)

    def test_actual_product_feature_graph_is_also_checked(self):
        for runner in ("cargo", "nextest"):
            with self.subTest(runner=runner):
                checks = [command for command in native_commands(runner) if command[:2] == ["cargo", "check"]]
                self.assertEqual(len(checks), 1)
                command = checks[0]
                self.assertEqual(command[command.index("--features") + 1], "gpui-shell")
                self.assertEqual(command[command.index("--bin") + 1], "pebrel")

    def test_nextest_runs_all_native_targets_and_preserves_doctests(self):
        commands = native_commands("nextest")
        tests = [command for command in commands if command[:3] == ["cargo", "nextest", "run"]]
        docs = [command for command in commands if command[:2] == ["cargo", "test"]]
        self.assertEqual(len(tests), 1)
        self.assertEqual(len(docs), 1)
        self.assertIn("--doc", docs[0])
        self.assertNotIn("--doc", tests[0])
        for command, profile_flag in ((tests[0], "--cargo-profile"), (docs[0], "--profile")):
            self.assertIn("--locked", command)
            self.assertIn("--workspace", command)
            self.assertIn("--timings", command)
            self.assertEqual(command[command.index("--features") + 1], "pebrel/gpui-test-support")
            self.assertEqual(command[command.index(profile_flag) + 1], "ci")
            self.assertEqual(command[command.index("--config") + 1], ".github/ci-profile.toml")
            for excluded in ("--exclude", "--lib", "--skip", "--filterset", "--partition", "--no-run"):
                self.assertNotIn(excluded, command)
        self.assertIn("--no-fail-fast", tests[0])
        self.assertEqual(tests[0][tests[0].index("--retries") + 1], "0")
        self.assertLess(commands.index(tests[0]), commands.index(docs[0]))

    def test_native_workflow_installs_nextest_without_changing_release_callers(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        native = workflow.split("\n  native-tests:\n", 1)[1].split("\n  native-checks:\n", 1)[0]
        install = native.split("- name: Install the pinned native test runner", 1)[1].split("      - uses:", 1)[0]
        self.assertIn("uses: taiki-e/install-action@v2", install)
        self.assertIn("tool: cargo-nextest@0.9.146", install)
        self.assertNotIn("if:", install)
        self.assertIn("run: python scripts/ci_native_tests.py --runner nextest", native)
        release = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
        self.assertIn("run: python scripts/ci_native_tests.py\n", release)

    def test_nextest_reserves_only_shared_settings_and_exact_bounded_io_fixtures(self):
        root = Path(__file__).resolve().parents[2]
        config = tomllib.loads((root / ".config/nextest.toml").read_text(encoding="utf-8"))
        self.assertEqual(config["test-groups"], {"theme-studio": {"max-threads": 1}})
        self.assertEqual(config["profile"]["default"], {
            "overrides": [{
                "filter": "test(serial_editor_saves_reloads_and_reopens_without_ssh_username)"
                          " or test(gpui_shell::settings_pane::theme_studio_tests::)"
                          " or test(ctrl_wheel_font_zoom_toggle_gates_zoom_and_terminal_scroll)"
                          " or test(ctrl_wheel_font_zoom_setting_is_searchable_and_has_a_visible_switch)"
                          " or test(=gpui_shell::settings_pane::tests::automatic_command_output_switch_is_searchable_and_persists)"
                          " or test(environment_refresh_switch_is_searchable_and_persists)"
                          " or test(pasted_proxy_scheme_updates_the_visible_protocol_and_saved_url)"
                          " or test(=gpui_shell::settings_pane::tests::custom_proxy_bypass_list_persists_and_clears)"
                          " or test(capsule_uses_inset_thumb_full_hit_targets_and_keyboard_selection)"
                          " or test(completion_capsules_keep_all_chinese_choices_at_large_font_size)"
                          " or test(font_size_click_input_commits_cancels_and_bounds_values)"
                          " or test(cjk_dropdown_selection_preserves_the_english_font_chain)"
                          " or test(review_regression_font_fields_align_and_dropdown_toggles_with_search)"
                          " or test(=gpui_shell::workspace::keyboard_bindings::tests::dispatch::hybrid_completion_uses_window_tab_dispatch_in_both_workspace_layouts)"
                          " or test(=gpui_shell::workspace::windowing::startup::startup_tests::launch_visibility_reaches_the_actual_workspace)"
                          " or test(=gpui_shell::workspace::windowing::elevated_launch::tests::elevated_launch_reuses_window_and_preserves_each_program_and_directory)"
                          " or test(=gpui_shell::workspace::windowing::elevated_launch::tests::elevated_launch_new_window_policy_and_invalid_requests_preserve_existing_tabs)"
                          " or test(=gpui_shell::workspace::windowing::elevated_launch::tests::update_recovery_tracks_its_windows_and_retries_only_missing_slots)"
                          " or test(=gpui_shell::settings_pane::tests::rename_keymap_row_is_searchable_and_enters_capture)"
                          " or test(=gpui_shell::settings_pane::providers::interaction_tests::api_key_and_json_edits_stay_in_sync_without_recursive_updates)"
                          " or test(=gpui_shell::workspace::windowing::elevated_launch::tests::elevated_hold_is_scoped_to_each_forwarded_pane)"
                          " or test(=gpui_shell::workspace::windowing::startup::startup_tests::cli_hold_reaches_the_initial_pane_after_successful_exit)"
                          " or test(=gpui_shell::settings_pane::command_history::tests::command_history_persistence_switch_saves_and_drives_the_write_gate)",
                "test-group": "theme-studio",
            }, {
                "filter": "test(=gpui_shell::terminal::view::startup_tests::"
                          "git_completion_real_repository_reaches_all_modes_and_preserves_quoted_edits)",
                "threads-required": "num-test-threads",
            }, {
                "filter": "test(=git_completion::tests::real_explicit_tracking_creates_and_inherits_the_expected_upstream)"
                          " or test(=git_completion::tests::real_remote_guesses_follow_configuration_and_refspecs)"
                          " or test(=git_completion::tests::real_branches_cache_invalidation_and_directory_context)",
                "threads-required": "num-test-threads",
            }, {
                "filter": "test(=completion::tests::completion_requests_work_without_a_view_and_keep_repository_invalidation)"
                          " or test(=completion::tests::editor_cursor_requests_replace_only_the_active_token_and_keep_following_options)"
                          " or test(=completion::tests::checkout_completion_combines_branches_and_paths_and_scopes_remote_demand)"
                          " or test(=completion::tests::explicit_tracking_requests_keep_edits_scoped_and_do_not_execute)"
                          " or test(=completion::tests::network_completion_reads_configured_remotes_and_refspecs_without_network_access)",
                "threads-required": "num-test-threads",
            }, {
                "filter": "test(=ai_hook::unix::tests::"
                          "local_hook_socket_routes_identity_and_releases_its_private_directory)",
                "threads-required": "num-test-threads",
            }, {
                "filter": "test(=tty::windows::test::bash_input::"
                          "git_bash_wrapped_input_can_be_fully_erased_in_byte_and_utf8_locales)",
                "threads-required": "num-test-threads",
            }, {
                "filter": "test(=ai_hook::native_events::subagent_tests::"
                          "antigravity_in_process_subagents_never_hijack_primary_conversation_or_turn)",
                "threads-required": "num-test-threads",
            }],
        })

        unix_hook = (root / "pebrel_app/src/ai_hook/unix.rs").read_text(encoding="utf-8")
        self.assertIn("fn local_hook_socket_routes_identity_and_releases_its_private_directory(", unix_hook)

        serial = (root / "pebrel_app/src/gpui_shell/ssh_settings/serial_tests.rs").read_text(encoding="utf-8")
        self.assertIn("fn serial_editor_saves_reloads_and_reopens_without_ssh_username(", serial)
        self.assertIn("let _lock = lock_theme_studio();", serial)
        self.assertIn("SettingsBytesGuard::capture()", serial)

        # 核对真实函数名，避免配置和期望同时保留旧名字却漏掉写设置的测试。
        segmented = (root / "pebrel_app/src/gpui_shell/settings_pane/segmented/tests.rs").read_text(encoding="utf-8")
        for name in (
            "capsule_uses_inset_thumb_full_hit_targets_and_keyboard_selection",
            "completion_capsules_keep_all_chinese_choices_at_large_font_size",
        ):
            self.assertIn(f"fn {name}(", segmented)

        # 这些夹具同样会写共享设置；只加入真实函数，不放宽其它测试的调度。
        elevated = (root / "pebrel_app/src/gpui_shell/workspace/windowing/elevated_launch.rs").read_text(encoding="utf-8")
        for name in (
            "elevated_launch_reuses_window_and_preserves_each_program_and_directory",
            "elevated_launch_new_window_policy_and_invalid_requests_preserve_existing_tabs",
            "update_recovery_tracks_its_windows_and_retries_only_missing_slots",
        ):
            self.assertIn(f"fn {name}(", elevated)

        history = (root / "pebrel_app/src/gpui_shell/settings_pane/command_history/tests.rs").read_text(encoding="utf-8")
        self.assertIn("fn command_history_persistence_switch_saves_and_drives_the_write_gate(", history)

        startup = (root / "pebrel_app/src/gpui_shell/workspace/windowing/startup.rs").read_text(encoding="utf-8")
        self.assertIn("fn launch_visibility_reaches_the_actual_workspace(", startup)

        bash_input = (root / "pebrel_terminal/src/tty/windows/test/bash_input.rs").read_text(encoding="utf-8")
        self.assertIn(
            "fn git_bash_wrapped_input_can_be_fully_erased_in_byte_and_utf8_locales()",
            bash_input,
        )

        subagents = (root / "pebrel_app/src/ai_hook/native_events/subagent_tests.rs").read_text(encoding="utf-8")
        self.assertIn(
            "fn antigravity_in_process_subagents_never_hijack_primary_conversation_or_turn()",
            subagents,
        )
        # 成功准入夹具独占资源；故意阻塞 worker 的 fail-closed 用例仍使用普通调度。
        timeout_fixture = "antigravity_timeout_queue_full_and_incomplete_scan_never_replace_foreground_identity"
        self.assertIn(f"fn {timeout_fixture}()", subagents)
        for override in config["profile"]["default"]["overrides"]:
            self.assertNotIn(timeout_fixture, override["filter"])

    def test_native_caches_are_default_branch_snapshots_not_per_pr_uploads(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        native = workflow.split("\n  native-tests:\n", 1)[1].split("\n  native-checks:\n", 1)[0]
        for cache_id, save_name in (("rust-cache", "Save compiled workload"),
                                   ("macos-release-cache", "Save macOS release workload")):
            cache = native.split(f"id: {cache_id}\n", 1)[1].split("\n      - ", 1)[0]
            self.assertIn("revision: dependencies-v1", cache)
            self.assertIn("save-if: ${{ github.ref == format('refs/heads/{0}', github.event.repository.default_branch) }}", cache)
            save = native.split(f"- name: {save_name}", 1)[1].split("\n      - ", 1)[0]
            self.assertIn(f"success() && steps.{cache_id}.outputs.save-enabled == 'true'", save)
            self.assertNotIn("always()", save)
            self.assertIn(f"steps.{cache_id}.outputs.cache-hit != 'true'", save)
        self.assertLess(native.index("Test complete workspace"), native.index("Save compiled workload"))
        self.assertLess(native.index("Restore macOS release workload"), native.index("Test complete workspace"))
        self.assertLess(native.index("Save compiled workload"), native.index("Check macOS release workspace"))
        release_cache = native.split("- name: Restore macOS release workload", 1)[1].split("\n      - ", 1)[0]
        self.assertIn("key: native-release-check", release_cache)
        self.assertIn("target: target/release", release_cache)
        self.assertIn('restore-downloads: "false"', release_cache)

    def test_macos_release_compilation_reuses_the_native_runner(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        native = workflow.split("\n  native-tests:\n", 1)[1].split("\n  native-checks:\n", 1)[0]
        release = native.split("- name: Check macOS release workspace", 1)[1].split("\n      - ", 1)[0]
        self.assertIn("if: ${{ !cancelled() && runner.os == 'macOS' }}", release)
        self.assertIn("run: cargo check --locked --workspace --release --timings", release)
        self.assertNotIn("continue-on-error", native)
        self.assertLess(native.index("Require the AppKit SDK"), native.index("Check macOS release workspace"))
        self.assertLess(native.index("Restore macOS release workload"), native.index("Check macOS release workspace"))
        self.assertLess(native.index("Check macOS release workspace"), native.index("Save macOS release workload"))

    def test_required_contexts_reject_failed_or_missing_native_results(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        report = workflow.split("\n  native-checks:\n", 1)[1]
        self.assertIn("needs: [lint, native-tests]", report)
        # 必需汇总若随取消一起 skipped，GitHub 会接受这个 skipped 结果。
        self.assertIn("if: ${{ always() && inputs.windows_diagnostics_run == '' && needs.lint.result == 'success' }}", report)
        self.assertIn("name: ${{ matrix.name }}", report)
        self.assertIn("fromJSON(needs.lint.outputs.check_matrix)", report)
        self.assertIn("runs-on: ubuntu-24.04", report)
        self.assertIn("shell: python", report)
        self.assertIn("NATIVE_RESULT: ${{ needs.native-tests.result }}", report)
        self.assertNotIn("uses:", report)
        self.assertNotIn("continue-on-error", report)
        script = textwrap.dedent(report.split("        run: |\n", 1)[1])
        for selected in ([], [{"os": "ubuntu-24.04"}]):
            for scheduled in ("true", "false", "invalid"):
                for result in ("success", "failure", "cancelled", "skipped", "", "success\n"):
                    with self.subTest(result=result, selected=selected, scheduled=scheduled), tempfile.TemporaryDirectory() as directory:
                        summary = Path(directory) / "summary.md"
                        completed = subprocess.run(
                            [sys.executable, "-c", script],
                            env={**os.environ, "NATIVE_RESULT": result,
                                 "NATIVE_MATRIX": json.dumps(selected), "SCHEDULED": scheduled,
                                 "CHECK_NAME": "Tests (macos-26-intel)", "GITHUB_STEP_SUMMARY": str(summary)},
                            capture_output=True, text=True, encoding="utf-8", check=False,
                        )
                        accepted = (result == ("success" if selected else "skipped")
                                    and scheduled in {"true", "false"}
                                    and (bool(selected) or scheduled == "false"))
                        self.assertEqual(completed.returncode, 0 if accepted else 1, completed.stderr)
                        if accepted:
                            self.assertIn("Executed successfully" if scheduled == "true" else "Not run:",
                                          summary.read_text(encoding="utf-8"))

    def test_docs_do_not_request_an_empty_native_matrix_and_daily_runs_are_scheduled(self):
        root = Path(__file__).resolve().parents[2]
        workflow = (root / ".github/workflows/linux-lua.yml").read_text(encoding="utf-8")
        native = workflow.split("\n  native-tests:\n", 1)[1].split("\n  native-checks:\n", 1)[0]
        self.assertIn("needs.lint.outputs.native_matrix != '[]'", native)
        self.assertIn("name: Native tests (${{ matrix.os }})", native)
        self.assertRegex(workflow, r'(?m)^  schedule:\n    - cron:')
        lint = workflow.split("\n  lint:\n", 1)[1].split("\n  native-tests:\n", 1)[0]
        self.assertIn("fetch-depth: 0", lint)

    def test_fast_test_profile_preserves_runtime_checks_and_resets_named_overrides(self):
        root = Path(__file__).resolve().parents[2]
        config = tomllib.loads((root / ".github/ci-profile.toml").read_text(encoding="utf-8"))
        workspace = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
        profile = config["profile"]["ci"]
        self.assertEqual(profile["inherits"], "dev")
        self.assertTrue(profile["debug-assertions"])
        self.assertTrue(profile["overflow-checks"])
        for package in workspace["profile"]["dev"]["package"]:
            self.assertEqual(profile["package"][package]["opt-level"], 0)
        self.assertNotIn("release", config["profile"])

    def test_both_python_test_roots_are_discovered(self):
        suites = [command for command in native_commands() if "unittest" in command]
        self.assertEqual(
            {command[command.index("-s") + 1] for command in suites},
            {"scripts/tests", "scripts/conformance/tests"},
        )
        self.assertTrue(all("discover" in command for command in suites))

    def test_success_runs_every_command_and_checks_exit_codes(self):
        for runner in ("cargo", "nextest"):
            with self.subTest(runner=runner), patch("scripts.ci_native_tests.subprocess.run") as run:
                self.assertEqual(main(["--runner", runner]), 0)
                self.assertEqual([call.args[0] for call in run.call_args_list], native_commands(runner))
                self.assertTrue(all(call.kwargs["check"] for call in run.call_args_list))

    def test_failure_stops_the_suite_and_is_not_reported_as_success(self):
        for runner in ("cargo", "nextest"):
            for failed in range(len(native_commands(runner))):
                with self.subTest(runner=runner, failed=failed), patch("scripts.ci_native_tests.subprocess.run") as run:
                    run.side_effect = [None] * failed + [subprocess.CalledProcessError(7, "test")]
                    with self.assertRaises(subprocess.CalledProcessError):
                        main(["--runner", runner])
                    self.assertEqual(run.call_count, failed + 1)

    def test_unknown_runner_is_rejected_before_running_commands(self):
        with self.assertRaises(ValueError):
            native_commands("typo")


if __name__ == "__main__":
    unittest.main()
