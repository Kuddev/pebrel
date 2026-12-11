"""Prepare generated iOS resources from the checked-in mobile authorities."""
import hashlib
import json
from pathlib import Path
import shutil
import sys

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "mobile/tools"))
from generate_assets import host_icons, theme_palettes
from build_russh import notices


def generate():
    out = ROOT / "mobile/ios/.generated"
    out.mkdir(exist_ok=True)
    palettes = theme_palettes((ROOT / "pebrel_settings/src/themes.rs").read_text(encoding="utf-8"),
                              (ROOT / "pebrel_settings/src/lib.rs").read_text(encoding="utf-8"))
    (out / "themes.json").write_text(json.dumps(palettes, separators=(",", ":")), encoding="utf-8")
    icons = host_icons((ROOT / "pebrel_app/src/display/ui/os_icons.rs").read_text(encoding="utf-8"))
    (out / "host-icons.json").write_text(json.dumps(icons, ensure_ascii=False), encoding="utf-8")
    for font in json.loads((ROOT / "mobile/android/third_party/FONTS.json").read_text(encoding="utf-8")).values():
        src = ROOT / font["file"]
        if hashlib.sha256(src.read_bytes()).hexdigest() != font["sha256"]:
            raise ValueError(f"Font checksum mismatch for {src.name}")
        shutil.copyfile(src, out / src.name)
    licenses = out/"Licenses"
    shutil.copytree(ROOT/"tmp/ios-vt/licenses", licenses/"Ghostty", dirs_exist_ok=True)
    shutil.copytree(ROOT/"mobile/android/third_party/licenses", licenses/"Fonts", dirs_exist_ok=True)
    notices(licenses/"SSH", target="aarch64-apple-ios")
    icon = out / "Assets.xcassets/AppIcon.appiconset"
    icon.mkdir(parents=True, exist_ok=True)
    import subprocess
    logo_src = str(ROOT / "extra/logo/nebula-titanium.png")
    subprocess.run(["sips", "-z", "1024", "1024", logo_src,
                    "--out", str(icon/"Icon.png")], check=True)
    (icon/"Contents.json").write_text(json.dumps({"images":[{"filename":"Icon.png","idiom":"universal",
        "platform":"ios","size":"1024x1024"}],"info":{"author":"xcode","version":1}}))
    brand = out / "Assets.xcassets/PebrelLogo.imageset"
    brand.mkdir(parents=True, exist_ok=True)
    subprocess.run(["sips", "-z", "128", "128", logo_src,
                    "--out", str(brand/"PebrelLogo@2x.png")], check=True)
    subprocess.run(["sips", "-z", "192", "192", logo_src,
                    "--out", str(brand/"PebrelLogo@3x.png")], check=True)
    (brand/"Contents.json").write_text(json.dumps({
        "images": [
            {"filename": "PebrelLogo@2x.png", "idiom": "universal", "scale": "2x"},
            {"filename": "PebrelLogo@3x.png", "idiom": "universal", "scale": "3x"},
        ],
        "info": {"author": "xcode", "version": 1},
    }))


if __name__ == "__main__":
    generate()
