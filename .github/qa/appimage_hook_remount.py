"""Exercise package installs with two disposable AppImage extractions."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import shlex
import shutil
import subprocess
import tempfile
import time
import tomllib


def checked(command, *, env, cwd, data=None):
    result = subprocess.run(command, env=env, cwd=cwd, input=data, text=True,
                            capture_output=True, timeout=60)
    if result.returncode:
        raise RuntimeError(f"{command}: {result.returncode}\n{result.stderr}\n{result.stdout}")
    return result


def run(image, codex_bin, expectation, report, migrate_from=None):
    image = image.resolve()
    with tempfile.TemporaryDirectory(prefix="appimage-remount-") as tmp:
        root = Path(tmp)
        user = root / "user's test home"
        codex = user / ".codex"
        codex.mkdir(parents=True)
        notify_record = root / "notify-record"
        hook_record = root / "hook-record"
        recorder = root / "original-notifier"
        recorder.write_text('#!/usr/bin/python3\nimport json,sys\nfrom pathlib import Path\n'
                            'Path(sys.argv[1]).write_text(json.dumps(sys.argv[2:]))\n', encoding="utf-8")
        recorder.chmod(0o755)
        config = codex / "config.toml"
        config.write_text(
            'notify = ' + json.dumps([str(recorder), str(notify_record)]) + '\n'
            '[features]\nhooks = true\n', encoding="utf-8"
        )
        custom_hook = {"hooks": [{"type": "command", "command": "true"}]}
        (codex / "hooks.json").write_text(
            json.dumps({"hooks": {"Stop": [custom_hook]}}) + "\n", encoding="utf-8"
        )
        env = {
            "PATH": f"{codex_bin}:/usr/local/bin:/usr/bin:/bin",
            "HOME": str(user),
            "CODEX_HOME": str(codex),
            "PEBREL_CONFIG_DIR": str(user / "pebrel"),
            "PEBREL_HOOK_LOG": str(hook_record),
            "LANG": "C.UTF-8",
        }
        version = checked(["codex", "--version"], env=env, cwd=root).stdout.strip()
        assert version == "codex-cli 0.162.1", version

        def invoke(notify, command):
            helper = Path(notify[0])
            if not helper.exists():
                return False
            payload = '{"type":"agent-turn-complete","thread-id":"qa"}'
            notify_record.unlink(missing_ok=True)
            hook_record.unlink(missing_ok=True)
            checked([*notify, payload], cwd=root, env=env)
            deadline = time.monotonic() + 3
            while not notify_record.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            checked(["/bin/sh", "-c", command], env=env, cwd=root,
                    data='{"hook_event_name":"Stop"}')
            assert json.loads(notify_record.read_text()) == [payload]
            assert len(hook_record.read_text().splitlines()) == 2
            return True

        migrated = None
        if migrate_from:
            old = root / "previous-version"
            old.mkdir()
            prior_image = migrate_from.resolve()
            checked([str(prior_image), "--appimage-extract"], cwd=old, env=env)
            prior = old / "squashfs-root"
            checked([str(prior / "AppRun"), "setup-ai"], cwd=root,
                    env=dict(env, APPIMAGE=str(prior_image), APPDIR=str(prior)))
            stale = Path(tomllib.loads(config.read_text())["notify"][0])
            assert stale == prior / "usr/bin/pebrel-hook" and stale.is_file()
            shutil.rmtree(old)
            assert not stale.exists()
            migrated = str(stale.relative_to(root))

        observations = []
        for name in ["first", "second"]:
            extract = root / ("mount-" + name)
            extract.mkdir()
            checked([str(image), "--appimage-extract"], cwd=extract, env=env)
            mount = extract / "squashfs-root"
            launch_env = dict(env, APPIMAGE=str(image), APPDIR=str(mount))
            checked([str(mount / "AppRun"), "setup-ai"], cwd=root, env=launch_env)
            notify = tomllib.loads(config.read_text())["notify"]
            assert notify[1:] == ["codex", "--chain", str(recorder), str(notify_record)], notify
            helper = Path(notify[0])
            hooks = json.loads((codex / "hooks.json").read_text())["hooks"]
            assert custom_hook in hooks["Stop"]
            marker = json.loads((codex / "hooks.pebrel-managed.json").read_text())
            assert len(marker["groups"]) == 8, marker
            commands = {group["hooks"][0]["command"]
                        for groups in marker["groups"].values() for group in groups}
            assert len(commands) == 1
            command = commands.pop()
            assert shlex.split(command) == [str(helper), "codex", "--hooks=full"]
            for event, groups in marker["groups"].items():
                assert all(group in hooks[event] for group in groups)
            config_hashes = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in
                             [config, codex / "hooks.json", codex / "hooks.pebrel-managed.json"]}
            assert invoke(notify, command)
            shutil.rmtree(extract)
            after_removal = invoke(notify, command)
            observations.append({"helper": str(helper.relative_to(root)), "hashes": config_hashes,
                                 "install_count": len(marker["groups"]),
                                 "runs_after_removal": after_removal})
        stable = expectation == "stable"
        assert (observations[0]["helper"] == observations[1]["helper"]) == stable, observations
        for key in observations[0]["hashes"]:
            assert (observations[0]["hashes"][key] == observations[1]["hashes"][key]) == stable
        assert all(x["runs_after_removal"] == stable for x in observations)
        # Launch the loose AppDir with unrelated inherited parent AppImage hints.
        # The normal portable package must keep using its own shipped sibling.
        portable = root / "portable"
        portable.mkdir()
        checked([str(image), "--appimage-extract"], cwd=portable, env=env)
        native = portable / "squashfs-root"
        path_checks = {}
        if stable:
            mounted = dict(env, APPIMAGE=str(image), APPDIR=str(native))
            non_unicode = root / os.fsdecode(b"xdg-\xff")
            fallback = dict(mounted, XDG_DATA_HOME=str(non_unicode))
            checked([str(native / "AppRun"), "setup-ai"], cwd=root, env=fallback)
            notify = tomllib.loads(config.read_text())["notify"]
            assert Path(notify[0]) == root / observations[-1]["helper"]
            assert invoke(notify, command)
            path_checks["unrepresentable_xdg_used_existing_home_command"] = True
            saved = {p: p.read_bytes() for p in
                     (config, codex / "hooks.json", codex / "hooks.pebrel-managed.json")}
            result = subprocess.run([str(native / "AppRun"), "setup-ai"],
                                    cwd=root, env=dict(fallback, HOME=str(non_unicode)),
                                    text=True, capture_output=True, timeout=60)
            assert result.returncode != 0 and "UTF-8" in result.stderr, (result.returncode, result.stderr)
            assert all(p.read_bytes() == contents for p, contents in saved.items())
            assert invoke(notify, command)
            path_checks["unrepresentable_roots_preserved_callbacks"] = True
        parent = root / "foreign-appimage"
        parent.mkdir()
        other = dict(env, APPIMAGE=str(image), APPDIR=str(parent))
        # AppRun will reset APPDIR to its own root. Launch the installed executable
        # directly with the same bundle library path to exercise the foreign hints.
        other["LD_LIBRARY_PATH"] = str(native / "usr/lib")
        checked([str(native / "usr/bin/pebrel"), "setup-ai"], cwd=root, env=other)
        current = tomllib.loads(config.read_text())["notify"]
        assert Path(current[0]) == native / "usr/bin/pebrel-hook", current
        checked([str(native / "usr/bin/pebrel"), "setup-ai", "--remove"], cwd=root, env=other)
        assert tomllib.loads(config.read_text())["notify"] == [str(recorder), str(notify_record)]
        assert custom_hook in json.loads((codex / "hooks.json").read_text())["hooks"]["Stop"]
        result = {"platform": platform.machine(), "codex": version, "expectation": expectation,
                  "artificial_mounts": 2, "observations": observations, "migrated": migrated,
                  "normal_package_sibling": True, "restored_previous_notifier": True,
                  "provider_path_checks": path_checks}
        report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(report.read_text())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("image", type=Path)
    parser.add_argument("codex_bin", type=Path)
    parser.add_argument("expectation", choices=["stale", "stable"])
    parser.add_argument("report", type=Path)
    parser.add_argument("--migrate-from", type=Path)
    run(**vars(parser.parse_args()))
