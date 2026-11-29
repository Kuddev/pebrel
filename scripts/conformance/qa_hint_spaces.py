#!/usr/bin/env python3
"""Compile the reviewed path-extension functions against the real terminal grid."""
from pathlib import Path
import hashlib
import json
import os
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "tmp/hint-space-evidence"
PR_HEAD = "8c508212e526ea93b427c8af868e3f00f8e64cf8"
TESTS = '#[cfg(test)]\nmod review {\n    use super::*;\n    use pebrel_terminal::index::{Column, Line, Point};\n    use pebrel_terminal::term::test::mock_term;\n    fn fixture(label: &str) -> (std::path::PathBuf, String, String) {\n        let directory = std::env::temp_dir().join(format!("pebrel-space-{}-{label}", std::process::id()));\n        std::fs::create_dir_all(&directory).unwrap();\n        let path = directory.join("Start Menu");\n        std::fs::write(&path, b"fixture").unwrap();\n        let full = path.to_str().unwrap().to_owned();\n        let short = full.split(\' \').next().unwrap().to_owned();\n        (directory, full, short)\n    }\n    #[test]\n    fn rendered_path_does_not_claim_empty_columns_after_its_filename() {\n        let (directory, full, short) = fixture("empty-tail");\n        let text = format!("{full}{}", " ".repeat(40));\n        let term = mock_term(&text);\n        let bounds = Point::new(Line(0), Column(0))..=Point::new(Line(0), Column(short.len()-1));\n        let actual = extend_one_path(&term, bounds).unwrap();\n        let end = actual.end().column.0;\n        std::fs::remove_dir_all(directory).unwrap();\n        println!("HINT_TRAILING_SPACE expected_end={} actual_end={end}", full.len()-1);\n        assert_eq!(end, full.len()-1);\n    }\n    #[test]\n    fn padding_cannot_exhaust_the_filename_probe_budget() {\n        let (directory, full, short) = fixture("description");\n        let text = format!("{full} (785 B, MD5 example){}", " ".repeat(40));\n        let term = mock_term(&text);\n        let bounds = Point::new(Line(0), Column(0))..=Point::new(Line(0), Column(short.len()-1));\n        let actual = extend_one_path(&term, bounds);\n        std::fs::remove_dir_all(directory).unwrap();\n        println!("HINT_DESCRIPTION extension_found={}", actual.is_some());\n        assert!(actual.is_some(), "existing filename must survive trailing terminal padding");\n    }\n}\n'


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    subprocess.run(["git", "fetch", "origin", PR_HEAD], check=True)
    source = subprocess.run(["git", "show", PR_HEAD + ":nebula_app/src/display/hint.rs"], capture_output=True, text=True, check=True).stdout
    start = source.index("const PATH_EXTENSION_PROBES:")
    end = source.index("/// Iterate over every contiguous visible OSC 8 range", start)
    excerpt = source[start:end]
    crate = Path(tempfile.mkdtemp(prefix="pebrel-hint-review-"))
    (crate / "src").mkdir()
    terminal = (ROOT / "pebrel_terminal").as_posix()
    manifest = '[package]\nname = "pebrel-hint-review"\nversion = "0.1.0"\nedition = "2024"\n[workspace]\n[dependencies]\npebrel_terminal = { path = ' + json.dumps(terminal) + ' }\n'
    (crate / "Cargo.toml").write_text(manifest, encoding="utf-8")
    prelude = "use std::path::Path;\nuse pebrel_terminal::term::Term;\nuse pebrel_terminal::term::cell::Flags;\nuse pebrel_terminal::term::search::Match;\n"
    (crate / "src/lib.rs").write_text(prelude + excerpt + TESTS, encoding="utf-8")
    result = subprocess.run(["cargo", "+1.97.1", "test", "--manifest-path", str(crate / "Cargo.toml"), "--", "--nocapture"], capture_output=True, text=True, timeout=300)
    output = result.stdout + result.stderr
    (OUT / "tests.log").write_text(output, encoding="utf-8")
    summary = {"source_commit": PR_HEAD, "source_sha256": hashlib.sha256(source.encode()).hexdigest(), "excerpt_sha256": hashlib.sha256(excerpt.encode()).hexdigest(), "exit_code": result.returncode, "witnesses": [line for line in output.splitlines() if "HINT_" in line], "scope": "Exact production path-extension functions with the real terminal grid, called directly after the initial path match."}
    (OUT / "summary.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(json.dumps(summary), flush=True)
    assert result.returncode != 0
    assert len(summary["witnesses"]) == 2, "both regression witnesses must execute"
    assert "2 failed" in output


if __name__ == "__main__":
    main()
