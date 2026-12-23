import { useCallback, useEffect, useMemo, useRef, useState, type Dispatch, type ReactNode, type SetStateAction } from "react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import type { SetupParams, UpsertProfileParams } from "@/bridge/types";
import type {
  AegisStatus, AppUpdateInfo, DashboardSection, LaunchGuardContext, NetworkPhase,
  PfGuardStatus, ProfileStoreSnapshot, ProxyGateStatus, PurityReport, ShieldEvent,
  ShieldEventsWeeklySummary, TelemetryJson, ThemePreference, WindowSurface, WslBridgeStatus,
} from "@/types/core";
import { useLiveTelemetry } from "./useLiveTelemetry";
import {
  AUTO_KILL_KEY, THEME_KEY, WARDROBE_KEY, WEEKLY_DIGEST_KEY, broadcastShieldSync,
  readStoredString, sameJson, subscribeShieldSync, writeStoredString,
} from "./shieldSync";
import { executeTransactionalSpaceSwitch, runSafeLaunchCheck, switchMihomoSelection } from "./spaceNodeActions";
import { useAppUpdater } from "./useAppUpdater";
import { useMihomoNodes } from "./useMihomoNodes";
import { useUsageGuard } from "./useUsageGuard";
import { ShieldContext, type ShieldContextValue } from "./useShield";

const VISIBILITY_REFRESH_COOLDOWN_MS = 4000;

function updateIfChanged<T>(setter: Dispatch<SetStateAction<T>>, next: T): void {
  setter((prev) => (sameJson(prev, next) ? prev : next));
}

