#!/usr/bin/env python3
"""Claude Shield Guardian Pass Registry — zero-dependency, zero-PII unique ID issuer.

Contract:
- Each Mac hashes its own IOPlatformUUID locally with a fixed salt (`SHA256`) and sends ONLY
  the 64-hex digest + a 16-bit PoW nonce (`SHA256(f"{h}:{n}")` starting with `0000`).
- SQLite `UNIQUE(hash)` + `INTEGER PRIMARY KEY AUTOINCREMENT` guarantees:
  * NO.0001 is permanently reserved for the founder.
  * Every distinct Mac receives a strictly unique, gap-free sequential ID (NO.0002, NO.0003...).
  * Reinstalls, config wipes, and proxy/IP switches always return the exact same ID without
    incrementing the counter.
- Zero PII on disk: no IPs, no raw device UUIDs, no accounts, no access logs.
"""

from __future__ import annotations

import collections
import hashlib
import hmac
import http.server
import json
import os
import re
import secrets
import signal
import sqlite3
import sys
import threading
import time
from pathlib import Path

HASH_RE = re.compile(r"^[0-9a-f]{64}$")
FOUNDER_SENTINEL = "founder-reserved-no-0001"
# Verified pre-v4.5.2 GitHub Releases installer downloads (.dmg + .zip across 24 legacy releases)
# before the hardware-bound registry went live. New v4.5.2+ claims start cleanly at NO.0097 so
# they never collide with any legacy serial while remaining strictly deduplicated per Mac.
DEFAULT_LEGACY_BASELINE = 96
MAX_BODY_BYTES = 512
POW_ZERO_BYTES = 2  # 16-bit PoW: ~65,536 hashes (~3 ms on Apple Silicon, ~2 us server verify)
NEW_LIMIT_WINDOW_SECS = 600
NEW_LIMIT_PER_BUCKET = 8
NEW_LIMIT_GLOBAL_PER_MIN = 120


def verify_pow(device_hash: str, nonce: object, zero_bytes: int = POW_ZERO_BYTES) -> bool:
    if isinstance(nonce, bool) or not isinstance(nonce, int) or nonce < 0 or nonce > (1 << 63):
        return False
    digest = hashlib.sha256(f"{device_hash}:{nonce}".encode("ascii")).digest()
    return all(digest[i] == 0 for i in range(zero_bytes))


class EphemeralRateLimiter:
    """In-memory only, boot-salted rate limiter for NEW inserts (never persists IPs to disk)."""

    def __init__(self, per_bucket: int = NEW_LIMIT_PER_BUCKET, window_secs: int = NEW_LIMIT_WINDOW_SECS,
                 global_per_min: int = NEW_LIMIT_GLOBAL_PER_MIN) -> None:
        self._secret = secrets.token_bytes(32)
        self._per_bucket = per_bucket
        self._window = window_secs
        self._global_per_min = global_per_min
        self._lock = threading.Lock()
        self._buckets: dict[str, collections.deque[float]] = {}
        self._global: collections.deque[float] = collections.deque()

    def allow_new(self, raw_key: str) -> bool:
        now = time.monotonic()
        bucket = hmac.new(self._secret, raw_key.encode("utf-8", errors="ignore"), hashlib.sha256).hexdigest()[:16]
        with self._lock:
            while self._global and now - self._global[0] > 60.0:
                self._global.popleft()
            if len(self._global) >= self._global_per_min:
                return False

            # Opportunistic cleanup to keep memory strictly bounded.
            if len(self._buckets) > 4096:
                stale = [k for k, q in self._buckets.items() if not q or now - q[-1] > self._window]
                for k in stale:
                    del self._buckets[k]

            q = self._buckets.setdefault(bucket, collections.deque())
            while q and now - q[0] > self._window:
                q.popleft()
            if len(q) >= self._per_bucket:
                return False
            q.append(now)
            self._global.append(now)
            return True


