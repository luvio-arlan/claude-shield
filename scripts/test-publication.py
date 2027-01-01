#!/usr/bin/env python3
"""Offline release gate. Exercise the same evidence checks used before signing."""
import copy
import hashlib
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

import publish_release as pub


class PublicationTests(unittest.TestCase):
    tag = "v13.2.0"
    commit = "a" * 40
    notes = "第一行\n第二行"
    names = {"Claude-Shield-v13.2.0-macOS-arm64.dmg", "Claude-Shield-v13.2.0-macOS-arm64.zip", "SHA256SUMS.txt"}

    def setUp(self):
        directory = TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        assets = []
        for name in sorted(self.names):
            data = name.encode()
            (self.root / name).write_bytes(data)
            assets.append(dict(name=name, size=len(data), state="uploaded",
                               digest="sha256:" + hashlib.sha256(data).hexdigest()))
        self.draft = dict(tagName=self.tag, name=f"Claude Shield {self.tag}", isDraft=True, isPrerelease=False,
                          body="第一行\r\n第二行\r\n", assets=assets, databaseId=7)

    def validate(self, draft, signed=False):
        pub.validate_release(draft, self.tag, self.notes, signed=signed, draft=True, root=self.root)

    def test_unsigned_draft_is_valid_for_inspection_only(self):
        self.validate(self.draft)
        with self.assertRaises(ValueError):
            self.validate(self.draft, signed=True)
        for key, value in (("isPrerelease", True), ("tagName", "v13.1.3"), ("isDraft", False),
                           ("body", "new notes"), ("name", "other")):
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.validate(dict(self.draft, **{key: value}))

    def test_upload_must_exactly_match_the_build(self):
        for key, value in (("name", "../SHA256SUMS.txt"), ("size", 0), ("state", "started"),
                           ("digest", "sha256:" + "a" * 64)):
            draft = copy.deepcopy(self.draft)
            draft["assets"][0][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.validate(draft)
        for assets in (self.draft["assets"][1:], self.draft["assets"] * 2):
            with self.assertRaises(ValueError):
                self.validate(dict(self.draft, assets=assets))
        (self.root / "SHA256SUMS.txt").write_bytes(b"altered")
        with self.assertRaises(ValueError):
            self.validate(self.draft)

    def test_signature_is_a_separate_exact_size_asset(self):
        name = "SHA256SUMS.txt.sig"
        path = self.root / name
        for size in (63, 64, 65):
            data = b"t" * size
            path.write_bytes(data)
            sig = dict(name=name, state="uploaded", size=size, digest="sha256:" + hashlib.sha256(data).hexdigest())
            draft = dict(self.draft, assets=self.draft["assets"] + [sig])
            if size == 64:
                self.validate(draft, signed=True)
                with self.assertRaises(ValueError):
                    self.validate(draft, signed=False)
            else:
                with self.assertRaises(ValueError):
                    self.validate(draft, signed=True)

    def test_reject_rollback_or_noncanonical_tags(self):
        for tag in ("v13.02.0", "v13.2", "v13.2.0\n", "v13.2.0-rc1", "v13.2.0", "v13.1.99"):
            with self.subTest(tag=tag), self.assertRaises(ValueError):
                pub.require_newer(tag, "v13.2.0")
        pub.require_newer("v13.10.0", "v13.2.0")

    def test_only_successful_ci_and_tag_build_at_same_revision(self):
        ci = dict(path=".github/workflows/ci.yml", event="push", head_branch="main", head_sha=self.commit,
                  id=100, run_attempt=1, status="completed", conclusion="success")
        build = dict(ci, path=".github/workflows/release.yml", head_branch=self.tag, id=101)
        self.assertEqual(pub.select_build([ci, build], self.tag, self.commit)["id"], 101)
        for change in (dict(event="pull_request"), dict(head_sha="b" * 40), dict(path="other.yml"),
                       dict(head_branch="v1.0.0"), dict(status="queued", conclusion=None)):
            self.assertIsNone(pub.select_build([ci, dict(build, **change)], self.tag, self.commit))
        self.assertIsNone(pub.select_build([build], self.tag, self.commit))
        with self.assertRaises(ValueError):
            pub.select_build([ci, dict(build, conclusion="failure")], self.tag, self.commit)
        with self.assertRaises(ValueError):
            pub.select_build([dict(ci, conclusion="cancelled"), build], self.tag, self.commit)

    def test_attestation_must_bind_all_files_to_the_right_run_attempt(self):
        workflow = dict(ref="refs/tags/v13.2.0", path=".github/workflows/release.yml")
        meta = dict(invocationId="https://github.com/luvio-arlan/claude-shield/actions/runs/101/attempts/1")
        predicate = dict(buildDefinition=dict(externalParameters=dict(workflow=workflow)), runDetails=dict(metadata=meta))
        subjects = [dict(name=a["name"], digest=dict(sha256=a["digest"][7:])) for a in self.draft["assets"]]
        proof = [dict(verificationResult=dict(statement=dict(subject=subjects, predicate=predicate)))]
        build = dict(id=101, run_attempt=1)

        def verify():
            pub.verify_evidence(proof, self.draft, self.tag, build)

        verify()
        for obj, key, value in ((subjects[0]["digest"], "sha256", "b" * 64), (workflow, "ref", "refs/heads/main"),
                                (workflow, "path", "other.yml"), (build, "run_attempt", 2), (build, "id", 199)):
            before = obj[key]
            obj[key] = value
            with self.assertRaises(ValueError):
                verify()
            obj[key] = before
        subjects.pop()
        with self.assertRaises(ValueError):
            verify()


if __name__ == "__main__":
    unittest.main()
