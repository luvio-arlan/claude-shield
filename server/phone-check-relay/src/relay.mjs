/**
 * Claude Shield Phone Check Ephemeral Relay (Cloudflare Workers + Durable Objects).
 *
 * Security & privacy contract (verified by scripts/garden_guard/rust_rules.py):
 * - 100% volatile RAM inside a per-token Durable Object; NEVER persists to storage/SQLite/KV.
 * - Zero access logs / IP logging: never logs client IPs, tokens, secrets, or payloads.
 * - Strict 128-bit hex token & desktop secret (`[0-9a-f]{32}`), constant-time secret verify.
 * - Hard TTL ceiling <= 300s, hard body cap <= 16 KiB, single-use phone submission.
 * - Immediate RAM purge upon result delivery, desktop DELETE, timeout, or expiry.
 */

export const MAX_TTL_SECS = 300;
export const MIN_TTL_SECS = 10;
export const MAX_BODY_BYTES = 16 * 1024;
export const MAX_POLL_WAIT_SECS = 15;
export const DEFAULT_RESULT_WAIT_MS = 22_000;

export const TOKEN_RE = /^[0-9a-f]{32}$/;
// Guardian Pass registry origin. Mainland networks cannot reach the unfiled .cn origin directly,
// so apps fall back to this stateless pass-through (no storage, no logging, 512B body cap).
export const GUARDIAN_REGISTRY_ORIGIN = "https://claudeshield.cn";
export const GUARDIAN_MAX_BODY_BYTES = 512;
// Shared with the registry (`REGISTRY_RELAY_KEY`). The registry believes `X-Relay-Client`
// only when this key matches, so relayed claims are rate-limited per phone instead of
// per Cloudflare egress IP. Unset or short key ⇒ nothing extra is forwarded.
export const MIN_RELAY_KEY_LEN = 32;
export const PAGE_CSP =
  "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; " +
  "connect-src 'self' https://api.ipify.org https://api6.ipify.org https://api64.ipify.org https://*.edns.ip-api.com; " +
  "base-uri 'none'; form-action 'none'";

const BASE_HEADERS = Object.freeze({
  "Cache-Control": "no-store",
  "X-Content-Type-Options": "nosniff",
  "Referrer-Policy": "no-referrer",
  "X-Frame-Options": "DENY",
});

export function constantTimeEqual(a, b) {
  if (typeof a !== "string" || typeof b !== "string") return false;
  const enc = new TextEncoder();
  const ba = enc.encode(a);
  const bb = enc.encode(b);
  if (ba.length !== bb.length) return false;
  let diff = 0;
  for (let i = 0; i < ba.length; i++) diff |= ba[i] ^ bb[i];
  return diff === 0;
}

function jsonResponse(status, payload) {
  return new Response(JSON.stringify(payload), {
    status,
    headers: { ...BASE_HEADERS, "Content-Type": "application/json; charset=utf-8" },
  });
}

function rawJsonResponse(status, rawBody) {
  return new Response(rawBody, {
    status,
    headers: { ...BASE_HEADERS, "Content-Type": "application/json; charset=utf-8" },
  });
}

function textResponse(status, text) {
  return new Response(text, {
    status,
    headers: { ...BASE_HEADERS, "Content-Type": "text/plain; charset=utf-8" },
  });
}

async function readBoundedBytes(request, maxBytes = MAX_BODY_BYTES) {
  const lenHeader = request.headers.get("Content-Length");
  if (lenHeader !== null) {
    const parsedLen = Number(lenHeader);
    if (!Number.isFinite(parsedLen) || parsedLen < 0) return { error: "bad_length", status: 400 };
    if (parsedLen > maxBytes) return { error: "body_too_large", status: 413 };
  }
  const buf = new Uint8Array(await request.arrayBuffer());
  if (buf.byteLength === 0) return { error: "empty_body", status: 400 };
  if (buf.byteLength > maxBytes) return { error: "body_too_large", status: 413 };
  return { buf };
}