export function ShieldProvider({
  children,
  initialFirstRun = false,
  initialSection = "radar",
  surface = "console",
}: {
  children: ReactNode;
  initialFirstRun?: boolean;
  initialSection?: DashboardSection;
  surface?: WindowSurface;
}) {
  const bridge = useMemo(() => getShieldBridge(), []);

  const { snapshot, setSnapshot, setSnapshotState, gateStatus, setGateStatus, gateEpoch } = useLiveTelemetry();
  const [purity, setPurityState] = useState<PurityReport | null>(null);
  const [profileStore, setProfileStoreState] = useState<ProfileStoreSnapshot | null>(null);
  const [aegisStatus, setAegisStatusState] = useState<AegisStatus | null>(null);
  const [firewallStatus, setFirewallStatusState] = useState<PfGuardStatus | null>(null);
  const [wslStatus, setWslStatusState] = useState<WslBridgeStatus | null>(null);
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
  const [networkPhase, setNetworkPhase] = useState<NetworkPhase>("steady");
  const [toastMessage, setToastMessage] = useState<string | null>(null);
  const toastTimerRef = useRef<number | null>(null);

  const [isRefreshing, setIsRefreshing] = useState(false);
  const [isAuditing, setIsAuditing] = useState(false);
  const [isOpeningAegis, setIsOpeningAegis] = useState(false);
  const [isCheckingLaunch, setIsCheckingLaunch] = useState(false);
  const [isTogglingFirewall, setIsTogglingFirewall] = useState(false);
  const [isSwitchingSpace, setIsSwitchingSpace] = useState(false);
  const [switchingTargetId, setSwitchingTargetId] = useState<string | null>(null);
  const [isReconnectingNode, setIsReconnectingNode] = useState(false);
  const [isMutatingProfile, setIsMutatingProfile] = useState(false);
  const [isVerifyingGate, setIsVerifyingGate] = useState(false);
  const [isAdoptingExit, setIsAdoptingExit] = useState(false);
  const [verifiedAtMap, setVerifiedAtMap] = useState<Record<string, number>>({});

  const [autoKillOnBreach, setAutoKillOnBreach] = useState(() => readStoredString(AUTO_KILL_KEY) !== "false");
  const [loginAutoStart, setLoginAutoStart] = useState(true);
  const [hideOriginal, setHideOriginal] = useState(true);
  const [dailyPatrol, setDailyPatrol] = useState(true);
  const [weeklyDigest, setWeeklyDigest] = useState(() => readStoredString(WEEKLY_DIGEST_KEY) !== "false");
  const [soundEnabled, setSoundEnabled] = useState(() => soundEngine.isEnabled());

  const [dismissedFirewallReminder, setDismissedFirewallReminder] = useState(false);
  const [launchGuardContext, setLaunchGuardContext] = useState<LaunchGuardContext | null>(null);

  const setPurity = useCallback((next: PurityReport | null) => updateIfChanged(setPurityState, next), []);
  const setProfileStore = useCallback((next: ProfileStoreSnapshot | null) => updateIfChanged(setProfileStoreState, next), []);
  const setAegisStatus = useCallback((next: AegisStatus | null) => updateIfChanged(setAegisStatusState, next), []);
  const setFirewallStatus = useCallback((next: PfGuardStatus | null) => updateIfChanged(setFirewallStatusState, next), []);
  const setWslStatus = useCallback((next: WslBridgeStatus | null) => updateIfChanged(setWslStatusState, next), []);

  const latestRef = useRef({ snapshot, purity, profileStore, autoKillOnBreach, weeklyDigest, soundEnabled });
  latestRef.current = { snapshot, purity, profileStore, autoKillOnBreach, weeklyDigest, soundEnabled };

  const lastGateModeRef = useRef<string | null>(null);
  const refreshGenRef = useRef(0);
  const purityGenRef = useRef(0);
  const eventsGenRef = useRef(0);
  const checkingLaunchRef = useRef(false);
  const lastVisibleRefreshAtRef = useRef(0);

  const showToast = useCallback((msg: string) => {
    setToastMessage(msg);
    if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
    toastTimerRef.current = window.setTimeout(() => { setToastMessage(null); toastTimerRef.current = null; }, 3200);
  }, []);

  useEffect(() => () => {
    if (toastTimerRef.current !== null) { window.clearTimeout(toastTimerRef.current); toastTimerRef.current = null; }
  }, []);

  const updater = useAppUpdater(bridge, showToast, surface === "console");
  const installUpdate = useCallback(
    async (info: AppUpdateInfo) => {
      if (surface !== "console" && info.download_url && bridge.isTauriRuntime()) {
        void bridge.window_open_console({ section: "settings", is_first_run: false }).catch(() => undefined);
      }
      await updater.installUpdate(info);
    },
    [bridge, surface, updater],
  );

  const refreshUsage = useCallback(async () => {
    const { usage } = await bridge.get_defenses();
    setSnapshotState((current) =>
      sameJson(current.defenses.usage, usage)
        ? current
        : { ...current, defenses: { ...current.defenses, usage } },
    );
  }, [bridge, setSnapshotState]);
  const usageGuard = useUsageGuard(bridge, snapshot.defenses.usage, refreshUsage, showToast);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "system") root.removeAttribute("data-theme");
    else root.setAttribute("data-theme", theme);
    writeStoredString(THEME_KEY, theme);
  }, [theme]);

  const setTheme = useCallback((next: ThemePreference) => {
    setThemeState(next);
    broadcastShieldSync({ kind: "theme", theme: next });
  }, []);

  const equipCardLevel = useCallback((level: number | null) => {
    setEquippedCardLevel(level);
    writeStoredString(WARDROBE_KEY, level === null ? null : String(level));
    broadcastShieldSync({ kind: "wardrobe", level });
  }, []);

  const refreshEvents = useCallback(async () => {
    const gen = ++eventsGenRef.current;
    try {
      const since = Math.floor(Date.now() / 1000) - 30 * 86400;
      const [evList, summary] = await Promise.all([
        bridge.get_events({ since_ts: since }),
        bridge.get_events_weekly_summary(),
      ]);
      if (gen !== eventsGenRef.current) return;
      setEvents((prev) => (sameJson(prev, evList) ? prev : evList));
      setWeeklySummary((prev) => (sameJson(prev, summary) ? prev : summary));
      setEventsLoaded(true);
    } catch {
      if (gen === eventsGenRef.current) setEventsLoaded(true);
    }
  }, [bridge]);

  const refreshPurity = useCallback(
    async (silent = false) => {
      const gen = ++purityGenRef.current;
      setIsAuditing(true);
      try {
        const rep = await bridge.run_purity_audit();
        if (gen !== purityGenRef.current) return;
        setPurity(rep);
        if (!silent) showToast(`体检完成：${rep.purity_score} 分（${rep.grade} 级）`);
      } catch {
        if (gen === purityGenRef.current && !silent) {
          showToast("纯净度体检失败，请检查代理连接");
        }
      } finally {
        if (gen === purityGenRef.current) setIsAuditing(false);
      }
    },
    [bridge, setPurity, showToast],
  );

  const refreshGate = useCallback(async () => {
    const epoch = gateEpoch.current;
    const gen = refreshGenRef.current;
    const gate = await bridge.get_gate_status();
    if (gen === refreshGenRef.current) setGateStatus(gate, epoch);
  }, [bridge, gateEpoch, setGateStatus]);

  const refreshAll = useCallback(
    async (opts?: { full?: boolean; resetPool?: boolean; userInitiated?: boolean }) => {
      const gen = ++refreshGenRef.current;
      setIsRefreshing(true);
      try {
        const [tel, store, aegis, fw, wsl] = await Promise.all([
          bridge.get_telemetry({ light: !opts?.full, reset_pool: Boolean(opts?.resetPool) }),
          bridge.get_profiles(),
          bridge.get_aegis_status(),
          bridge.get_firewall_status(),
          bridge.get_wsl_bridge_status(),
          refreshGate(),
        ]);
        if (gen !== refreshGenRef.current) return;
        setSnapshot(tel);
        setProfileStore(store);
        setAegisStatus(aegis);
        setFirewallStatus(fw);
        setWslStatus(wsl);
        setLoginAutoStart(tel.defenses.login_item_enabled);
        setHideOriginal(tel.defenses.hide_original_enabled ?? true);
        setDailyPatrol(tel.defenses.daily_patrol_enabled);
        const verified = await bridge.space_action({ action: "verified" });
        if (gen !== refreshGenRef.current) return;
        setVerifiedAtMap((prev) => (sameJson(prev, verified) ? prev : verified));
        if (opts?.userInitiated) showToast("出口状态与延迟已更新");
      } catch {
        if (gen === refreshGenRef.current && opts?.userInitiated) {
          showToast("检测失败，请确认本地核心运行正常");
        }
      } finally {
        if (gen === refreshGenRef.current) setIsRefreshing(false);
      }
    },
    [bridge, refreshGate, setAegisStatus, setFirewallStatus, setProfileStore, setSnapshot, setWslStatus, showToast],
  );

  const onNodeAutoSwitched = useCallback(() => {
    void refreshAll({ full: true, resetPool: true });
  }, [refreshAll]);

  const mihomoNodes = useMihomoNodes({
    bridge,
    surface,
    profileStore,
    purity,
    showToast,
    onSwitched: onNodeAutoSwitched,
  });
  const { preferredGroup, selectorGroups, refreshSelectorGroups } = mihomoNodes;

  useEffect(() => {
    if (surface === "launch-guard") return;
    let cancelled = false;
    void bridge.set_auto_kill_on_breach({ enabled: latestRef.current.autoKillOnBreach }).catch(() => undefined);
    void bridge
      .get_cached_snapshot()
      .then((cached) => {
        if (cancelled) return;
        if (cached.telemetry) {
          setSnapshot(cached.telemetry);
          setLoginAutoStart(cached.telemetry.defenses.login_item_enabled);
          setHideOriginal(cached.telemetry.defenses.hide_original_enabled ?? true);
          setDailyPatrol(cached.telemetry.defenses.daily_patrol_enabled);
        }
        if (cached.purity) setPurity(cached.purity);
        if (surface === "popover" || surface === "tray-menu") {
          void Promise.all([
            bridge.get_profiles(),
            bridge.get_aegis_status(),
            bridge.get_firewall_status(),
            surface === "popover" ? bridge.get_events_weekly_summary() : Promise.resolve(null),
            refreshGate(),
          ])
            .then(([store, aegis, fw, summary]) => {
              if (cancelled) return;
              setProfileStore(store);
              setAegisStatus(aegis);
              setFirewallStatus(fw);
              if (summary) setWeeklySummary(summary);
            })
            .catch(() => undefined);
          if (!cached.telemetry) void refreshAll({ full: false });
          return;
        }
        void bridge.take_switch_recovery().then((msg) => {
          if (!cancelled && msg) showToast(msg);
        }).catch(() => undefined);
        void refreshAll({ full: true });
        if (!cached.purity) void refreshPurity(true);
        void refreshEvents();
        void bridge
          .claim_guardian_serial()
          .then((res) => {
            if (!cancelled) setSerialNumber(res.serial);
          })
          .catch(() => undefined);
      })
      .catch(() => {
        if (cancelled) return;
        void refreshAll({ full: surface === "console" });
        if (surface === "console") {
          void refreshPurity(true);
          void refreshEvents();
        }
      });
    return () => {
      cancelled = true;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [bridge, surface]);

  // Live radar + cross-window sync across Console, Tray Popover & Tray Context Menu.
  useEffect(() => {
    if (surface === "launch-guard") return;
    let active = true;
    const disposers: Array<() => void> = [];
    const keep = (unsub: () => void) => {
      if (active) disposers.push(unsub);
      else unsub();
    };
    const onSubError = (err: unknown) => console.warn("[shield] subscribe failed:", err);
    void bridge
      .subscribe<TelemetryJson>("telemetry-updated", (tel) => {
        if (!active) return;
        setSnapshot(tel);
        setLoginAutoStart(tel.defenses.login_item_enabled);
        setHideOriginal(tel.defenses.hide_original_enabled ?? true);
        setDailyPatrol(tel.defenses.daily_patrol_enabled);
      })
      .then(keep)
      .catch(onSubError);
    void bridge
      .subscribe<ProxyGateStatus>("gate-updated", (gate) => {
        if (!active) return;
        const prevMode = lastGateModeRef.current;
        lastGateModeRef.current = gate.mode;
        setGateStatus(gate);
        if (surface === "console" && prevMode !== null && prevMode !== gate.mode) {
          void refreshEvents();
        }
      })
      .then(keep)
      .catch(onSubError);
    void bridge.subscribe<NetworkPhase>("network-phase", (phase) => { if (active) setNetworkPhase(phase); }).then(keep).catch(onSubError);
    void bridge.subscribe<PurityReport>("purity-updated", (rep) => { if (active) setPurity(rep); }).then(keep).catch(onSubError);
    if (surface === "console") {
      void bridge
        .subscribe<{ section?: DashboardSection; firstRun?: boolean }>("navigate-section", (nav) => {
          if (!active) return;
          if (nav.section) setSection(nav.section);
          if (nav.firstRun) setShowOnboarding(true);
        })
        .then(keep)
        .catch(onSubError);
      void bridge
        .subscribe<string>("protection-alert", (msg) => {
          if (active && typeof msg === "string" && msg.length > 0) showToast(msg);
        })
        .then(keep)
        .catch(onSubError);
    }
    keep(
      subscribeShieldSync((msg) => {
        if (!active) return;
        if (msg.kind === "theme") setThemeState(msg.theme);
        else if (msg.kind === "wardrobe") setEquippedCardLevel(msg.level);
        else if (msg.kind === "auto-kill") setAutoKillOnBreach(msg.enabled);
        else if (msg.kind === "weekly-digest") setWeeklyDigest(msg.enabled);
        else if (msg.kind === "sound") {
          setSoundEnabled(msg.enabled);
          soundEngine.syncExternalEnabled(msg.enabled);
        } else if (msg.kind === "refresh-state") {
          void refreshAll({ full: false });
        }
      }),
    );
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      const now = Date.now();
      if (now - lastVisibleRefreshAtRef.current < VISIBILITY_REFRESH_COOLDOWN_MS) return;
      lastVisibleRefreshAtRef.current = now;
      void refreshAll();
    };
    document.addEventListener("visibilitychange", onVisible);
    return () => {
      active = false;
      document.removeEventListener("visibilitychange", onVisible);
      disposers.forEach((d) => d());
    };
  }, [bridge, refreshAll, refreshEvents, setGateStatus, setPurity, setSnapshot, showToast, surface]);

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
          broadcastShieldSync({ kind: "refresh-state" });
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

  const openAegis = useCallback(async (url?: string) => {
    setIsOpeningAegis(true);
    try {
      const res = await bridge.open_aegis({ url: url ?? "https://claude.ai/" });
      showToast(res.ok ? "已在 Aegis 浏览器中打开" : res.message || "打开 Aegis 失败");
      setAegisStatus(await bridge.get_aegis_status());
    } catch { showToast("打开 Aegis 失败"); }
    finally { setIsOpeningAegis(false); }
  }, [bridge, setAegisStatus, showToast]);

  const setOAuthTakeover = useCallback(async (enabled: boolean) => {
    try {
      setAegisStatus(await bridge.set_oauth_takeover({ enabled }));
      broadcastShieldSync({ kind: "refresh-state" });
      showToast(enabled ? "已开启 Aegis 登录接管" : "已关闭登录接管，链接将仅复制到剪贴板");
    } catch { showToast("更新登录接管状态失败"); }
  }, [bridge, setAegisStatus, showToast]);

  const ensureProtection = useCallback(async () => {
    try {
      await bridge.ensure_protection();
      await refreshAll({ full: true });
      broadcastShieldSync({ kind: "refresh-state" });
      showToast("Aegis 与保护闸门已就绪");
    } catch {
      showToast("自动部署保护失败");
    }
  }, [bridge, refreshAll, showToast]);

  const launchClaudeSafe = useCallback(async () => {
    if (checkingLaunchRef.current) return;
    checkingLaunchRef.current = true;
    setIsCheckingLaunch(true);
    try {
      const result = await runSafeLaunchCheck({
        bridge,
        cachedPurity: latestRef.current.purity,
        fallbackExpectedIp: latestRef.current.snapshot.expected_ip,
        onPurityUpdated: setPurity,
      });
      if (result.kind === "blocked") {
        if (bridge.isTauriRuntime()) {
          try {
            await bridge.window_open_launch_guard({ context: result.ctx });
            return;
          } catch (err) {
            console.warn("[shield] native LaunchGuard window unavailable, falling back inline:", err);
          }
        }
        setLaunchGuardContext(result.ctx);
        return;
      }
      showToast(result.message);
      await refreshAll();
    } catch {
      showToast("安全启动失败，请检查代理与出口配置");
    } finally {
      checkingLaunchRef.current = false;
      setIsCheckingLaunch(false);
    }
  }, [bridge, refreshAll, setPurity, showToast]);

  const forceLaunchClaude = useCallback(
    async (verifiedIP?: string): Promise<boolean> => {
      const clean = (ip?: string | null) =>
        ip && ip !== "..." && ip !== "无法连通" && ip !== "检测中..." && ip !== "未配置" ? ip : undefined;
      try {
        const outcome = await bridge.launch_desktop({
          skip_gate: true,
          verified_ip: clean(verifiedIP) ?? clean(latestRef.current.snapshot.proxy.ip),
        });
        setLaunchGuardContext(null);
        showToast(outcome.ok ? "已通过代理强制启动 Claude 桌面版" : outcome.message);
        await refreshAll();
        return outcome.ok;
      } catch {
        showToast("强制启动失败");
        return false;
      }
    },
    [bridge, refreshAll, showToast],
  );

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
      broadcastShieldSync({ kind: "refresh-state" });
    } catch {
      showToast("隐藏原版应用失败");
    }
  }, [bridge, refreshAll, showToast]);

  const toggleFirewall = useCallback(
    async (enable: boolean) => {
      setIsTogglingFirewall(true);
      try {
        const res = await bridge.toggle_firewall({
          enable,
          proxy_port: latestRef.current.snapshot.proxy_port,
        });
        setFirewallStatus(res.status);
        broadcastShieldSync({ kind: "refresh-state" });
        showToast(res.message);
      } catch {
        showToast("切换 WFP 系统级防泄露失败，请确认管理员授权");
      } finally {
        setIsTogglingFirewall(false);
      }
    },
    [bridge, setFirewallStatus, showToast],
  );

  const switchProfile = useCallback(
    async (id: string, thenOpen?: "desktop" | "aegis") => {
      setIsSwitchingSpace(true);
      setSwitchingTargetId(id);
      try {
        const out = await executeTransactionalSpaceSwitch(
          bridge,
          latestRef.current.profileStore?.active_profile_id,
          id,
        );
        showToast(out.message);
        await refreshAll({ full: true, resetPool: true });
        await refreshSelectorGroups();
        await refreshPurity(true);
        await refreshEvents();
        broadcastShieldSync({ kind: "refresh-state" });
        if (out.ok && thenOpen === "desktop") await launchClaudeSafe();
        if (out.ok && thenOpen === "aegis") await openAegis();
      } catch {
        showToast("切换身份空间失败");
      } finally {
        setIsSwitchingSpace(false);
        setSwitchingTargetId(null);
      }
    },
    [bridge, launchClaudeSafe, openAegis, refreshAll, refreshEvents, refreshPurity, refreshSelectorGroups, showToast],
  );

  const reconnectBoundNode = useCallback(async () => {
    const store = latestRef.current.profileStore;
    const active = store?.profiles.find((p) => p.id === store.active_profile_id);
    const group = active?.mihomo_group ?? preferredGroup ?? selectorGroups[0];
    const node = active?.mihomo_node;
    if (!group || !node) {
      showToast("当前空间尚未绑定固定节点，请先在身份空间中绑定");
      return;
    }
    setIsReconnectingNode(true);
    try {
      const ok = await switchMihomoSelection(bridge, group, node);
      if (ok) {
        showToast(`已切回绑定节点「${node}」，正在核验出口…`);
        await refreshAll({ full: true, resetPool: true });
        await refreshSelectorGroups();
      } else {
        showToast("切回绑定节点失败，请确认代理客户端运行中");
      }
    } catch {
      showToast("切回绑定节点失败，请确认代理客户端运行中");
    } finally {
      setIsReconnectingNode(false);
    }
  }, [bridge, preferredGroup, refreshAll, refreshSelectorGroups, selectorGroups, showToast]);

  const verifyGateNow = useCallback(async () => {
    setIsVerifyingGate(true);
    try {
      const st = await bridge.control_gate({ action: "verify_now", reason: null });
      setGateStatus(st);
      const cd = st.cooldown_remaining_secs ?? 0;
      showToast(st.mode === "open" ? "出口核验通过，已恢复放行" : cd > 0 ? `线路连续波动，防抖冷却中（剩余 ${cd} 秒）` : "出口尚未一致，保持关闭");
      await refreshAll({ resetPool: true, userInitiated: true });
      broadcastShieldSync({ kind: "refresh-state" });
    } catch (e) {
      showToast(typeof e === "string" ? e : "出口尚未通过核验，保持关闭");
    } finally { setIsVerifyingGate(false); }
  }, [bridge, refreshAll, setGateStatus, showToast]);

  const adoptCurrentExit = useCallback(async () => {
    setIsAdoptingExit(true);
    try {
      const out = await bridge.space_action({ action: "adopt_current" });
      setProfileStore(out.store);
      showToast(out.message);
      if (out.ok) {
        setPurityState(null);
        await refreshAll({ full: true, resetPool: true, userInitiated: true });
        void refreshPurity(true);
        broadcastShieldSync({ kind: "refresh-state" });
      }
      return out.ok;
    } catch (e) {
      showToast(typeof e === "string" ? e : "采用新出口失败");
      return false;
    } finally { setIsAdoptingExit(false); }
  }, [bridge, refreshAll, refreshPurity, setProfileStore, showToast]);

  const upsertProfile = useCallback(
    async (params: UpsertProfileParams) => {
      setIsMutatingProfile(true);
      try {
        const out = await bridge.upsert_profile(params);
        setProfileStore(out.store);
        if (out.ok) {
          showToast(out.message);
          await refreshAll({ full: true, resetPool: true });
          broadcastShieldSync({ kind: "refresh-state" });
        }
        return { ok: out.ok, message: out.message };
      } catch {
        return { ok: false, message: "保存空间失败，请重试" };
      } finally { setIsMutatingProfile(false); }
    },
    [bridge, refreshAll, setProfileStore, showToast],
  );

  const deleteProfile = useCallback(
    async (id: string) => {
      try {
        const out = await bridge.delete_profile({ id });
        setProfileStore(out.store);
        broadcastShieldSync({ kind: "refresh-state" });
        showToast(out.message);
        return { ok: out.ok, message: out.message };
      } catch {
        showToast("删除空间失败");
        return { ok: false, message: "删除空间失败" };
      }
    },
    [bridge, setProfileStore, showToast],
  );

  const runUninstall = useCallback(async () => {
    try {
      const rep = await bridge.run_uninstall();
      showToast(rep.ok ? "已一键还原全部系统改动" : rep.warnings[0] ?? "卸载还原遇到问题");
      await refreshAll();
      broadcastShieldSync({ kind: "refresh-state" });
    } catch {
      showToast("卸载还原失败");
    }
  }, [bridge, refreshAll, showToast]);

  const toggleAutoKillOnBreach = useCallback(() => {
    const next = !latestRef.current.autoKillOnBreach;
    setAutoKillOnBreach(next);
    writeStoredString(AUTO_KILL_KEY, String(next));
    broadcastShieldSync({ kind: "auto-kill", enabled: next });
    void bridge.set_auto_kill_on_breach({ enabled: next }).catch(() => undefined);
    showToast(next ? "已开启异常与唤醒自动保护" : "已关闭自动急停，仅保持断流拦截");
  }, [bridge, showToast]);

  const buildPrefParams = useCallback(
    (overrides: { hide_original?: boolean; autostart?: boolean; patrol?: boolean }) => {
      const store = latestRef.current.profileStore;
      const snap = latestRef.current.snapshot;
      const active = store?.profiles.find((p) => p.id === store.active_profile_id);
      return {
        expected_ip: active?.expected_ip ?? snap.expected_ip, proxy_port: active?.proxy_port ?? snap.proxy_port,
        target_tz: active?.target_tz ?? snap.target_tz, hide_original: overrides.hide_original ?? hideOriginal,
        autostart: overrides.autostart ?? loginAutoStart, patrol: overrides.patrol ?? dailyPatrol,
      };
    },
    [dailyPatrol, hideOriginal, loginAutoStart],
  );

  const toggleSetupPref = useCallback(
    async (key: "autostart" | "hide_original" | "patrol", current: boolean, setter: Dispatch<SetStateAction<boolean>>, onMsg: string, offMsg: string) => {
      const next = !current;
      setter(next);
      const ok = await applySetupPreferences(buildPrefParams({ [key]: next }), next ? onMsg : offMsg);
      if (!ok) setter(!next);
    },
    [applySetupPreferences, buildPrefParams],
  );

  const toggleLoginAutoStart = useCallback(
    () => toggleSetupPref("autostart", loginAutoStart, setLoginAutoStart, "已开启开机自启与后台守护", "已关闭开机自动启动"),
    [loginAutoStart, toggleSetupPref],
  );
  const toggleHideOriginal = useCallback(
    () => toggleSetupPref("hide_original", hideOriginal, setHideOriginal, "已开启隐藏原版 Claude 快捷方式", "已关闭自动隐藏原版"),
    [hideOriginal, toggleSetupPref],
  );
  const toggleDailyPatrol = useCallback(
    () => toggleSetupPref("patrol", dailyPatrol, setDailyPatrol, "已开启每日 09:30 自动巡检", "已关闭每日自动巡检"),
    [dailyPatrol, toggleSetupPref],
  );

  const toggleWeeklyDigest = useCallback(() => {
    const next = !latestRef.current.weeklyDigest;
    setWeeklyDigest(next);
    writeStoredString(WEEKLY_DIGEST_KEY, String(next));
    broadcastShieldSync({ kind: "weekly-digest", enabled: next });
  }, []);

  const toggleSoundEnabled = useCallback(() => {
    const next = !latestRef.current.soundEnabled;
    setSoundEnabled(next);
    soundEngine.setEnabled(next);
    broadcastShieldSync({ kind: "sound", enabled: next });
  }, []);

  const completeOnboarding = useCallback(() => {
    setShowOnboarding(false);
    setIsFirstRun(false);
    setSection("radar");
    void refreshAll({ full: true, resetPool: true });
    void refreshPurity(true);
  }, [refreshAll, refreshPurity]);

  const dismissFirewallReminder = useCallback(() => setDismissedFirewallReminder(true), []);

  const value: ShieldContextValue = useMemo(
    () => ({
      snapshot, purity, profileStore, aegisStatus, gateStatus, firewallStatus, wslStatus,
      events, weeklySummary, eventsLoaded, serialFormatted, equippedCardLevel, equipCardLevel,
      section, setSection, isFirstRun, showOnboarding, setShowOnboarding, completeOnboarding,
      theme, setTheme, networkPhase, toastMessage, showToast, isRefreshing, isAuditing,
      isOpeningAegis, isCheckingLaunch, isTogglingFirewall, isSwitchingSpace, switchingTargetId,
      isReconnectingNode, isMutatingProfile, isVerifyingGate, isAdoptingExit, verifiedAtMap,
      autoKillOnBreach, toggleAutoKillOnBreach,
      loginAutoStart, toggleLoginAutoStart, hideOriginal, toggleHideOriginal, dailyPatrol,
      toggleDailyPatrol, weeklyDigest, toggleWeeklyDigest, soundEnabled, toggleSoundEnabled,
      ...mihomoNodes, ...updater, installUpdate, ...usageGuard, dismissedFirewallReminder,
      dismissFirewallReminder, launchGuardContext, setLaunchGuardContext, refreshAll, refreshPurity,
      refreshEvents, openAegis, setOAuthTakeover, ensureProtection, launchClaudeSafe, forceLaunchClaude,
      emergencyKillClaude, hideOriginalNow, toggleFirewall, switchProfile, reconnectBoundNode,
      verifyGateNow, adoptCurrentExit, upsertProfile, deleteProfile, runUninstall, applySetupPreferences,
    }),
    [
      snapshot, purity, profileStore, aegisStatus, gateStatus, firewallStatus, wslStatus,
      events, weeklySummary, eventsLoaded, serialFormatted, equippedCardLevel,
      equipCardLevel, section, isFirstRun, showOnboarding, completeOnboarding, theme, setTheme,
      networkPhase, toastMessage, showToast, isRefreshing, isAuditing, isOpeningAegis,
      isCheckingLaunch, isTogglingFirewall, isSwitchingSpace, switchingTargetId,
      isReconnectingNode, isMutatingProfile, isVerifyingGate, isAdoptingExit, verifiedAtMap, autoKillOnBreach,
      toggleAutoKillOnBreach, loginAutoStart, toggleLoginAutoStart, hideOriginal,
      toggleHideOriginal, dailyPatrol, toggleDailyPatrol, weeklyDigest, toggleWeeklyDigest,
      soundEnabled, toggleSoundEnabled, mihomoNodes, updater, installUpdate, usageGuard,
      dismissedFirewallReminder, dismissFirewallReminder, launchGuardContext, refreshAll,
      refreshPurity, refreshEvents, openAegis, setOAuthTakeover, ensureProtection,
      launchClaudeSafe, forceLaunchClaude, emergencyKillClaude, hideOriginalNow,
      toggleFirewall, switchProfile, reconnectBoundNode, verifyGateNow, adoptCurrentExit,
      upsertProfile, deleteProfile, runUninstall, applySetupPreferences,
    ],
  );

  return <ShieldContext.Provider value={value}>{children}</ShieldContext.Provider>;
}
