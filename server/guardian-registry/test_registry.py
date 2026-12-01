#!/usr/bin/env python3
"""Hermetic unit & concurrency tests for the Claude Shield Guardian Registry."""

from __future__ import annotations

import concurrent.futures
import hashlib
import json
import sqlite3
import tempfile
import threading
import unittest
from unittest.mock import patch
import urllib.error
import urllib.request
from pathlib import Path

import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
import registry  # noqa: E402


def solve_pow(device_hash: str, zero_bytes: int = registry.POW_ZERO_BYTES) -> int:
    n = 0
    while True:
        digest = hashlib.sha256(f"{device_hash}:{n}".encode("ascii")).digest()
        if all(digest[i] == 0 for i in range(zero_bytes)):
            return n
        n += 1


class GuardianRegistryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = tempfile.TemporaryDirectory()
        self.db = Path(self.tmp.name) / "guardians.sqlite3"
        self.store = registry.GuardianStore(self.db)
        self.limiter = registry.EphemeralRateLimiter(per_bucket=20, window_secs=60, global_per_min=100)
        self.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        self.httpd = registry.RegistryHTTPServer(
            ("127.0.0.1", 0), registry.make_handler(self.store, self.limiter)
        )
        self.port = self.httpd.server_address[1]
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()

    def tearDown(self) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()
        self.store.close()
        self.tmp.cleanup()

    def _get(self, path: str) -> tuple[int, dict]:
        with self.opener.open(f"http://127.0.0.1:{self.port}{path}", timeout=5) as resp:
            return resp.status, json.loads(resp.read().decode("utf-8"))

    def _post(self, path: str, payload: dict) -> tuple[int, dict]:
        data = json.dumps(payload).encode("utf-8")
        req = urllib.request.Request(
            f"http://127.0.0.1:{self.port}{path}",
            data=data,
            headers={"Content-Type": "application/json"},
            method="POST",
        )
        try:
            with self.opener.open(req, timeout=5) as resp:
                return resp.status, json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as err:
            return err.code, json.loads(err.read().decode("utf-8"))

    def test_founder_reserved_and_sequential_idempotent_claims(self) -> None:
        code, count = self._get("/api/guardian/count")
        self.assertEqual(code, 200)
        self.assertEqual(count["total"], 1)
        self.assertEqual(count["next_serial"], 2)

        h1 = hashlib.sha256(b"claude-shield:guardian:v1:mac-device-alpha").hexdigest()
        n1 = solve_pow(h1)
        code, r1 = self._post("/api/guardian/claim", {"h": h1, "n": n1})
        self.assertEqual(code, 200)
        self.assertEqual(r1, {"serial": 2, "total": 2, "created": True})

        # Same Mac reclaiming (e.g., reinstall / IP switch) gets exact same serial, count unchanged.
        for _ in range(5):
            code, r_again = self._post("/api/guardian/claim", {"h": h1, "n": n1})
            self.assertEqual(code, 200)
            self.assertEqual(r_again, {"serial": 2, "total": 2, "created": False})

        # Second distinct Mac gets NO.0003.
        h2 = hashlib.sha256(b"claude-shield:guardian:v1:mac-device-beta").hexdigest()
        n2 = solve_pow(h2)
        code, r2 = self._post("/api/guardian/claim", {"h": h2, "n": n2})
        self.assertEqual(code, 200)
        self.assertEqual(r2, {"serial": 3, "total": 3, "created": True})

    def test_concurrent_same_device_never_duplicates(self) -> None:
        h = hashlib.sha256(b"claude-shield:guardian:v1:mac-concurrent").hexdigest()
        n = solve_pow(h)

        def call(_):
            return self._post("/api/guardian/claim", {"h": h, "n": n})

        with concurrent.futures.ThreadPoolExecutor(max_workers=12) as pool:
            results = list(pool.map(call, range(12)))

        serials = {body["serial"] for code, body in results if code == 200}
        created_count = sum(1 for _, body in results if body.get("created"))
        self.assertTrue(all(code == 200 for code, _ in results))
        self.assertEqual(serials, {2})
        self.assertEqual(created_count, 1)
        _, count = self._get("/api/guardian/count")
        self.assertEqual(count["total"], 2)

    def test_rejects_bad_hash_and_invalid_pow(self) -> None:
        code, _ = self._post("/api/guardian/claim", {"h": "not-hex", "n": 0})
        self.assertEqual(code, 400)

        h = hashlib.sha256(b"mac-bad-pow").hexdigest()
        self.assertEqual(self._post("/api/guardian/claim", {"h": h + "\n", "n": 0})[0], 400)
        bad_n = 0
        while registry.verify_pow(h, bad_n):
            bad_n += 1
        code, _ = self._post("/api/guardian/claim", {"h": h, "n": bad_n})
        self.assertEqual(code, 403)

    def test_legacy_baseline_advances_serials_without_collision(self) -> None:
        db2 = Path(self.tmp.name) / "legacy.sqlite3"
        s = registry.GuardianStore(db2, legacy_baseline=96)
        try:
            self.assertEqual(s.stats(), {"total": 96, "next_serial": 97, "legacy_baseline": 96, "live_devices": 0})
            h1 = hashlib.sha256(b"mac-after-legacy-1").hexdigest()
            self.assertEqual(s.claim(h1), (97, 97, True))
            self.assertEqual(s.claim(h1), (97, 97, False))
            h2 = hashlib.sha256(b"mac-after-legacy-2").hexdigest()
            self.assertEqual(s.claim(h2), (98, 98, True))
            self.assertEqual(s.stats(), {"total": 98, "next_serial": 99, "legacy_baseline": 96, "live_devices": 2})
        finally:
            s.close()

    def test_upgrade_preserves_serials_and_shares_committed_counts(self) -> None:
        db = Path(self.tmp.name) / "old.sqlite3"
        conn = sqlite3.connect(db)
        with conn:
            conn.execute("CREATE TABLE guardians(serial INTEGER PRIMARY KEY AUTOINCREMENT, hash TEXT NOT NULL UNIQUE, created_at INTEGER NOT NULL)")
            conn.executemany("INSERT INTO guardians VALUES (?, ?, 0)", [(1, registry.FOUNDER_SENTINEL), (97, 'a' * 64)])
        conn.close()
        first = registry.GuardianStore(db, legacy_baseline=96)
        second = registry.GuardianStore(db, legacy_baseline=96)
        try:
            self.assertEqual(first.claim('a' * 64, lambda: False), (97, 97, False))
            self.assertIsNone(second.claim('b' * 64, lambda: False))
            self.assertEqual(first.stats()['next_serial'], 98)
            self.assertEqual(second.claim('b' * 64), (98, 98, True))
            self.assertEqual(first.stats()['live_devices'], 2)
            self.assertEqual(first.lookup('a' * 64), (97, 98))
        finally:
            second.close()
            first.close()

    def test_storage_error_returns_retryable_response(self) -> None:
        with patch.object(self.store, 'stats', side_effect=sqlite3.OperationalError):
            with self.assertRaises(urllib.error.HTTPError) as failure:
                self._get('/api/guardian/count')
            with failure.exception as response:
                self.assertEqual(response.code, 503)
                self.assertEqual(json.load(response), {'error': 'registry_unavailable'})


if __name__ == "__main__":
    unittest.main()
