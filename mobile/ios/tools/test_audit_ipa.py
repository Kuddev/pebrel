import plistlib
import struct
from pathlib import Path
import tempfile
import unittest
import zipfile

from audit_ipa import (
    APP,
    BUNDLE_ID,
    CSMAGIC_CODEDIRECTORY,
    CSMAGIC_EMBEDDED_SIGNATURE,
    CSSLOT_CODEDIRECTORY,
    CSSLOT_SIGNATURESLOT,
    CS_ADHOC,
    audit,
)


def make_superblob(*, flags=CS_ADHOC, cms_payload=b""):
    cd = struct.pack(">4I", CSMAGIC_CODEDIRECTORY, 16, 0x20400, flags)
    cms = struct.pack(">2I", 0xfade0b01, 8 + len(cms_payload)) + cms_payload
    entries = [(CSSLOT_CODEDIRECTORY, cd), (CSSLOT_SIGNATURESLOT, cms)]
    header_size = 12 + len(entries) * 8
    offsets = []
    body = b""
    for slot_type, blob in entries:
        offsets.append((slot_type, header_size + len(body)))
        body += blob
    total_len = header_size + len(body)
    header = struct.pack(">3I", CSMAGIC_EMBEDDED_SIGNATURE, total_len, len(entries))
    index = b"".join(struct.pack(">2I", st, off) for st, off in offsets)
    return header + index + body


class AuditTests(unittest.TestCase):
    def fixture(self, *, cpu=0x100000c, platform=2, minimum=17 << 16, extra=None, sig_blob=None,
                omit=None, **properties):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        path = Path(directory.name) / "fixture.ipa"
        info = dict(CFBundleIdentifier=BUNDLE_ID, CFBundleVersion="1",
                    CFBundleShortVersionString="2.5.0", MinimumOSVersion="17.0",
                    CFBundleSupportedPlatforms=["iPhoneOS"], CFBundleExecutable="Pebrel",
                    NSLocalNetworkUsageDescription="Connect locally.", NSCameraUsageDescription="Scan a code.",
                    NSBonjourServices=["_pebrel-pair._tcp"])
        commands = struct.pack("<6I", 0x32, 24, platform, minimum, 26 << 16, 0)
        ncmds = 1
        blob = b""
        if sig_blob is not None:
            ncmds = 2
            blob = sig_blob
            sig_off = 32 + len(commands) + 16
            commands += struct.pack("<4I", 0x1d, 16, sig_off, len(blob))
        header = struct.pack("<8I", 0xfeedfacf, cpu, 0, 2, ncmds, len(commands), 0, 0)
        with zipfile.ZipFile(path, "w") as ipa:
            ipa.writestr(APP + "Info.plist", plistlib.dumps(info | properties))
            ipa.writestr(APP + "Pebrel", header + commands + blob)
            for resource in ("Assets.car", "themes.json", "host-icons.json", "Session.json",
                             "JetBrainsMono-Regular.ttf", "MapleMono-NF-CN-Regular.ttf",
                             "Licenses/Ghostty/LICENSE", "Licenses/SSH/LICENSE", "Licenses/Fonts/LICENSE"):
                if resource != omit:
                    ipa.writestr(APP + resource, b"fixture")
            if extra:
                ipa.writestr(extra, b"fixture")
        return path

    def test_unsigned_device_archive(self):
        audit(self.fixture(), "2.5.0")

    def test_adhoc_signed_device_archive(self):
        valid = make_superblob(flags=CS_ADHOC)
        audit(self.fixture(sig_blob=valid, extra=APP + "_CodeSignature/CodeResources"), "2.5.0", adhoc=True)

        # Reject missing CodeResources, missing LC_CODE_SIGNATURE, garbage blob, non-adhoc flag, or non-empty CMS cert
        for bad_kwargs in [
            dict(sig_blob=valid),
            dict(sig_blob=None, extra=APP + "_CodeSignature/CodeResources"),
            dict(sig_blob=b"\x00" * 64, extra=APP + "_CodeSignature/CodeResources"),
            dict(sig_blob=make_superblob(flags=0), extra=APP + "_CodeSignature/CodeResources"),
            dict(sig_blob=make_superblob(flags=CS_ADHOC, cms_payload=b"cert"), extra=APP + "_CodeSignature/CodeResources"),
        ]:
            with self.subTest(bad_kwargs=bad_kwargs):
                with self.assertRaises(ValueError):
                    audit(self.fixture(**bad_kwargs), "2.5.0", adhoc=True)

    def test_missing_resource_or_damaged_entry_blocks_delivery(self):
        for resource in ("themes.json", "host-icons.json", "Session.json", "Assets.car",
                         "JetBrainsMono-Regular.ttf", "MapleMono-NF-CN-Regular.ttf",
                         "Licenses/Ghostty/LICENSE", "Licenses/Fonts/LICENSE", "Licenses/SSH/LICENSE"):
            with self.subTest(resource=resource), self.assertRaises(ValueError):
                audit(self.fixture(omit=resource), "2.5.0")
        path = self.fixture()
        path.write_bytes(path.read_bytes().replace(b"fixture", b"corrupt", 1))
        with self.assertRaisesRegex(ValueError, "CRC"):
            audit(path, "2.5.0")

    def test_reject_mismatched_binary_plist_or_payload(self):
        for case in [dict(cpu=0x1000007), dict(platform=7), dict(minimum=18 << 16),
                     dict(CFBundleIdentifier="other"), dict(CFBundleShortVersionString="2.4.0"),
                     dict(MinimumOSVersion="18.0"), dict(NSLocalNetworkUsageDescription=""),
                     dict(NSBonjourServices=[]), dict(extra=APP + "PlugIns/Extra.appex/Info.plist"),
                     dict(extra=APP + "embedded.mobileprovision"), dict(extra=APP + "_CodeSignature/CodeResources")]:
            with self.subTest(case=case):
                with self.assertRaises(ValueError):
                    audit(self.fixture(**case), "2.5.0")


if __name__ == "__main__":
    unittest.main()