async function readBoundedJson(request, maxBytes = MAX_BODY_BYTES) {
  const read = await readBoundedBytes(request, maxBytes);
  if (read.error) return read;
  const { buf } = read;
  let raw;
  try {
    raw = new TextDecoder("utf-8", { fatal: true }).decode(buf);
  } catch {
    return { error: "invalid_utf8", status: 400 };
  }
  let value;
  try {
    value = JSON.parse(raw);
  } catch {
    return { error: "invalid_json", status: 400 };
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) {
    return { error: "invalid_json", status: 400 };
  }
  return { raw, value };
}

export function createRelayRuntime(pageHtml, options = {}) {
  const nowFn = options.now ?? (() => Date.now());
  const resultWaitMs = options.resultWaitMs ?? DEFAULT_RESULT_WAIT_MS;
  const registryFetch = options.registryFetch ?? ((input, init) => fetch(input, init));

  async function proxyGuardianRegistry(path, method, request, env) {
    const init = { method, headers: { Accept: "application/json" } };
    if (method === "POST") {
      const read = await readBoundedBytes(request, GUARDIAN_MAX_BODY_BYTES);
      if (read.error) return jsonResponse(read.status, { error: read.error });
      init.headers["Content-Type"] = "application/json";
      init.body = read.buf;
      const relayKey = typeof env?.REGISTRY_RELAY_KEY === "string" ? env.REGISTRY_RELAY_KEY : "";
      const client = request.headers.get("CF-Connecting-IP") || "";
      if (relayKey.length >= MIN_RELAY_KEY_LEN && client) {
        init.headers["X-Relay-Auth"] = relayKey;
        init.headers["X-Relay-Client"] = client;
      }
    }
    try {
      const upstream = await registryFetch(`${GUARDIAN_REGISTRY_ORIGIN}${path}`, init);
      const body = await upstream.text();
      return rawJsonResponse(upstream.status, body.slice(0, 1024));
    } catch {
      return jsonResponse(502, { error: "registry_unreachable" });
    }
  }

  class PhoneCheckRoom {
    constructor(ctx, env) {
      this.ctx = ctx;
      this.env = env;
      // Volatile RAM only: zero durable disk or KV persistence.
      this.session = null;
    }

    _clearSession() {
      const s = this.session;
      this.session = null;
      if (!s) return;
      if (s.reportWaiter) {
        clearTimeout(s.reportWaiter.timer);
        s.reportWaiter.resolve(null);
        s.reportWaiter = null;
      }
      if (s.resultWaiter) {
        clearTimeout(s.resultWaiter.timer);
        s.resultWaiter.resolve(null);
        s.resultWaiter = null;
      }
    }

    _activeSession() {
      if (!this.session) return null;
      if (nowFn() >= this.session.expiresAt) {
        this._clearSession();
        return null;
      }
      return this.session;
    }

    _hasValidSecret(request, session) {
      const provided = request.headers.get("X-Session-Secret") || "";
      return TOKEN_RE.test(provided) && constantTimeEqual(provided, session.secret);
    }

    async fetch(request) {
      const url = new URL(request.url);
      const path = url.pathname;
      const method = request.method;

      if (path === "/room/init" && method === "POST") {
        const existing = this._activeSession();
        if (existing) return jsonResponse(409, { error: "session_exists" });
        const parsed = await readBoundedJson(request, 512);
        if (parsed.error) return jsonResponse(parsed.status, { error: parsed.error });
        const { secret, ttl } = parsed.value;
        if (typeof secret !== "string" || !TOKEN_RE.test(secret)) {
          return jsonResponse(400, { error: "invalid_secret" });
        }
        const ttlSecs = Math.min(
          MAX_TTL_SECS,
          Math.max(MIN_TTL_SECS, Number.isFinite(ttl) ? Math.trunc(ttl) : MAX_TTL_SECS)
        );
        this.session = {
          secret,
          expiresAt: nowFn() + ttlSecs * 1000,
          phase: "waiting",
          report: null,
          reportWaiter: null,
          resultWaiter: null,
        };
        return jsonResponse(201, { ok: true, expires_in: ttlSecs });
      }

      if (path === "/room/page" && method === "GET") {
        const s = this._activeSession();
        if (!s || s.phase !== "waiting") return textResponse(404, "Not Found");
        return new Response(pageHtml, {
          status: 200,
          headers: {
            ...BASE_HEADERS,
            "Content-Type": "text/html; charset=utf-8",
            "Content-Security-Policy": PAGE_CSP,
          },
        });
      }

      if (path === "/room/submit" && method === "POST") {
        const s = this._activeSession();
        if (!s || s.phase !== "waiting") return textResponse(404, "Not Found");
        const parsed = await readBoundedJson(request, MAX_BODY_BYTES);
        if (parsed.error) return jsonResponse(parsed.status, { error: parsed.error });

        // Re-check after async body read so concurrent POSTs remain strictly single-use.
        if (this.session !== s || s.phase !== "waiting" || nowFn() >= s.expiresAt) {
          return textResponse(404, "Not Found");
        }
        s.phase = "checking";
        s.report = parsed.value;
        if (s.reportWaiter) {
          clearTimeout(s.reportWaiter.timer);
          const wake = s.reportWaiter.resolve;
          s.reportWaiter = null;
          wake(s.report);
        }

        const waitBudget = Math.max(100, Math.min(resultWaitMs, s.expiresAt - nowFn() + 15_000));
        const scoredRaw = await new Promise((resolve) => {
          const timer = setTimeout(() => {
            if (s.resultWaiter && s.resultWaiter.resolve === resolve) {
              s.resultWaiter = null;
            }
            resolve(null);
          }, waitBudget);
          s.resultWaiter = { resolve, timer };
        });

        // Always purge volatile state once the phone request finishes.
        if (this.session === s) this._clearSession();
        if (typeof scoredRaw === "string") {
          return rawJsonResponse(200, scoredRaw);
        }
        return jsonResponse(504, { error: "desktop_timeout" });
      }

      if (path === "/room/poll" && method === "GET") {
        const s = this._activeSession();
        if (!s || !this._hasValidSecret(request, s)) return jsonResponse(404, { error: "not_found" });
        if (s.phase === "checking" && s.report) {
          return jsonResponse(200, { phase: "checking", report: s.report });
        }

        const waitParam = Number(url.searchParams.get("wait") || "0");
        const waitSecs = Number.isFinite(waitParam)
          ? Math.min(MAX_POLL_WAIT_SECS, Math.max(0, Math.trunc(waitParam)))
          : 0;
        if (waitSecs > 0 && s.phase === "waiting") {
          const remainingMs = s.expiresAt - nowFn();
          const waitMs = Math.min(waitSecs * 1000, Math.max(0, remainingMs));
          if (waitMs > 0) {
            if (s.reportWaiter) {
              clearTimeout(s.reportWaiter.timer);
              s.reportWaiter.resolve(null);
              s.reportWaiter = null;
            }
            await new Promise((resolve) => {
              const timer = setTimeout(() => {
                if (s.reportWaiter && s.reportWaiter.resolve === resolve) {
                  s.reportWaiter = null;
                }
                resolve(null);
              }, waitMs);
              s.reportWaiter = { resolve, timer };
            });
          }
        }

        const cur = this._activeSession();
        if (!cur || cur !== s) return jsonResponse(404, { error: "expired" });
        if (cur.phase === "checking" && cur.report) {
          return jsonResponse(200, { phase: "checking", report: cur.report });
        }
        return jsonResponse(200, {
          phase: "waiting",
          remaining_secs: Math.max(0, Math.ceil((cur.expiresAt - nowFn()) / 1000)),
        });
      }

      if (path === "/room/result" && method === "POST") {
        const s = this._activeSession();
        if (!s || !this._hasValidSecret(request, s)) return jsonResponse(404, { error: "not_found" });
        if (s.phase !== "checking") return jsonResponse(409, { error: "not_waiting_for_result" });
        const parsed = await readBoundedJson(request, MAX_BODY_BYTES);
        if (parsed.error) return jsonResponse(parsed.status, { error: parsed.error });
        if (this.session !== s || s.phase !== "checking") return jsonResponse(404, { error: "not_found" });

        if (s.resultWaiter) {
          clearTimeout(s.resultWaiter.timer);
          const wake = s.resultWaiter.resolve;
          s.resultWaiter = null;
          this.session = null;
          wake(parsed.raw);
        } else {
          this._clearSession();
        }
        return jsonResponse(200, { ok: true });
      }

      if (path === "/room/delete" && method === "DELETE") {
        const s = this._activeSession();
        if (!s || !this._hasValidSecret(request, s)) return jsonResponse(404, { error: "not_found" });
        this._clearSession();
        return jsonResponse(200, { ok: true });
      }

      return textResponse(404, "Not Found");
    }
  }

  function roomStub(env, token) {
    const id = env.PHONE_CHECK_ROOMS.idFromName(token);
    return env.PHONE_CHECK_ROOMS.get(id);
  }

  const handler = {
    async fetch(request, env) {
      const url = new URL(request.url);
      const path = url.pathname;
      const method = request.method;

      if (path === "/health" && method === "GET") {
        return jsonResponse(200, { ok: true });
      }

      if (
        (path === "/api/guardian/claim" && method === "POST") ||
        (path === "/api/guardian/health" && method === "GET")
      ) {
        return proxyGuardianRegistry(path, method, request, env);
      }

      if (path === "/api/phone-check/sessions" && method === "POST") {
        const parsed = await readBoundedJson(request, 512);
        if (parsed.error) return jsonResponse(parsed.status, { error: parsed.error });
        const { token, secret, ttl } = parsed.value;
        if (typeof token !== "string" || !TOKEN_RE.test(token)) {
          return jsonResponse(400, { error: "invalid_token" });
        }
        if (typeof secret !== "string" || !TOKEN_RE.test(secret)) {
          return jsonResponse(400, { error: "invalid_secret" });
        }
        const stub = roomStub(env, token);
        return stub.fetch(
          new Request("https://room.internal/room/init", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ secret, ttl }),
          })
        );
      }

      const phoneMatch = path.match(/^\/c\/([0-9a-f]{32})$/);
      if (phoneMatch) {
        const stub = roomStub(env, phoneMatch[1]);
        if (method === "GET") {
          return stub.fetch(new Request("https://room.internal/room/page", { method: "GET" }));
        }
        if (method === "POST") {
          const read = await readBoundedBytes(request, MAX_BODY_BYTES);
          if (read.error) return jsonResponse(read.status, { error: read.error });
          return stub.fetch(
            new Request("https://room.internal/room/submit", {
              method: "POST",
              headers: {
                "Content-Type": request.headers.get("Content-Type") || "application/json",
                "Content-Length": String(read.buf.byteLength),
              },
              body: read.buf,
            })
          );
        }
        return textResponse(404, "Not Found");
      }

      const sessionMatch = path.match(/^\/api\/phone-check\/sessions\/([0-9a-f]{32})(\/result)?$/);
      if (sessionMatch) {
        const [, token, suffix] = sessionMatch;
        const stub = roomStub(env, token);
        const secret = request.headers.get("X-Session-Secret") || "";
        if (!suffix && method === "GET") {
          const wait = url.searchParams.get("wait") || "0";
          return stub.fetch(
            new Request(`https://room.internal/room/poll?wait=${encodeURIComponent(wait)}`, {
              method: "GET",
              headers: { "X-Session-Secret": secret },
            })
          );
        }
        if (suffix === "/result" && method === "POST") {
          const read = await readBoundedBytes(request, MAX_BODY_BYTES);
          if (read.error) return jsonResponse(read.status, { error: read.error });
          return stub.fetch(
            new Request("https://room.internal/room/result", {
              method: "POST",
              headers: {
                "X-Session-Secret": secret,
                "Content-Type": request.headers.get("Content-Type") || "application/json",
                "Content-Length": String(read.buf.byteLength),
              },
              body: read.buf,
            })
          );
        }
        if (!suffix && method === "DELETE") {
          return stub.fetch(
            new Request("https://room.internal/room/delete", {
              method: "DELETE",
              headers: { "X-Session-Secret": secret },
            })
          );
        }
        return jsonResponse(404, { error: "not_found" });
      }

      return textResponse(404, "Not Found");
    },
  };

  return { handler, PhoneCheckRoom };
}
