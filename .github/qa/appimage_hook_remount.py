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


def run(image, codex_bin, expectation, report):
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
        result = {"platform": platform.machine(), "codex": version, "expectation": expectation,
                  "artificial_mounts": 2, "observations": observations}
        report.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(report.read_text())


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("image", type=Path)
    parser.add_argument("codex_bin", type=Path)
    parser.add_argument("expectation", choices=["stale", "stable"])
    parser.add_argument("report", type=Path)
    run(**vars(parser.parse_args()))
