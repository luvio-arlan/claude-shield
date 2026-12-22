import { describe, expect, it } from "vitest";
import { BLOCKED_CLAUDE_REGIONS, EXTRA_UNSUPPORTED_REGIONS, FRAUD_SOURCE_WEIGHTS, RISK_GRADE_THRESHOLDS, SAFE_PURITY_THRESHOLD, type PurityReport } from "@/types/core";
import { computeTelemetryFlags, getDnsAuditStatus, isDnsVerified, isRegionBlocked, isTimezoneVerified, isValidIpAddress, resolveShieldStatusPresentation, resolveToastTone, riskLevelForScore } from "@/types/helpers";
import { defaultTelemetry } from "@/bridge/mockFixtures";
import { INITIAL_TELEMETRY } from "@/state/nodeHelpers";
import { GUARDIAN_RANK_EDITIONS, realmForLevel } from "@/state/guardianCatalog";
import { buildGuardianBoardSnapshot, filterDayGroups, formatEventTitle, resolveGuardianTier } from "@/state/eventsAnalytics";
import { computeGallerySealGlyph, stabilizeTelemetry } from "@/state/shieldSync";
import { parseSurfaceRoute } from "@/state/routing";

function makePurity(overrides: Partial<PurityReport> = {}): PurityReport {
  return {
    checked_at: "12:00:00",
    exit_ip: "45.77.128.42",
    expected_ip: "45.77.128.42",
    claude_edge_ip: "45.77.128.42",
    tun_ip: "45.77.128.42",
    dual_channel_match: true,
    claude_edge_match: true,
    country_code: "US",
    country: "United States",
    region: "California",
    city: "Los Angeles",
    isp: "AT&T",
    asn: "AS7018",
    ip_type: "原生静态 ISP",
    is_residential: true,
    is_hosting: false,
    is_proxy_or_vpn: false,
    is_tor: false,
    is_broadcast: false,
    is_anycast: false,
    is_blacklisted: false,
    region_supported: true,
    ip_timezone: "America/Los_Angeles",
    target_timezone: "America/Los_Angeles",
    timezone_aligned: true,
    claude_colo: "LAX",
    claude_tls: "TLSv1.3",
    claude_warp: "off",
    scamalytics_score: 4,
    ippure_fraud_score: 8,
    proxycheck_risk: 0,
    ipquery_risk: 2,
    combined_fraud_score: 3,
    dns_proxy: { ip: "1.1.1.1", geo: "US", leaked: false },
    dns_tun: { ip: "1.1.1.2", geo: "US", leaked: false },
    dns_leak: false,
    dns_ecs_leak: false,
    ipv6_leak: false,
    ipv6_exposed_ip: null,
    purity_score: 96,
    grade: "S",
    verdict: "原生住宅级高纯净出口",
    risk_headline: null,
    factors: [],
    ...overrides,
  };
}

