import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";
import {
  createRelayRuntime,
  constantTimeEqual,
  MAX_BODY_BYTES,
  MAX_TTL_SECS,
  PAGE_CSP,
} from "./src/relay.mjs";

const PAGE_HTML = fs.readFileSync(
  new URL("../../core/assets/phone-check.html", import.meta.url),
  "utf8"
);

function makeHarness(opts = {}) {
  let now = opts.startNow ?? 1_700_000_000_000;
  const runtime = createRelayRuntime(PAGE_HTML, {
    now: () => now,
    resultWaitMs: opts.resultWaitMs ?? 2000,
    registryFetch: opts.registryFetch,
  });
  const rooms = new Map();
  const env = {
    ...(opts.env ?? {}),
    PHONE_CHECK_ROOMS: {
      idFromName(name) {
        return name;
      },
      get(id) {
        if (!rooms.has(id)) {
          rooms.set(id, new runtime.PhoneCheckRoom({}, env));
        }
        return rooms.get(id);
      },
    },
  };
  return {
    env,
    rooms,
    advance(ms) {
      now += ms;
    },
    fetch(path, init = {}) {
      const req = new Request(`https://check.claudeshield.cn${path}`, init);
      return runtime.handler.fetch(req, env);
    },
  };
}

const TOKEN_A = "0123456789abcdef0123456789abcdef";
const SECRET_A = "fedcba9876543210fedcba9876543210";
const WRONG_SECRET = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

test("health and unknown routes", async () => {
  const h = makeHarness();
  const ok = await h.fetch("/health");
  assert.equal(ok.status, 200);
  assert.deepEqual(await ok.json(), { ok: true });
  assert.equal((await h.fetch("/")).status, 404);
  assert.equal((await h.fetch("/c/not-a-valid-token")).status, 404);
  assert.equal((await h.fetch(`/c/${TOKEN_A}`)).status, 404);
});

test("full roundtrip: create -> phone GET -> phone POST -> Mac poll -> Mac result -> RAM purged", async () => {
  const h = makeHarness();
  const created = await h.fetch("/api/phone-check/sessions", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token: TOKEN_A, secret: SECRET_A, ttl: 9999 }),
  });
  assert.equal(created.status, 201);
  const createdJson = await created.json();
  // Server clamps TTL to <= 300s even if caller asks for more.
  assert.equal(createdJson.expires_in, MAX_TTL_SECS);

  // Duplicate session init is rejected (409) so active sessions cannot be hijacked.
  const dup = await h.fetch("/api/phone-check/sessions", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token: TOKEN_A, secret: WRONG_SECRET, ttl: 60 }),
  });
  assert.equal(dup.status, 409);

  // Phone opens page and receives strict CSP + inline HTML.
  const page = await h.fetch(`/c/${TOKEN_A}`);
  assert.equal(page.status, 200);
  assert.equal(page.headers.get("Content-Security-Policy"), PAGE_CSP);
  assert.ok(PAGE_CSP.includes("https://*.edns.ip-api.com"));
  assert.equal(page.headers.get("Cache-Control"), "no-store");
  const pageText = await page.text();
  assert.ok(pageText.includes("手机网络体检"));
  assert.ok(pageText.includes(".edns.ip-api.com/json"));

  // Start Mac long-poll before phone posts.
  const pollPromise = h.fetch(`/api/phone-check/sessions/${TOKEN_A}?wait=5`, {
    headers: { "X-Session-Secret": SECRET_A },
  });

  // Phone submits measurements; POST waits for desktop verdict.
  const report = {
    ip: "198.51.100.2",
    webrtc_status: "complete",
    webrtc_ips: [],
    dns_ip: "162.158.185.74",
    dns_geo: "United States - Cloudflare, Inc.",
    dns_ecs_geo: null,
    dns_status: "ok",
    languages: ["en-US"],
  };
  const phonePostPromise = h.fetch(`/c/${TOKEN_A}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(report),
  });

  // Mac long-poll wakes immediately with the phone report.
  const pollRes = await pollPromise;
  assert.equal(pollRes.status, 200);
  const pollBody = await pollRes.json();
  assert.equal(pollBody.phase, "checking");
  assert.deepEqual(pollBody.report, report);

  // Second phone POST is rejected (single-use token).
  const replay = await h.fetch(`/c/${TOKEN_A}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(report),
  });
  assert.equal(replay.status, 404);

  // Wrong secret cannot submit result.
  const forged = await h.fetch(`/api/phone-check/sessions/${TOKEN_A}/result`, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Session-Secret": WRONG_SECRET },
    body: JSON.stringify({ score: 100 }),
  });
  assert.equal(forged.status, 404);

  // Mac posts scored verdict; phone receives it immediately and RAM is purged.
  const verdict = { score: 92, level: { grade: "A", label: "低风险", tone: "good", headline: "ok" } };
  const submitVerdict = await h.fetch(`/api/phone-check/sessions/${TOKEN_A}/result`, {
    method: "POST",
    headers: { "Content-Type": "application/json", "X-Session-Secret": SECRET_A },
    body: JSON.stringify(verdict),
  });
  assert.equal(submitVerdict.status, 200);

  const phoneRes = await phonePostPromise;
  assert.equal(phoneRes.status, 200);
  assert.deepEqual(await phoneRes.json(), verdict);

  // Session is purged from RAM immediately after completion.
  assert.equal((await h.fetch(`/c/${TOKEN_A}`)).status, 404);
  assert.equal(
    (await h.fetch(`/api/phone-check/sessions/${TOKEN_A}`, { headers: { "X-Session-Secret": SECRET_A } })).status,
    404
  );
});

