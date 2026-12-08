"""Compare the visible prompt in the packaged terminal against ConsoleHost."""
import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp


def set_powerline(path, enabled):
    lines = path.read_text(encoding="utf-8-sig").splitlines()
    lines = [line for line in lines if not line.startswith("powerline=")]
    path.write_text("\n".join([*lines, f"powerline={int(enabled)}", ""]), encoding="utf-8")


def check_shell(app, root, shell, baseline):
    root = root / shell
    ctx = ConformanceContext(app, "windows-x86_64", root / "config", root / "work", root / "logs")
    ctx.prepare()
    config = ctx.config_dir / "pebrel_settings.txt"
    with config.open("a", encoding="utf-8") as out:
        out.write(f"shell={shell}\n")
    set_powerline(config, False)
    executable = shutil.which(shell)
    if executable is None:
        raise RuntimeError(f"The runner must provide {shell}")
    reference = subprocess.check_output(
        [executable, "-NoLogo", "-NoProfile", "-NonInteractive", "-Command",
         "[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false); [Console]::Write((prompt))"],
        cwd=ctx.work_dir,
    ).decode("utf-8").rstrip()
    evidence = []
    try:
        ctx.start()
        ctx.refresh_targets()
        for step, enabled in enumerate([False, True, False, False]):
            set_powerline(config, enabled)
            if step == 3:
                ctx.prompt("function global:prompt { 'PROFILE-' + 'PROMPT> ' }")
            marker = f"CHECKPOINT-{step}-"
            cmd = f"Clear-Host; Write-Output ('CHECK' + 'POINT-{step}-' + $PID + '-' + $PSVersionTable.PSVersion.Major)"
            ctx.prompt(cmd)

            def observation():
                lines = [line.rstrip() for line in ctx.read(ctx.pane_id, 30)["text"].splitlines() if line.strip()]
                marked = next((line for line in reversed(lines) if line.startswith(marker)), "")
                return marked, lines[-1] if lines else ""

            def matches(item):
                marked, last = item
                if not marked or last == marked:
                    return False
                if step == 3:
                    return last == "PROFILE-PROMPT>"
                if enabled:
                    return last == "❯"
                return last.endswith("❯") and last != reference if baseline else last == reference

            marked, line = ctx.poll(observation, matches, f"{shell}: prompt at step {step}", 18)
            identity = marked.removeprefix(marker)
            evidence.append({"powerline": enabled, "session": identity, "matches_consolehost": line == reference,
                             "theme_arrow": line.endswith("❯"), "custom_prompt": line == "PROFILE-PROMPT>"})
        if len({s["session"] for s in evidence}) != 1:
            raise AssertionError("The shell restarted between toggle operations")
        expected_major = 5 if shell == "powershell" else 7
        if evidence[0]["session"].split("-")[-1] != str(expected_major):
            raise AssertionError(f"The pane did not start the selected {shell}")
        return evidence
    finally:
        ctx.stop(force=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package")
    parser.add_argument("output", type=Path)
    parser.add_argument("--baseline", action="store_true")
    args = parser.parse_args()
    app = ResolvedApp(args.package)
    try:
        with tempfile.TemporaryDirectory(prefix="pp-") as directory:
            results = {shell: check_shell(app, Path(directory), shell, args.baseline)
                       for shell in ("powershell", "pwsh")}
    finally:
        app.close()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
