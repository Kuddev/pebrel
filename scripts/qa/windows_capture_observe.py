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


def observe(binary: Path, output: Path, composition: str, phases: list[str]) -> int:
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
    user32.SetCursorPos.argtypes = [ctypes.c_int, ctypes.c_int]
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
        width = min(1000, user32.GetSystemMetrics(0) - 24)
        height = min(700, user32.GetSystemMetrics(1) - 64)
        if not user32.SetWindowPos(hwnd, None, 12, 12, width, height, 0x0040):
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
        region = (bounds[0] + 250, bounds[1] + 140, bounds[2] - 90, bounds[3] - 100)
        # Positions were independently located in the 96-DPI product image from
        # run46423154483; do not silently reuse them for a different layout.
        if report["window_dpi"] != 96 or rect.right < 900:
            raise RuntimeError("The image-reviewed hover coordinates require the 96-DPI fixture")
        hover_points = [(bounds[0] + 110, bounds[1] + 220),
                        (bounds[0] + 110, bounds[1] + 115)]
        hover_rect = (bounds[0] + 8, bounds[1] + 98, bounds[0] + 211, bounds[1] + 132)
        report["hover_coordinates"] = {"points": hover_points, "row_rect": hover_rect,
                                       "source": "run46423154483 independently viewed client image"}
        if region[2] <= region[0] or region[3] <= region[1]:
            raise RuntimeError("Product client rectangle cannot contain the capture region")
        report["window_bounds"], report["sample_region"] = bounds, region
        camera = dxcam.create(output_color="BGRA", processor_backend="numpy", max_buffer_len=2)
        for phase in phases:
            phase_path.write_text(phase, encoding="utf-8")
            time.sleep(0.25)
            ImageGrab.grab(bbox=bounds, include_layered_windows=True).save(output / f"{phase}-window.png")
            rows, saved = [], 0
            previous_hover = None
            hover_reference = None
            hover_max_delta = 0.0
            started = time.monotonic()
            while time.monotonic() - started < 8:
                index = len(rows)
                hover_state = None
                if phase == "hover":
                    hover_state = int((time.monotonic() - started) / 0.25) % 2
                    if not user32.SetCursorPos(*hover_points[hover_state]):
                        raise ctypes.WinError(ctypes.get_last_error())
                    if hover_state != previous_hover:
                        # Allow a rendered frame to carry the actual hover state.
                        time.sleep(0.07)
                        image = ImageGrab.grab(bbox=hover_rect, include_layered_windows=True)
                        pixels = np.asarray(image)[:, :, :3].astype(np.int16)
                        if hover_reference is None:
                            hover_reference = pixels
                        elif hover_state:
                            hover_max_delta = max(hover_max_delta, float(np.abs(pixels - hover_reference).mean()))
                        if index < 25:
                            ImageGrab.grab(bbox=bounds, include_layered_windows=True).save(
                                output / f"hover-{'tab' if hover_state else 'blank'}-window.png")
                        previous_hover = hover_state
                gdi = np.asarray(ImageGrab.grab(bbox=region, include_layered_windows=True))[:, :, :3]
                dxgi = camera.grab(region=region)
                row = {"seconds": round(time.monotonic() - started, 4),
                       "gdi_marker": marker_fraction(gdi), "dxgi_marker": None,
                       "hover_state": hover_state}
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
                "hover_row_max_mean_delta": hover_max_delta if phase == "hover" else None,
            })
            write_json(output / "observation.json", report)
        # Static desktops may have no new frame. Dynamic observations must prove
        # both native frames and the requested UI transition actually occurred.
        for observed in report["phases"]:
            if observed["phase"] != "static" and observed["dxgi_frames"] < 10:
                raise RuntimeError(f"Too few native frames for {observed['phase']}")
            if observed["gdi_marker_range"][1] < 0.25:
                raise RuntimeError("The GDI control did not see the synthetic terminal marker")
            if observed["phase"] == "hover" and observed["hover_row_max_mean_delta"] < 0.5:
                raise RuntimeError("The image-reviewed tab row did not visibly change on hover")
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
    parser.add_argument("--phases", nargs="+", choices=("static", "output", "hover"),
                        default=["static", "output", "hover"])
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("This observer requires an isolated native Windows desktop")
    return observe(args.binary.resolve(strict=True), args.output.resolve(), args.composition, args.phases)


if __name__ == "__main__":
    raise SystemExit(main())
