import { useState } from "react";
import {
  AlertTriangle,
  ArrowDownCircle,
  ArrowLeftRight,
  ChevronUp,
  Clock,
  EyeOff,
  FileText,
  Loader2,
  Maximize2,
  Monitor,
  Moon,
  RefreshCw,
  RotateCcw,
  SearchCheck,
  Shield,
  ShieldCheck,
  Sparkles,
  Sun,
  Terminal,
  Volume2,
  Zap,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import { openTrustedGitHubUrl } from "@/state/trustedUrl";
import { APP_SHORT_VERSION, type ThemePreference } from "@/types/core";
import { formatBytes } from "@/types/helpers";
import { UpdateHighlights } from "@/components/ui/UpdateHighlights";
import { UsageGuardSettingsCard } from "./UsageGuardCards";
import {
  ShieldAnnouncementBanner,
  ShieldCard,
  ShieldCloseButton,
  ShieldGhostButton,
  ShieldMeterBar,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldSegmentedControl,
  ShieldStatusLine,
  ShieldSwitch,
} from "@/components/ui/ShieldPrimitives";
import { useModalDismiss } from "@/components/ui/toneStyles";
import { ShieldPolicyGroupPicker } from "@/components/ui/ShieldSelectors";
import { FirewallRulesInspector } from "@/components/modals/FirewallRulesInspector";

function formatLocalHHMM(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso.slice(11, 16) || iso;
  return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", hour12: false });
}

export function DashboardSettingsSection() {
  const shield = useShield();
  const [showRules, setShowRules] = useState(false);
  const [confirmUninstall, setConfirmUninstall] = useState(false);
  const uninstallBackdrop = useModalDismiss(confirmUninstall, () => setConfirmUninstall(false));

  const fw = shield.firewallStatus;
  const fwOn = fw?.active ?? false;
  const hasArtifact = Boolean(fw && (fw.anchor_file_exists || fw.pf_conf_hooked || fw.active_rules_count > 0 || fw.active));
  const fwServiceInstalled = fw?.launch_daemon_installed ?? true;
  const ruleCount = fw?.active_rules_count ?? 0;
  const available = shield.updatePhase.kind === "available" ? shield.updatePhase.info : null;

  return (
    <div className="space-y-4.5">
      {/* Update Banner when available / failed */}
      {shield.updatePhase.kind === "available" ||
      shield.updatePhase.kind === "downloading" ||
      shield.updatePhase.kind === "installing" ? (
        <ShieldCard padding="p-4.5" tintBorder="var(--titanium-accent-border)">
          <div className="space-y-2.5">
            <div className="flex flex-wrap items-center gap-3">
              <span
                className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px]"
                style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
              >
                <ArrowDownCircle className="h-4.5 w-4.5" />
              </span>
              <div className="min-w-0 flex-1">
                <div className="flex items-center gap-2">
                  <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                    {shield.updatePhase.info.title || `发现新版本 ${shield.updatePhase.info.tag_name}`}
                  </span>
                  <span className="font-mono-num rounded-full bg-[var(--recessed-tray)] px-2 text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    {APP_SHORT_VERSION} → {shield.updatePhase.info.tag_name}
                  </span>
                  {shield.updatePhase.info.installer_size !== undefined && shield.updatePhase.info.installer_size > 0 && (
                    <span className="font-mono-num text-[11.5px]" style={{ color: "var(--subtle-label)" }}>
                      {formatBytes(shield.updatePhase.info.installer_size)}
                    </span>
                  )}
                </div>
                {shield.updatePhase.kind === "downloading" ||
                shield.updatePhase.kind === "installing" ||
                !shield.updatePhase.info.highlights?.length ? (
                  <p className="mt-0.5 truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                    {shield.updatePhase.kind === "downloading"
                      ? `正在下载安装包… ${Math.round(shield.updatePhase.progress * 100)}%`
                      : shield.updatePhase.kind === "installing"
                        ? shield.updatePhase.stage
                        : shield.updatePhase.info.notes_summary}
                  </p>
                ) : null}
              </div>
              {available ? (
                <>
                  <ShieldSecondaryButton
                    title="重新检测"
                    icon={<RefreshCw className="h-3.5 w-3.5" />}
                    onClick={() => void shield.checkForUpdates(true)}
                  />
                  <ShieldSecondaryButton title="完整日志" onClick={() => openTrustedGitHubUrl(available.html_url)} />
                  <ShieldPrimaryButton title={available.download_url ? "立即更新" : "前往下载"}
                    height={34} onClick={() => void shield.installUpdate(available)} />
                </>
              ) : (
                <ShieldSecondaryButton
                  title="查看更新进度"
                  icon={<Maximize2 className="h-3.5 w-3.5" />}
                  height={32}
                  onClick={() => shield.setUpdateOverlayOpen(true)}
                />
              )}
            </div>
            <UpdateHighlights highlights={available?.highlights} />
            {(shield.updatePhase.kind === "downloading" ||
              shield.updatePhase.kind === "installing") && (
              <button
                type="button"
                onClick={() => shield.setUpdateOverlayOpen(true)}
                className="block w-full cursor-pointer text-left"
                aria-label="展开全屏更新视图"
              >
                <ShieldMeterBar
                  value={shield.updatePhase.kind === "downloading" ? shield.updatePhase.progress : 1}
                  height={6}
                  shimmer
                  gradient={["var(--update-progress-start)", "var(--update-progress-end)"]}
                  glow="var(--update-progress-glow)"
                />
              </button>
            )}
          </div>
        </ShieldCard>
      ) : shield.updatePhase.kind === "checking" ? (
        <ShieldCard padding="p-4" tintBorder="var(--titanium-accent-border)">
          <div className="flex items-center gap-3">
            <Loader2 className="h-4 w-4 animate-spin" style={{ color: "var(--titanium-accent)" }} />
            <div className="min-w-0 flex-1">
              <div className="text-[13.5px] font-medium" style={{ color: "var(--ink-primary)" }}>
                正在检测最新版本…
              </div>
              <p className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
                当前版本 {APP_SHORT_VERSION} · 正在从 GitHub 拉取最新正式版
              </p>
            </div>
          </div>
        </ShieldCard>
      ) : shield.updatePhase.kind === "failed" ? (
        <ShieldAnnouncementBanner
          icon={<AlertTriangle className="h-4 w-4" />}
          title={shield.availableUpdate ? "更新下载或安装失败" : "检查更新失败"}
          detail={shield.updatePhase.message}
          tone="warn"
          actionTitle="重试"
          onAction={() => void (shield.availableUpdate ? shield.installUpdate(shield.availableUpdate) : shield.checkForUpdates(true))}
          onDismiss={shield.dismissUpdateError}
        />
      ) : null}

      {/* Core Protection & Appearance Options */}
      <ShieldCard padding="p-0">
        <div className="divide-y" style={{ borderColor: "var(--divider-color)" }}>
          {[
            {
              icon: EyeOff,
              title: "隐藏原版 Claude 快捷方式",
              subtitle: "防止误点原版应用导致直连，卸载时自动恢复",
              checked: shield.hideOriginal,
              onToggle: () => void shield.toggleHideOriginal(),
            },
            {
              icon: Zap,
              title: "开机自动启动系统托盘雷达",
              subtitle: "登录后自动监测唤醒和网络变化",
              checked: shield.loginAutoStart,
              onToggle: () => void shield.toggleLoginAutoStart(),
            },
            {
              icon: SearchCheck,
              title: "每日 09:30 自动巡检",
              subtitle: "检测出口纯净度与本地防线，异常时发送系统通知",
              checked: shield.dailyPatrol,
              onToggle: () => void shield.toggleDailyPatrol(),
            },
            {
              icon: Clock,
              title: "每周一防护周报",
              subtitle: "周一首次唤醒时汇总上周拦截次数",
              checked: shield.weeklyDigest,
              onToggle: shield.toggleWeeklyDigest,
            },
            {
              icon: Volume2,
              title: "界面交互与卡册音效",
              subtitle: "按钮反馈和卡册声景",
              checked: shield.soundEnabled,
              onToggle: shield.toggleSoundEnabled,
            },
          ].map((row) => (
            <div key={row.title} className="flex items-center gap-3.5 px-5.5 py-3.5">
              <span
                className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[9px]"
                style={{
                  background: "var(--recessed-tray)",
                  color: row.checked ? "var(--safe-green)" : "var(--subtle-label)",
                }}
              >
                <row.icon className="h-4 w-4" />
              </span>
              <div className="min-w-0 flex-1">
                <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  {row.title}
                </div>
                <div className="mt-0.5 truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                  {row.subtitle}
                </div>
              </div>
              <ShieldSwitch checked={row.checked} onChange={row.onToggle} ariaLabel={row.title} />
            </div>
          ))}

          {/* Theme Switcher Row */}
          <div className="flex flex-wrap items-center justify-between gap-3 px-5.5 py-3.5">
            <div className="flex items-center gap-3.5">
              <span
                className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[9px]"
                style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
              >
                {shield.theme === "dark" ? (
                  <Moon className="h-4 w-4" />
                ) : shield.theme === "light" ? (
                  <Sun className="h-4 w-4" />
                ) : (
                  <Monitor className="h-4 w-4" />
                )}
              </span>
              <div>
                <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  界面外观主题
                </div>
                <div className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
                  跟随系统或手动切换浅色 / 深色
                </div>
              </div>
            </div>
            <ShieldSegmentedControl<ThemePreference>
              items={[
                { id: "system", title: "跟随系统" },
                { id: "light", title: "浅色" },
                { id: "dark", title: "深色" },
              ]}
              value={shield.theme}
              onChange={shield.setTheme}
              height={28}
            />
          </div>
        </div>

        <div
          className="flex flex-wrap items-center justify-between gap-2 border-t px-5.5 py-3"
          style={{ background: "var(--recessed-tray)", borderColor: "var(--divider-color)" }}
        >
          <span className="inline-flex items-center gap-2 text-[12px] font-semibold" style={{ color: "var(--ink-primary)" }}>
            <span className="h-2 w-2 rounded-full" style={{ background: "var(--safe-green)" }} />
            默认防线自动开启
          </span>
          <span className="text-[12px]" style={{ color: "var(--subtle-label)" }}>
            断线保护 · 登录接管 · 终端门禁 · 系统沙盒 · 隐私静音
          </span>
        </div>
      </ShieldCard>

      <UsageGuardSettingsCard />

      {/* Same-Country Node Failover */}
      <ShieldCard padding="p-0">
        <div className="divide-y" style={{ borderColor: "var(--divider-color)" }}>
          <div className="flex items-center gap-3.5 px-5.5 py-3.5">
            <span
              className="flex h-8.5 w-8.5 shrink-0 items-center justify-center rounded-[9px]"
              style={{
                background: "var(--recessed-tray)",
                color: shield.autoNodeSwitch ? "var(--safe-green)" : "var(--subtle-label)",
              }}
            >
              <ArrowLeftRight className="h-4 w-4" />
            </span>
            <div className="min-w-0 flex-1">
              <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                同地区自动换节点
              </div>
              <div className="mt-0.5 truncate text-[12px]" style={{ color: "var(--label-color)" }}>
                节点变差时自动切换到同地区更好节点，不跨国；关闭时仅提醒
              </div>
            </div>
            <ShieldSwitch
              checked={shield.autoNodeSwitch}
              onChange={shield.toggleAutoNodeSwitch}
              ariaLabel="同地区自动换节点"
            />
          </div>

          <div className="flex items-center justify-between gap-3 px-5.5 py-3 pl-[70px]">
            <span className="text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
              策略组
            </span>
            <ShieldPolicyGroupPicker
              selectedGroup={shield.preferredGroup}
              detectedGroup={shield.selectorGroups[0] ?? null}
              groups={shield.selectorGroups}
              groupNodes={shield.groupNodes}
              groupCurrentNode={shield.groupCurrentNode}
              onSelect={shield.setPreferredGroup}
              onRefresh={() => void shield.refreshSelectorGroups()}
            />
          </div>
        </div>
      </ShieldCard>

      {/* Windows WFP Kernel Firewall Card */}
      <ShieldCard padding="p-5.5">
        <div className="space-y-4">
          <div className="flex items-center gap-3.5">
            <span
              className="flex h-9.5 w-9.5 shrink-0 items-center justify-center rounded-[10px] border"
              style={{
                background: "var(--recessed-tray)",
                borderColor: "var(--card-border)",
                color: fwOn ? "var(--safe-green)" : hasArtifact ? "var(--warn-amber)" : "var(--subtle-label)",
              }}
            >
              {fwOn ? <ShieldCheck className="h-4.5 w-4.5" /> : <Shield className="h-4.5 w-4.5" />}
            </span>
            <div className="min-w-0 flex-1">
              <div className="flex flex-wrap items-center gap-2.5">
                <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  WFP 内核防泄露
                </span>
                <ShieldStatusLine
                  tone={fwOn ? "good" : hasArtifact ? "warn" : "neutral"}
                  text={fwOn ? `实时生效 · ${ruleCount} 条规则` : hasArtifact ? "本次开机未激活" : "未开启"}
                />
              </div>
              <p className="mt-1 text-[13px]" style={{ color: "var(--label-color)" }}>
                {!fwOn && !fwServiceInstalled
                  ? "当前为便携运行，安装官方 Setup 安装包即可注册并启用 WFP 内核级防泄露服务"
                  : "在 Windows WFP 防火墙层阻断 IPv6、QUIC、WebRTC 与直连 DNS 泄露"}
              </p>
            </div>
            {shield.isTogglingFirewall ? (
              <Loader2 className="h-4 w-4 animate-spin" style={{ color: "var(--label-color)" }} />
            ) : (
              <ShieldSwitch
                checked={fwOn}
                onChange={() => void shield.toggleFirewall(!fwOn)}
                ariaLabel="WFP 内核防泄露"
              />
            )}
          </div>

          {((fw && fw.loaded_rules.length > 0) || hasArtifact) && (
            <>
              <div className="h-px" style={{ background: "var(--divider-color)" }} />
              <div className="flex flex-wrap items-center gap-2.5">
                {fw && fw.loaded_rules.length > 0 && (
                  <ShieldSecondaryButton
                    title={showRules ? "收起防火墙规则" : "查看防火墙规则"}
                    icon={showRules ? <ChevronUp className="h-3.5 w-3.5" /> : <FileText className="h-3.5 w-3.5" />}
                    onClick={() => setShowRules((v) => !v)}
                  />
                )}
                {hasArtifact && (
                  <ShieldGhostButton
                    title="还原系统防火墙"
                    icon={<RotateCcw className="h-3.5 w-3.5" />}
                    tone="warn"
                    disabled={shield.isTogglingFirewall}
                    onClick={() => void shield.toggleFirewall(false)}
                  />
                )}
                {fwOn && fw?.verified_at && (
                  <span className="font-mono-num ml-auto text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    本次开机校验 · {formatLocalHHMM(fw.verified_at)}
                  </span>
                )}
              </div>
            </>
          )}

          {showRules && fw && fw.loaded_rules.length > 0 && (
            <FirewallRulesInspector status={fw} onCopied={shield.showToast} />
          )}
        </div>
      </ShieldCard>

      {/* Windows WSL2 Bridge Status */}
      {shield.wslStatus?.wsl_detected && (
        <ShieldCard padding="p-4.5">
          <div className="flex items-center gap-3.5">
            <span
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded-[10px]"
              style={{ background: "var(--recessed-tray)", color: "var(--safe-green)" }}
            >
              <Terminal className="h-4 w-4" />
            </span>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <span className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                  WSL2 终端代理桥接
                </span>
                <ShieldStatusLine
                  tone={shield.wslStatus.bridge_configured ? "good" : "warn"}
                  text={shield.wslStatus.bridge_configured ? "已同步 0ms 门禁" : "待同步"}
                />
              </div>
              <p className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
                {shield.wslStatus.distros.length > 0
                  ? `已识别发行版：${shield.wslStatus.distros.join("、")}（端口 :${shield.wslStatus.proxy_port}）`
                  : `已检测 WSL2 环境，首次启动发行版后自动同步（端口 :${shield.wslStatus.proxy_port}）`}
              </p>
            </div>
          </div>
        </ShieldCard>
      )}

      {/* Wizard & Uninstall */}
      <ShieldCard padding="p-4.5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
              向导与卸载
            </div>
            <div className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
              重新运行初始化向导，或一键还原全部系统改动
              {shield.formattedLastUpdateCheck ? ` · 上次检查更新：${shield.formattedLastUpdateCheck}` : ""}
            </div>
          </div>
          <div className="flex items-center gap-2">
            <ShieldSecondaryButton
              title="重新运行向导"
              icon={<Sparkles className="h-3.5 w-3.5" />}
              onClick={() => shield.setShowOnboarding(true)}
            />
            <ShieldGhostButton
              title="卸载并还原"
              icon={<RotateCcw className="h-3.5 w-3.5" />}
              tone="danger"
              onClick={() => setConfirmUninstall(true)}
            />
          </div>
        </div>
      </ShieldCard>

      {confirmUninstall && (
        <div
          role="dialog"
          aria-modal="true"
          aria-label="确认卸载并还原全部系统改动"
          className="fixed inset-0 flex items-center justify-center p-6"
          style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
          {...uninstallBackdrop}
        >
          <div
            className="animate-condense-in w-full max-w-[440px] space-y-4 rounded-[18px] border p-5.5"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              boxShadow: "var(--modal-shadow)",
            }}
            onClick={(e) => e.stopPropagation()}
          >
            <div className="flex items-start justify-between gap-3">
              <div>
                <h3 className="text-[16px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                  确认还原全部系统改动？
                </h3>
                <p className="mt-1.5 text-[12.5px] leading-relaxed" style={{ color: "var(--label-color)" }}>
                  将停止 0ms 保护闸门、清除 WFP 防火墙规则、恢复原版 Claude 快捷方式与终端环境，并移除每日自动巡检任务。
                </p>
              </div>
              <ShieldCloseButton onClick={() => setConfirmUninstall(false)} ariaLabel="取消卸载" />
            </div>
            <div className="flex justify-end gap-2">
              <ShieldSecondaryButton title="取消" height={34} onClick={() => setConfirmUninstall(false)} />
              <ShieldSecondaryButton
                title="确认还原"
                tone="danger"
                height={34}
                onClick={() => {
                  setConfirmUninstall(false);
                  void shield.runUninstall();
                }}
              />
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