class GuardianStore:
    """Thread-safe SQLite WAL registry (NO.0001 reserved; unique sequential IDs after legacy baseline)."""

    def __init__(self, db_path: str | Path, legacy_baseline: int = 0) -> None:
        self.db_path = Path(db_path)
        self.db_path.parent.mkdir(parents=True, exist_ok=True)
        self.legacy_baseline = max(0, int(legacy_baseline))
        self._lock = threading.Lock()
        self._conn = sqlite3.connect(str(self.db_path), isolation_level=None, check_same_thread=False)
        self._conn.execute("PRAGMA journal_mode = WAL")
        self._conn.execute("PRAGMA synchronous = FULL")
        self._conn.execute("PRAGMA busy_timeout = 5000")
        self._conn.execute(
            """
            CREATE TABLE IF NOT EXISTS guardians (
                serial     INTEGER PRIMARY KEY AUTOINCREMENT,
                hash       TEXT NOT NULL UNIQUE,
                created_at INTEGER NOT NULL
            )
            """
        )
        # Permanently reserve NO.0001 for the founder.
        self._conn.execute(
            "INSERT OR IGNORE INTO guardians(serial, hash, created_at) VALUES (1, ?, ?)",
            (FOUNDER_SENTINEL, int(time.time())),
        )
        # Advance AUTOINCREMENT sequence past legacy_baseline so v4.5.2+ IDs never collide with legacy downloads.
        if self.legacy_baseline > 1:
            seq_row = self._conn.execute("SELECT seq FROM sqlite_sequence WHERE name = 'guardians'").fetchone()
            cur_seq = int(seq_row[0]) if seq_row else 1
            if cur_seq < self.legacy_baseline:
                self._conn.execute(
                    "UPDATE sqlite_sequence SET seq = ? WHERE name = 'guardians'",
                    (self.legacy_baseline,),
                )
        self._live_devices = self._query_live_devices_unlocked()
        self._total = self._compute_total_unlocked()

    def _query_live_devices_unlocked(self) -> int:
        row = self._conn.execute("SELECT COUNT(*) FROM guardians WHERE hash != ?", (FOUNDER_SENTINEL,)).fetchone()
        return int(row[0]) if row else 0

    def _compute_total_unlocked(self) -> int:
        if self.legacy_baseline > 0:
            return self.legacy_baseline + self._live_devices
        return 1 + self._live_devices

    def stats(self) -> dict[str, int]:
        with self._lock:
            return {
                "total": self._total,
                "next_serial": self._total + 1,
                "legacy_baseline": self.legacy_baseline,
                "live_devices": self._live_devices,
            }

    def total(self) -> int:
        with self._lock:
            return self._total

    def lookup(self, device_hash: str) -> tuple[int, int] | None:
        with self._lock:
            row = self._conn.execute("SELECT serial FROM guardians WHERE hash = ?", (device_hash,)).fetchone()
            if row is None:
                return None
            return int(row[0]), self._total

    def claim(self, device_hash: str, allow_insert_cb=None) -> tuple[int, int, bool] | None:
        """Returns `(serial, total, created)` or `None` if rate-limited on a new insert."""
        with self._lock:
            row = self._conn.execute("SELECT serial FROM guardians WHERE hash = ?", (device_hash,)).fetchone()
            if row is not None:
                return int(row[0]), self._total, False

            if allow_insert_cb is not None and not allow_insert_cb():
                return None

            self._conn.execute("BEGIN IMMEDIATE")
            try:
                row = self._conn.execute("SELECT serial FROM guardians WHERE hash = ?", (device_hash,)).fetchone()
                if row is not None:
                    self._conn.execute("COMMIT")
                    return int(row[0]), self._total, False
                cur = self._conn.execute(
                    "INSERT INTO guardians(hash, created_at) VALUES (?, ?)",
                    (device_hash, int(time.time())),
                )
                serial = int(cur.lastrowid)
                self._live_devices = self._query_live_devices_unlocked()
                self._total = self._compute_total_unlocked()
                self._conn.execute("COMMIT")
                return serial, self._total, True
            except Exception:
                self._conn.execute("ROLLBACK")
                raise

    def close(self) -> None:
        with self._lock:
            self._conn.close()


