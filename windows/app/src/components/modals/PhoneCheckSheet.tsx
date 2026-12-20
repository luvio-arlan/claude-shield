import { useEffect, useRef, useState } from "react";
import QRCode from "qrcode";
import { AlertTriangle, CheckCircle2, Clock, HelpCircle, Loader2, RefreshCw, Smartphone, WifiOff } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import type { PhoneCheckItem, PhoneCheckResult, PhoneCheckSession, ShieldTone } from "@/types/core";
import {
  ShieldChip,
  ShieldCloseButton,
  ShieldEmptyState,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
} from "@/components/ui/ShieldPrimitives";
import { ShieldRiskBadge, ShieldScoreRing } from "@/components/ui/RiskScaleViews";
import { riskToneToShieldTone, toneBorderVar, toneColorVar, toneSoftBgVar, useModalDismiss } from "@/components/ui/toneStyles";

function formatMmSs(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function itemTone(status: string): ShieldTone {
  if (status === "pass") return "good";
  if (status === "warn") return "warn";
  if (status === "fail") return "danger";
  return "neutral";
}

function itemTrailing(item: PhoneCheckItem): string {
  if (item.penalty > 0) return `−${item.penalty} 分`;
  if (item.status === "pass") return "通过";
  if (item.status === "fail") return "红线";
  if (item.status === "unknown") return "无法检测";
  return "注意";
}

export function PhoneCheckSheet({ onClose }: { onClose: () => void }) {
  const bridge = getShieldBridge();
  const [session, setSession] = useState<PhoneCheckSession | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [remaining, setRemaining] = useState(0);
  const mountedRef = useRef(true);
  const sessionGenRef = useRef(0);

  const startSession = async () => {
    const gen = ++sessionGenRef.current;
    setSession(null);
    setRemaining(0);
    try {
      const s = await bridge.start_phone_check();
      if (!mountedRef.current || sessionGenRef.current !== gen) return;
      setSession(s);
      setRemaining(s.remaining_secs);
    } catch {
      if (!mountedRef.current || sessionGenRef.current !== gen) return;
      setSession({
        phase: "error",
        url: null,
        expires_at: 0,
        remaining_secs: 0,
        error: "无法启动手机体检，请检查网络连接后重试",
        result: null,
      });
    }
  };

  useEffect(() => {
    mountedRef.current = true;
    soundEngine.play("sheetOpen");
    void startSession();
    return () => {
      mountedRef.current = false;
      sessionGenRef.current += 1;
      void bridge.stop_phone_check().catch((err) => console.warn("[phone-check] stop failed:", err));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  useEffect(() => {
    if (!session?.url) {
      setQrDataUrl(null);
      return;
    }
    let cancelled = false;
    void QRCode.toDataURL(session.url, { width: 200, margin: 1 })
      .then((url) => {
        if (!cancelled) setQrDataUrl(url);
      })
      .catch(() => {
        if (!cancelled) setQrDataUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [session?.url]);

  const phase = session?.phase ?? "starting";

  useEffect(() => {
    if (phase !== "waiting" && phase !== "checking") return;
    let cancelled = false;
    let timer: number | null = null;
    const gen = sessionGenRef.current;

    const poll = async () => {
      try {
        const next = await bridge.get_phone_check_status();
        if (cancelled || !mountedRef.current || sessionGenRef.current !== gen) return;
        setSession(next);
        setRemaining(next.remaining_secs);
        if (next.phase !== "waiting" && next.phase !== "checking") return;
      } catch (err) {
        console.warn("[phone-check] poll failed:", err);
      }
      if (!cancelled && mountedRef.current && sessionGenRef.current === gen) {
        timer = window.setTimeout(() => void poll(), 1000);
      }
    };

    timer = window.setTimeout(() => void poll(), 1000);
    return () => {
      cancelled = true;
      if (timer !== null) window.clearTimeout(timer);
    };
  }, [bridge, phase]);

  const handleClose = () => {
    soundEngine.play("sheetClose");
    onClose();
  };
  const modalBackdrop = useModalDismiss(true, handleClose);

  const renderResult = (r: PhoneCheckResult) => {
    const tone = riskToneToShieldTone(r.level.tone);
    const issues = r.items.filter((i) => i.status === "warn" || i.status === "fail");
    const passed = r.items.filter((i) => i.status === "pass");
    const unknown = r.items.filter((i) => !["pass", "warn", "fail"].includes(i.status));
    const same = Boolean(r.phone_ip && r.phone_ip === r.mac_ip);
    const sameCountry = Boolean(r.phone_country && r.phone_country === r.mac_country);
    const compTone: ShieldTone = same || sameCountry ? "good" : !r.phone_ip || !r.mac_ip ? "neutral" : "danger";

    return (
      <div className="space-y-4">
        <div
          className="flex items-center gap-5 rounded-[18px] border p-5"
          style={{ background: toneSoftBgVar(tone), borderColor: toneBorderVar(tone) }}
        >
          <ShieldScoreRing score={r.score} level={r.level} size={96} />
          <div className="min-w-0 flex-1 space-y-2">
            <ShieldRiskBadge level={r.level} />
            <div className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              {r.level.headline}
            </div>
            <div className="flex flex-wrap items-center gap-2 text-[12px]">
              <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                手机 {[r.phone_ip ?? "未知", r.phone_country].filter(Boolean).join(" · ")}
              </span>
              <ShieldChip
                text={same ? "同一出口" : sameCountry ? "同一地区" : !r.phone_ip || !r.mac_ip ? "无法比对" : "不同国家"}
                tone={compTone}
              />
              <span className="font-mono-num" style={{ color: "var(--ink-primary)" }}>
                电脑 {[r.mac_ip ?? "未知", r.mac_country].filter(Boolean).join(" · ")}
              </span>
            </div>
          </div>
        </div>

        <div className="max-h-[280px] space-y-3 overflow-y-auto pr-1">
          {issues.length === 0 ? (
            <div className="flex items-center gap-2 text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              <CheckCircle2 className="h-4 w-4" style={{ color: "var(--safe-green)" }} />
              没有需要处理的问题
            </div>
          ) : (
            <div className="space-y-2">
              <div className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                需要处理 ({issues.length})
              </div>
              {issues.map((it) => {
                const itTone = itemTone(it.status);
                return (
                  <div
                    key={it.key}
                    className="flex items-start gap-3 rounded-[14px] border px-3.5 py-2.5"
                    style={{ background: toneSoftBgVar(itTone), borderColor: toneBorderVar(itTone) }}
                  >
                    <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" style={{ color: toneColorVar(itTone) }} />
                    <div className="min-w-0 flex-1">
                      <div className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                        {it.title}
                      </div>
                      <div className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
                        {it.detail}
                      </div>
                    </div>
                    <ShieldChip text={itemTrailing(it)} tone={itTone} />
                  </div>
                );
              })}
            </div>
          )}

          {passed.length > 0 && (
            <div className="space-y-2">
              <div className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                已通过 ({passed.length})
              </div>
              <div className="grid grid-cols-3 gap-2">
                {passed.map((it) => (
                  <div
                    key={it.key}
                    className="rounded-[12px] p-2.5"
                    style={{ background: "var(--recessed-tray)" }}
                  >
                    <div className="flex items-center gap-1.5 text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                      <CheckCircle2 className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--safe-green)" }} />
                      <span className="truncate">{it.title}</span>
                    </div>
                    <div className="mt-0.5 truncate text-[11px]" style={{ color: "var(--subtle-label)" }}>
                      {it.detail}
                    </div>
                  </div>
                ))}
              </div>
            </div>
          )}

          {unknown.length > 0 && (
            <div className="space-y-2">
              <div className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                未能检测 ({unknown.length})
              </div>
              {unknown.map((it) => (
                <div
                  key={it.key}
                  className="flex items-center gap-2.5 rounded-[12px] border border-dashed px-3 py-2 text-[12px]"
                  style={{ borderColor: "var(--card-border)" }}
                >
                  <HelpCircle className="h-3.5 w-3.5 shrink-0" style={{ color: "var(--subtle-label)" }} />
                  <span className="font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {it.title}
                  </span>
                  <span className="truncate" style={{ color: "var(--label-color)" }}>
                    {it.detail}
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between gap-2 pt-1">
          <span className="inline-flex items-center gap-1.5 text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
            <Smartphone className="h-3.5 w-3.5" />
            修改建议和推荐设置已同步显示在手机页面上
          </span>
          <div className="flex items-center gap-2">
            <ShieldSecondaryButton
              title="再测一次"
              icon={<RefreshCw className="h-3.5 w-3.5" />}
              height={34}
              onClick={() => void startSession()}
            />
            <ShieldPrimaryButton title="完成" height={34} onClick={handleClose} />
          </div>
        </div>
      </div>
    );
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="给手机体检"
      className="fixed inset-0 flex items-center justify-center p-6"
      style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
      {...modalBackdrop}
    >
      <div
        className="animate-condense-in max-h-[88vh] w-full max-w-[740px] space-y-5 overflow-y-auto rounded-[22px] border p-6"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--modal-shadow)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-3">
          <span
            className="flex h-9 w-9 items-center justify-center rounded-[10px]"
            style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
          >
            <Smartphone className="h-4.5 w-4.5" />
          </span>
          <div className="min-w-0 flex-1">
            <h2 className="text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              给手机体检
            </h2>
            <p className="text-[12px]" style={{ color: "var(--label-color)" }}>
              检查手机的出口是否与电脑一致、有没有泄露
            </p>
          </div>
          <ShieldCloseButton onClick={handleClose} ariaLabel="关闭并停止手机体检页" />
        </div>

        {phase === "waiting" && (
          <div className="flex flex-col gap-5 sm:flex-row">
            <div
              className="flex h-[216px] w-[216px] shrink-0 items-center justify-center rounded-[16px] border p-3"
              style={{ background: "var(--qr-surface)", borderColor: "var(--card-border)" }}
            >
              {qrDataUrl ? (
                <img src={qrDataUrl} alt="手机体检二维码" className="h-full w-full object-contain" />
              ) : (
                <Loader2 className="h-6 w-6 animate-spin" style={{ color: "var(--subtle-label)" }} />
              )}
            </div>
            <div className="flex flex-1 flex-col justify-center space-y-3">
              {[
                "让手机连上与这台电脑相同的 Wi-Fi",
                "用手机相机扫描左侧二维码",
                "在打开的页面停留约 10 秒，结果会同时显示在这里",
              ].map((step, i) => (
                <div key={step} className="flex items-center gap-2.5 text-[13px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  <span
                    className="flex h-5 w-5 shrink-0 items-center justify-center rounded-full text-[11px] font-bold"
                    style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
                  >
                    {i + 1}
                  </span>
                  <span>{step}</span>
                </div>
              ))}
              <div className="flex items-center gap-2 pt-1">
                <Loader2 className="h-3.5 w-3.5 animate-spin" style={{ color: "var(--titanium-accent)" }} />
                <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                  等待手机扫码…
                </span>
                <ShieldChip
                  text={`${formatMmSs(remaining)} 后失效`}
                  icon={<Clock className="h-3 w-3" />}
                  tone={remaining < 60 ? "warn" : "neutral"}
                />
              </div>
              <p className="text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
                当前为局域网直连模式：若 Wi-Fi 开启设备隔离或未放行局域网访问，手机可能打不开；Windows 防火墙询问时请选择“允许”。
              </p>
            </div>
          </div>
        )}

        {phase === "checking" && (
          <div className="flex items-center gap-3 py-8">
            <Loader2 className="h-5 w-5 animate-spin" style={{ color: "var(--titanium-accent)" }} />
            <div>
              <div className="text-[14px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                手机已连接，正在分析…
              </div>
              <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
                正在查询手机出口的纯净度，通常不超过 15 秒
              </div>
            </div>
          </div>
        )}

        {phase === "done" && session?.result && renderResult(session.result)}

        {phase === "expired" && (
          <ShieldEmptyState
            icon={<Clock className="h-5 w-5" />}
            title="二维码已过期"
            detail="为了安全，体检页只开放 5 分钟。重新生成一个即可。"
            actionTitle="重新生成二维码"
            onAction={() => void startSession()}
          />
        )}

        {phase === "error" && (
          <ShieldEmptyState
            icon={<WifiOff className="h-5 w-5" />}
            title="暂时无法开始"
            detail={session?.error ?? "请检查网络连接后重试"}
            actionTitle="重新生成二维码"
            onAction={() => void startSession()}
          />
        )}

        {phase === "starting" && (
          <div className="flex items-center gap-3 py-8">
            <Loader2 className="h-5 w-5 animate-spin" style={{ color: "var(--titanium-accent)" }} />
            <div>
              <div className="text-[14px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                正在准备体检页…
              </div>
              <div className="text-[12px]" style={{ color: "var(--label-color)" }}>
                正在创建一次性加密体检通道，5 分钟后自动销毁
              </div>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
