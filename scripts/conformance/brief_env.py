#!/usr/bin/env python3
"""Verify compact orientation using a packaged executable and isolated runtime."""
from __future__ import annotations

import argparse
import json
import sys
import tempfile
from pathlib import Path

SCRIPTS = Path(__file__).resolve().parents[1]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from conformance.harness import ConformanceContext, ResolvedApp, require


def verify(ctx: ConformanceContext) -> dict[str, object]:
    outputs = []
    for flags in (["--brief"], []):
        execution = ctx.api("pane.exec", {
            "window_id": ctx.window_id, "pane_id": ctx.pane_id,
            "argv": [str(ctx.app.executable), "env", *flags],
        })
        require(execution.get("success") and execution.get("exit_code") == 0,
                "packaged env command failed")
        raw = execution["stdout"]
        require(len(raw.strip().splitlines()) == 1, "env output must be one JSON line")
        try:
            response = json.loads(raw)
        except (ValueError, TypeError):
            raise RuntimeError("env output is not valid JSON") from None
        require(response.get("ok") is True, "env response failed")
        result = response.get("result")
        require(isinstance(result, dict), "env result is not an object")
        require(result.get("pane_id") == ctx.pane_id, "env targets a different pane")
        require(result.get("runtime", {}).get("reachable") is True,
                "env did not reach the isolated runtime")
        require(result.get("self", {}).get("id") == ctx.pane_id,
                "env did not describe the caller")
        outputs.append((result, len(raw.encode("utf-8"))))
    (brief, brief_bytes), (full, full_bytes) = outputs
    require("commands" not in brief and bool(full.get("commands")),
            "brief must omit the default command catalog")
    description = brief["runtime"]["describe"]
    require(set(description) == {"app_version", "protocol", "protocol_version"},
            "brief runtime description contains unexpected fields")
    require(bool(full["runtime"]["describe"].get("capabilities")),
            "default env must retain runtime capabilities")
    caller = brief["self"]
    required = {"id", "cwd", "branch", "task_state", "state_change_seq"}
    require(required <= set(caller) <= required | {"agent"},
            "brief caller fields differ from the compact contract")
    require(caller["cwd"] == full["self"]["cwd"] and caller["branch"] == full["self"]["branch"],
            "brief lost caller cwd or branch")
    if caller.get("agent") is not None:
        require(set(caller["agent"]) <= {"agent_id", "generation", "kind", "session_id"},
                "brief agent contains discovery noise")
    require(brief_bytes < full_bytes, "brief output is not shorter than default output")
    return {"passed": True, "brief_bytes": brief_bytes, "default_bytes": full_bytes,
            "runtime_reachable": True, "caller_identity_preserved": True}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--app", required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    app = ResolvedApp(args.app)
    try:
        with tempfile.TemporaryDirectory(prefix="pebrel-brief-env-") as directory:
            root = Path(directory)
            ctx = ConformanceContext(app, "windows-x86_64", root / "config",
                                     root / "work", root / "logs")
            try:
                ctx.prepare()
                ctx.start()
                ctx.refresh_targets()
                result = verify(ctx)
            finally:
                ctx.stop(force=True)
    finally:
        app.close()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print(json.dumps(result))


if __name__ == "__main__":
    main()