def make_handler(store: GuardianStore, limiter: EphemeralRateLimiter, pow_zero_bytes: int = POW_ZERO_BYTES):
    class Handler(http.server.BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, format: str, *args) -> None:  # noqa: A002
            # Intentionally silent: never write client IPs to logs.
            return

        def _send_json(self, code: int, payload: dict, cache_control: str = "no-store") -> None:
            raw = json.dumps(payload, separators=(",", ":")).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", "application/json; charset=utf-8")
            self.send_header("Content-Length", str(len(raw)))
            self.send_header("Cache-Control", cache_control)
            self.send_header("X-Content-Type-Options", "nosniff")
            self.end_headers()
            self.wfile.write(raw)

        def do_GET(self) -> None:  # noqa: N802
            path = self.path.split("?", 1)[0]
            if path == "/api/guardian/health":
                self._send_json(200, {"ok": True})
                return
            if path == "/api/guardian/count":
                self._send_json(200, store.stats(), cache_control="public, max-age=5")
                return
            self._send_json(404, {"error": "not_found"})

        def do_POST(self) -> None:  # noqa: N802
            path = self.path.split("?", 1)[0]
            if path != "/api/guardian/claim":
                self._send_json(404, {"error": "not_found"})
                return
            try:
                length = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._send_json(400, {"error": "bad_length"})
                return
            if length <= 0 or length > MAX_BODY_BYTES:
                self._send_json(413 if length > MAX_BODY_BYTES else 400, {"error": "invalid_body_size"})
                return

            try:
                body = json.loads(self.rfile.read(length).decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                self._send_json(400, {"error": "invalid_json"})
                return
            if not isinstance(body, dict):
                self._send_json(400, {"error": "invalid_json"})
                return

            device_hash = body.get("h")
            nonce = body.get("n")
            if not isinstance(device_hash, str) or not HASH_RE.match(device_hash):
                self._send_json(400, {"error": "invalid_hash"})
                return
            if not verify_pow(device_hash, nonce, pow_zero_bytes):
                self._send_json(403, {"error": "invalid_pow"})
                return

            # Transient rate-limit key exists only in RAM (boot-salted HMAC) for NEW inserts.
            rate_key = self.headers.get("X-Real-IP") or (self.client_address[0] if self.client_address else "local")
            result = store.claim(device_hash, allow_insert_cb=lambda: limiter.allow_new(rate_key))
            if result is None:
                self._send_json(429, {"error": "rate_limited"})
                return
            serial, total, created = result
            self._send_json(200, {"serial": serial, "total": total, "created": created})

    return Handler


class RegistryHTTPServer(http.server.ThreadingHTTPServer):
    allow_reuse_address = True
    daemon_threads = True
    request_queue_size = 128


def main() -> int:
    host = os.environ.get("REGISTRY_HOST", "127.0.0.1")
    port = int(os.environ.get("REGISTRY_PORT", "18910"))
    db_path = os.environ.get("REGISTRY_DB", "/var/lib/claudeshield-registry/guardians.sqlite3")
    legacy_baseline = int(os.environ.get("REGISTRY_LEGACY_BASELINE", str(DEFAULT_LEGACY_BASELINE)))

    store = GuardianStore(db_path, legacy_baseline=legacy_baseline)
    limiter = EphemeralRateLimiter()
    server = RegistryHTTPServer((host, port), make_handler(store, limiter))

    def _shutdown(_signum, _frame):
        threading.Thread(target=server.shutdown, daemon=True).start()

    signal.signal(signal.SIGTERM, _shutdown)
    signal.signal(signal.SIGINT, _shutdown)
    try:
        server.serve_forever()
    finally:
        server.server_close()
        store.close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
