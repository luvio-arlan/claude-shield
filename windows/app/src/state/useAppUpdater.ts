import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ShieldBridge } from "@/bridge/types";
import { APP_SHORT_VERSION } from "@/types/core";
import type {
  AppUpdateInfo,
  AppUpdateProgressEvent,
  UpdatePhase,
} from "@/types/core";
import { openTrustedGitHubUrl } from "./trustedUrl";

const AUTO_UPDATE_CHECK_INTERVAL_MS = 6 * 3600 * 1000;
const LAUNCH_UPDATE_CHECK_INTERVAL_MS = 15 * 60 * 1000;
export const SETTINGS_OPEN_RECHECK_INTERVAL_MS = 3600 * 1000;
const SILENT_RETRY_COOLDOWN_MS = 10 * 60 * 1000;
const UP_TO_DATE_RESET_MS = 10_000;
const LAST_CHECK_KEY = "claude-shield.last-update-check-at";

function storedLastCheck() {
  try {
    const value = Number(localStorage.getItem(LAST_CHECK_KEY));
    return value > 0 && value <= Date.now() ? value : null;
  } catch {
    return null;
  }
}

function relativeTime(timestamp: number) {
  const minutes = Math.floor((Date.now() - timestamp) / 60_000);
  if (minutes < 1) return "刚刚";
  if (minutes < 60) return `${minutes} 分钟前`;
  if (minutes < 1440) return `${Math.floor(minutes / 60)} 小时前`;
  return `${Math.floor(minutes / 1440)} 天前`;
}

function isVersionNewer(remote: string, local: string): boolean {
  const parse = (raw: string) =>
    (raw.trim().replace(/^v/i, "").split(/[-+]/)[0] ?? "").split(".").map((n) => Number(n) || 0);
  const r = parse(remote);
  const l = parse(local);
  const len = Math.max(r.length, l.length);
  for (let i = 0; i < len; i += 1) {
    const rv = r[i] ?? 0;
    const lv = l[i] ?? 0;
    if (rv !== lv) return rv > lv;
  }
  return false;
}

const PREVIEW_UPDATE_INFO: AppUpdateInfo = {
  version: "5.1.0",
  tag_name: "v5.1.0",
  notes_summary: "更新期间防护网关与规则持续运行，Claude 不会中断",
  html_url: "https://github.com/luvio-arlan/claude-shield/releases/latest",
  download_url: null,
};

function isUpdatePreviewRequested(isTauriRuntime: boolean): boolean {
  if (isTauriRuntime || typeof window === "undefined") return false;
  try {
    const search = new URLSearchParams(window.location.search);
    if (search.get("preview") === "update") return true;
    const hash = window.location.hash;
    const hashQuery = hash.includes("?") ? hash.slice(hash.indexOf("?")) : "";
    return new URLSearchParams(hashQuery).get("preview") === "update";
  } catch {
    return false;
  }
}

