import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { App } from "@/App";
import { parseSurfaceRoute } from "@/state/routing";
import { buildGuardianBoardSnapshot } from "@/state/eventsAnalytics";
import { PurifyHonestChecklist } from "@/components/modals/SpacePurifyVisuals";
import { GuardianRecoveryPurityCard } from "@/components/console/DashboardEventsWidgets";
import { LaunchGuardView } from "@/components/modals/LaunchGuardView";
import { AppUpdateView } from "@/components/modals/AppUpdateView";
import { ErrorBoundary } from "@/components/ui/ErrorBoundary";
import { GuardianFlipCard3D } from "@/components/guardian/GuardianIdCard";
import { getGuardianEdition } from "@/state/guardianCatalog";
import { isTrustedGitHubUrl } from "@/state/trustedUrl";
import { defaultPurity, defaultTelemetry } from "@/bridge/mockFixtures";
import { getShieldBridge } from "@/bridge/tauri";
import { SAFE_PURITY_THRESHOLD, type AppUpdateInfo, type LaunchGuardContext, type ProxyGateStatus } from "@/types/core";
import {
  computeTelemetryFlags,
  isPurityFreshForSnapshot,
  resolveAdoptableNewExitIp,
  resolveObservedDriftIp,
  resolveShieldStatusPresentation,
} from "@/types/helpers";

