import { AlertTriangle, ExternalLink, Globe, Layers, RefreshCw, Shield, ShieldOff, UserSquare2, Zap } from "lucide-react";
import { useShield } from "@/state/useShield";
import { cityFromTimezone, formatProxyModeName, type ShieldTone } from "@/types/core";
import { AEGIS_SLOGAN, AegisEmblem } from "@/components/ui/AegisEmblem";
import {
  ShieldCard,
  ShieldChip,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldStatusLine,
  ShieldSwitch,
} from "@/components/ui/ShieldPrimitives";

export function DashboardBrowserSection() {
  const shield = useShield();
  const aegis = shield.aegisStatus;
  const city = aegis ? cityFromTimezone(aegis.identity.timezone) : "出口地区";
  const profileName = aegis?.identity.profile_name ?? "主力身份";
  const normalizedMode = aegis?.proxy_mode?.trim().toLowerCase() ?? "";
  const isNonGlobal = Boolean(normalizedMode && normalizedMode !== "global");
  const isDirect = normalizedMode === "direct";

  const heroMeta: { tone: ShieldTone; status: string; btnTitle: string; action: () => void; enabled: boolean } = !aegis
    ? {
        tone: "neutral",
        status: "正在检查…",
        btnTitle: "打开 Aegis",
        action: () => void shield.openAegis(),
        enabled: true,
      }
    : !aegis.configured
      ? {
          tone: "warn",
          status: "完成部署后即可使用",
          btnTitle: "前往设置",
          action: () => shield.setShowOnboarding(true),
          enabled: true,
        }
      : !aegis.supported
        ? {
            tone: "warn",
            status: "需要 Windows 10/11 且安装 WebView2 运行时",
            btnTitle: "打开 Aegis",
            action: () => void shield.openAegis(),
            enabled: false,
          }
        : !aegis.installed
          ? {
              tone: "info",
              status: "尚未完成本地安装",
              btnTitle: "安装 Aegis",
              action: () => void shield.ensureProtection(),
              enabled: true,
            }
          : aegis.running
            ? {
                tone: "good",
                status: `运行中 · ${city} · en-US`,
                btnTitle: "切换到 Aegis",
                action: () => void shield.openAegis(),
                enabled: true,
              }
            : {
                tone: "good",
                status: `已就绪 · ${city} · en-US`,
                btnTitle: "打开 Aegis",
                action: () => void shield.openAegis(),
                enabled: true,
              };

  const oauthOn = aegis?.oauth_takeover ?? true;

  return (
    <div className="space-y-5">
      {/* Hero Card */}
      <ShieldCard padding="p-6">
        <div className="flex flex-wrap items-center gap-5">
          <AegisEmblem size={58} />
          <div className="min-w-0 flex-1 space-y-1.5">
            <div className="flex items-center gap-2.5">
              <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
                Aegis 浏览器
              </h2>
              <ShieldChip text={profileName} tone="neutral" />
            </div>
            <p className="text-[14px]" style={{ color: "var(--label-color)" }}>
              {AEGIS_SLOGAN}
            </p>
            <ShieldStatusLine tone={heroMeta.tone} text={heroMeta.status} />
          </div>
          <ShieldPrimaryButton
            title={shield.isOpeningAegis ? "正在打开…" : heroMeta.btnTitle}
            icon={<ExternalLink className="h-3.5 w-3.5" />}
            isLoading={shield.isOpeningAegis}
            disabled={!heroMeta.enabled}
            onClick={heroMeta.action}
          />
        </div>
      </ShieldCard>

      {/* Proxy Mode Warning */}
      {aegis?.configured && isNonGlobal && (
        <div
          className="flex flex-wrap items-center gap-3.5 rounded-[14px] border px-4 py-3"
          style={{
            background: isDirect ? "var(--amber-banner-bg)" : "var(--card-surface)",
            borderColor: isDirect ? "var(--amber-banner-border)" : "var(--card-border)",
          }}
        >
          <span
            className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[10px]"
            style={{
              background: isDirect ? "var(--warn-amber-soft)" : "var(--recessed-tray)",
              color: isDirect ? "var(--warn-amber)" : "var(--profile-slate)",
            }}
          >
            {isDirect ? <AlertTriangle className="h-4 w-4" /> : <Globe className="h-4 w-4" />}
          </span>
          <div className="min-w-0 flex-1">
            <div className="flex items-center gap-2">
              <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                {isDirect ? "请切为全局模式" : "建议切为全局模式"}
              </span>
              <ShieldChip text={`当前：${formatProxyModeName(aegis.proxy_mode)}`} tone={isDirect ? "warn" : "neutral"} />
            </div>
            <p className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
              {isDirect ? "直连会绕过纯净节点，切换后恢复全流量保护" : "防止 Google、Microsoft 登录及网页分流串区"}
            </p>
          </div>
          <ShieldSecondaryButton
            title="重新检查"
            icon={<RefreshCw className="h-3.5 w-3.5" />}
            tone={isDirect ? "warn" : "neutral"}
            height={32}
            onClick={() => void shield.refreshAll({ full: true, userInitiated: true })}
          />
        </div>
      )}

      {/* 2x2 Guarantees Matrix */}
      <ShieldCard padding="p-6">
        <div className="space-y-4.5">
          <div className="flex items-baseline justify-between">
            <h3 className="text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              全自动隐私护航
            </h3>
            <ShieldStatusLine tone="good" text="无需手动配置" />
          </div>

          <div className="grid grid-cols-1 gap-3.5 md:grid-cols-2">
            {[
              {
                icon: Layers,
                title: "独立存储空间",
                detail: "WebView2 数据目录、登录态与 Cookie 完全隔离，与日常浏览器互不干扰",
              },
              {
                icon: UserSquare2,
                title: "固定身份环境",
                detail: `自动锁定 ${city} 时区与英文语言，页面与后台请求头完全一致`,
              },
              {
                icon: Zap,
                title: "断线自动保护",
                detail: "电脑唤醒或节点变动瞬间暂停访问，防止暴露真实 IP",
              },
              {
                icon: ShieldOff,
                title: "全面防追踪与防泄露",
                detail: "自动屏蔽 WebRTC、本地端口探测与第三方追踪脚本",
              },
            ].map((item) => (
              <div
                key={item.title}
                className="flex items-start gap-3.5 rounded-[14px] border p-4"
                style={{ background: "var(--recessed-tray)", borderColor: "var(--card-border)" }}
              >
                <span
                  className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px] border"
                  style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--safe-green)" }}
                >
                  <item.icon className="h-4 w-4" />
                </span>
                <div>
                  <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                    {item.title}
                  </div>
                  <p className="mt-1 text-[13px] leading-relaxed" style={{ color: "var(--label-color)" }}>
                    {item.detail}
                  </p>
                </div>
              </div>
            ))}
          </div>
        </div>
      </ShieldCard>

      {/* Single Login Takeover Switch */}
      <ShieldCard padding="p-5">
        <div className="flex items-center justify-between gap-4">
          <div className="space-y-1">
            <div className="flex items-center gap-2">
              <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                Claude 登录自动在 Aegis 中打开
              </span>
              {oauthOn && <ShieldChip text="已生效" icon={<Shield className="h-3 w-3" />} tone="good" />}
            </div>
            <p className="text-[12px]" style={{ color: "var(--label-color)" }}>
              {oauthOn
                ? "桌面版与终端发起的登录链接将自动直达 Aegis，其他网页仍使用你的日常浏览器"
                : "已关闭，登录链接仅复制到剪贴板，由你手动打开"}
            </p>
          </div>
          <ShieldSwitch
            checked={oauthOn}
            onChange={() => void shield.setOAuthTakeover(!oauthOn)}
            ariaLabel="Claude 登录自动在 Aegis 中打开"
          />
        </div>
      </ShieldCard>
    </div>
  );
}