test("TTL expiration, DELETE purge, and oversized body rejection", async () => {
  const h = makeHarness();
  await h.fetch("/api/phone-check/sessions", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ token: TOKEN_A, secret: SECRET_A, ttl: 60 }),
  });

  // Oversized phone payload returns 413 without consuming the session.
  const huge = await h.fetch(`/c/${TOKEN_A}`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ pad: "x".repeat(MAX_BODY_BYTES + 128) }),
  });
  assert.equal(huge.status, 413);

  // Wrong secret cannot delete.
  assert.equal(
    (await h.fetch(`/api/phone-check/sessions/${TOKEN_A}`, {
      method: "DELETE",
      headers: { "X-Session-Secret": WRONG_SECRET },
    })).status,
    404
  );

  // Advancing past TTL expires the session.
  h.advance(61_000);
  assert.equal((await h.fetch(`/c/${TOKEN_A}`)).status, 404);

  // Fresh session can be deleted cleanly by desktop.
  assert.equal(
    (await h.fetch("/api/phone-check/sessions", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ token: TOKEN_A, secret: SECRET_A, ttl: 120 }),
    })).status,
    201
  );
  assert.equal(
    (await h.fetch(`/api/phone-check/sessions/${TOKEN_A}`, {
      method: "DELETE",
      headers: { "X-Session-Secret": SECRET_A },
    })).status,
    200
  );
  assert.equal((await h.fetch(`/c/${TOKEN_A}`)).status, 404);
  assert.ok(constantTimeEqual(SECRET_A, SECRET_A));
  assert.ok(!constantTimeEqual(SECRET_A, WRONG_SECRET));
});

