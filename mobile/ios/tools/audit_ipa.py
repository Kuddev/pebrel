"""Check the iOS app's IPA package, Mach-O architecture, platform, and signing."""
import argparse
from pathlib import Path
import plistlib
import struct
import zipfile

BUNDLE_ID = "io.github.kuddev.pebrel.ios"
APP = "Payload/Pebrel.app/"
CSMAGIC_EMBEDDED_SIGNATURE = 0xfade0cc0
CSMAGIC_CODEDIRECTORY = 0xfade0c02
CSSLOT_CODEDIRECTORY = 0
CSSLOT_SIGNATURESLOT = 0x10000
CS_ADHOC = 0x00000002


def check(condition, reason):
    if not condition:
        raise ValueError(reason)


def verify_adhoc_superblob(blob):
    check(len(blob) >= 12, "Truncated code signature SuperBlob")
    magic, length, count = struct.unpack_from(">3I", blob, 0)
    check(magic == CSMAGIC_EMBEDDED_SIGNATURE, "Expected CS_SuperBlob magic")
    check(12 <= length <= len(blob), "Invalid CS_SuperBlob length")
    check(12 + count * 8 <= length, "Truncated CS_SuperBlob index")
    found_cd = False
    for idx in range(count):
        slot_type, slot_off = struct.unpack_from(">2I", blob, 12 + idx * 8)
        check(slot_off + 8 <= length, "Invalid CS_SuperBlob slot offset")
        slot_magic, slot_len = struct.unpack_from(">2I", blob, slot_off)
        check(slot_len >= 8 and slot_off + slot_len <= length, "Invalid CS_SuperBlob slot length")
        if slot_type == CSSLOT_CODEDIRECTORY:
            check(slot_magic == CSMAGIC_CODEDIRECTORY and slot_len >= 16, "Invalid CodeDirectory blob")
            _, flags = struct.unpack_from(">2I", blob, slot_off + 8)
            check((flags & CS_ADHOC) != 0, "Expected CS_ADHOC flag in CodeDirectory")
            found_cd = True
        elif slot_type == CSSLOT_SIGNATURESLOT:
            # codesign --sign - writes an empty 8-byte BlobWrapper for CMS slot 0x10000.
            check(slot_len == 8, "Unexpected non-empty CMS certificate signature in ad-hoc IPA")
    check(found_cd, "Missing CodeDirectory in CS_SuperBlob")


def audit(path, version, *, adhoc=False):
    with zipfile.ZipFile(path) as ipa:
        names = ipa.namelist()
        check(len(names) == len(set(names)), "Duplicate zip entries")
        for name in names:
            parts = Path(name).parts
            check(name == "Payload/" or name.startswith(APP), "Unexpected top-level content")
            check(".." not in parts and not any(part.endswith((".appex", ".mobileprovision")) for part in parts),
                  "Provisioned or extended payload")
            if not adhoc:
                check("_CodeSignature" not in parts, "Signed payload")
        files = {entry.filename for entry in ipa.infolist() if not entry.is_dir() and entry.file_size}
        for resource in ("Assets.car", "themes.json", "host-icons.json", "Session.json",
                         "JetBrainsMono-Regular.ttf", "MapleMono-NF-CN-Regular.ttf"):
            check(APP + resource in files, f"Missing iOS resource: {resource}")
        for component in ("Ghostty", "SSH", "Fonts"):
            check(any(name.startswith(APP + f"Licenses/{component}/") for name in files),
                  f"Missing iOS notices for {component}")
        check(ipa.testzip() is None, "Damaged IPA entry (CRC)")
        if adhoc:
            check(APP + "_CodeSignature/CodeResources" in files, "Missing _CodeSignature/CodeResources in ad-hoc IPA")
        info = plistlib.loads(ipa.read(APP + "Info.plist"))
        check(info["CFBundleIdentifier"] == BUNDLE_ID, "Bundle identifier")
        check(info["CFBundleShortVersionString"] == version and info["CFBundleVersion"] == "1", "Version")
        check(info["MinimumOSVersion"] == "17.0", "Minimum OS")
        check(info["CFBundleSupportedPlatforms"] == ["iPhoneOS"], "Device platform")
        for key in ("NSCameraUsageDescription", "NSLocalNetworkUsageDescription"):
            check(isinstance(info[key], str) and info[key].strip(), key)
        check("_pebrel-pair._tcp" in info["NSBonjourServices"], "Bonjour service")
        executable = info["CFBundleExecutable"]
        check(executable == "Pebrel", "Executable name")
        binary = ipa.read(APP + executable)
        magic, cpu, _, filetype, commands, size, _, _ = struct.unpack_from("<8I", binary)
        check((magic, cpu, filetype) == (0xfeedfacf, 0x100000c, 2), "Expected arm64 Mach-O executable")
        end = 32 + size
        check(end <= len(binary), "Truncated load commands")
        pos, builds, sig_span = 32, [], None
        for _ in range(commands):
            cmd, length = struct.unpack_from("<II", binary, pos)
            check(length >= 8 and pos + length <= end, "Invalid load command")
            if cmd == 0x32:
                check(length >= 24, "Truncated LC_BUILD_VERSION")
                builds.append(struct.unpack_from("<II", binary, pos + 8))
            elif cmd in (0x21, 0x2c):
                min_len = 24 if cmd == 0x2c else 20
                check(length >= min_len, "Truncated LC_ENCRYPTION_INFO")
                check(struct.unpack_from("<I", binary, pos + 16)[0] == 0, "Encrypted binary")
            elif cmd == 0x1d:
                check(length >= 16, "Truncated LC_CODE_SIGNATURE")
                sig_off, sig_size = struct.unpack_from("<II", binary, pos + 8)
                check(sig_size > 0 and sig_off + sig_size <= len(binary), "Invalid LC_CODE_SIGNATURE bounds")
                sig_span = (sig_off, sig_size)
            pos += length
        check(pos == end and builds == [(2, 17 << 16)], "Expected iOS 17.0 device binary")
        if adhoc:
            check(sig_span is not None, "Ad-hoc IPA must include LC_CODE_SIGNATURE for Sinapis iOS VM / TrollStore")
            verify_adhoc_superblob(binary[sig_span[0]:sig_span[0] + sig_span[1]])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ipa", type=Path)
    parser.add_argument("version")
    parser.add_argument("--adhoc", action="store_true", help="Require ad-hoc LC_CODE_SIGNATURE without provisioning profile")
    args = parser.parse_args()
    audit(args.ipa, args.version, adhoc=args.adhoc)
    kind = "ad-hoc signed" if args.adhoc else "unsigned"
    print(f"Verified {kind} {BUNDLE_ID} {args.version}, arm64, iOS 17.0")