describe("DTO Parity & Honesty Contracts", () => {
  it("matches Rust BLOCKED_CLAUDE_REGIONS and EXTRA_UNSUPPORTED_REGIONS exactly", () => {
    expect(BLOCKED_CLAUDE_REGIONS).toEqual([
      "CN", "HK", "MO", "RU", "BY", "KP", "IR", "SY", "CU", "VE", "AF", "MM", "YE",
    ]);
    expect(EXTRA_UNSUPPORTED_REGIONS).toEqual(["T1", "XX", "A1", "A2", "O1"]);
    for (const code of BLOCKED_CLAUDE_REGIONS) {
      expect(isRegionBlocked(code)).toBe(true);
    }
    for (const code of EXTRA_UNSUPPORTED_REGIONS) {
      expect(isRegionBlocked(code)).toBe(true);
    }
    expect(isRegionBlocked("US")).toBe(false);
    expect(isRegionBlocked("JP")).toBe(false);
    expect(isRegionBlocked(null)).toBe(false);
  });

  it("matches core/src/risk_level.rs thresholds (S=90, A=78, B=60, C=40) and never promises no-ban", () => {
    expect(RISK_GRADE_THRESHOLDS).toEqual({ S: 90, A: 78, B: 60, C: 40 });
    expect(SAFE_PURITY_THRESHOLD).toBe(78);

    const sampleScores = [100, 90, 89, 78, 77, 60, 59, 40, 39, 0];
    const grades = sampleScores.map((s) => riskLevelForScore(s).grade);
    expect(grades).toEqual(["S", "S", "A", "A", "B", "B", "C", "C", "F", "F"]);

    expect(riskLevelForScore(78).tone).toBe("good");
    expect(riskLevelForScore(77).tone).toBe("warn");
    expect(riskLevelForScore(59).tone).toBe("danger");
    expect(riskLevelForScore(null).grade).toBe("?");

    for (const s of sampleScores) {
      const level = riskLevelForScore(s);
      for (const banned of ["永不封号", "100% 防封", "保证不封", "不会封号", "绝不封号", "100% 安全", "99% 安全"]) {
        expect(level.headline).not.toContain(banned);
        expect(level.short).not.toContain(banned);
      }
    }
  });

  it("requires BOTH dns_proxy.geo and dns_tun.geo for isDnsVerified", () => {
    const both = makePurity();
    expect(isDnsVerified(both)).toBe(true);
    expect(getDnsAuditStatus(both)).toBe("clean");

    const proxyOnly = makePurity({ dns_tun: { ip: null, geo: null, leaked: false } });
    expect(isDnsVerified(proxyOnly)).toBe(false);
    expect(getDnsAuditStatus(proxyOnly)).toBe("unverified");

    const tunOnly = makePurity({ dns_proxy: { ip: null, geo: null, leaked: false } });
    expect(isDnsVerified(tunOnly)).toBe(false);
    expect(getDnsAuditStatus(tunOnly)).toBe("unverified");

    const ecsLeaked = makePurity({ dns_ecs_leak: true });
    expect(getDnsAuditStatus(ecsLeaked)).toBe("leaked");
  });

  it("never defaults unknown timezone to green", () => {
    expect(isTimezoneVerified(null)).toBe(false);
    expect(isTimezoneVerified(makePurity({ ip_timezone: null, timezone_aligned: true }))).toBe(false);
    expect(isTimezoneVerified(makePurity({ ip_timezone: "Asia/Tokyo", timezone_aligned: false }))).toBe(false);
    expect(isTimezoneVerified(makePurity({ ip_timezone: "America/Los_Angeles", timezone_aligned: true }))).toBe(true);
  });

  it("uses exact fraud source weights from core/src/purity_intel.rs::fuse_fraud_scores", () => {
    expect(FRAUD_SOURCE_WEIGHTS.map((w) => [w.id, w.weightPct, w.weightLabel])).toEqual([
      ["scamalytics", 34, "权重 34%"],
      ["proxycheck", 30, "权重 30%"],
      ["ipquery", 21, "权重 21%"],
      ["ippure", 15, "权重 15%"],
    ]);
    const total = FRAUD_SOURCE_WEIGHTS.reduce((acc, w) => acc + w.weightPct, 0);
    expect(total).toBe(100);
  });

  it("preserves the 九景 Guardian Rank Catalog and power progression", () => {
    expect(GUARDIAN_RANK_EDITIONS).toHaveLength(9);
    expect(GUARDIAN_RANK_EDITIONS.map((e) => e.sealGlyph)).toEqual([
      "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖",
    ]);
    expect(realmForLevel(1).name).toBe("卷一 · 人间");
    expect(realmForLevel(5).name).toBe("卷二 · 山水");
    expect(realmForLevel(9).name).toBe("卷三 · 云霄");

    expect(resolveGuardianTier(0).level).toBe(1);
    expect(resolveGuardianTier(40).level).toBe(2);
    expect(resolveGuardianTier(1800).level).toBe(9);
    expect(resolveGuardianTier(1800).remaining).toBeNull();

    const snap = buildGuardianBoardSnapshot(
      [
        { ts: 1_700_000_000, kind: "gate_trip", profile_id: "primary", detail: "drift", count: 1 },
        { ts: 1_700_000_010, kind: "leak_blocked", profile_id: "primary", detail: "", count: 20 },
        { ts: 1_700_000_020, kind: "gate_restore", profile_id: "primary", detail: "", count: 1 },
      ],
      null,
    );
    expect(snap.monthMetrics.gateTrips).toBe(1);
    expect(snap.monthMetrics.leaksBlocked).toBe(20);
    expect(snap.tier.power).toBeGreaterThanOrEqual(47);
    expect(snap.guardedDays).toBeGreaterThanOrEqual(1);

    // Zero-fake: empty events with no guard_since_ts reports 0 guarded days.
    const emptySnap = buildGuardianBoardSnapshot([], null);
    expect(emptySnap.guardSinceTs).toBeNull();
    expect(emptySnap.guardedDays).toBe(0);
  });

  it("reports unprotected processes without mislabeling a healthy exit as exit drift", () => {
    const base = defaultTelemetry();
    const unprotectedSnap = {
      ...base,
      defenses: {
        ...base.defenses,
        original_hidden: false,
        original_app_exposed: false,
        active_cli_pids: ["4242"],
        unprotected_cli_pids: ["4242"],
        unprotected_cli_details: ["进程 4242：缺少代理环境变量"],
      },
    };
    const flags = computeTelemetryFlags(unprotectedSnap);
    expect(flags.proxyOK).toBe(true);
    expect(flags.tunOK).toBe(true);
    expect(flags.isConfirmedIPDrift).toBe(false);
    // MSIX / no exposed shortcut still earns shortcut-safety score once configured (only CLI loses 1 point).
    expect(flags.defenseScore).toBe(7);
    expect(computeTelemetryFlags(INITIAL_TELEMETRY).defenseScore).toBe(0);

    const status = resolveShieldStatusPresentation(unprotectedSnap, flags);
    expect(status.tone).toBe("danger");
    expect(status.heroHeading).toBe("发现未保护进程");
    expect(status.heroChip).toBe("需处理");
    expect(status.headerChip).toBe("未保护进程");
    expect(status.popoverTitle).toBe("发现未保护进程");
    expect(status.trayTitle).toBe("进程异常");

    const driftedSnap = {
      ...base,
      proxy: { ...base.proxy, ip: "203.0.113.99" },
    };
    const drifted = resolveShieldStatusPresentation(driftedSnap);
    expect(drifted.heroHeading).toBe("检测到出口异常");
    expect(drifted.headerChip).toBe("出口异常");

    const gateCutSnap = { ...base, defenses: { ...base.defenses, gate_running: true, gate_mode: "tripped_drift" } };
    const gateCut = resolveShieldStatusPresentation(gateCutSnap);
    expect(gateCut.tone).toBe("danger");
    expect(gateCut.heroChip).toBe("已秒断");
    expect(gateCut.popoverBadge).toBe("已秒断");

    expect(resolveToastTone("未检测到 Claude 桌面版")).toBe("warn");
    expect(resolveToastTone("已启动受保护的桌面版")).toBe("good");
  });

  it("never shows a safe badge on paused, stopped or verifying gates", () => {
    const healthy = defaultTelemetry();
    for (const mode of ["stopped", "frozen_sleep", "tripped_drift", "paused"]) {
      const snap = { ...healthy, defenses: { ...healthy.defenses, gate_mode: mode, gate_running: mode !== "stopped" } };
      expect(computeTelemetryFlags(snap).isSafe).toBe(false);
      expect(resolveShieldStatusPresentation(snap).tone).not.toBe("good");
    }
    const unknown = { ...healthy, tun: { ...healthy.tun, loc: null }, claude_edge: { ...healthy.claude_edge, loc: "?" } };
    expect(computeTelemetryFlags(unknown).isSafe).toBe(false);
    expect(resolveShieldStatusPresentation(healthy, undefined, "settling").tone).not.toBe("good");
  });

  it("preserves the live gate during a late telemetry response and ignores clock-only redraws", () => {
    const healthy = defaultTelemetry();
    const current = { ...healthy, defenses: { ...healthy.defenses, gate_mode: "tripped_drift" } };
    const incoming = { ...healthy, checked_at: "15:18:32" };
    const result = stabilizeTelemetry(current, incoming, { running: true, mode: "tripped_drift" });
    expect(result.defenses.gate_mode).toBe("tripped_drift");
    expect(result).toBe(current);
  });

  it("validates IPv4/IPv6 addresses, stabilizes telemetry polling, aligns thresholds, and handles usage events", () => {
    expect(isValidIpAddress("45.77.128.42")).toBe(true);
    expect(isValidIpAddress("2001:db8::1")).toBe(true);
    expect(isValidIpAddress("::1")).toBe(true);
    expect(isValidIpAddress("::ffff:192.0.2.1")).toBe(true);
    expect(isValidIpAddress("")).toBe(false);
    expect(isValidIpAddress("foo:bar")).toBe(false);
    expect(isValidIpAddress(":::")).toBe(false);
    expect(isValidIpAddress("999.1.1.1")).toBe(false);
    expect(isValidIpAddress("1:2:3:4:5:6:7:8:9")).toBe(false);

    const t1 = { ...defaultTelemetry(), api_latency: { ...defaultTelemetry().api_latency, sample_age_secs: 12 } };
    const t2 = {
      ...defaultTelemetry(),
      api_latency: { ...defaultTelemetry().api_latency, sample_age_secs: 18 },
      defenses: { ...defaultTelemetry().defenses, usage: t1.defenses.usage ? { ...t1.defenses.usage } : null },
    };
    expect(stabilizeTelemetry(t1, t2)).toBe(t1);
    const t3 = { ...t2, proxy: { ...t2.proxy, latency_ms: 999 } };
    const stabilized = stabilizeTelemetry(t1, t3);
    expect(stabilized).not.toBe(t1);
    expect(stabilized.defenses.usage).toBe(t1.defenses.usage);

    const now = Math.floor(Date.now() / 1000);
    const u1 = { id: "u1", ts: now - 300, kind: "usage_alert" as const, count: 1, detail: "high_pace", profile_id: "default" };
    const u2 = { id: "u2", ts: now - 200, kind: "usage_blocked" as const, count: 1, detail: "strict_limit", profile_id: "default" };
    const evs = [
      u1,
      u2,
      { id: "p78", ts: now - 150, kind: "purity_change" as const, count: 1, detail: "70:78", profile_id: "default" },
      { id: "p77", ts: now - 100, kind: "purity_change" as const, count: 1, detail: "78:77", profile_id: "default" },
    ];
    expect(formatEventTitle(u1)).toBe("检测到自动化调用 Claude");
    expect(formatEventTitle(u2)).toBe("已按严格模式停止异常后台调用");

    const snap = buildGuardianBoardSnapshot(evs, null);
    const envKinds = filterDayGroups(snap, "env", "month", 0).flatMap((g) => g.rows.map((r) => r.event.kind));
    expect(envKinds).toContain("usage_alert");
    expect(envKinds).toContain("usage_blocked");
    expect(snap.deep.purityTrend.map((p) => `${p.score}:${p.grade}`)).toEqual(["78:A", "77:B"]);
    expect(computeGallerySealGlyph(evs)).toBe(snap.tier.edition.sealGlyph);

    const route = parseSurfaceRoute(
      `?view=launch-guard&context=${encodeURIComponent(JSON.stringify({ currentIP: "1.2.3.4", expectedIP: "1.2.3.4", gateOK: false }))}`,
      "",
    );
    expect(route.launchGuardContext?.threshold).toBe(SAFE_PURITY_THRESHOLD);
  });
});

it("attributes a delayed blocked sample to the matching trip across a rapid route switch", () => {
  const base = { ts: 100, kind: "gate_trip", profile_id: "primary", count: 1, detail: "route_changed" };
  const { allRows } = buildGuardianBoardSnapshot([
    base,
    { ...base, ts: 127, kind: "gate_restore", detail: "" },
    { ...base, ts: 128, detail: "direct_mode" },
    { ...base, ts: 130, kind: "leak_blocked", count: 6 },
    { ...base, ts: 132, kind: "leak_blocked", count: 1, detail: "direct_mode" },
  ], null);
  expect(allRows.find((row) => row.event.detail === "route_changed")?.blockedDuringPause).toBe(6);
  expect(allRows.find((row) => row.event.detail === "direct_mode")?.blockedDuringPause).toBe(1);
});
