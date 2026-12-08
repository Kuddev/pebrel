"""Check the tab under a fixed screen position after a real mouse-wheel burst."""
import ctypes
from ctypes import wintypes as wt
import json
from pathlib import Path
import re
import sys
import tempfile
import time

from windows_ctrl_o import ConformanceContext, Desktop, ResolvedApp, until


def verify(ctx, baseline, result):
    ctx.prepare()
    with (ctx.config_dir / "pebrel_settings.txt").open("a", encoding="utf-8") as settings:
        settings.write("tabs_position=sidebar\nsidebar_width=220\n")
    ctx.start()
    ctx.refresh_targets()
    original = ctx.tab_for_pane(ctx.snapshot(), ctx.pane_id)["tab_id"]
    shell = ctx.detect_shell()
    if shell == "powershell":
        ctx.prompt("1..90 | ForEach-Object { Write-Output ('History line ' + $_) }")
    for index in range(24):
        file = ctx.work_dir / f"document-{index:02}.txt"
        file.write_text(f"Document {index}\n", encoding="utf-8")
        ctx.api("tab.open", {"window_id": ctx.window_id, "path": str(file)})

    def active():
        item = next(w for w in ctx.snapshot()["windows"] if w["id"] == ctx.window_id)
        assert len(item["tabs"]) >= 25
        return next(tab for tab in item["tabs"] if tab["index"] == item["active_tab"])

    def focus_terminal():
        ctx.api("tab.focus", {"window_id": ctx.window_id, "tab_id": original})
        until(active, lambda tab: tab["tab_id"] == original, "Original terminal did not receive focus")
        time.sleep(0.4)

    focus_terminal()
    desktop = Desktop(ctx.snapshot()["process_id"])
    rect = wt.RECT()
    assert desktop.api.GetClientRect(desktop.handle, ctypes.byref(rect))

    def move(x, y):
        desktop.check()
        point = wt.POINT(x, y)
        assert desktop.api.ClientToScreen(desktop.handle, ctypes.byref(point))
        assert desktop.api.SetCursorPos(point.x, point.y)
        time.sleep(0.035)

    def click():
        desktop.check()
        desktop.api.mouse_event(0x02, 0, 0, 0, 0)
        desktop.api.mouse_event(0x04, 0, 0, 0, 0)

    def clicked_tab():
        click()
        return until(active, lambda tab: tab["tab_id"] != original, "Sidebar click did not select a document", 4)

    # Calibrate a visible document row, keeping the same physical coordinate for
    # the baseline, crossed burst and independent sidebar wheel.
    x = min(108, rect.right // 8)
    for percent in (42, 48, 54, 60, 36):
        y = rect.bottom * percent // 100
        move(x, y)
        click()
        time.sleep(0.25)
        row = active()
        if row["tab_id"] != original and Path((row.get("file") or {}).get("path", "")).parent == ctx.work_dir:
            initial = row["index"]
            break
        focus_terminal()
    else:
        raise AssertionError("No selectable file row in the sidebar")
    result["initial_tab_index"] = initial

    def visible_history():
        read = ctx.api("pane.read", {"window_id": ctx.window_id, "pane_id": ctx.pane_id,
                                     "screen": True, "screen_viewport": True, "lines": 1})
        numbers = []
        for cells in read["screen"]["rows"]:
            text = "".join(cell[0] for cell in cells).strip()
            match = re.fullmatch(r"History line (\d+)", text)
            if match:
                numbers.append(int(match.group(1)))
        assert numbers, "The visible terminal did not contain the numbered history"
        return [numbers[0], numbers[-1]]

    def cross_or_start_here(cross):
        focus_terminal()
        if cross:
            move(rect.right * 2 // 3, rect.bottom // 2)
            for _ in range(10):
                desktop.wheel(120)
            time.sleep(0.35)
            for _ in range(4):
                desktop.wheel(-120)
            result["visible_history_before_crossing"] = visible_history()
            assert result["visible_history_before_crossing"][-1] < 90
        move(x, y)
        for _ in range(12):
            desktop.wheel(-120)
        if cross:
            result["visible_history_after_crossing"] = visible_history()
            assert result["visible_history_before_crossing"] == result["visible_history_after_crossing"]
        return clicked_tab()["index"]

    crossed = cross_or_start_here(True)
    result["tab_index_after_crossing"] = crossed
    independent = cross_or_start_here(False)
    result["tab_index_after_independent_sidebar_scroll"] = independent
    assert independent > initial, "A deliberate independent scroll must move the tab list"
    if baseline:
        assert crossed > initial, "The v2.6.6 cursor slot did not change after crossing"
    else:
        assert crossed == initial, "The same physical slot must still select the same file"


if __name__ == "__main__":
    app = ResolvedApp(sys.argv[1])
    output = Path(sys.argv[2])
    output.parent.mkdir(parents=True, exist_ok=True)
    baseline = sys.argv[3] == "baseline"
    result = {"mode": "baseline" if baseline else "candidate", "passed": False}
    try:
        with tempfile.TemporaryDirectory(prefix="pebrel-sidebar-") as directory:
            root = Path(directory)
            ctx = ConformanceContext(app, "windows-x86_64", root / "config", root / "work", root / "logs")
            try:
                verify(ctx, baseline, result)
                result["passed"] = True
            finally:
                ctx.stop(force=True)
    finally:
        app.close()
        output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
        print(json.dumps(result))
