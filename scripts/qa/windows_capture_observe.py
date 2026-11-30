"""Observe synthetic Pebrel frames through desktop capture APIs for issue #1030.

Run on an isolated Windows desktop. These observations do not establish that a
UU Remote connection reproduces the report; they separate the local capture path.
"""
from __future__ import annotations

import argparse
import ctypes
from ctypes import wintypes
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import time


def write_json(path: Path, value: dict) -> None:
    temporary = path.with_suffix(".tmp")
    temporary.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    temporary.replace(path)


def marker_fraction(rgb) -> float:
    """The fixture paints RGB(32,96,160); tolerate composition and color conversion."""
    import numpy as np
    pixels = rgb.astype(np.int16)
    matching = ((pixels[:, :, 2] - pixels[:, :, 0] > 65)
                & (pixels[:, :, 1] - pixels[:, :, 0] > 25)
                & (pixels[:, :, 2] - pixels[:, :, 1] > 25))
    return float(matching.mean())


def observe(binary: Path, output: Path, composition: str) -> int:
    import dxcam
    import numpy as np
    from PIL import Image, ImageGrab

    output.mkdir(parents=True, exist_ok=False)
    scratch = output.parent / (output.name + "-private")
    scratch.mkdir(exist_ok=False)
    user32 = ctypes.WinDLL("user32", use_last_error=True)
    user32.SetProcessDpiAwarenessContext.argtypes = [ctypes.c_void_p]
    user32.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
    user32.GetWindowThreadProcessId.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.DWORD)]
    user32.IsWindowVisible.argtypes = [wintypes.HWND]
    user32.GetClientRect.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.RECT)]
    user32.ClientToScreen.argtypes = [wintypes.HWND, ctypes.POINTER(wintypes.POINT)]
    user32.GetDpiForWindow.argtypes = [wintypes.HWND]
    user32.SetWindowPos.argtypes = [wintypes.HWND, wintypes.HWND, ctypes.c_int,
                                  ctypes.c_int, ctypes.c_int, ctypes.c_int, wintypes.UINT]
    user32.ShowWindow.argtypes = [wintypes.HWND, ctypes.c_int]
    user32.SetForegroundWindow.argtypes = [wintypes.HWND]
    callback_type = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user32.EnumWindows.argtypes = [callback_type, wintypes.LPARAM]

    phase_path = scratch / "phase.txt"
    phase_path.write_text("static", encoding="utf-8")
    script = scratch / "fixture.ps1"
    script.write_text(r'''param([string]$PhasePath)
$esc = [char]27
[Console]::Write("${esc}[?25l${esc}[48;2;32;96;160m${esc}[2J${esc}[H")
for ($row = 1; $row -le 80; $row++) {
    [Console]::Write("${esc}[${row};1H" + (' ' * 160))
}
[Console]::Write("${esc}[2;2HCAPTURE FIXTURE - SYNTHETIC CONTENT")
$counter = 0
while ($true) {
    $phase = Get-Content -LiteralPath $PhasePath -Raw
    if ($phase.Trim() -eq 'output') {
        [Console]::Write("${esc}[4;2HFRAME $counter       ")
        $counter++
    }
    Start-Sleep -Milliseconds 33
}
''', encoding="utf-8")
    env = os.environ.copy()
    env["PEBREL_CONFIG_DIR"] = str(scratch / "config")
    env["NEBULA_CONFIG_DIR"] = env["PEBREL_CONFIG_DIR"]
    if composition == "disabled":
        env["GPUI_DISABLE_DIRECT_COMPOSITION"] = "1"
    else:
        env.pop("GPUI_DISABLE_DIRECT_COMPOSITION", None)
    # Child output stays in this disposable fixture directory, outside the artifact.
    log = (scratch / "process.log").open("wb")
    process = subprocess.Popen(
        [str(binary), "--title", "Pebrel capture fixture", "--hold", "-e", "pwsh.exe",
         "-NoLogo", "-NoProfile", "-File", str(script), "-PhasePath", str(phase_path)],
        cwd=scratch, env=env, stdout=log, stderr=subprocess.STDOUT,
    )
    camera = None
    report = {
        "issue": 1030, "scope": "desktop capture APIs; UU Remote is not connected",
        "uu_reproduction": "not_run", "composition": composition,
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "platform": sys.getwindowsversion().platform_version,
        "pid": process.pid, "phases": [], "errors": [], "measurement_complete": False,
    }
    try:
        windows = []

        @callback_type
        def collect(hwnd, _):
            pid = wintypes.DWORD()
            user32.GetWindowThreadProcessId(hwnd, ctypes.byref(pid))
            if pid.value == process.pid and user32.IsWindowVisible(hwnd):
                rect = wintypes.RECT()
                user32.GetClientRect(hwnd, ctypes.byref(rect))
                if rect.right > 200 and rect.bottom > 150:
                    windows.append(hwnd)
            return True

        deadline = time.monotonic() + 35
        while time.monotonic() < deadline and not windows:
            if process.poll() is not None:
                raise RuntimeError(f"Product exited before its window appeared: {process.returncode}")
            user32.EnumWindows(collect, 0)
            if not windows:
                time.sleep(0.1)
        if len(windows) != 1:
            raise RuntimeError(f"Expected one owned visible product window, found {len(windows)}")
        hwnd = windows[0]
        user32.ShowWindow(hwnd, 9)
        if not user32.SetWindowPos(hwnd, None, 60, 60, 1000, 700, 0x0040):
            raise ctypes.WinError(ctypes.get_last_error())
        user32.SetForegroundWindow(hwnd)
        report["window_dpi"] = user32.GetDpiForWindow(hwnd)
        report["devices"] = dxcam.device_info()
        report["outputs"] = dxcam.output_info()
        time.sleep(2)
        rect, point = wintypes.RECT(), wintypes.POINT()
        if not user32.GetClientRect(hwnd, ctypes.byref(rect)) or not user32.ClientToScreen(hwnd, ctypes.byref(point)):
            raise ctypes.WinError(ctypes.get_last_error())
        bounds = (point.x, point.y, point.x + rect.right, point.y + rect.bottom)
        # Sample the terminal interior; the full owned window is saved for visual review.
        region = (bounds[0] + 90, bounds[1] + 140, bounds[2] - 90, bounds[3] - 100)
        if region[2] <= region[0] or region[3] <= region[1]:
            raise RuntimeError("Product client rectangle cannot contain the capture region")
        report["window_bounds"], report["sample_region"] = bounds, region
        camera = dxcam.create(output_color="BGRA", processor_backend="numpy", max_buffer_len=2)
        for phase in ("static", "output", "hover"):
            phase_path.write_text(phase, encoding="utf-8")
            time.sleep(0.25)
            ImageGrab.grab(bbox=bounds, include_layered_windows=True).save(output / f"{phase}-window.png")
            rows, saved = [], 0
            started = time.monotonic()
            while time.monotonic() - started < 8:
                index = len(rows)
                if phase == "hover":
                    user32.SetCursorPos(bounds[0] + (130 if index % 2 else 340), bounds[1] + 18)
                gdi = np.asarray(ImageGrab.grab(bbox=region, include_layered_windows=True))[:, :, :3]
                dxgi = camera.grab(region=region)
                row = {"seconds": round(time.monotonic() - started, 4),
                       "gdi_marker": marker_fraction(gdi), "dxgi_marker": None}
                if dxgi is not None:
                    rgb = dxgi[:, :, [2, 1, 0]]
                    row["dxgi_marker"] = marker_fraction(rgb)
                    if index == 0 or (row["dxgi_marker"] < 0.25 and saved < 6):
                        Image.fromarray(rgb).save(output / f"{phase}-dxgi-{index}.png")
                        saved += 1
                rows.append(row)
                time.sleep(0.02)
            valid = [r["dxgi_marker"] for r in rows if r["dxgi_marker"] is not None]
            baseline = [r["gdi_marker"] for r in rows]
            report["phases"].append({
                "phase": phase, "samples": rows, "dxgi_frames": len(valid),
                "gdi_marker_range": [min(baseline), max(baseline)],
                "dxgi_marker_range": [min(valid), max(valid)] if valid else None,
                "gdi_low_marker_frames": sum(x < 0.25 for x in baseline),
                "dxgi_low_marker_frames": sum(x < 0.25 for x in valid),
            })
            write_json(output / "observation.json", report)
        # No new DXGI frame is expected for an unchanged desktop. The output phase
        # must produce frames and the GDI control must actually see the fixture.
        output_phase = report["phases"][1]
        if output_phase["dxgi_frames"] < 10:
            raise RuntimeError("Desktop Duplication did not observe ten output frames")
        if max(output_phase["gdi_marker_range"]) < 0.25:
            raise RuntimeError("The GDI control did not see the synthetic terminal marker")
        report["measurement_complete"] = True
    except Exception as error:
        report["errors"].append(f"{type(error).__name__}: {error}")
    finally:
        if camera is not None:
            camera.release()
        subprocess.run(["taskkill", "/PID", str(process.pid), "/T", "/F"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
        process.wait(timeout=10)
        log.close()
        write_json(output / "observation.json", report)
    print(json.dumps({k:report[k] for k in ("composition", "measurement_complete", "uu_reproduction", "errors")}))
    return 0 if report["measurement_complete"] else 1


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--composition", choices=("default", "disabled"), required=True)
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("This observer requires an isolated native Windows desktop")
    return observe(args.binary.resolve(strict=True), args.output.resolve(), args.composition)


if __name__ == "__main__":
    raise SystemExit(main())
