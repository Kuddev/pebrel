#!/usr/bin/env python3
"""Compare the stable file-tree toggle and candidate in full native product tests."""
from pathlib import Path
import json
import os
import subprocess
import sys

BASE = "e9a318c1333d7e4dc884a961dbfbb8704f76192b"
CANDIDATE = "38dee1ab836d8882e4efc9cdb0db38c1f5ef9f26"
ROOT = Path(sys.argv[1]).resolve()
OUT = ROOT.parent / "sidepanel-evidence"
PROBE = Path(__file__).with_suffix(".rs").read_text(encoding="utf-8")


def run(args, env=None):
    return subprocess.run(args, cwd=ROOT, env=env, text=True, encoding="utf-8", errors="replace", capture_output=True, timeout=5400)


def main():
    OUT.mkdir(exist_ok=True)
    summaries = []
    for label, commit, synchronous in (("baseline", BASE, True), ("candidate", CANDIDATE, False)):
        subprocess.run(["git", "checkout", "--detach", commit], cwd=ROOT, check=True)
        if label == "candidate":
            architecture = run(["python3", "scripts/check_architecture.py", "--base", BASE])
            (OUT / "candidate-architecture.log").write_text(architecture.stdout + architecture.stderr, encoding="utf-8")
            assert architecture.returncode == 0
        tests = ROOT / "nebula_app/src/display/side_panel/tests.rs"
        original = tests.read_bytes()
        try:
            tests.write_bytes(original + b"\n" + PROBE.encode())
            env = os.environ.copy()
            env["PEBREL_SIDE_PANEL_EXPECT_SYNC"] = "1" if synchronous else "0"
            args = ["cargo", "test", "--locked", "--config", ".github/ci-profile.toml", "--profile", "ci", "-p", "nebula", "--bin", "pebrel", "--features", "gpui-test-support"]
            suite = run(args + ["side_panel", "--", "--skip", "qa_slow_git_is_not_on_the_directory_toggle_thread"], env)
            (OUT / f"{label}-suite.log").write_text(suite.stdout + suite.stderr, encoding="utf-8")
            assert suite.returncode == 0, f"{label}: native side-panel suite failed"
            witness = run(args + ["qa_slow_git_is_not_on_the_directory_toggle_thread", "--", "--nocapture", "--test-threads=1"], env)
            output = witness.stdout + witness.stderr
            (OUT / f"{label}-toggle.log").write_text(output, encoding="utf-8")
            summary = {"variant":label,"source":commit,"suite_exit":suite.returncode,"suite_results":[line for line in suite.stdout.splitlines()if "test result:"in line],"witness_exit":witness.returncode,"witnesses":[line for line in output.splitlines()if "SIDE_PANEL_TOGGLE"in line]}
            summaries.append(summary)
            print(json.dumps(summary), flush=True)
            assert witness.returncode == 0
        finally:
            tests.write_bytes(original)
            (OUT / "summary.json").write_text(json.dumps(summaries,indent=2),encoding="utf-8")


if __name__ == "__main__":
    main()