export function useAppUpdater(
  bridge: ShieldBridge,
  showToast: (msg: string) => void,
  autoCheckEnabled = true,
) {
  const updatePreviewMode = useMemo(
    () => import.meta.env.DEV && isUpdatePreviewRequested(bridge.isTauriRuntime()),
    [bridge],
  );
  const [updatePhase, setUpdatePhase] = useState<UpdatePhase>(() =>
    updatePreviewMode
      ? { kind: "downloading", info: PREVIEW_UPDATE_INFO, progress: 0.6 }
      : { kind: "idle" },
  );
  const [availableUpdate, setAvailableUpdate] = useState<AppUpdateInfo | null>(() =>
    updatePreviewMode ? PREVIEW_UPDATE_INFO : null,
  );
  const [dismissedUpdateVersion, setDismissedUpdateVersion] = useState<string | null>(null);
  const [updateOverlayOpen, setUpdateOverlayOpen] = useState<boolean>(updatePreviewMode);
  const installing = useRef(false);
  const activeUpdateInfoRef = useRef<AppUpdateInfo | null>(
    updatePreviewMode ? PREVIEW_UPDATE_INFO : null,
  );

  useEffect(() => {
    let active = true;
    let dispose: (() => void) | null = null;
    void bridge
      .subscribe<AppUpdateProgressEvent>("app-update-progress", (payload) => {
        if (!active) return;
        if (!installing.current) {
          installing.current = true;
        }
        const info: AppUpdateInfo = activeUpdateInfoRef.current ?? {
          version: APP_SHORT_VERSION,
          tag_name: "新版本",
          notes_summary: payload.stage || "更新期间防护网关持续运行",
          html_url: "https://github.com/luvio-arlan/claude-shield/releases/latest",
          download_url: null,
        };
        activeUpdateInfoRef.current = info;
        const clamped = Math.max(
          0,
          Math.min(1, Number.isFinite(payload.progress) ? payload.progress : 0),
        );
        if (payload.phase === "installing") {
          setUpdatePhase({
            kind: "installing",
            info,
            stage: payload.stage || "正在校验签名并启动安装程序…",
          });
        } else {
          setUpdatePhase({
            kind: "downloading",
            info,
            progress: clamped,
            stage: payload.stage,
          });
        }
      })
      .then((unsub) => {
        if (active) {
          dispose = unsub;
        } else {
          unsub();
        }
      })
      .catch((err) => {
        console.warn("[updater] subscribe failed:", err);
      });
    return () => {
      active = false;
      dispose?.();
    };
  }, [bridge]);

  useEffect(() => {
    if (!import.meta.env.DEV || !updatePreviewMode || !updateOverlayOpen) return;
    let pct = 0.12;
    setUpdatePhase({ kind: "downloading", info: PREVIEW_UPDATE_INFO, progress: pct });
    const timer = window.setInterval(() => {
      pct = pct >= 0.96 ? 0.12 : Math.min(1, Number((pct + 0.04).toFixed(2)));
      setUpdatePhase({ kind: "downloading", info: PREVIEW_UPDATE_INFO, progress: pct });
    }, 420);
    return () => {
      window.clearInterval(timer);
    };
  }, [updatePreviewMode, updateOverlayOpen]);

  const [lastUpdateCheckAt, setLastUpdateCheckAt] = useState(storedLastCheck);
  const lastSuccess = useRef(lastUpdateCheckAt);
  const lastAttempt = useRef(-Infinity);
  const operation = useRef(0);
  const busy = useRef(false);
  const isSilentCheckInFlight = useRef(false);
  const reset = useRef<number | undefined>(undefined);
  const deferred = useRef<number | undefined>(undefined);
  const installGrace = useRef<number | undefined>(undefined);
  const checkForUpdates = useCallback(async (manual = true) => {
    if (busy.current || updatePreviewMode || (!manual && isSilentCheckInFlight.current)) return;
    const prev = activeUpdateInfoRef.current;
    const id = ++operation.current;
    lastAttempt.current = Date.now();
    window.clearTimeout(reset.current);
    if (manual) {
      busy.current = true;
      setUpdatePhase({ kind: "checking" });
    } else {
      isSilentCheckInFlight.current = true;
    }
    try {
      const info = await bridge.check_app_update();
      if (id !== operation.current) return;
      const now = Date.now();
      lastSuccess.current = now;
      setLastUpdateCheckAt(now);
      try {
        localStorage.setItem(LAST_CHECK_KEY, String(now));
      } catch (err) {
        console.warn("[updater] persist lastCheck failed:", err);
      }
      activeUpdateInfoRef.current = info;
      setAvailableUpdate(info);
      if (info) {
        const advanced = prev ? isVersionNewer(info.version, prev.version) : false;
        setUpdatePhase({ kind: "available", info });
        if (manual || advanced) setDismissedUpdateVersion(null);
        if (manual) {
          showToast(
            advanced
              ? `已刷新至最新版本 ${info.tag_name}`
              : prev?.tag_name === info.tag_name
                ? `已是最新可更新版本 ${info.tag_name}`
                : `发现新版本 ${info.tag_name}`,
          );
        }
      } else if (manual) {
        setUpdatePhase({ kind: "upToDate" });
        showToast(`当前已是最新版本 ${APP_SHORT_VERSION}`);
        reset.current = window.setTimeout(() => {
          setUpdatePhase((phase) => phase.kind === "upToDate" ? { kind: "idle" } : phase);
        }, UP_TO_DATE_RESET_MS);
      } else {
        setUpdatePhase({ kind: "idle" });
      }
    } catch {
      if (manual && id === operation.current) {
        const message = "无法连接更新服务，请检查网络";
        setUpdatePhase(prev ? { kind: "available", info: prev } : { kind: "failed", message });
        showToast(message);
      }
    } finally {
      if (id === operation.current && manual) busy.current = false;
      if (!manual) isSilentCheckInFlight.current = false;
    }
  }, [bridge, showToast, updatePreviewMode]);

  const checkForUpdatesIfStale = useCallback((minIntervalMs = AUTO_UPDATE_CHECK_INTERVAL_MS, delayMs = 0) => {
    if (!bridge.isTauriRuntime() || updatePreviewMode) return;
    const run = async () => {
      const now = Date.now();
      if (busy.current || isSilentCheckInFlight.current || now - lastAttempt.current < SILENT_RETRY_COOLDOWN_MS) return;
      const last = lastSuccess.current;
      if (!last || now - last >= minIntervalMs) await checkForUpdates(false);
    };
    if (delayMs) {
      window.clearTimeout(deferred.current);
      deferred.current = window.setTimeout(run, delayMs);
    } else run();
  }, [bridge, checkForUpdates, updatePreviewMode]);

  useEffect(() => {
    if (!autoCheckEnabled || !bridge.isTauriRuntime() || updatePreviewMode) return;
    let triggeredByQuery = false;
    try {
      const url = new URL(window.location.href);
      if (url.searchParams.get("checkUpdate") === "1") {
        triggeredByQuery = true;
        url.searchParams.delete("checkUpdate");
        window.history.replaceState(null, "", url.toString());
      }
    } catch (err) {
      console.debug("[updater] checkUpdate query parse skipped:", err);
    }
    if (triggeredByQuery) {
      void checkForUpdates(true);
    } else {
      checkForUpdatesIfStale(LAUNCH_UPDATE_CHECK_INTERVAL_MS, 3000);
    }
    const timer = window.setInterval(
      () => checkForUpdatesIfStale(AUTO_UPDATE_CHECK_INTERVAL_MS - 30_000),
      AUTO_UPDATE_CHECK_INTERVAL_MS,
    );
    let active = true;
    const catchUp = () => {
      if (active) checkForUpdatesIfStale(AUTO_UPDATE_CHECK_INTERVAL_MS, 4000);
    };
    const listeners: Array<() => void> = [];
    const listen = async (event: string, handler: () => void) => {
      try {
        const dispose = await bridge.subscribe(event, handler);
        if (active) listeners.push(dispose);
        else dispose();
      } catch (err) {
        console.warn("[updater] subscription failed:", err);
      }
    };
    void listen("system-woke", catchUp);
    void listen("network-reconnected", catchUp);
    void listen("check-updates-now", () => {
      if (active) void checkForUpdates(true);
    });
    window.addEventListener("online", catchUp);
    return () => {
      active = false;
      window.clearTimeout(deferred.current);
      window.clearInterval(timer);
      window.removeEventListener("online", catchUp);
      listeners.forEach((dispose) => dispose());
    };
  }, [autoCheckEnabled, bridge, checkForUpdates, checkForUpdatesIfStale, updatePreviewMode]);

  useEffect(() => () => {
    operation.current++;
    window.clearTimeout(deferred.current);
    window.clearTimeout(reset.current);
    window.clearTimeout(installGrace.current);
  }, []);

  const installUpdate = useCallback(
    async (info: AppUpdateInfo) => {
      if (busy.current) return;
      window.clearTimeout(installGrace.current);
      busy.current = true;
      ++operation.current;
      installing.current = true;
      let target = info;
      activeUpdateInfoRef.current = target;
      setAvailableUpdate(target);
      setUpdateOverlayOpen(true);
      setUpdatePhase({
        kind: "downloading",
        info: target,
        progress: 0.0,
        stage: "正在核对最新版本并连接下载服务器…",
      });
      try {
        const latest = await bridge.check_app_update();
        if (latest === null) {
          installing.current = false;
          busy.current = false;
          activeUpdateInfoRef.current = null;
          setAvailableUpdate(null);
          setUpdateOverlayOpen(false);
          setUpdatePhase({ kind: "upToDate" });
          showToast(`当前已是最新版本 ${APP_SHORT_VERSION}`);
          reset.current = window.setTimeout(() => {
            setUpdatePhase((phase) => phase.kind === "upToDate" ? { kind: "idle" } : phase);
          }, UP_TO_DATE_RESET_MS);
          return;
        }
        if (latest.tag_name === info.tag_name || isVersionNewer(latest.version, info.version)) {
          target = latest;
          activeUpdateInfoRef.current = latest;
          setAvailableUpdate(latest);
          setDismissedUpdateVersion(null);
          setUpdatePhase({
            kind: "downloading",
            info: latest,
            progress: 0.0,
            stage: `正在获取 ${latest.tag_name} 的安装信息…`,
          });
        }
      } catch (err) {
        console.warn("[updater] pre-install refresh failed, using cached release:", err);
      }
      if (!target.download_url) {
        installing.current = false;
        busy.current = false;
        setUpdateOverlayOpen(false);
        setUpdatePhase({ kind: "available", info: target });
        openTrustedGitHubUrl(target.html_url);
        return;
      }
      try {
        const res = await bridge.install_app_update({ info: target });
        if (res.ok) {
          setUpdatePhase({ kind: "installing", info: target, stage: res.message });
          showToast(res.message);
          installGrace.current = window.setTimeout(() => {
            installing.current = false;
            busy.current = false;
            setUpdatePhase((cur) =>
              cur.kind === "installing" ? { kind: "available", info: target } : cur,
            );
          }, 15_000);
        } else {
          installing.current = false;
          busy.current = false;
          setUpdatePhase({ kind: "failed", message: res.message });
        }
      } catch (err) {
        installing.current = false;
        busy.current = false;
        const msg =
          typeof err === "string" && err.trim().length > 0
            ? err
            : err instanceof Error && err.message
              ? err.message
              : "更新安装失败，请稍后重试";
        setUpdatePhase({ kind: "failed", message: msg });
      }
    },
    [bridge, showToast],
  );

  const formattedLastUpdateCheck = lastUpdateCheckAt ? relativeTime(lastUpdateCheckAt) : null;
  const updateCheckHelpText = updatePhase.kind === "installing" || updatePhase.kind === "downloading"
    ? "点击查看实时更新进度"
    : availableUpdate ? `点击下载并安全升级至 ${availableUpdate.tag_name}`
    : `每 6 小时自动检查更新${formattedLastUpdateCheck ? ` · 上次检查：${formattedLastUpdateCheck}` : ""}，点击立即检查`;

  const dismissUpdateError = useCallback(() => {
    setUpdatePhase((phase) => (phase.kind === "failed" ? { kind: "idle" } : phase));
  }, []);

  return useMemo(
    () => ({
      lastUpdateCheckAt,
      formattedLastUpdateCheck,
      updateCheckHelpText,
      checkForUpdatesIfStale,
      dismissUpdateError,
      updatePhase,
      availableUpdate,
      dismissedUpdateVersion,
      updateOverlayOpen,
      setUpdateOverlayOpen,
      updatePreviewMode,
      checkForUpdates,
      installUpdate,
      dismissUpdateBanner: setDismissedUpdateVersion,
    }),
    [
      lastUpdateCheckAt,
      formattedLastUpdateCheck,
      updateCheckHelpText,
      checkForUpdatesIfStale,
      dismissUpdateError,
      updatePhase,
      availableUpdate,
      dismissedUpdateVersion,
      updateOverlayOpen,
      updatePreviewMode,
      checkForUpdates,
      installUpdate,
    ],
  );
}
