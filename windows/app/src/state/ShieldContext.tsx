import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import type { SetupParams, UpsertProfileParams } from "@/bridge/types";
import {
  SAFE_PURITY_THRESHOLD,
  type AegisStatus,
  type DashboardSection,
  type LaunchGuardContext,
  type NetworkPhase,
  type PfGuardStatus,
  type ProfileStoreSnapshot,
  type ProxyGateStatus,
  type PurityReport,
  type ShieldEvent,
  type ShieldEventsWeeklySummary,
  type TelemetryJson,
  type ThemePreference,
  type WslBridgeStatus,
} from "@/types/core";
import { buildGuardianBoardSnapshot } from "./eventsAnalytics";
import { INITIAL_TELEMETRY, type MihomoNodeMeta } from "./nodeHelpers";
import { useAppUpdater } from "./useAppUpdater";
import { useUsageGuard } from "./useUsageGuard";
import { ShieldContext, type ShieldContextValue } from "./useShield";

const THEME_KEY = "claude-shield.theme";
const WARDROBE_KEY = "claude-shield.wardrobe-level";
const AUTO_SWITCH_KEY = "claude-shield.node-auto-switch";
const PREFERRED_GROUP_KEY = "claude-shield.node-preferred-group";
const WEEKLY_DIGEST_KEY = "claude-shield.weekly-digest";
const AUTO_KILL_KEY = "claude-shield.auto-kill-breach";

function readStoredString(key: string): string | null {
  try {
    return typeof localStorage !== "undefined" ? localStorage.getItem(key) : null;
  } catch {
    return null;
  }
}

function writeStoredString(key: string, value: string | null): void {
  try {
    if (typeof localStorage === "undefined") return;
    if (value === null) localStorage.removeItem(key);
    else localStorage.setItem(key, value);
  } catch {
    // Ignore storage quota or sandbox restrictions
  }
}

