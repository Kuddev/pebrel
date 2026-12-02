"""Decide whether a reviewed stable branch has enough new verified fixes to release."""
import argparse
import json
from pathlib import Path
import re
import subprocess

if __package__:
    from .stable_release import validate_version
    from .release_source import validate_main_source
else:
    from stable_release import validate_version
    from release_source import validate_main_source


def published_fix_ids(repo: Path, tag: str) -> set[str]:
    ids = set()
    # The first tagged batch (v2.6.1) points back to the pre-ledger v2.6.0.
    while tag != "v2.6.0":
        result = subprocess.run(["git", "show", f"refs/tags/{tag}:packaging/release-batch.json"],
                                cwd=repo, capture_output=True, text=True, encoding="utf-8")
        if result.returncode:
            raise ValueError(f"cannot read published batch {tag}")
        batch = json.loads(result.stdout)
        fixes, base = batch["fixes"], batch["base"]
        if not isinstance(fixes, list) or not all(isinstance(fix, dict) and
                isinstance(fix.get("id"), str) for fix in fixes):
            raise ValueError(f"invalid published fixes in {tag}")
        if not isinstance(base, str) or not base.startswith("v"):
            raise ValueError(f"invalid published batch predecessor in {tag}")
        validate_version(base[1:])
        if tuple(map(int, base[1:].split("."))) >= tuple(map(int, tag[1:].split("."))):
            raise ValueError(f"invalid published batch predecessor in {tag}")
        ids.update(fix["id"] for fix in fixes)
        tag = base
    return ids


def batch_ready(repo: Path, latest: str, version: str) -> bool:
    validate_version(version)
    if latest == f"v{version}":
        return False
    if not latest.startswith("v"):
        raise ValueError("latest release must be a stable version tag")
    validate_version(latest[1:])
    if tuple(map(int, version.split("."))) <= tuple(map(int, latest[1:].split("."))):
        raise ValueError("batch version must follow the latest stable release")
    manifest = repo / "packaging/release-batch.json"
    if not manifest.exists():
        return False
    batch = json.loads(manifest.read_text(encoding="utf-8"))
    if batch["base"] != latest:
        raise ValueError("batch base differs from the latest stable release")
    main = validate_main_source(repo, batch)
    commits = set(subprocess.check_output(
        ["git", "rev-list", f"{latest}..{main}"], cwd=repo, text=True).splitlines())
    fixes = batch["fixes"]
    if not isinstance(fixes, list):
        raise ValueError("fixes must be a list")
    published = published_fix_ids(repo, latest)
    ids = set()
    for fix in fixes:
        key = fix["id"]
        if not isinstance(key, str) or not re.fullmatch(r"[a-z0-9][a-z0-9._-]*", key) or key in ids:
            raise ValueError("each verified defect needs a distinct stable identifier")
        if key in published:
            raise ValueError(f"{key} already published; not a new verified defect")
        if fix["commit"] not in commits or not isinstance(fix["verification"], str) or not fix["verification"].strip():
            raise ValueError(f"{key} needs a commit in this batch and its verification result")
        ids.add(key)
    print(f"{len(ids)} verified fixes since {latest}")
    if len(ids) >= 10:
        validate_main_source(repo, batch, require_current=True)
        return True
    return False


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--latest", required=True)
    parser.add_argument("--version", required=True)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    ready = batch_ready(Path.cwd(), args.latest, args.version)
    main = ""
    if ready:
        main = json.loads(Path("packaging/release-batch.json").read_text(encoding="utf-8"))["main"]
    with args.output.open("a", encoding="utf-8") as output:
        output.write(f"ready={str(ready).lower()}\nversion={args.version}\nbase={args.latest}\nmain_source={main}\n")
