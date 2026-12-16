import json
from pathlib import Path
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from scripts.release_batch import batch_ready, published_fix_ids


class ReleaseBatchTests(unittest.TestCase):
    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.repo = Path(directory.name)
        self.manifest = self.repo / "packaging/release-batch.json"
        self.manifest.parent.mkdir()
        self.git("init", "-q")
        self.git("config", "user.name", "Fixture")
        self.git("config", "user.email", "fixture@example.invalid")
        self.git("commit", "-q", "--allow-empty", "-m", "Last stable")
        self.git("tag", "v2.6.0")
        self.git("commit", "-q", "--allow-empty", "-m", "Reviewed backport")
        self.commit = self.git("rev-parse", "HEAD")
        self.git("update-ref", "refs/remotes/origin/main", self.commit)

    def git(self, *args):
        return subprocess.check_output(["git", *args], cwd=self.repo, text=True).strip()

    def fixes(self, count):
        return [{"id": f"fix-{n}", "commit": self.commit, "verification": f"Regression {n} passed"}
                for n in range(count)]

    def record(self, fixes, base="v2.6.0"):
        self.manifest.write_text(json.dumps({"base": base, "main": self.commit, "fixes": fixes}), encoding="utf-8")
        self.git("add", "packaging/release-batch.json")
        self.git("commit", "-q", "--allow-empty", "-m", "Update reviewed batch evidence")

    def ready(self):
        return batch_ready(self.repo, "v2.6.0", "2.6.1")

    def test_ninth_and_tenth_verified_defects(self):
        self.assertFalse(self.ready())
        self.record(self.fixes(9))
        self.assertFalse(self.ready())
        self.record(self.fixes(10))
        self.assertTrue(self.ready())
        self.assertFalse(batch_ready(self.repo, "v2.6.1", "2.6.1"))

    def test_duplicate_id_old_commit_and_absent_verification(self):
        for replacement in [{"id": "fix-0"}, {"commit": self.git("rev-parse", "v2.6.0")},
                            {"verification": " "}]:
            with self.subTest(replacement=replacement):
                fixes = self.fixes(10)
                fixes[-1].update(replacement)
                self.record(fixes)
                with self.assertRaises(ValueError):
                    self.ready()

    def test_published_ids_cannot_be_recounted_with_different_main_commits(self):
        for version, base, key in [(1, "v2.6.0", "older-fix"), (2, "v2.6.1", "issue-1134")]:
            self.record([dict(self.fixes(1)[0], id=key)], base)
            self.git("tag", f"v2.6.{version}")
        self.git("commit", "--allow-empty", "-qm", "Port already published fixes to main")
        self.commit = self.git("rev-parse", "HEAD")
        self.git("update-ref", "refs/remotes/origin/main", self.commit)

        def ready():
            return batch_ready(self.repo, "v2.6.2", "2.6.3")

        self.record(self.fixes(9), "v2.6.2")
        self.assertFalse(ready())
        for key in ("issue-1134", "older-fix"):
            with self.subTest(key=key):
                self.record(self.fixes(9) + [dict(self.fixes(1)[0], id=key)], "v2.6.2")
                with self.assertRaisesRegex(ValueError, key + " already published"):
                    ready()
        self.record(self.fixes(9) + [dict(self.fixes(1)[0], id="issue-1134-distinct-fix")], "v2.6.2")
        self.assertTrue(ready())

    def test_missing_published_manifest_fails_closed(self):
        self.git("tag", "v2.6.1")
        self.record(self.fixes(10), "v2.6.1")
        with self.assertRaisesRegex(ValueError, "cannot read published batch v2.6.1"):
            batch_ready(self.repo, "v2.6.1", "2.6.2")

    def test_only_the_published_267_commit_can_use_the_reconstructed_ids(self):
        self.record([dict(self.fixes(1)[0], id="older-fix")])
        self.git("tag", "v2.6.6")
        self.git("rm", "-q", "packaging/release-batch.json")
        self.git("commit", "-qm", "Publish directly from main")
        self.git("tag", "v2.6.7")
        with self.assertRaisesRegex(ValueError, "cannot read published batch v2.6.7"):
            published_fix_ids(self.repo, "v2.6.7")
        with patch("scripts.release_batch.PUBLISHED_267_COMMIT", self.git("rev-parse", "HEAD")):
            ids = published_fix_ids(self.repo, "v2.6.7")
            self.assertIn("issue-1187", ids)
            self.assertIn("codex-async-question-attention", ids)
            self.assertIn("older-fix", ids)
            self.git("tag", "v2.6.8")
            with self.assertRaisesRegex(ValueError, "cannot read published batch v2.6.8"):
                published_fix_ids(self.repo, "v2.6.8")

    def test_latest_release_and_candidate_must_share_the_reviewed_baseline(self):
        self.record(self.fixes(10), base="v2.5.9")
        with self.assertRaisesRegex(ValueError, "batch base"):
            self.ready()
        self.record(self.fixes(10))
        self.git("checkout", "--orphan", "unrelated")
        self.git("commit", "-q", "--allow-empty", "-m", "Other baseline")
        with self.assertRaisesRegex(ValueError, "omits the pinned main"):
            self.ready()

    def test_tenth_fix_cannot_release_a_stale_main_cutoff(self):
        self.record(self.fixes(10))
        self.git("update-ref", "refs/remotes/origin/main", self.git("rev-parse", "HEAD"))
        with self.assertRaisesRegex(ValueError, "pin current main"):
            self.ready()

    def test_old_stable_branch_with_a_later_main_dot_fix_is_rejected(self):
        stable = self.git("rev-parse", "HEAD")
        (self.repo / "dot.rs").write_text("small upper-right dot")
        self.git("add", "dot.rs")
        self.git("commit", "-qm", "Fix the tray notification dot on main")
        self.commit = self.git("rev-parse", "HEAD")
        self.git("update-ref", "refs/remotes/origin/main", self.commit)
        self.git("checkout", "-q", "--detach", stable)
        self.record(self.fixes(10))
        with self.assertRaisesRegex(ValueError, "omits the pinned main"):
            self.ready()
