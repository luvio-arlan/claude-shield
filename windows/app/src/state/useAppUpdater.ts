import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { ShieldBridge } from "@/bridge/types";
import type {
  AppUpdateInfo,
  AppUpdateProgressEvent,
  UpdatePhase,
} from "@/types/core";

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
) {
  const updatePreviewMode = useMemo(
    () => isUpdatePreviewRequested(bridge.isTauriRuntime()),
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
  const activeUpdateInfoRef = useRef<AppUpdateInfo | null>(
    updatePreviewMode ? PREVIEW_UPDATE_INFO : null,
  );

  useEffect(() => {
    let active = true;
    let dispose: (() => void) | null = null;
    void bridge
      .subscribe<AppUpdateProgressEvent>("app-update-progress", (payload) => {
        if (!active) return;
        const info = activeUpdateInfoRef.current;
        if (!info) return;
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
      });
    return () => {
      active = false;
      dispose?.();
    };
  }, [bridge]);

  useEffect(() => {
    if (!updatePreviewMode || !updateOverlayOpen) return;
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

  const checkForUpdates = useCallback(async () => {
    setUpdatePhase({ kind: "checking" });
    try {
      const info = await bridge.check_app_update();
      if (info) {
        activeUpdateInfoRef.current = info;
        setAvailableUpdate(info);
        setUpdatePhase({ kind: "available", info });
      } else {
        setAvailableUpdate(null);
        setUpdatePhase({ kind: "upToDate" });
      }
    } catch {
      setUpdatePhase({ kind: "failed", message: "无法连接更新服务，请检查网络" });
    }
  }, [bridge]);

  const installUpdate = useCallback(
    async (info: AppUpdateInfo) => {
      activeUpdateInfoRef.current = info;
      setAvailableUpdate(info);
      setUpdateOverlayOpen(true);
      setUpdatePhase({
        kind: "downloading",
        info,
        progress: 0.0,
        stage: "正在连接下载服务器…",
      });
      try {
        const res = await bridge.install_app_update({ info });
        if (res.ok) {
          setUpdatePhase({ kind: "installing", info, stage: res.message });
          showToast(res.message);
        } else {
          setUpdatePhase({ kind: "failed", message: res.message });
        }
      } catch (err) {
        const msg = err instanceof Error && err.message ? err.message : "更新安装失败，请稍后重试";
        setUpdatePhase({ kind: "failed", message: msg });
      }
    },
    [bridge, showToast],
  );

  return {
    updatePhase,
    availableUpdate,
    dismissedUpdateVersion,
    updateOverlayOpen,
    setUpdateOverlayOpen,
    updatePreviewMode,
    checkForUpdates,
    installUpdate,
    dismissUpdateBanner: setDismissedUpdateVersion,
  };
}
