import { describe, expect, it, vi } from "vitest";
import { render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { App } from "@/App";
import { parseSurfaceRoute } from "@/state/routing";
import { PurifyHonestChecklist } from "@/components/modals/SpacePurifyVisuals";
import { LaunchGuardView } from "@/components/modals/LaunchGuardView";
import { SAFE_PURITY_THRESHOLD, type LaunchGuardContext } from "@/types/core";

describe("Multi-Window Surface Routing & Core Views", () => {
  it("parses console, popover, tray-menu and launch-guard routes cleanly", () => {
    expect(parseSurfaceRoute("", "")).toEqual({ surface: "console", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=popover", "")).toEqual({ surface: "popover", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=tray-menu", "")).toEqual({ surface: "tray-menu", section: "radar", firstRun: false });
    expect(parseSurfaceRoute("?view=launch-guard", "")).toEqual({ surface: "launch-guard", section: "radar", firstRun: false });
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

  it("renders the Studio Console with all 6 navigation sections and switches tabs", async () => {
    const user = userEvent.setup();
    render(<App initialRoute={{ surface: "console", section: "radar", firstRun: false }} />);

    await waitFor(() => {
      expect(screen.getByText("防护正常运行")).toBeInTheDocument();
    });

    expect(screen.getByRole("button", { name: /实时雷达/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /身份空间/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /Aegis 浏览器/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /纯净度体检/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /防护记录/ })).toBeInTheDocument();
    expect(screen.getByRole("button", { name: /系统设置/ })).toBeInTheDocument();

    // Navigate to Purity tab and verify exact weights are displayed
    await user.click(screen.getByRole("button", { name: /纯净度体检/ }));
    await waitFor(() => {
      expect(screen.getByText("风控评分明细")).toBeInTheDocument();
    });
    expect(screen.getByText("权重 34%")).toBeInTheDocument();
    expect(screen.getByText("权重 30%")).toBeInTheDocument();
    expect(screen.getByText("权重 21%")).toBeInTheDocument();
    expect(screen.getByText("权重 15%")).toBeInTheDocument();

    // Navigate to Guardian Pass / Events tab
    await user.click(screen.getByRole("button", { name: /防护记录/ }));
    await waitFor(() => {
      expect(screen.getByText("晋升之路")).toBeInTheDocument();
      expect(screen.getByText("拦截脉冲")).toBeInTheDocument();
      expect(screen.getByText("守护功业")).toBeInTheDocument();
      expect(screen.getByText("已守护")).toBeInTheDocument();
    });

    // Navigate to Settings tab and verify Windows WFP copy
    await user.click(screen.getByRole("button", { name: /系统设置/ }));
    await waitFor(() => {
      expect(screen.getByText("WFP 内核防泄露")).toBeInTheDocument();
    });
  });

  it("renders the 420px Tray Popover with Radar and Purity tabs", async () => {
    const user = userEvent.setup();
    render(<App initialRoute={{ surface: "popover", section: "radar", firstRun: false }} />);

    await waitFor(() => {
      expect(screen.getByText("防护正常运行")).toBeInTheDocument();
    });

    await user.click(screen.getByRole("button", { name: /纯净度体检/ }));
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
});
