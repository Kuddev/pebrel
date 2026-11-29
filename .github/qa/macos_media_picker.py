"""Exercise the real Appearance controls and the native macOS open panel."""

import argparse
from contextlib import ExitStack
from difflib import SequenceMatcher
import json
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

from macos_media_pixels import ConformanceContext, ResolvedApp, control, fixtures, launch_bundle

CMD = 1 << 20
SHIFT = 1 << 17


def documents_fixture(stack, source, name):
    target = Path.home() / "Documents" / name
    with target.open("xb") as output:
        stack.callback(target.unlink, missing_ok=True)
        with source.open("rb") as stream:
            shutil.copyfileobj(stream, output)
    return target


def normal(text):
    return re.sub(r"[^a-z0-9]", "", text.lower())


class WindowUI:
    def __init__(self, utility, pid, out):
        self.utility = utility
        self.pid = pid
        self.out = out
        self.history = []

    def key(self, code, modifiers=0):
        return control(self.utility, "key", self.pid, code, modifiers)

    def inspect(self, stage):
        window = control(self.utility, "window", self.pid)
        image = self.out / f"picker-{stage}.png"
        subprocess.run(["/usr/sbin/screencapture", "-x", "-o", "-l", str(window["id"]), str(image)],
                       check=True, timeout=8)
        labels = control(self.utility, "ocr", self.pid, image)
        self.history.append({"stage": stage, "labels": labels, "window": window})
        return window, labels

    def open_settings(self):
        self.key(43, CMD)
        for attempt in range(3):
            time.sleep(0.7)
            window, labels = self.inspect(f"settings-open-{attempt}")
            titles = [normal(item["text"]) for item in labels]
            if any("appearance" in title for title in titles):
                return
            if attempt == 1 and "tabs" in titles:
                box = window["bounds"]
                clicked = control(self.utility, "click", self.pid, box["X"] + 145, box["Y"] + 26)
                self.history.append({"stage": "settings-toolbar", "click": clicked})

    def dialog(self, label, media):
        def key(code, flags=0):
            control(self.utility, "dialogKey", self.pid, code, flags)

        def screen(stage):
            # The native Open panel is hosted by AppKit's XPC service on macOS.
            # Capture the disposable runner display so panel and sheet share coordinates.
            image = self.out / f"picker-dialog-{label}-{stage}.png"
            subprocess.run(["/usr/sbin/screencapture", "-x", str(image)], check=True, timeout=8)
            labels = control(self.utility, "ocr", self.pid, image)
            state = control(self.utility, "state", self.pid)
            self.history.append({"stage": f"dialog-{label}-{stage}", "labels": labels, "native": state})
            words = {normal(row["text"]) for row in labels}
            panel = ("cancel" in words and bool(words & {"documents", "newfolder", "recents"})) or any(
                row.get("AXTitle") == "Open" or "dialog" in row.get("AXSubrole", "").lower()
                for row in state["ax"]
            ) or any(row.get("title") == "Open" or "openandsavepanel" in normal(row["owner"])
                     for row in state["cg"])
            return labels, panel

        display = control(self.utility, "window", self.pid)["display"]

        def click(row):
            result = control(self.utility, "dialogClick", self.pid, row["x"] * display["width"],
                             row["y"] * display["height"], "single")
            self.history.append({"stage": f"dialog-{label}-click", "label": row["text"], **result})

        def confirm(stage, labels):
            result = control(self.utility, "confirmPanel", self.pid)
            self.history.append({"stage": f"dialog-{label}-{stage}-confirm", **result})
            if not result["pressed"]:
                buttons = [row for row in labels if normal(row["text"]).startswith("select")
                           and "background" in normal(row["text"])]
                if len(buttons) == 1:
                    click(buttons[0])
                else:
                    key(36)

        def files(rows):
            stem = normal(media.stem).split("pebrel")[0]
            matches = []
            for row in rows:
                prefix, marker, _ = normal(row["text"]).partition("pebrel")
                if marker and (stem in prefix or SequenceMatcher(None, stem, prefix).ratio() >= 0.8):
                    matches.append(row)
            return matches

        for attempt in range(4):
            time.sleep(0.8)
            opened, panel = screen(f"opened-{attempt}")
            if panel:
                break
            if attempt == 1:
                self.pick(f"retry-choose-{label}", f"Choose {label}", mode="contains", action="press")
        else:
            raise RuntimeError(f"the native Open panel did not appear for {label}")
        matches = files(opened)
        if not matches:
            key(31, CMD | SHIFT)
            time.sleep(0.6)
            rows, _ = screen("documents")
            matches = files(rows)
        if matches:
            click(matches[0])
            time.sleep(0.4)
            selected, _ = screen("selected")
            confirm("selected", selected)
            time.sleep(0.6)
            _, still_open = screen("returned")
            if not still_open:
                return
        key(5, CMD | SHIFT)  # Go to Folder
        time.sleep(0.45)
        key(0, CMD)
        control(self.utility, "dialogText", self.pid, str(media))
        time.sleep(0.5)
        screen("typed-path")
        key(36)
        time.sleep(0.65)
        selected, still_open = screen("path-selected")
        if still_open:
            confirm("path", selected)
        time.sleep(0.6)
        _, still_open = screen("path-returned")
        if still_open:
            raise RuntimeError(f"native panel still open after selecting {media.name}")

    def pick(self, stage, label, low_x=0, high_x=1, mode="exact", action="click"):
        for _ in range(3):
            window, labels = self.inspect(stage)
            choices = [item for item in labels if low_x <= item["x"] <= high_x and
                       (normal(item["text"]) == normal(label) if mode == "exact" else
                        normal(label) in normal(item["text"]))]
            if choices:
                item = min(choices, key=lambda e: (len(e["text"]), e["x"]))
                box = window["bounds"]
                posted = control(self.utility, action, self.pid,
                                 box["X"] + item["x"] * box["Width"],
                                 box["Y"] + item["y"] * box["Height"])
                self.history.append({"stage": f"{stage}-{action}", "label": item["text"], **posted})
                time.sleep(0.4)
                return
            time.sleep(0.25)
        raise ValueError(f"{stage}: {label!r} missing among {[x['text'] for x in labels]}")