describe("Multi-Window Surface Routing & Core Views", () => {
  it("parses console, popover, tray-menu and launch-guard routes cleanly", () => {
    expect(parseSurfaceRoute("", "")).toEqual({ surface: "console", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=popover", "")).toEqual({ surface: "popover", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=tray-menu", "")).toEqual({ surface: "tray-menu", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=launch-guard", "")).toEqual({ surface: "launch-guard", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=console&section=gallery", "")).toEqual({
      surface: "console",
      section: "gallery",
      firstRun: false,
    });
    expect(parseSurfaceRoute("?view=console&section=purity&firstRun=1", "")).toEqual({
      surface: "console",
      section: "purity",
      firstRun: true,
    });
    const encoded = encodeURIComponent(
      JSON.stringify({
        currentIP: "203.0.113.9",
        lastLaunchIP: "45.77.128.42",
        expectedIP: "45.77.128.42",
        tunIP: "45.77.128.42",
        gateOK: false,
        gateError: "出口飘移",
        claudeLoc: "US",
        purity: null,
        ipChangedFromLast: true,
        purityBelowThreshold: false,
        threshold: SAFE_PURITY_THRESHOLD,
      }),
    );
    const lg = parseSurfaceRoute(`?view=launch-guard&context=${encoded}`, "");
    expect(lg.surface).toBe("launch-guard");
    expect(lg.launchGuardContext?.currentIP).toBe("203.0.113.9");
    expect(lg.launchGuardContext?.gateOK).toBe(false);
  });

  it("renders the Studio Console with all 7 navigation sections and switches tabs", async () => {
    const user = userEvent.setup();
    render(<App initialRoute={{ surface: "console", section: "radar", firstRun: false }} />);

    await waitFor(() => {
      expect(screen.getByText("防护正常运行")).toBeInTheDocument();
    });

    expect(screen.getByRole("button", { name: /防护概览/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /身份空间/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /隔离浏览器/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /网络体检/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /防护记录/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /九景藏馆/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /系统设置/ })).toBeInTheDocument();

    // Navigate to Purity tab and verify exact weights are displayed
    await user.click(screen.getByRole("button", { name: /网络体检/ }));
    await waitFor(() => {
      expect(screen.getByText("风控评分明细")).toBeInTheDocument();
    });
    expect(screen.getByText("权重 34%")).toBeInTheDocument();
    expect(screen.getByText("权重 30%")).toBeInTheDocument();
    expect(screen.getByText("权重 21%")).toBeInTheDocument();
    expect(screen.getByText("权重 15%")).toBeInTheDocument();

    // Navigate to Protection Analytics Dashboard (防护记录)
    await user.click(screen.getByRole("button", { name: /防护记录/ }));
    await waitFor(() => {
      expect(screen.getByText("防护趋势分析")).toBeInTheDocument();
      expect(screen.getByText("守护节律热力")).toBeInTheDocument();
      expect(screen.getByText("自动复原效能")).toBeInTheDocument();
      expect(screen.getByText("出口纯净度走势")).toBeInTheDocument();
      expect(screen.getByText("已守护")).toBeInTheDocument();
    });
    // KPI status badges speak human-readable stability labels instead of cryptic negative percentages
    const kpiBtn = screen.getByRole("button", { name: /累计防护/ });
    expect(kpiBtn.textContent).not.toMatch(/-\d+%/);
    await user.click(screen.getByRole("button", { name: "近 30 天" }));
    expect(screen.getByRole("button", { name: /累计防护/ }).textContent).not.toMatch(/-\d+%/);

    // Navigate to dedicated Nine-Scenes Gallery (九景藏馆)
    await user.click(screen.getByRole("button", { name: /九景藏馆/ }));
    const vault = await screen.findByRole("region", { name: "九景藏馆主展台" });
    expect(vault).toBeInTheDocument();
    expect(screen.getByText("三卷九景")).toBeInTheDocument();
    expect(screen.getAllByText("卷一 · 人间").length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText("卷二 · 山水").length).toBeGreaterThanOrEqual(1);
    expect(screen.getAllByText("卷三 · 云霄").length).toBeGreaterThanOrEqual(1);
    expect(screen.getByText("守护里程碑")).toBeInTheDocument();

    const sceneImgs = document.querySelectorAll('img[src*="scene-"]');
    expect(sceneImgs.length).toBeGreaterThanOrEqual(11);

    // Clean gallery vault & card faces: no dead hint strip, no acquisition date, no points on card surfaces
    expect(screen.queryByText("单击翻面")).not.toBeInTheDocument();
    expect(screen.queryByText("拖拽旋转")).not.toBeInTheDocument();
    expect(screen.queryByText(/方向键切景/)).not.toBeInTheDocument();
    const cardStage = vault.querySelector(".card-3d-stage");
    expect(cardStage).not.toBeNull();
    const cardText = cardStage?.textContent ?? "";
    expect(cardText).not.toContain("获得时间");
    expect(cardText).not.toContain("积分");
    expect(cardText).not.toContain("分解锁");

    await user.click(screen.getByText("翻转卡背"));
    expect(screen.getByText("查看正面")).toBeInTheDocument();
    await user.keyboard("{ArrowRight}");
    expect(screen.getByText("翻转卡背")).toBeInTheDocument();

    // Navigate to Settings tab and verify Windows WFP copy
    await user.click(screen.getByRole("button", { name: /系统设置/ }));
    await waitFor(() => {
      expect(screen.getByText("WFP 内核防泄露")).toBeInTheDocument();
      expect(screen.getByText("用法守则")).toBeInTheDocument();
    });
  });

  it("derives deep analytics accurately while excluding sleep pauses from incidents and recovery", () => {
    const now = new Date("2026-12-13T15:00:00Z");
    const nowTs = Math.floor(now.getTime() / 1000);
    const snap = buildGuardianBoardSnapshot(
      [
        { ts: nowTs - 7200, kind: "gate_trip", profile_id: "p1", detail: "wake", count: 1 },
        { ts: nowTs - 7150, kind: "leak_blocked", profile_id: "p1", detail: "", count: 40 },
        { ts: nowTs - 3600, kind: "gate_restore", profile_id: "p1", detail: "", count: 1 },
        { ts: nowTs - 1800, kind: "gate_trip", profile_id: "p1", detail: "drift", count: 1 },
        { ts: nowTs - 1788, kind: "gate_restore", profile_id: "p1", detail: "", count: 1 },
        { ts: nowTs - 900, kind: "gate_trip", profile_id: "p2", detail: "offline", count: 1 },
        { ts: nowTs - 870, kind: "gate_restore", profile_id: "p2", detail: "", count: 1 },
        { ts: nowTs - 600, kind: "purity_change", profile_id: "p1", detail: "72:94", count: 1 },
      ],
      null,
      now,
    );
    expect(snap.deep.monthCauses.map((c) => c.id).sort()).toEqual(["drift", "offline"]);
    expect(snap.deep.monthRecovery.sampleCount).toBe(2);
    expect(snap.deep.monthRecovery.fastest).toBe(12);
    expect(snap.deep.dailyHeat30d).toHaveLength(30);
    expect(snap.deep.hourlyRhythm24h).toHaveLength(24);
    expect(snap.deep.purityTrend.at(-1)?.score).toBe(94);
    expect(snap.deep.monthSpaces).toHaveLength(2);
  });

  it("folds deleted space IDs without ever exposing raw UUIDs or tiny 0% dots", () => {
    const profiles = [
      {
        id: "main",
        name: "主力身份",
        color: "jade",
        expected_ip: "1.2.3.4",
        proxy_port: 7897,
        target_tz: "America/Los_Angeles",
        store_uuid: "00000000-0000-4000-8000-000000000001",
        cli_config_dir: null,
        is_primary: true,
        mihomo_group: null,
        mihomo_node: null,
      },
      {
        id: "work",
        name: "研发空间",
        color: "indigo",
        expected_ip: "5.6.7.8",
        proxy_port: 7897,
        target_tz: "America/New_York",
        store_uuid: "00000000-0000-4000-8000-000000000002",
        cli_config_dir: null,
        is_primary: false,
        mihomo_group: null,
        mihomo_node: null,
      },
    ];
    const spaces = [
      { id: "main", count: 4000, share: 0.90 },
      { id: "work", count: 350, share: 0.08 },
      { id: "id-793a0a54", count: 45, share: 0.01 },
      { id: "id-deadbeef", count: 45, share: 0.01 },
    ];
    const { container } = render(
      <GuardianRecoveryPurityCard
        recovery={{ sampleCount: 0, fastest: null, median: null, average: null, p90: null, buckets: [] }}
        purityTrend={[
          { id: "1", ts: 100, label: "12/13", score: 100, grade: "S" },
          { id: "2", ts: 200, label: "12/13", score: 100, grade: "S" },
        ]}
        spaces={spaces}
        profiles={profiles}
        selectedSpaceId={null}
        onSelectSpace={vi.fn()}
      />,
    );
    const text = container.textContent ?? "";
    expect(text).toContain("主力身份");
    expect(text).toContain("研发空间");
    expect(text).toContain("已移除空间");
    expect(text).not.toContain("id-793a0a54");
    expect(text).not.toContain("id-deadbeef");
    expect(text).toContain("共 2 次巡检");
  });

  it("renders the 420px Tray Popover with Radar and Purity tabs", async () => {
    const user = userEvent.setup();
    render(<App initialRoute={{ surface: "popover", section: "radar", firstRun: false }} />);

    await waitFor(() => {
      expect(screen.getByText("防护正常运行")).toBeInTheDocument();
    });

    const spaceBtn = screen.getByTitle("点击切换身份空间");
    expect(spaceBtn).toHaveTextContent("身份空间");
    expect(spaceBtn).toHaveTextContent("切换");
    await user.click(spaceBtn);
    expect(screen.getByText("快速切换身份空间")).toBeInTheDocument();
    expect(spaceBtn).toHaveTextContent("收起");

    await user.click(screen.getByRole("button", { name: /网络体检/ }));
    await waitFor(() => {
      expect(screen.getByText(/重新全面体检/)).toBeInTheDocument();
    });
  });

  it("renders the Launch Guard modal with IP comparison and action buttons", () => {
    const onCancel = vi.fn();
    const onForce = vi.fn();
    const ctx: LaunchGuardContext = {
      currentIP: "203.0.113.9",
      lastLaunchIP: "45.77.128.42",
      expectedIP: "45.77.128.42",
      tunIP: "45.77.128.42",
      gateOK: false,
      gateError: "出口 IP 与白名单不一致",
      claudeLoc: "US",
      purity: null,
      ipChangedFromLast: true,
      purityBelowThreshold: false,
      threshold: SAFE_PURITY_THRESHOLD,
    };

    render(<LaunchGuardView context={ctx} onCancel={onCancel} onForceLaunch={onForce} />);

    expect(screen.getByText("高危风险 · 启动已拦截")).toBeInTheDocument();
    expect(screen.getByText("出口 IP 变化记录")).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /忽略风险强制启动/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /重新检测并启动/ })).toBeInTheDocument();
  });

  it("highlights only the drifted channel with full IPv4 addresses and honest purity signals", () => {
    const purity = {
      ...defaultPurity("192.220.27.106", "America/Los_Angeles"),
      purity_score: 100,
      grade: "S",
      verdict: "极低风险 · 环境几乎无懈可击",
      ip_type: "原生静态 ISP",
      country_code: "US",
      city: "Los Angeles",
      factors: [],
      dns_proxy: { ip: "192.220.27.106", geo: "US", leaked: false },
      dns_tun: { ip: null, geo: null, leaked: false },
      dns_leak: false,
      dns_ecs_leak: false,
      ipv6_leak: false,
      ip_timezone: null,
      timezone_aligned: true,
    };
    const ctx: LaunchGuardContext = {
      currentIP: "192.220.27.106",
      lastLaunchIP: "192.220.27.106",
      expectedIP: "192.220.27.106",
      tunIP: "156.59.149.33",
      gateOK: false,
      gateError: "默认路由 (TUN) 出口 IP 异常 (当前: 156.59.149.33，期望: 192.220.27.106)。",
      claudeLoc: "US",
      purity,
      ipChangedFromLast: false,
      purityBelowThreshold: false,
      threshold: SAFE_PURITY_THRESHOLD,
    };

    const { container } = render(
      <LaunchGuardView context={ctx} onCancel={vi.fn()} onForceLaunch={vi.fn()} />,
    );

    expect(screen.getByText("1 项异常")).toBeInTheDocument();
    expect(screen.getByText("US · Los Angeles")).toBeInTheDocument();

    const expectedRow = container.querySelector('[data-channel="expected"]');
    const proxyRow = container.querySelector('[data-channel="proxy"]');
    const tunRow = container.querySelector('[data-channel="tun"]');

    expect(expectedRow).toHaveAttribute("data-anomaly", "false");
    expect(expectedRow?.textContent).toContain("192.220.27.106");
    expect(expectedRow?.textContent).toContain("基准");

    expect(proxyRow).toHaveAttribute("data-anomaly", "false");
    expect(proxyRow?.textContent).toContain("192.220.27.106");
    expect(proxyRow?.textContent).toContain("一致");

    expect(tunRow).toHaveAttribute("data-anomaly", "true");
    expect(tunRow?.textContent).toContain("156.59.149.33");
    expect(tunRow?.textContent).toContain("偏离");

    // Zero-fake signals: unverified TUN DNS & missing ip_timezone must stay warn, never green
    const dnsSig = container.querySelector('[data-signal="dns"]');
    const ipv6Sig = container.querySelector('[data-signal="ipv6"]');
    const tzSig = container.querySelector('[data-signal="tz"]');
    expect(dnsSig).toHaveAttribute("data-tone", "warn");
    expect(dnsSig?.textContent).toContain("待复测");
    expect(ipv6Sig).toHaveAttribute("data-tone", "good");
    expect(ipv6Sig?.textContent).toContain("已封闭");
    expect(tzSig).toHaveAttribute("data-tone", "warn");
    expect(tzSig?.textContent).toContain("待确认");
  });

  it("enforces Space Purify honest boundary checklist with all 4 user-owned risk factors and zero banned promises", () => {
    const { container } = render(
      <PurifyHonestChecklist
        localVerifiedClean
        newExitIP="45.77.194.101"
        checkedNewIP={false}
        onToggleNewIP={vi.fn()}
        checkedPayment={false}
        onTogglePayment={vi.fn()}
        checkedPhoneEmail={false}
        onTogglePhoneEmail={vi.fn()}
      />,
    );

    const text = container.textContent ?? "";
    for (const required of ["出口 IP", "付款卡", "手机号", "邮箱"]) {
      expect(text).toContain(required);
    }
    for (const forbidden of [
      "永不封号",
      "100% 防封",
      "保证不封",
      "彻底绕过风控",
      "不会封号",
      "绝不封号",
      "99% 安全",
      "100% 安全",
    ]) {
      expect(text).not.toContain(forbidden);
    }
  });

  it("renders AppUpdateView across downloading (60%), installing, and failed states with interactions", async () => {
    const user = userEvent.setup();
    const sampleInfo: AppUpdateInfo = {
      version: "5.1.0",
      tag_name: "v5.1.0",
      notes_summary: "包含最新安全防护优化",
      highlights: [{ title: "用法检测更新", detail: "支持严格模式" }],
      html_url: "https://github.com/luvio-arlan/claude-shield/releases/tag/v5.1.0",
      download_url: null,
    };

    const onMinimize = vi.fn();
    const onOpenRelease = vi.fn();
    const { rerender } = render(
      <AppUpdateView
        phase={{ kind: "downloading", info: sampleInfo, progress: 0.6 }}
        currentVersion="v5.0.0"
        onMinimize={onMinimize}
        onOpenReleasePage={onOpenRelease}
      />,
    );

    expect(screen.getByText("正在更新 Claude Shield")).toBeInTheDocument();
    expect(screen.getByText("更新期间防护网关与规则持续运行，Claude 不会中断")).toBeInTheDocument();
    expect(screen.getByText("60%")).toBeInTheDocument();
    expect(screen.getByText("v5.0.0 → v5.1.0")).toBeInTheDocument();

    const downloadLink = screen.getByRole("button", { name: /下载最新版本/ });
    expect(downloadLink).toBeInTheDocument();
    await user.click(downloadLink);
    expect(onOpenRelease).toHaveBeenCalledWith(sampleInfo.html_url);

    await user.click(screen.getByRole("button", { name: /后台继续/ }));
    expect(onMinimize).toHaveBeenCalledTimes(1);

    rerender(<AppUpdateView phase={{ kind: "available", info: sampleInfo }} onMinimize={onMinimize} />);
    expect(screen.getByText("用法检测更新")).toBeInTheDocument();
    expect(screen.getByText("支持严格模式")).toBeInTheDocument();

    // Installing state
    rerender(
      <AppUpdateView
        phase={{ kind: "installing", info: sampleInfo, stage: "正在校验 SHA-256 签名…" }}
        currentVersion="v5.0.0"
        onMinimize={onMinimize}
        onOpenReleasePage={onOpenRelease}
      />,
    );

    expect(screen.getByText("正在安全安装 Claude Shield")).toBeInTheDocument();
    expect(screen.getByText("正在校验 SHA-256 签名…")).toBeInTheDocument();
    expect(screen.getByText("100%")).toBeInTheDocument();

    // Failed state with retry CTA
    const onRetry = vi.fn();
    rerender(
      <AppUpdateView
        phase={{ kind: "failed", message: "安装包 SHA-256 校验失败，更新已中止" }}
        info={sampleInfo}
        currentVersion="v5.0.0"
        onMinimize={onMinimize}
        onRetry={onRetry}
        onOpenReleasePage={onOpenRelease}
      />,
    );

    expect(screen.getByText("更新暂未完成")).toBeInTheDocument();
    expect(screen.getByText("安装包 SHA-256 校验失败，更新已中止")).toBeInTheDocument();
    const retryBtn = screen.getByRole("button", { name: /重试更新/ });
    expect(retryBtn).toBeInTheDocument();
    await user.click(retryBtn);
    expect(onRetry).toHaveBeenCalledTimes(1);
    expect(screen.getByRole("button", { name: /下载最新版本/ })).toBeInTheDocument();
  });

  it("keeps locked card front and back faces free of points and acquisition dates", () => {
    const { container } = render(
      <GuardianFlipCard3D
        edition={getGuardianEdition(9)}
        serialText="NO.0001"
        holderLabel="主力身份"
        unlocked={false}
        isFlipped={false}
        onToggleFlip={vi.fn()}
      />,
    );
    const text = container.textContent ?? "";
    expect(text).toContain("CLAUDE SHIELD");
    expect(text).toContain("未解锁");
    expect(text).not.toContain("分解锁");
    expect(text).not.toContain("积分");
    expect(text).not.toContain("获得时间");
  });

  it("validates trusted GitHub release URLs, malformed launch-guard routes, LaunchGuard updates and ErrorBoundary recovery", () => {
    expect(isTrustedGitHubUrl("https://github.com/luvio-arlan/claude-shield/releases/tag/v7.0.0")).toBe(true);
    expect(isTrustedGitHubUrl("javascript:alert(1)")).toBe(false);
    expect(isTrustedGitHubUrl("https://evil.example/luvio-arlan/claude-shield/releases")).toBe(false);
    expect(isTrustedGitHubUrl("https://github.com:8443/luvio-arlan/claude-shield/releases")).toBe(false);

    const malformed = encodeURIComponent(
      JSON.stringify({ currentIP: "1.2.3.4", expectedIP: "1.2.3.4", gateOK: false, purity: { bad: true } }),
    );
    const parsed = parseSurfaceRoute(`?view=launch-guard&context=${malformed}`, "");
    expect(parsed.launchGuardContext?.purity).toBeNull();

    const baseCtx: LaunchGuardContext = {
      currentIP: "203.0.113.9",
      lastLaunchIP: "45.77.128.42",
      expectedIP: "45.77.128.42",
      tunIP: "45.77.128.42",
      gateOK: false,
      gateError: "出口飘移",
      claudeLoc: "US",
      purity: null,
      ipChangedFromLast: true,
      purityBelowThreshold: false,
      threshold: SAFE_PURITY_THRESHOLD,
    };
    const { rerender } = render(
      <LaunchGuardView context={baseCtx} onCancel={vi.fn()} onForceLaunch={vi.fn()} />,
    );
    expect(screen.getAllByText("203.0.113.9").length).toBeGreaterThanOrEqual(1);
    rerender(
      <LaunchGuardView
        context={{ ...baseCtx, currentIP: "198.51.100.7" }}
        onCancel={vi.fn()}
        onForceLaunch={vi.fn()}
      />,
    );
    expect(screen.getAllByText("198.51.100.7").length).toBeGreaterThanOrEqual(1);
    expect(screen.queryByText("203.0.113.9")).not.toBeInTheDocument();

    const spyErr = vi.spyOn(console, "error").mockImplementation(() => undefined);
    const Boom = (): never => {
      throw new Error("simulated render crash");
    };
    render(
      <ErrorBoundary>
        <Boom />
      </ErrorBoundary>,
    );
    expect(screen.getByRole("alert")).toHaveTextContent("simulated render crash");
    spyErr.mockRestore();
  });

  it("never auto-launches Claude when LaunchGuard is cancelled during an in-flight recheck", async () => {
    const user = userEvent.setup();
    const bridge = getShieldBridge();
    let resolveGate!: (val: Awaited<ReturnType<typeof bridge.evaluate_gate>>) => void;
    const gateSpy = vi.spyOn(bridge, "evaluate_gate").mockImplementation(
      () => new Promise((resolve) => { resolveGate = resolve; }),
    );
    const launchSpy = vi.spyOn(bridge, "launch_desktop");
    const onCancel = vi.fn();

    const ctx: LaunchGuardContext = {
      currentIP: "203.0.113.9",
      lastLaunchIP: "45.77.128.42",
      expectedIP: "45.77.128.42",
      tunIP: "45.77.128.42",
      gateOK: false,
      gateError: "出口飘移",
      claudeLoc: "US",
      purity: null,
      ipChangedFromLast: true,
      purityBelowThreshold: false,
      threshold: SAFE_PURITY_THRESHOLD,
    };

    const { unmount } = render(
      <LaunchGuardView context={ctx} onCancel={onCancel} onForceLaunch={vi.fn()} />,
    );

    await user.click(screen.getByRole("button", { name: /重新检测并启动/ }));
    await user.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledTimes(1);
    resolveGate({
      ok: true,
      proxy_ip: "45.77.128.42",
      expected_ip: "45.77.128.42",
      tun_ip: "45.77.128.42",
      claude_edge_ip: "45.77.128.42",
      claude_colo: "LAX",
      claude_loc: "US",
      elapsed_ms: 42,
      error: null,
    });
    unmount();

    await new Promise((r) => window.setTimeout(r, 750));
    expect(launchSpy).not.toHaveBeenCalled();
    gateSpy.mockRestore();
    launchSpy.mockRestore();
  });

  it("hides stale 100/S purity during exit drift, surfaces drifted system IP, and unlocks 1-click adopt only on dual-channel match", () => {
    const bound = "198.51.100.10";
    const driftedTun = "203.0.113.214";
    const newClean = "203.0.113.77";

    const splitSnap = defaultTelemetry(bound);
    splitSnap.tun.ip = driftedTun;
    splitSnap.defenses.gate_mode = "tripped_drift";
    splitSnap.defenses.desktop_pid = null;
    splitSnap.defenses.desktop_pids = [];
    splitSnap.defenses.active_cli_pids = [];

    const splitFlags = computeTelemetryFlags(splitSnap);
    const stalePurity = defaultPurity(bound);
    const gateTripped = {
      running: true,
      mode: "tripped_drift",
      reason: "ip_drift",
      observed_exit_ip: bound,
    } as ProxyGateStatus;

    expect(isPurityFreshForSnapshot(splitSnap, splitFlags, stalePurity)).toBe(false);
    expect(resolveObservedDriftIp(splitSnap, gateTripped)).toBe(driftedTun);
    expect(resolveAdoptableNewExitIp(splitSnap, splitFlags)).toBeNull();
    const pres = resolveShieldStatusPresentation(splitSnap, splitFlags, "steady", gateTripped);
    expect(pres.popoverTitle).toBe("出口已变化");
    expect(pres.popoverBadge).toBe("已秒断");

    const switchedSnap = defaultTelemetry(bound);
    switchedSnap.proxy.ip = newClean;
    switchedSnap.tun.ip = newClean;
    switchedSnap.claude_edge.ip = newClean;
    switchedSnap.defenses.gate_mode = "tripped_drift";
    const switchedFlags = computeTelemetryFlags(switchedSnap);
    expect(resolveAdoptableNewExitIp(switchedSnap, switchedFlags)).toBe(newClean);
  });

  it("auto-aligns SpaceEditorSheet to Mihomo live mixed-port when subscription shifts from 7897 to 7900", async () => {
    const user = userEvent.setup();
    const bridge = getShieldBridge();
    const origMihomo = bridge.mihomo_request.bind(bridge);
    const mihomoSpy = vi.spyOn(bridge, "mihomo_request").mockImplementation(async (params) => {
      if (params.method === "GET" && params.path === "/configs") {
        return { ok: true, status: 200, body: JSON.stringify({ mode: "global", "mixed-port": 7900, tun: { enable: true } }), error: null };
      }
      return origMihomo(params);
    });
    const spaceActionSpy = vi.spyOn(bridge, "space_action").mockResolvedValue({
      ok: true,
      message: "检测通过：出口 192.220.27.106（US · Los Angeles）",
      exit_ip: "192.220.27.106",
      country_code: "US",
      city: "Los Angeles",
      detected_tz: "America/Los_Angeles",
      isp: "Cogent",
      proxy_port: 7900,
      burned_match: null,
      burned_detail: null,
    });

    render(<App initialRoute={{ surface: "console", section: "spaces", firstRun: false }} />);
    const [createBtn] = await screen.findAllByRole("button", { name: /新建空间/ });
    if (!createBtn) throw new Error("create-space button missing");
    await user.click(createBtn);

    await waitFor(() => expect(screen.getByText(/:7900/)).toBeInTheDocument());
    await user.click(screen.getByRole("button", { name: /检测出口/ }));
    await waitFor(() => expect(screen.getByText("192.220.27.106")).toBeInTheDocument());
    expect(spaceActionSpy).toHaveBeenCalledWith(expect.objectContaining({ action: "measure", a: "7900" }));

    spaceActionSpy.mockRestore();
    mihomoSpy.mockRestore();
  });
});
