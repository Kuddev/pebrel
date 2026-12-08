"""Sample the released Linux desktop during idle and ordinary progress output."""
import csv
import json
import os
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from conformance.harness import ConformanceContext, ResolvedApp

PROGRESS_PROGRAM = """from pathlib import Path
import time

Path('progress.started').write_text(str(time.monotonic()))
for index in range(10):
    print(f'Progress update {index + 1:02d}'.ljust(55, '.'), flush=True)
    time.sleep(2)
Path('progress.ended').write_text(str(time.monotonic()))
time.sleep(24)
"""


def cpu_ticks(pid):
    # After comm and its closing parenthesis come fields 3 onward.
    values = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return int(values[11]) + int(values[12])


def sample(app, root, output):
    ctx = ConformanceContext(app, "linux-x86_64", root / "config", root / "work", root / "logs")
    ctx.prepare()
    (ctx.work_dir / "progress.py").write_text(PROGRESS_PROGRAM, encoding="utf-8")
    try:
        ctx.start()
        ctx.refresh_targets()
        pid = ctx.snapshot()["process_id"]
        window_ids = subprocess.check_output(
            ["xdotool", "search", "--onlyvisible", "--pid", str(pid)], text=True
        ).split()
        assert window_ids, "No visible product window"
        subprocess.run(["xdotool", "windowactivate", "--sync", window_ids[-1]], timeout=8, check=True)
        focus = subprocess.check_output(["xdotool", "getactivewindow", "getwindowpid"], text=True).strip()
        assert int(focus) == pid, "Product window is not active"
        time.sleep(16)
        ticks_per_second = os.sysconf("SC_CLK_TCK")
        previous_time = time.monotonic()
        previous_ticks = cpu_ticks(pid)
        origin = previous_time
        rows = []
        for index in range(52):
            if index == 8:
                ctx.prompt("python3 -u progress.py", submit=True)
            time.sleep(max(0, origin + index + 1 - time.monotonic()))
            current = time.monotonic()
            ticks = cpu_ticks(pid)
            delta = current - previous_time
            rows.append((previous_time, current, ticks - previous_ticks, (ticks - previous_ticks) / ticks_per_second / delta))
            previous_time, previous_ticks = current, ticks
        started = float((ctx.work_dir / "progress.started").read_text())
        ended = float((ctx.work_dir / "progress.ended").read_text())
        screen = ctx.read(lines=100)["text"]
        for i in range(1, 11):
            assert f"Progress update {i:02d}." in screen, "Output did not reach the visible grid"
        groups = {}
        with (output / "cpu.csv").open("w", encoding="utf-8", newline="") as f:
            report = csv.writer(f)
            report.writerow(("start_seconds", "end_seconds", "process_cpu_ticks", "cpu_cores", "phase"))
            for start, finish, ticks, cores in rows:
                if finish <= started and finish <= origin + 8.05:
                    phase = "idle"
                elif start >= started + 2 and finish < ended - 1:
                    phase = "ordinary_output"
                elif start >= ended + 14 and finish < ended + 23:
                    phase = "idle_after_output"
                else:
                    phase = "transition"
                report.writerow((round(start - origin, 4), round(finish - origin, 4), ticks, round(cores, 4), phase))
                if phase != "transition":
                    groups.setdefault(phase, []).append(cores)
        required = ("idle", "ordinary_output", "idle_after_output")
        assert all(len(groups[p]) >= 5 for p in required)
        values = {p: {"intervals": len(groups[p]), "mean_cores": round(statistics.mean(groups[p]), 3),
                      "median_cores": round(statistics.median(groups[p]), 3)} for p in required}
        summary = {"package": "v2.6.6", "output_lines_seen": 10, "bytes_per_line_with_lf": 56,
                   "period_seconds": 2, "active_window": True, "ticks_per_second": ticks_per_second,
                   "elapsed_output_seconds": round(ended - started, 3), "process_cpu": values}
        (output / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
        print(json.dumps(summary))
    finally:
        ctx.stop(force=True)


if __name__ == "__main__":
    output = Path(sys.argv[2])
    output.mkdir(parents=True, exist_ok=True)
    app = ResolvedApp(sys.argv[1])
    try:
        with tempfile.TemporaryDirectory(prefix="pebrel-cpu-") as directory:
            sample(app, Path(directory), output)
    finally:
        app.close()
