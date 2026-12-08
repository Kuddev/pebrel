from __future__ import annotations

import copy
import json
from pathlib import Path
from types import SimpleNamespace
import sys
import unittest

SCRIPTS = Path(__file__).resolve().parents[2]
if str(SCRIPTS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS))

from conformance.brief_env import verify
from conformance.harness import ConformanceError


class BriefEnvironmentTests(unittest.TestCase):
    def context(self, mutate=lambda brief, full: None):
        description = {"app_version": "2.6.7", "protocol": "nebula.runtime", "protocol_version": 1}
        caller = {"id": 7, "cwd": "C:/isolated/中文", "branch": None,
                  "task_state": "idle", "state_change_seq": 0}
        brief = {"pane_id": 7, "runtime": {"reachable": True, "describe": description}, "self": caller}
        full = copy.deepcopy(brief)
        full["commands"] = [{"example": "x" * 2000}]
        full["runtime"]["describe"]["capabilities"] = ["runtime.snapshot"]
        mutate(brief, full)
        responses = iter([brief, full])
        calls = []

        def api(method, params):
            calls.append((method, params))
            return {"success": True, "exit_code": 0,
                    "stdout": json.dumps({"ok": True, "result": next(responses)}) + "\n"}

        return SimpleNamespace(api=api, app=SimpleNamespace(executable=Path("extracted/pebrel.exe")),
                               window_id=1, pane_id=7, calls=calls)

    def test_packaged_commands_and_redacted_measurements(self):
        ctx = self.context()
        result = verify(ctx)
        self.assertTrue(result["passed"])
        self.assertLess(result["brief_bytes"], result["default_bytes"])
        self.assertNotIn("中文", json.dumps(result))
        exe = str(ctx.app.executable)
        self.assertEqual([call[1]["argv"] for call in ctx.calls],
                         [[exe, "env", "--brief"], [exe, "env"]])

    def test_rejects_unreachable_runtime(self):
        ctx = self.context(lambda brief, full: brief["runtime"].update(reachable=False))
        with self.assertRaisesRegex(ConformanceError, "isolated runtime"):
            verify(ctx)

    def test_rejects_catalog_in_brief(self):
        ctx = self.context(lambda brief, full: brief.update(commands=["noise"]))
        with self.assertRaisesRegex(ConformanceError, "command catalog"):
            verify(ctx)

    def test_rejects_default_output_also_being_compact(self):
        ctx = self.context(lambda brief, full: full.pop("commands"))
        with self.assertRaisesRegex(ConformanceError, "command catalog"):
            verify(ctx)

    def test_rejects_lost_caller_and_discovery_noise(self):
        for mutate in [lambda brief, full: brief["self"].update(cwd="wrong"),
                       lambda brief, full: brief["self"].update(last_run={}),
                       lambda brief, full: brief["runtime"]["describe"].update(capabilities=["noise"])]:
            with self.subTest(mutate=mutate), self.assertRaises(ConformanceError):
                verify(self.context(mutate))


if __name__ == "__main__":
    unittest.main()