def config_values(config):
    return dict(line.split("=", 1) for line in config.read_text().splitlines()
                if "=" in line and not line.startswith("#"))


def wait_config(config, expected):
    deadline = time.monotonic() + 7
    while time.monotonic() < deadline:
        current = config_values(config)
        def matches(key, value):
            observed = current.get(key, "")
            if key == "background_image" and value and observed:
                return Path(observed).resolve() == Path(value).resolve()
            return observed == value
        if all(matches(key, value) for key, value in expected.items()):
            return
        time.sleep(0.1)
    raise ValueError(f"settings did not persist {expected}, observed media kind={current.get('background_media_kind')} "
                     f"file={Path(current.get('background_image', '')).name}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("app", type=Path)
    parser.add_argument("utility", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--gif", action="store_true")
    args = parser.parse_args()
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    report = {"checks": [], "expected_gif": args.gif}
    with tempfile.TemporaryDirectory(prefix="pebrel-media-picker-") as tmp:
        root = Path(tmp)
        fixtures(root)
        app = ResolvedApp(args.app)
        ctx = ConformanceContext(app, "macos", root / "config", root / "work", out)
        ctx.prepare()
        config = ctx.config_dir / "pebrel_settings.txt"
        with config.open("a", encoding="utf-8") as f:
            f.write("language=en-US\nbackground_image_opacity=1\nbackground_media_kind=image\n")
        ui = None
        stack = ExitStack()
        try:
            video = documents_fixture(stack, root / "loop.mp4", "Violet Pebrel.mp4")
            gif = documents_fixture(stack, root / "forever.gif", "Copper Pebrel.gif")
            stack.enter_context(launch_bundle(ctx))
            pid = ctx.snapshot()["process_id"]
            ui = WindowUI(args.utility, pid, out)
            control(args.utility, "show", pid)
            time.sleep(0.5)
            ui.open_settings()
            ui.pick("settings", "Appearance", high_x=0.5, mode="contains")
            window, labels = ui.inspect("appearance-section")
            if not any("custombackground" in normal(it["text"]) and it["x"] < 0.52 for it in labels):
                # The released sidebar separates opening Appearance from expanding
                # its children. The disclosure sits 34 logical pixels from its edge.
                label = next(it for it in labels if normal(it["text"]).endswith("appearance") and it["x"] < 0.35)
                box = window["bounds"]
                control(args.utility, "click", pid, box["X"] + 214, box["Y"] + label["y"] * box["Height"])
                time.sleep(0.5)
            ui.pick("appearance", "Custom background", high_x=0.52, mode="contains")
            ui.pick("background", "Image", low_x=0.48, mode="contains")
            ui.pick("source", "Video", low_x=0.4)
            wait_config(config, {"background_media_kind": "video"})
            report["checks"].append("selected-video")
            ui.pick("video", "Choose video", mode="contains")
            ui.dialog("video", video)
            wait_config(config, {"background_image": str(video)})
            report["checks"].append("native-import-video")
            ui.pick("video-imported", "Video", low_x=0.65)
            ui.pick("select-gif", "Animated GIF", low_x=0.45)
            if args.gif:
                wait_config(config, {"background_media_kind": "gif", "background_image": ""})
                report["checks"].append("switched-to-gif-and-cleared-video")
                ui.pick("gif", "Choose GIF", mode="contains")
                ui.dialog("gif", gif)
                wait_config(config, {"background_image": str(gif)})
                report["checks"].append("native-import-gif")
                ui.pick("gif-imported", "Animated GIF", low_x=0.65)
                ui.pick("return-to-image", "Image", low_x=0.45)
                wait_config(config, {"background_media_kind": "image", "background_image": ""})
                report["checks"].append("switched-to-still-and-cleared-gif")
            else:
                time.sleep(0.75)
                wait_config(config, {"background_media_kind": "video", "background_image": str(video)})
                _, labels = ui.inspect("unsupported-gif")
                assert any("animatedgifbackgroundsarenotenabled" in normal(it["text"]) for it in labels), labels
                report["checks"].append("gif-rejected-video-preserved")
        except Exception as e:
            report["error"] = f"{type(e).__name__}: {e}"
        finally:
            if ui:
                report["navigation"] = ui.history
            stack.close()
            app.close()
    (out / "picker.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({key: val for key, val in report.items() if key != "navigation"}, indent=2))
    return int("error" in report)


if __name__ == "__main__":
    raise SystemExit(main())