test("phone-check.html dnsProbe uses HTTPS 32-hex nonce, hedges on failure, and never fakes pass", async () => {
  const script = PAGE_HTML.match(/<script>([\s\S]*?)<\/script>/)[1].replace(/\nrun\(\);\s*$/, "\n");
  const load = (fetchImpl) => {
    const ctx = {
      window: { crypto: globalThis.crypto },
      crypto: globalThis.crypto,
      AbortController,
      setTimeout,
      clearTimeout,
      fetch: fetchImpl,
    };
    vm.createContext(ctx);
    vm.runInContext(script, ctx);
    return ctx;
  };

  let calls = 0;
  const hedged = await load(async (url) => {
    calls++;
    assert.match(url, /^https:\/\/[0-9a-f]{32}\.edns\.ip-api\.com\/json$/);
    if (calls === 1) throw new Error("transient");
    return {
      ok: true,
      json: async () => ({
        dns: { ip: "162.158.185.74", geo: "United States - Cloudflare, Inc." },
        edns: { geo: "China - China Telecom" },
      }),
    };
  }).dnsProbe();
  assert.equal(calls, 2);
  assert.deepEqual({ ...hedged }, {
    status: "ok",
    ip: "162.158.185.74",
    geo: "United States - Cloudflare, Inc.",
    ecs_geo: "China - China Telecom",
  });

  const failed = await load(async () => ({ ok: false })).dnsProbe();
  assert.equal(failed.status, "error");
  assert.equal(failed.geo, null);
});

test("guardian registry pass-through forwards only claim/health, caps body, never fakes success", async () => {
  const seen = [];
  const h = makeHarness({
    registryFetch: async (url, init) => {
      seen.push({
        url,
        method: init.method,
        body: init.body ? new TextDecoder().decode(init.body) : null,
        headers: init.headers["X-Relay-Auth"] ? init.headers : undefined,
      });
      return new Response(JSON.stringify({ serial: 123, total: 200, created: true }), { status: 200 });
    },
  });
  const ok = await h.fetch("/api/guardian/claim", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ h: "a".repeat(64), n: 7 }),
  });
  assert.equal(ok.status, 200);
  assert.equal((await ok.json()).serial, 123);
  assert.equal(seen[0].url, "https://claudeshield.cn/api/guardian/claim");
  assert.equal(JSON.parse(seen[0].body).n, 7);
  assert.equal((await h.fetch("/api/guardian/health")).status, 200);
  assert.equal((await h.fetch("/api/guardian/claim")).status, 404);
  assert.equal((await h.fetch("/api/guardian/count")).status, 404);
  const big = await h.fetch("/api/guardian/claim", { method: "POST", body: "x".repeat(600) });
  assert.equal(big.status, 413);
  assert.equal(seen.length, 2);

  assert.equal(seen[0].headers, undefined, "no relay key ⇒ no client attribution headers");

  const down = makeHarness({ registryFetch: async () => { throw new Error("tls reset"); } });
  const failed = await down.fetch("/api/guardian/claim", { method: "POST", body: "{}" });
  assert.equal(failed.status, 502);
  assert.equal((await failed.json()).error, "registry_unreachable");
});

test("guardian claims carry the signed real client only when the relay key is configured", async () => {
  const KEY = "k".repeat(40);
  const claim = async (env, clientIp) => {
    const seen = [];
    const h = makeHarness({
      env,
      registryFetch: async (_url, init) => {
        seen.push(init.headers);
        return new Response("{}", { status: 200 });
      },
    });
    const headers = { "Content-Type": "application/json" };
    if (clientIp) headers["CF-Connecting-IP"] = clientIp;
    await h.fetch("/api/guardian/claim", { method: "POST", headers, body: "{}" });
    await h.fetch("/api/guardian/health", { headers });
    return seen;
  };

  const [post, get] = await claim({ REGISTRY_RELAY_KEY: KEY }, "203.0.113.9");
  assert.equal(post["X-Relay-Auth"], KEY);
  assert.equal(post["X-Relay-Client"], "203.0.113.9");
  assert.equal(get["X-Relay-Auth"], undefined, "health never carries the key");

  for (const [env, ip] of [[{}, "203.0.113.9"], [{ REGISTRY_RELAY_KEY: "short" }, "203.0.113.9"], [{ REGISTRY_RELAY_KEY: KEY }, ""]]) {
    const [p] = await claim(env, ip);
    assert.equal(p["X-Relay-Auth"], undefined);
    assert.equal(p["X-Relay-Client"], undefined);
  }
});
