"""Require a release to contain the complete, pinned main source."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import subprocess
import tomllib


class ReleaseSourceError(ValueError):
    pass


def git(repo: Path, *args: str) -> str:
    return subprocess.check_output(["git", *args], cwd=repo, text=True).strip()


def blob(repo: Path, revision: str, path: str) -> bytes | None:
    result = subprocess.run(["git", "show", f"{revision}:{path}"], cwd=repo,
                            capture_output=True, check=False)
    return result.stdout if result.returncode == 0 else None


def package_version(value: object) -> str:
    """Validate SemVer before removing a release-only version value."""
    if not isinstance(value, str):
        raise ValueError("package versions must be strings")
    match = re.fullmatch(
        r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)"
        r"(?:-([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?"
        r"(?:\+([0-9A-Za-z-]+(?:\.[0-9A-Za-z-]+)*))?", value)
    if not match or any(int(part) > 2**64 - 1 for part in match.groups()[:3]):
        raise ValueError("invalid package version")
    if match[4] and any(part.isdigit() and len(part) > 1 and part.startswith("0")
                        for part in match[4].split(".")):
        raise ValueError("invalid numeric prerelease identifier")
    return "release-version"


def local_requirement(value: object) -> object:
    # Only a full version with the existing default/caret/tilde/exact operator is
    # release metadata. Ranges and wildcards must stay byte-for-byte unchanged.
    if not isinstance(value, str):
        raise ValueError("dependency versions must be strings")
    match = re.fullmatch(r"([\^~=]?)[ \t]*(.+)", value)
    if match:
        try:
            return (match[1], package_version(match[2]))
        except ValueError:
            pass
    return value


def cargo_metadata(data: bytes, lock: bool) -> dict:
    document = tomllib.loads(data.decode("utf-8"))
    if lock:
        local = {(entry["name"], entry["version"]) for entry in document.get("package", [])
                 if "source" not in entry}
        for entry in document.get("package", []):
            if "source" not in entry:
                entry["version"] = package_version(entry["version"])
            if "dependencies" in entry:
                dependencies = []
                for value in entry["dependencies"]:
                    parts = value.split()
                    if len(parts) == 2 and tuple(parts) in local:
                        value = parts[0] + " " + package_version(parts[1])
                    dependencies.append(value)
                entry["dependencies"] = dependencies
        return document
    package = document.get("package", {})
    if "version" in package and not same_metadata(package["version"], {"workspace": True}):
        package["version"] = package_version(package["version"])
    workspace_package = document.get("workspace", {}).get("package", {})
    if "version" in workspace_package:
        workspace_package["version"] = package_version(workspace_package["version"])
    tables = [document, document.get("workspace", {})]
    tables.extend(document.get("target", {}).values())
    for table in tables:
        for name in ("dependencies", "dev-dependencies", "build-dependencies"):
            for dependency in table.get(name, {}).values():
                if isinstance(dependency, dict) and "path" in dependency and "version" in dependency:
                    dependency["version"] = local_requirement(dependency["version"])
    return document


def android_metadata(data: bytes) -> str:
    def replace(match: re.Match) -> str:
        value = match[3].strip()
        if match[2] == "versionCode":
            if not re.fullmatch(r"[1-9][0-9]*", value):
                raise ValueError("Android versionCode must be a positive integer")
        else:
            quoted = re.fullmatch(r'"([^"\r\n]+)"', value)
            if not quoted:
                raise ValueError("Android versionName must be a version string")
            package_version(quoted[1])
        return match[1] + "release-version"

    return re.sub(r"(?m)^([ \t]*(versionCode|versionName)[ \t]*=[ \t]*)([^\r\n]*)",
                  replace, data.decode("utf-8"))


# Only literal declarations in these reviewed files are release metadata.
# A separator denotes a four-WORD Windows version; None denotes a SemVer string.
WINDOWS_VERSION_FIELDS = {
    "pebrel_app/windows/nebula.rc": (
        (r'FILEVERSION[ \t]+', ',', ''),
        (r'PRODUCTVERSION[ \t]+', ',', ''),
        (r'VALUE[ \t]+"FileVersion",[ \t]*"', None, '"'),
        (r'VALUE[ \t]+"ProductVersion",[ \t]*"', None, '"'),
    ),
    "scripts/installer.iss": (
        (r'#define[ \t]+AppVersion[ \t]+"', None, '"'),
        (r'#define[ \t]+NumericVersion[ \t]+"', '.', '"'),
    ),
}


def windows_metadata(path: str, data: bytes) -> str:
    text = data.decode("utf-8")
    for prefix, separator, quote in WINDOWS_VERSION_FIELDS[path]:
        pattern = rf'(?m)^([ \t]*{prefix})([^"\s]+)({quote}[ \t]*\r?)$'

        def replace(match: re.Match) -> str:
            if separator is None:
                package_version(match[2])
            else:
                parts = match[2].split(separator)
                if len(parts) != 4 or not all(
                        re.fullmatch(r"0|[1-9][0-9]{0,4}", part) and int(part) <= 65535
                        for part in parts):
                    raise ValueError("invalid Windows numeric version")
            return match[1] + "release-version" + match[3]

        text, count = re.subn(pattern, replace, text)
        if count != 1:
            raise ValueError("missing or ambiguous Windows version field")
    return text


def same_metadata(before: object, after: object) -> bool:
    # Python otherwise equates TOML false with 0 and true with 1.
    if type(before) is not type(after):
        return False
    if isinstance(before, dict):
        return before.keys() == after.keys() and all(
            same_metadata(value, after[key]) for key, value in before.items())
    if isinstance(before, (list, tuple)):
        return len(before) == len(after) and all(map(same_metadata, before, after))
    return before == after


def version_only(path: str, before: bytes | None, after: bytes | None) -> bool:
    if before is None or after is None:
        return False
    try:
        if path == "Cargo.lock" or path.endswith("/Cargo.lock"):
            return same_metadata(cargo_metadata(before, True), cargo_metadata(after, True))
        if path == "Cargo.toml" or path.endswith("/Cargo.toml"):
            return same_metadata(cargo_metadata(before, False), cargo_metadata(after, False))
        if path == "mobile/android/app/build.gradle.kts":
            return android_metadata(before) == android_metadata(after)
        if path in WINDOWS_VERSION_FIELDS:
            return windows_metadata(path, before) == windows_metadata(path, after)
    except (ValueError, KeyError, TypeError, AttributeError):
        return False
    return False


def validate_main_source(repo: Path, batch: dict | None = None,
                         main_ref: str = "refs/remotes/origin/main", *,
                         candidate: str = "HEAD", expected_main: str | None = None,
                         require_current: bool = False) -> str:
    if batch is None:
        raw = blob(repo, candidate, "packaging/release-batch.json")
        if raw is None:
            raise ReleaseSourceError("release source requires packaging/release-batch.json")
        batch = json.loads(raw)
    source = batch.get("main")
    if not isinstance(source, str) or not re.fullmatch(r"[0-9a-f]{40}", source):
        raise ReleaseSourceError("release batch must pin the complete main commit")
    if expected_main and source != expected_main:
        raise ReleaseSourceError("release main pin differs from the validated build input")
    if require_current and source != git(repo, "rev-parse", "--verify", f"{main_ref}^{{commit}}"):
        raise ReleaseSourceError("release must pin current main before starting a new build")
    for descendant, message in ((main_ref, "pinned source is not in fetched main"),
                                (candidate, "release candidate omits the pinned main commit")):
        result = subprocess.run(["git", "merge-base", "--is-ancestor", source, descendant],
                                cwd=repo, capture_output=True)
        if result.returncode:
            raise ReleaseSourceError(message)
    changes = subprocess.check_output(
        ["git", "diff", "--raw", "--no-renames", "-z", source, candidate, "--"], cwd=repo)
    fields = changes.split(b"\0")
    if fields.pop() != b"" or len(fields) % 2:
        raise ReleaseSourceError("incomplete source comparison")
    omitted = []
    for header, raw_path in zip(fields[::2], fields[1::2]):
        path = raw_path.decode("utf-8")
        modes = header.decode("ascii").split()[:2]
        metadata = (path in ("packaging/release-batch.json", "CHANGELOG.md")
                    or re.fullmatch(r"docs/release-notes/v[0-9]+\.[0-9]+\.[0-9]+\.md", path))
        if metadata and modes[1] == "100644" and modes[0] in (":000000", ":100644"):
            continue
        if modes != [":100644", "100644"] or not version_only(
                path, blob(repo, source, path), blob(repo, candidate, path)):
            omitted.append(path)
    if omitted:
        raise ReleaseSourceError("release differs from pinned main outside version/notes metadata: "
                                 + ", ".join(omitted))
    return source


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--main-ref", default="refs/remotes/origin/main")
    parser.add_argument("--expected-main", default="")
    parser.add_argument("--require-current", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    source = validate_main_source(Path.cwd(), main_ref=args.main_ref,
                                  expected_main=args.expected_main or None,
                                  require_current=args.require_current)
    if args.output:
        with args.output.open("a", encoding="utf-8") as output:
            output.write(f"main_source={source}\n")
    print("Complete main release source: " + source)