export function ShieldProvider({
  children,
  initialFirstRun = false,
  initialSection = "radar",
}: {
  children: ReactNode;
  initialFirstRun?: boolean;
  initialSection?: DashboardSection;
}) {
  const bridge = useMemo(() => getShieldBridge(), []);

  const [snapshot, setSnapshot] = useState<TelemetryJson>(INITIAL_TELEMETRY);
  const [purity, setPurity] = useState<PurityReport | null>(null);
  const [profileStore, setProfileStore] = useState<ProfileStoreSnapshot | null>(null);
  const [aegisStatus, setAegisStatus] = useState<AegisStatus | null>(null);
  const [gateStatus, setGateStatus] = useState<ProxyGateStatus | null>(null);
  const [firewallStatus, setFirewallStatus] = useState<PfGuardStatus | null>(null);
  const [wslStatus, setWslStatus] = useState<WslBridgeStatus | null>(null);
  const [events, setEvents] = useState<ShieldEvent[]>([]);
  const [weeklySummary, setWeeklySummary] = useState<ShieldEventsWeeklySummary | null>(null);
  const [eventsLoaded, setEventsLoaded] = useState(false);
  const [serialNumber, setSerialNumber] = useState<number | null>(null);
  const [equippedCardLevel, setEquippedCardLevel] = useState<number | null>(() => {
    const raw = readStoredString(WARDROBE_KEY);
    if (!raw) return null;
    const parsed = Number(raw);
    return parsed >= 1 && parsed <= 9 ? parsed : null;
  });

  const [section, setSection] = useState<DashboardSection>(initialSection);
  const [isFirstRun, setIsFirstRun] = useState(initialFirstRun);
  const [showOnboarding, setShowOnboarding] = useState(initialFirstRun);
  const [theme, setThemeState] = useState<ThemePreference>(() => {
    const saved = readStoredString(THEME_KEY);
    return saved === "light" || saved === "dark" ? saved : "system";
  });
  const [networkPhase] = useState<NetworkPhase>("steady");
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const [isRefreshing, setIsRefreshing] = useState(false);
  const [isAuditing, setIsAuditing] = useState(false);
  const [isOpeningAegis, setIsOpeningAegis] = useState(false);
  const [isCheckingLaunch, setIsCheckingLaunch] = useState(false);
  const [isTogglingFirewall, setIsTogglingFirewall] = useState(false);
  const [isSwitchingSpace, setIsSwitchingSpace] = useState(false);
  const [switchingTargetId, setSwitchingTargetId] = useState<string | null>(null);
  const [isMutatingProfile, setIsMutatingProfile] = useState(false);
  const [verifiedAtMap, setVerifiedAtMap] = useState<Record<string, number>>({});

  const [autoKillOnBreach, setAutoKillOnBreach] = useState(() => readStoredString(AUTO_KILL_KEY) !== "false");
  const [loginAutoStart, setLoginAutoStart] = useState(true);
  const [hideOriginal, setHideOriginal] = useState(true);
  const [dailyPatrol, setDailyPatrol] = useState(true);
  const [weeklyDigest, setWeeklyDigest] = useState(() => readStoredString(WEEKLY_DIGEST_KEY) !== "false");
  const [soundEnabled, setSoundEnabled] = useState(() => soundEngine.isEnabled());

  const [autoNodeSwitch, setAutoNodeSwitch] = useState(() => readStoredString(AUTO_SWITCH_KEY) === "true");
  const [preferredGroup, setPreferredGroupState] = useState<string | null>(() => readStoredString(PREFERRED_GROUP_KEY));
  const [selectorGroups, setSelectorGroups] = useState<string[]>([]);
  const [groupNodes, setGroupNodes] = useState<Record<string, string[]>>({});
  const [groupCurrentNode, setGroupCurrentNode] = useState<Record<string, string>>({});
  const [nodeMeta, setNodeMeta] = useState<Record<string, MihomoNodeMeta>>({});
  const [isLoadingGroups, setIsLoadingGroups] = useState(false);

  const [dismissedFirewallReminder, setDismissedFirewallReminder] = useState(false);
  const [launchGuardContext, setLaunchGuardContext] = useState<LaunchGuardContext | null>(null);

  const showToast = useCallback((msg: string) => {
    setToastMessage(msg);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      setToastMessage(null);
      toastTimerRef.current = null;
    }, 3200);
  }, []);

  const updater = useAppUpdater(bridge, showToast);
  const refreshUsage = useCallback(async () => {
    const { usage } = await bridge.get_defenses();
    setSnapshot((current) => ({ ...current, defenses: { ...current.defenses, usage } }));
  }, [bridge]);
  const usageGuard = useUsageGuard(bridge, snapshot.defenses.usage, refreshUsage, showToast);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", theme);
    writeStoredString(THEME_KEY, theme);
  }, [theme]);

  const setTheme = useCallback((next: ThemePreference) => {
    setThemeState(next);
  }, []);

  const equipCardLevel = useCallback((level: number | null) => {
    setEquippedCardLevel(level);
    writeStoredString(WARDROBE_KEY, level === null ? null : String(level));
  }, []);

  const refreshSelectorGroups = useCallback(async () => {
    setIsLoadingGroups(true);
    try {
      const resp = await bridge.mihomo_request({ method: "GET", path: "/proxies" });
      if (!resp.ok || !resp.body) return;
      const parsed = JSON.parse(resp.body) as {
        proxies?: Record<
          string,
          { type?: string; now?: string; all?: string[]; history?: Array<{ delay?: number }> }
        >;
      };
      const proxies = parsed.proxies ?? {};
      const groups: string[] = [];
      const nodesByGroup: Record<string, string[]> = {};
      const curByGroup: Record<string, string> = {};
      const meta: Record<string, MihomoNodeMeta> = {};

      for (const [name, entry] of Object.entries(proxies)) {
        const t = entry.type ?? "";
        if (t === "Selector" && Array.isArray(entry.all)) {
          const cleanNodes = entry.all.filter(
            (n) => !["DIRECT", "REJECT", "PASS", "COMPATIBLE"].includes(n.toUpperCase()),
          );
          if (cleanNodes.length > 0) {
            groups.push(name);
            nodesByGroup[name] = cleanNodes;
            if (entry.now) curByGroup[name] = entry.now;
          }
        } else {
          const hist = entry.history ?? [];
          const lastDelay = hist.length > 0 ? (hist[hist.length - 1]?.delay ?? null) : null;
          meta[name] = { protocol: t || null, lastDelayMs: lastDelay };
        }
      }
      setSelectorGroups(groups);
      setGroupNodes(nodesByGroup);
      setGroupCurrentNode(curByGroup);
      setNodeMeta(meta);
    } catch {
      // Proxy controller may be offline
    } finally {
      setIsLoadingGroups(false);
    }
  }, [bridge]);

  const refreshEvents = useCallback(async () => {
    try {
      const since = Math.floor(Date.now() / 1000) - 30 * 86400;
      const [evList, summary] = await Promise.all([
        bridge.get_events({ since_ts: since }),
        bridge.get_events_weekly_summary(),
      ]);
      setEvents(evList);
      setWeeklySummary(summary);
      setEventsLoaded(true);
    } catch {
      setEventsLoaded(true);
    }
  }, [bridge]);

  const refreshPurity = useCallback(
    async (silent = false) => {
      setIsAuditing(true);
      try {
        const rep = await bridge.run_purity_audit();
        setPurity(rep);
        if (!silent) showToast(`体检完成：${rep.purity_score} 分（${rep.grade} 级）`);
      } catch {
        if (!silent) showToast("纯净度体检失败，请检查代理连接");
      } finally {
        setIsAuditing(false);
      }
    },
    [bridge, showToast],
  );

  const refreshAll = useCallback(
    async (opts?: { full?: boolean; resetPool?: boolean; userInitiated?: boolean }) => {
      setIsRefreshing(true);
      try {
        const [tel, store, aegis, gate, fw, wsl] = await Promise.all([
          bridge.get_telemetry({ light: !opts?.full, reset_pool: Boolean(opts?.resetPool) }),
          bridge.get_profiles(),
          bridge.get_aegis_status(),
          bridge.get_gate_status(),
          bridge.get_firewall_status(),
          bridge.get_wsl_bridge_status(),
        ]);
        setSnapshot(tel);
        setProfileStore(store);
        setAegisStatus(aegis);
        setGateStatus(gate);
        setFirewallStatus(fw);
        setWslStatus(wsl);
        setLoginAutoStart(tel.defenses.login_item_enabled);
        setHideOriginal(tel.defenses.hide_original_enabled ?? true);
        setDailyPatrol(tel.defenses.daily_patrol_enabled);
        const verified = await bridge.space_action({ action: "verified" });
        if (verified && typeof verified === "object" && !("ok" in verified)) {
          setVerifiedAtMap(verified as Record<string, number>);
        }
        if (opts?.userInitiated) showToast("出口状态与延迟已更新");
      } catch {
        if (opts?.userInitiated) showToast("检测失败，请确认本地核心运行正常");
      } finally {
        setIsRefreshing(false);
      }
    },
    [bridge, showToast],
  );

  useEffect(() => {
    void refreshAll({ full: true });
    void refreshPurity(true);
    void refreshEvents();
    void refreshSelectorGroups();
    void bridge
      .claim_guardian_serial()
      .then((res) => setSerialNumber(res.serial))
      .catch(() => undefined);
  }, [bridge, refreshAll, refreshEvents, refreshPurity, refreshSelectorGroups]);

  // Live radar: the backend pushes every verdict and gate change (route / node / gate events),
  // so the page flips the moment the exit breaks or recovers instead of waiting for a refresh.
  useEffect(() => {
    let active = true;
    const disposers: Array<() => void> = [];
    const keep = (unsub: () => void) => {
      if (active) disposers.push(unsub);
      else unsub();
    };
    void bridge
      .subscribe<TelemetryJson>("telemetry-updated", (tel) => {
        if (!active) return;
        setSnapshot(tel);
        setLoginAutoStart(tel.defenses.login_item_enabled);
      })
      .then(keep);
    void bridge
      .subscribe<ProxyGateStatus>("gate-updated", (gate) => {
        if (active) setGateStatus(gate);
      })
      .then(keep);
    const onVisible = () => {
      if (document.visibilityState === "visible") void refreshAll();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      active = false;
      document.removeEventListener("visibilitychange", onVisible);
      disposers.forEach((d) => d());
    };
  }, [bridge, refreshAll]);

  const boardSnapshot = useMemo(
    () => buildGuardianBoardSnapshot(events, weeklySummary),
    [events, weeklySummary],
  );

  const serialFormatted = useMemo(() => {
    if (!serialNumber || serialNumber <= 0) return "NO.····";
    return `NO.${String(serialNumber).padStart(4, "0")}`;
  }, [serialNumber]);

  const applySetupPreferences = useCallback(
    async (params: SetupParams, toast: string) => {
      try {
        const rep = await bridge.run_setup(params);
        if (rep.ok) {
          showToast(toast);
          await refreshAll({ full: true });
          return true;
        }
        showToast(rep.warnings[0] ?? "保存设置失败，请重试");
        return false;
      } catch {
        showToast("保存设置失败，请重试");
        return false;
      }
    },
    [bridge, refreshAll, showToast],
  );

  const openAegis = useCallback(
    async (url?: string) => {
      setIsOpeningAegis(true);
      try {
        const res = await bridge.open_aegis({ url: url ?? "https://claude.ai/" });
        showToast(res.ok ? "已在 Aegis 浏览器中打开" : res.message || "打开 Aegis 失败");
        const fresh = await bridge.get_aegis_status();
        setAegisStatus(fresh);
      } catch {
        showToast("打开 Aegis 失败");
      } finally {
        setIsOpeningAegis(false);
      }
    },
    [bridge, showToast],
  );

  const setOAuthTakeover = useCallback(
    async (enabled: boolean) => {
      try {
        const next = await bridge.set_oauth_takeover({ enabled });
        setAegisStatus(next);
        showToast(enabled ? "已开启 Aegis 登录接管" : "已关闭登录接管，链接将仅复制到剪贴板");
      } catch {
        showToast("更新登录接管状态失败");
      }
    },
    [bridge, showToast],
  );

  const ensureProtection = useCallback(async () => {
    try {
      await bridge.ensure_protection();
      await refreshAll({ full: true });
      showToast("Aegis 与保护闸门已就绪");
    } catch {
      showToast("自动部署保护失败");
    }
  }, [bridge, refreshAll, showToast]);

  const launchClaudeSafe = useCallback(async () => {
    setIsCheckingLaunch(true);
    try {
      const gate = await bridge.evaluate_gate({ reset_pool: false });
      const currentPurity = purity ?? (await bridge.run_purity_audit());
      const below = currentPurity.purity_score < SAFE_PURITY_THRESHOLD;
      if (!gate.ok || below) {
        const ctx: LaunchGuardContext = {
          currentIP: gate.proxy_ip || "无法连通",
          lastLaunchIP: snapshot.expected_ip,
          expectedIP: gate.expected_ip,
          tunIP: gate.tun_ip,
          gateOK: gate.ok,
          gateError: gate.error,
          claudeLoc: gate.claude_loc,
          purity: currentPurity,
          ipChangedFromLast: Boolean(gate.proxy_ip && gate.proxy_ip !== gate.expected_ip),
          purityBelowThreshold: below,
          threshold: SAFE_PURITY_THRESHOLD,
        };
        setLaunchGuardContext(ctx);
        if (bridge.isTauriRuntime()) {
          await bridge.window_open_launch_guard({ context: ctx });
        }
        return;
      }
      const outcome = await bridge.launch_desktop({ skip_gate: false, verified_ip: gate.proxy_ip });
      showToast(outcome.ok ? "已安全启动 Claude 桌面版" : outcome.message);
      await refreshAll();
    } catch {
      showToast("安全启动失败，请检查代理与出口配置");
    } finally {
      setIsCheckingLaunch(false);
    }
  }, [bridge, purity, refreshAll, showToast, snapshot.expected_ip]);

  const forceLaunchClaude = useCallback(async () => {
    try {
      const outcome = await bridge.launch_desktop({ skip_gate: true, verified_ip: snapshot.proxy.ip });
      setLaunchGuardContext(null);
      showToast(outcome.ok ? "已通过代理强制启动 Claude 桌面版" : outcome.message);
      await refreshAll();
    } catch {
      showToast("强制启动失败");
    }
  }, [bridge, refreshAll, showToast, snapshot.proxy.ip]);

  const emergencyKillClaude = useCallback(
    async (includeCli = true) => {
      try {
        const res = await bridge.kill_claude({ include_cli: includeCli });
        showToast(`已急停 Claude（桌面版 ${res.killed_desktop} · 终端 ${res.killed_cli}）`);
        await refreshAll();
      } catch {
        showToast("急停操作失败");
      }
    },
    [bridge, refreshAll, showToast],
  );

  const hideOriginalNow = useCallback(async () => {
    try {
      const res = await bridge.hide_original();
      showToast(res.message);
      await refreshAll();
    } catch {
      showToast("隐藏原版应用失败");
    }
  }, [bridge, refreshAll, showToast]);

  const toggleFirewall = useCallback(
    async (enable: boolean) => {
      setIsTogglingFirewall(true);
      try {
        const res = await bridge.toggle_firewall({ enable, proxy_port: snapshot.proxy_port });
        setFirewallStatus(res.status);
        showToast(res.message);
      } catch {
        showToast("切换 WFP 系统级防泄露失败，请确认管理员授权");
      } finally {
        setIsTogglingFirewall(false);
      }
    },
    [bridge, showToast, snapshot.proxy_port],
  );

  const switchProfile = useCallback(
    async (id: string, thenOpen?: "desktop" | "aegis") => {
      setIsSwitchingSpace(true);
      setSwitchingTargetId(id);
      try {
        const out = await bridge.switch_profile({ id });
        setProfileStore(out.store);
        showToast(out.message);
        await refreshAll({ full: true, resetPool: true });
        await refreshPurity(true);
        await refreshEvents();
        if (out.ok && thenOpen === "desktop") await launchClaudeSafe();
        if (out.ok && thenOpen === "aegis") await openAegis();
      } catch {
        showToast("切换身份空间失败");
      } finally {
        setIsSwitchingSpace(false);
        setSwitchingTargetId(null);
      }
    },
    [bridge, launchClaudeSafe, openAegis, refreshAll, refreshEvents, refreshPurity, showToast],
  );

  const upsertProfile = useCallback(
    async (params: UpsertProfileParams) => {
      setIsMutatingProfile(true);
      try {
        const out = await bridge.upsert_profile(params);
        setProfileStore(out.store);
        if (out.ok) {
          showToast(out.message);
          await refreshAll({ full: true });
        }
        return { ok: out.ok, message: out.message };
      } catch {
        return { ok: false, message: "保存空间失败，请重试" };
      } finally {
        setIsMutatingProfile(false);
      }
    },
    [bridge, refreshAll, showToast],
  );

  const deleteProfile = useCallback(
    async (id: string) => {
      try {
        const out = await bridge.delete_profile({ id });
        setProfileStore(out.store);
        showToast(out.message);
      } catch {
        showToast("删除空间失败");
      }
    },
    [bridge, showToast],
  );

  const runUninstall = useCallback(async () => {
    try {
      const rep = await bridge.run_uninstall();
      showToast(rep.ok ? "已一键还原全部系统改动" : rep.warnings[0] ?? "卸载还原遇到问题");
      await refreshAll();
    } catch {
      showToast("卸载还原失败");
    }
  }, [bridge, refreshAll, showToast]);

  const toggleAutoKillOnBreach = useCallback(() => {
    setAutoKillOnBreach((prev) => {
      const next = !prev;
      writeStoredString(AUTO_KILL_KEY, String(next));
      showToast(next ? "已开启异常与唤醒自动保护" : "已关闭自动急停，仅保持断流拦截");
      return next;
    });
  }, [showToast]);

  const toggleLoginAutoStart = useCallback(async () => {
    const next = !loginAutoStart;
    setLoginAutoStart(next);
    const active = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id);
    await applySetupPreferences(
      {
        expected_ip: active?.expected_ip ?? snapshot.expected_ip,
        proxy_port: active?.proxy_port ?? snapshot.proxy_port,
        target_tz: active?.target_tz ?? snapshot.target_tz,
        hide_original: hideOriginal,
        autostart: next,
        patrol: dailyPatrol,
      },
      next ? "已开启开机自启与后台守护" : "已关闭开机自动启动",
    );
  }, [applySetupPreferences, dailyPatrol, hideOriginal, loginAutoStart, profileStore, snapshot]);

  const toggleHideOriginal = useCallback(async () => {
    const next = !hideOriginal;
    setHideOriginal(next);
    const active = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id);
    await applySetupPreferences(
      {
        expected_ip: active?.expected_ip ?? snapshot.expected_ip,
        proxy_port: active?.proxy_port ?? snapshot.proxy_port,
        target_tz: active?.target_tz ?? snapshot.target_tz,
        hide_original: next,
        autostart: loginAutoStart,
        patrol: dailyPatrol,
      },
      next ? "已开启隐藏原版 Claude 快捷方式" : "已关闭自动隐藏原版",
    );
  }, [applySetupPreferences, dailyPatrol, hideOriginal, loginAutoStart, profileStore, snapshot]);

  const toggleDailyPatrol = useCallback(async () => {
    const next = !dailyPatrol;
    setDailyPatrol(next);
    const active = profileStore?.profiles.find((p) => p.id === profileStore.active_profile_id);
    await applySetupPreferences(
      {
        expected_ip: active?.expected_ip ?? snapshot.expected_ip,
        proxy_port: active?.proxy_port ?? snapshot.proxy_port,
        target_tz: active?.target_tz ?? snapshot.target_tz,
        hide_original: hideOriginal,
        autostart: loginAutoStart,
        patrol: next,
      },
      next ? "已开启每日 09:30 自动巡检" : "已关闭每日自动巡检",
    );
  }, [applySetupPreferences, dailyPatrol, hideOriginal, loginAutoStart, profileStore, snapshot]);

  const toggleWeeklyDigest = useCallback(() => {
    setWeeklyDigest((prev) => {
      const next = !prev;
      writeStoredString(WEEKLY_DIGEST_KEY, String(next));
      return next;
    });
  }, []);

  const toggleSoundEnabled = useCallback(() => {
    const next = !soundEnabled;
    setSoundEnabled(next);
    soundEngine.setEnabled(next);
  }, [soundEnabled]);

  const toggleAutoNodeSwitch = useCallback(() => {
    setAutoNodeSwitch((prev) => {
      const next = !prev;
      writeStoredString(AUTO_SWITCH_KEY, String(next));
      showToast(next ? "已开启同地区自动换节点" : "已关闭自动换节点（劣化时仅提醒）");
      return next;
    });
  }, [showToast]);

  const setPreferredGroup = useCallback((g: string | null) => {
    setPreferredGroupState(g);
    writeStoredString(PREFERRED_GROUP_KEY, g);
  }, []);

  const completeOnboarding = useCallback(() => {
    setShowOnboarding(false);
    setIsFirstRun(false);
    setSection("radar");
    void refreshAll({ full: true, resetPool: true });
    void refreshPurity(true);
  }, [refreshAll, refreshPurity]);

  const value: ShieldContextValue = {
    snapshot,
    purity,
    profileStore,
    aegisStatus,
    gateStatus,
    firewallStatus,
    wslStatus,
    events,
    weeklySummary,
    boardSnapshot,
    eventsLoaded,
    serialFormatted,
    equippedCardLevel,
    equipCardLevel,
    section,
    setSection,
    isFirstRun,
    showOnboarding,
    setShowOnboarding,
    completeOnboarding,
    theme,
    setTheme,
    networkPhase,
    toastMessage,
    showToast,
    isRefreshing,
    isAuditing,
    isOpeningAegis,
    isCheckingLaunch,
    isTogglingFirewall,
    isSwitchingSpace,
    switchingTargetId,
    isMutatingProfile,
    verifiedAtMap,
    autoKillOnBreach,
    toggleAutoKillOnBreach,
    loginAutoStart,
    toggleLoginAutoStart,
    hideOriginal,
    toggleHideOriginal,
    dailyPatrol,
    toggleDailyPatrol,
    weeklyDigest,
    toggleWeeklyDigest,
    soundEnabled,
    toggleSoundEnabled,
    autoNodeSwitch,
    toggleAutoNodeSwitch,
    preferredGroup,
    setPreferredGroup,
    selectorGroups,
    groupNodes,
    groupCurrentNode,
    nodeMeta,
    isLoadingGroups,
    refreshSelectorGroups,
    ...updater,
    ...usageGuard,
    dismissedFirewallReminder,
    dismissFirewallReminder: () => setDismissedFirewallReminder(true),
    launchGuardContext,
    setLaunchGuardContext,
    refreshAll,
    refreshPurity,
    refreshEvents,
    openAegis,
    setOAuthTakeover,
    ensureProtection,
    launchClaudeSafe,
    forceLaunchClaude,
    emergencyKillClaude,
    hideOriginalNow,
    toggleFirewall,
    switchProfile,
    upsertProfile,
    deleteProfile,
    runUninstall,
    applySetupPreferences,
  };

  return <ShieldContext.Provider value={value}>{children}</ShieldContext.Provider>;
}
