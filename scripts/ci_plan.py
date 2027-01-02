#!/usr/bin/env python3
"""Plan the native CI matrices before GitHub creates runner jobs.

The output file is the path normally supplied as ``GITHUB_OUTPUT``. Validate
the event before requesting runners; draft and ready PRs get the same coverage.
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Sequence


@dataclass(frozen=True)
class Platform:
    runner: str
    macos_arch: str | None = None
    release_only: bool = False

    @property
    def release_check(self) -> bool:
        return self.macos_arch is not None


# 平台目录也是必需检查名称的来源；草稿和 Ready 使用相同的风险策略。
PLATFORMS = (
    Platform("ubuntu-24.04"),
    Platform("ubuntu-24.04-arm"),
    Platform("windows-2022"),
    Platform("macos-26", macos_arch="aarch64"),
    Platform("windows-11-arm"),
    Platform("macos-26-intel", macos_arch="x86_64", release_only=True),
)

DEVELOPMENT_RUNNERS = frozenset(p.runner for p in PLATFORMS if not p.release_only)
DEVELOPMENT_MACS = frozenset(p.runner for p in PLATFORMS if p.macos_arch and not p.release_only)
NON_PR_EVENTS = frozenset(
    {"push", "merge_group", "workflow_dispatch", "workflow_call", "schedule"}
)

# These modules carry negotiated graphics and input across host adapters.
# Match the Rust module file and its children, even when neither contains cfg.
SHARED_TERMINAL_MODULES = (
    "pebrel_terminal/src/event",
    "pebrel_terminal/src/event_loop",
    "pebrel_terminal/src/osc_cwd",
    "pebrel_terminal/src/inline_content",
    "pebrel_terminal/src/inline_image",
    "pebrel_terminal/src/kitty_graphics",
    "pebrel_terminal/src/sixel",
    "pebrel_terminal/src/render",
    "pebrel_terminal/src/term/grid_content",
    "pebrel_terminal/src/term/inline_image",
    "pebrel_terminal/src/term/sixel",
    "pebrel_terminal/src/term/input",
    "pebrel_terminal/src/term/keyboard",
    "pebrel_terminal/src/term/mouse",
    "pebrel_app/src/gpui_shell/terminal",
    "pebrel_app/src/input",
    "pebrel_app/src/product_input",
    "pebrel_app/src/window_context/runtime",
    "pebrel_app/src/runtime_api/command",
    "pebrel_app/src/runtime_api/shortcuts",
    "pebrel_app/src/runtime_api/terminal_read",
    "pebrel_app/src/runtime_api/mobile_bridge",
    "pebrel_app/src/runtime_api/mobile_screen",
    "mobile/link/src/endpoint/runtime",
)


class PlanError(ValueError):
    """An event cannot be converted into a safe CI plan."""


def linux_package_matrix(*, arm64: bool = True) -> list[dict[str, str]]:
    """Keep both package pipelines on the GLIBC 2.35 native baseline."""
    platforms = [
        {"runner": "ubuntu-22.04", "architecture": "x86_64", "asset_architecture": "x64",
         "report_prefix": "linux",
         "linuxdeploy_sha256": "c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d"},
        {"runner": "ubuntu-22.04-arm", "architecture": "aarch64", "asset_architecture": "arm64",
         "report_prefix": "linux-aarch64",
         "linuxdeploy_sha256": "620095110d693282b8ebeb244a95b5e911cf8f65f76c88b4b47d16ae6346fcff"},
    ]
    return platforms if arm64 else platforms[:1]


def preview_macos_matrix(event_name: str) -> list[dict[str, str]]:
    """A manual Preview builds the complete release set, including Intel."""
    if event_name not in {"push", "workflow_dispatch"}:
        raise PlanError(f"unsupported Preview event {event_name!r}")
    return [
        {"runner": p.runner, "architecture": p.macos_arch,
         "native_architecture": "arm64" if p.macos_arch == "aarch64" else p.macos_arch}
        for p in PLATFORMS
        if p.macos_arch and (not p.release_only or event_name == "workflow_dispatch")
    ]


def _matrices(selected: set[str] | frozenset[str] | None = None) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    platforms = [p for p in PLATFORMS if selected is None or p.runner in selected]
    return (
        [{"os": platform.runner} for platform in platforms],
        [{"os": platform.runner} for platform in platforms if platform.release_check],
    )


def _pr_changes(pull_request: dict[str, Any]) -> tuple[list[str], set[str]]:
    revisions = []
    for side in ("base", "head"):
        branch = pull_request.get(side)
        revision = branch.get("sha") if isinstance(branch, dict) else None
        if not isinstance(revision, str) or not re.fullmatch(r"[0-9a-fA-F]{40}", revision):
            raise PlanError(f"pull_request.{side}.sha must be a full commit SHA")
        revisions.append(revision)
    try:
        revisions[0] = subprocess.run(
            ["git", "merge-base", *revisions], check=True, capture_output=True, timeout=30,
        ).stdout.decode("ascii").strip()
        # 禁用 rename 合并，避免把平台文件移走后只按新路径选择验证平台。
        result = subprocess.run(
            ["git", "diff", "--name-status", "--no-renames", "-z", *revisions, "--"],
            check=True, capture_output=True, timeout=30,
        )
        fields = result.stdout.decode("utf-8").split("\0")
        if fields.pop() != "" or len(fields) % 2:
            raise PlanError("incomplete Git changed-file output")
        paths: list[str] = []
        platforms: set[str] = set()
        for status, path in zip(fields[::2], fields[1::2]):
            if status not in {"A", "M", "D", "T"}:
                raise PlanError(f"unsupported Git file status {status!r}")
            paths.append(path)
            if not path.endswith(".rs"):
                continue
            # welcome.rs 等普通路径内也包含平台专属函数。读两端的条件编译，
            # 而不是只看改动行，才能覆盖函数体修改以及删除平台条件的情况。
            for revision in ([revisions[1]] if status == "A" else [revisions[0]] if status == "D" else revisions):
                source = subprocess.run(
                    ["git", "show", f"{revision}:{path}"], check=True,
                    capture_output=True, timeout=30,
                ).stdout.decode("utf-8")
                platforms.update(_source_platforms(source))
        return paths, platforms
    except (OSError, UnicodeError, subprocess.SubprocessError) as exc:
        raise PlanError(f"cannot determine the complete PR diff: {exc}") from exc


def _source_platforms(source: str) -> set[str]:
    if re.search(r"\btarget_arch\s*=", source):
        return set(DEVELOPMENT_RUNNERS)
    conditions = " ".join(re.findall(
        r"(?:#\s*\[\s*cfg(?:_attr)?\s*\([^]]*|\bcfg!\s*\([^)]*)", source,
    ))
    selected: set[str] = set()
    if re.search(r"\b(?:linux|unix)\b", conditions) or re.search(r"\bstd::os::linux::", source):
        selected.update(("ubuntu-24.04", "ubuntu-24.04-arm"))
    if re.search(r"\bwindows\b", conditions) or re.search(r"\b(?:windows_sys|windows_core|std::os::windows)::", source):
        selected.update(("windows-2022", "windows-11-arm"))
    if re.search(r"\b(?:macos|unix)\b", conditions) or re.search(r"\b(?:objc2|core_foundation)::", source):
        selected.update(DEVELOPMENT_MACS)
    return selected


def _shared_terminal_path(path: str) -> bool:
    if path in {
        "pebrel_app/src/runtime_api.rs",
        "pebrel_app/src/mobile_connection.rs",
        "mobile/protocol/bridge-policy.json",
    }:
        return True
    if not path.endswith((".rs", ".glsl")):
        return False
    module = path.rsplit(".", 1)[0]
    if any(part == "tests" or part.endswith("_tests") for part in module.split("/")):
        return False
    return any(module == root or module.startswith(root + "/") for root in SHARED_TERMINAL_MODULES)


def select_pr_platforms(paths: Sequence[str]) -> set[str]:
    """Add native hosts for platform adapters and shared terminal contracts."""
    selected: set[str] = set()
    for path in paths:
        if not path or path.startswith("/") or "\\" in path or ".." in path.split("/"):
            raise PlanError(f"invalid repository path {path!r}")
        parts = re.split(r"[/_.-]+", path.lower())
        name = path.rsplit("/", 1)[-1].lower()
        # 工具链、依赖和平台入口影响所有宿主，使用完整开发矩阵。
        if (path.startswith((".github/", ".cargo/", "packaging/", "docs/release-notes/"))
                or name in {"cargo.toml", "cargo.lock", "build.rs", "rust-toolchain", "rust-toolchain.toml"}
                or (path.startswith("architecture/") and not path.startswith("architecture/notes/"))
                or path.startswith(("scripts/ci_", "scripts/tests/test_ci_", "scripts/build-", "scripts/package-"))
                or name in {"stable_release.py", "preview_release.py", "test_stable_release.py"}
                or name.endswith((".asm", ".s", ".wgsl"))
                or any(part in {"simd", "sse2", "avx", "neon", "x86", "aarch64"} for part in parts)
                or path in {"pebrel_app/src/main.rs", "pebrel_app/src/gpui_shell/mod.rs"}):
            return set(DEVELOPMENT_RUNNERS)
        if name.endswith((".md", ".rst")) or path.startswith("docs/"):
            continue
        selected.add("ubuntu-24.04")
        if "linux" in parts or "unix" in parts:
            selected.add("ubuntu-24.04-arm")
        if any(part.startswith(("windows", "win32", "wsl")) for part in parts) or name.endswith(".ps1"):
            selected.update(("windows-2022", "windows-11-arm"))
        elif any(part.startswith(("macos", "darwin", "appkit", "cocoa")) or part == "unix" for part in parts) or name.endswith((".m", ".mm", ".metal")):
            selected.update(DEVELOPMENT_MACS)
        elif "platform" in parts or "tty" in parts or _shared_terminal_path(path):
            return set(DEVELOPMENT_RUNNERS)
        elif not path.startswith(("pebrel_", "scripts/", "mobile/", "assets/", "locales/", "extra/", "tools/")):
            # 新的顶层代码区域没有经过分类时扩大验证，不默认为安全。
            return set(DEVELOPMENT_RUNNERS)
    return selected


def _reject_json_constant(value: str) -> None:
    raise ValueError(f"non-standard JSON constant {value}")


def _read_event(path: Path) -> dict[str, Any]:
    try:
        raw = path.read_text(encoding="utf-8")
    except (OSError, UnicodeError) as exc:
        raise PlanError(f"cannot read event payload {path}: {exc}") from exc

    try:
        payload = json.loads(raw, parse_constant=_reject_json_constant)
    except (json.JSONDecodeError, ValueError) as exc:
        raise PlanError(f"invalid event JSON in {path}: {exc}") from exc

    if not isinstance(payload, dict):
        raise PlanError("event payload must be a JSON object")
    return payload


def plan_matrices(
    event_name: str,
    payload: dict[str, Any],
    changed_paths: Sequence[str] | None = None,
    *,
    release_validation: bool = False,
) -> tuple[list[dict[str, str]], list[dict[str, str]]]:
    """Return native and release matrices for one validated event."""

    # A reusable job sees the original caller's event (tag/batch push or
    # manual dispatch). Only the release caller requests the full catalog.
    if release_validation:
        if event_name not in {"workflow_call", "push", "workflow_dispatch"}:
            raise PlanError(f"invalid release validation event {event_name!r}")
        return _matrices()

    if event_name == "pull_request":
        pull_request = payload.get("pull_request")
        if not isinstance(pull_request, dict):
            raise PlanError("pull_request event must contain a pull_request object")
        draft = pull_request.get("draft")
        if not isinstance(draft, bool):
            raise PlanError("pull_request.draft must be a boolean")
        paths, platforms = _pr_changes(pull_request) if changed_paths is None else (changed_paths, set())
        return _matrices(select_pr_platforms(paths) | platforms)

    if event_name in NON_PR_EVENTS:
        return _matrices(DEVELOPMENT_RUNNERS)

    supported = sorted(NON_PR_EVENTS | {"pull_request"})
    raise PlanError(f"unsupported event name {event_name!r}; expected one of {', '.join(supported)}")


def _compact_output(name: str, value: list[dict[str, str]]) -> str:
    return f"{name}={json.dumps(value, separators=(',', ':'), ensure_ascii=True)}"


def write_outputs(path: Path, native_matrix: list[dict[str, str]], release_matrix: list[dict[str, str]]) -> None:
    """Append both outputs in one write after planning has fully succeeded."""

    native = {row["os"] for row in native_matrix}
    release = {row["os"] for row in release_matrix}
    checks = [
        {"name": f"Tests ({p.runner})", "scheduled": str(p.runner in native).lower()}
        for p in PLATFORMS
    ] + [
        {"name": f"Release workspace ({p.runner})", "scheduled": str(p.runner in release).lower()}
        for p in PLATFORMS if p.release_check
    ]
    content = "\n".join(
        (
            _compact_output("native_matrix", native_matrix),
            _compact_output("release_matrix", release_matrix),
            _compact_output("check_matrix", checks),
        )
    ) + "\n"
    try:
        with path.open("a", encoding="utf-8", newline="\n") as output:
            output.write(content)
    except (OSError, UnicodeError) as exc:
        raise PlanError(f"cannot append CI plan to {path}: {exc}") from exc


def _arguments(argv: Sequence[str] | None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--event-name", required=True)
    parser.add_argument("--release-validation", choices=("true", "false"), default="false")
    parser.add_argument("--event-path", required=True, type=Path)
    parser.add_argument("--output", required=True, type=Path)
    return parser.parse_args(argv)


def main(argv: Sequence[str] | None = None) -> int:
    arguments = _arguments(argv)
    try:
        payload = _read_event(arguments.event_path)
        native_matrix, release_matrix = plan_matrices(
            arguments.event_name, payload, release_validation=arguments.release_validation == "true",
        )
        write_outputs(arguments.output, native_matrix, release_matrix)
    except PlanError as exc:
        print(f"ci_plan: {exc}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
