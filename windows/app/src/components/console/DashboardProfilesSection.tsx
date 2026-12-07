import { useState } from "react";
import {
  ArrowRightCircle,
  CheckCircle2,
  GitBranch,
  Globe,
  Layers,
  Loader2,
  Pencil,
  Plus,
  SlidersHorizontal,
  Sparkles,
  Terminal,
  Trash2,
  Users,
} from "lucide-react";
import { useShield } from "@/state/useShield";
import { cityFromTimezone, computeTelemetryFlags, type IdentityProfile } from "@/types/core";
import { SpaceGlyph } from "@/components/ui/AegisEmblem";
import {
  ShieldCard,
  ShieldChip,
  ShieldEmptyState,
  ShieldGhostButton,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
} from "@/components/ui/ShieldPrimitives";
import { profileColorVar } from "@/components/ui/toneStyles";

export function DashboardProfilesSection({
  onCreateSpace,
  onEditSpace,
  onPurifySpace,
}: {
  onCreateSpace: () => void;
  onEditSpace: (profile: IdentityProfile) => void;
  onPurifySpace: (profile: IdentityProfile) => void;
}) {
  const shield = useShield();
  const [confirmDeleteId, setConfirmDeleteId] = useState<string | null>(null);

  const profiles = shield.profileStore?.profiles ?? [];
  const active =
    profiles.find((p) => p.id === shield.profileStore?.active_profile_id) ?? profiles[0] ?? null;
  const others = profiles.filter((p) => p.id !== active?.id);
  const sharedExitChip = (profile: IdentityProfile) => {
    if (!profile.expected_ip || profile.expected_ip === "未配置") return null;
    const peers = profiles.filter((peer) => peer.id !== profile.id && peer.expected_ip === profile.expected_ip);
    return peers.length > 0 && (
      <span title={`与「${peers.map((peer) => peer.name).join("、")}」共用出口 IP。登录与容器互相隔离，切换时自动关闭旧空间进程，避免并发。`}>
        <ShieldChip text="共用出口" tone="info" />
      </span>
    );
  };
  const flags = computeTelemetryFlags(shield.snapshot);
  const deletingTarget = confirmDeleteId ? profiles.find((p) => p.id === confirmDeleteId) ?? null : null;

  const verifiedText = (id: string): string | null => {
    const ts = shield.verifiedAtMap[id];
    if (!ts) return null;
    const mins = Math.max(0, Math.floor((Date.now() / 1000 - ts) / 60));
    if (mins < 1) return "刚刚核验";
    if (mins < 60) return `${mins} 分钟前核验`;
    if (mins < 1440) return `${Math.floor(mins / 60)} 小时前核验`;
    return `${Math.floor(mins / 1440)} 天前核验`;
  };

  return (
    <div className="space-y-4.5">
      {active ? (
        <ShieldCard
          padding="p-5.5"
          tintBorder={`color-mix(in srgb, ${profileColorVar(active.color)} 30%, var(--card-border))`}
        >
          <div className="space-y-4.5">
            <div className="flex items-start gap-4">
              <SpaceGlyph colorToken={active.color} name={active.name} isPrimary={active.is_primary} size={54} />
              <div className="min-w-0 flex-1 space-y-1.5">
                <div className="flex flex-wrap items-center gap-2.5">
                  <h2 className="truncate text-[17px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {active.name}
                  </h2>
                  <ShieldChip text="当前使用" icon={<CheckCircle2 className="h-3 w-3" />} tone="good" />
                  {sharedExitChip(active)}
                </div>

                <div className="flex flex-wrap items-center gap-2 text-[13px]">
                  <span className="font-mono-num selectable font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {active.expected_ip}
                  </span>
                  <span style={{ color: "var(--subtle-label)" }}>·</span>
                  <span style={{ color: "var(--label-color)" }}>{cityFromTimezone(active.target_tz)}</span>
                  <span style={{ color: "var(--subtle-label)" }}>·</span>
                  <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    en-US
                  </span>
                  <span style={{ color: "var(--subtle-label)" }}>·</span>
                  <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                    :{active.proxy_port}
                  </span>
                </div>

                {active.mihomo_node && (
                  <span
                    className="inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[12px] font-medium"
                    style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
                  >
                    <GitBranch className="h-3 w-3" style={{ color: "var(--titanium-accent)" }} />
                    {active.mihomo_node}
                  </span>
                )}
              </div>
            </div>

            <div className="h-px" style={{ background: "var(--divider-color)" }} />

            <div className="flex flex-wrap items-center gap-2.5">
              <ShieldPrimaryButton
                title={flags.desktopRunning ? "切回 Claude" : "打开 Claude"}
                isLoading={shield.isCheckingLaunch}
                height={34}
                onClick={() => void shield.launchClaudeSafe()}
              />
              <ShieldSecondaryButton
                title={shield.isOpeningAegis ? "打开中…" : "Aegis 浏览器"}
                icon={<Globe className="h-3.5 w-3.5" />}
                isLoading={shield.isOpeningAegis}
                height={34}
                onClick={() => void shield.openAegis()}
              />
              <div className="ml-auto flex items-center gap-2">
                <ShieldSecondaryButton
                  title="净尘换新"
                  icon={<Sparkles className="h-3.5 w-3.5" />}
                  height={34}
                  titleAttr="清空当前空间的旧账号本地痕迹与浏览器容器，为启用新号做准备"
                  onClick={() => onPurifySpace(active)}
                />
                <ShieldSecondaryButton
                  title="编辑"
                  icon={<SlidersHorizontal className="h-3.5 w-3.5" />}
                  height={34}
                  onClick={() => onEditSpace(active)}
                />
              </div>
            </div>
          </div>
        </ShieldCard>
      ) : (
        <ShieldCard padding="p-6">
          <ShieldEmptyState
            icon={<Layers className="h-5 w-5" />}
            title="尚未配置身份空间"
            detail="完成初始化向导后即可管理多个独立 Claude 身份空间。"
            actionTitle="运行初始化向导"
            onAction={() => shield.setShowOnboarding(true)}
          />
        </ShieldCard>
      )}

      {deletingTarget && (
        <div
          className="flex flex-wrap items-center gap-3 rounded-[14px] border px-4 py-3"
          style={{ background: "var(--danger-banner-bg)", borderColor: "var(--danger-banner-border)" }}
        >
          <Trash2 className="h-4 w-4 shrink-0" style={{ color: "var(--danger-red)" }} />
          <span className="min-w-0 flex-1 text-[12.5px] font-medium" style={{ color: "var(--ink-primary)" }}>
            删除「{deletingTarget.name}」？它的 Claude 登录、Aegis 浏览器数据与本地快捷方式会一并清除，无法恢复。
          </span>
          <div className="flex items-center gap-2">
            <ShieldGhostButton title="取消" onClick={() => setConfirmDeleteId(null)} />
            <ShieldSecondaryButton
              title="确认删除"
              tone="danger"
              height={30}
              onClick={() => {
                setConfirmDeleteId(null);
                void shield.deleteProfile(deletingTarget.id);
              }}
            />
          </div>
        </div>
      )}

      {others.length === 0 ? (
        <ShieldCard padding="p-5">
          <div className="flex flex-wrap items-center gap-4">
            <span
              className="flex h-11 w-11 shrink-0 items-center justify-center rounded-[12px]"
              style={{ background: "var(--recessed-tray)", color: "var(--titanium-accent)" }}
            >
              <Users className="h-5 w-5" />
            </span>
            <div className="min-w-0 flex-1">
              <div className="text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                管理多个 Claude 账号
              </div>
              <div className="mt-0.5 text-[12px]" style={{ color: "var(--label-color)" }}>
                独立登录、出口 IP 与时区，隔离网络与浏览器身份
              </div>
            </div>
            <ShieldSecondaryButton
              title="新建空间"
              icon={<Plus className="h-3.5 w-3.5" />}
              height={34}
              onClick={onCreateSpace}
            />
          </div>
        </ShieldCard>
      ) : (
        <div className="space-y-2.5">
          <div className="flex items-center justify-between px-0.5">
            <div className="flex items-baseline gap-2">
              <span className="text-[13px] font-semibold" style={{ color: "var(--label-color)" }}>
                其他空间
              </span>
              <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                {others.length}
              </span>
            </div>
            {flags.hasActiveCLI && (
              <span className="inline-flex items-center gap-1.5 text-[11.5px] font-medium" style={{ color: "var(--warn-amber)" }}>
                <Terminal className="h-3.5 w-3.5" />
                切换后请在终端重启 claude
              </span>
            )}
          </div>

          <ShieldCard padding="p-0">
            <div className="divide-y" style={{ borderColor: "var(--divider-color)" }}>
              {others.map((prof) => {
                const busy = shield.isSwitchingSpace && shield.switchingTargetId === prof.id;
                const vText = verifiedText(prof.id);
                return (
                  <div key={prof.id} className="flex flex-wrap items-center gap-3.5 px-4.5 py-3.5">
                    <SpaceGlyph colorToken={prof.color} name={prof.name} isPrimary={prof.is_primary} size={42} />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[14px] font-medium" style={{ color: "var(--ink-primary)" }}>
                          {prof.name}
                        </span>
                        {sharedExitChip(prof)}
                        {vText && (
                          <span
                            className="rounded-full px-2 py-0.5 text-[11px] font-medium"
                            style={{ background: "var(--safe-green-soft)", color: "var(--safe-green)" }}
                          >
                            {vText}
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 flex flex-wrap items-center gap-1.5 text-[12px]">
                        <span className="font-mono-num" style={{ color: "var(--label-color)" }}>
                          {prof.expected_ip}
                        </span>
                        <span style={{ color: "var(--subtle-label)" }}>· {cityFromTimezone(prof.target_tz)}</span>
                        {prof.mihomo_node && (
                          <span className="truncate" style={{ color: "var(--subtle-label)" }}>
                            · {prof.mihomo_node}
                          </span>
                        )}
                      </div>
                    </div>

                    {busy ? (
                      <span className="inline-flex items-center gap-2 text-[12px] font-semibold" style={{ color: "var(--label-color)" }}>
                        <Loader2 className="h-3.5 w-3.5 animate-spin" />
                        切换中…
                      </span>
                    ) : (
                      <div className="flex items-center gap-2">
                        <ShieldSecondaryButton
                          title="切换进入"
                          icon={<ArrowRightCircle className="h-3.5 w-3.5" />}
                          disabled={shield.isSwitchingSpace}
                          height={32}
                          titleAttr="暂停访问 → 切换节点 → 核验出口后放行；失败自动退回原空间"
                          onClick={() => {
                            setConfirmDeleteId(null);
                            void shield.switchProfile(prof.id);
                          }}
                        />
                        <button
                          type="button"
                          title="净尘换新"
                          aria-label={`净尘换新 ${prof.name}`}
                          onClick={() => onPurifySpace(prof)}
                          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[10px] border"
                          style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--label-color)" }}
                        >
                          <Sparkles className="h-3.5 w-3.5" />
                        </button>
                        <button
                          type="button"
                          title="编辑空间"
                          aria-label={`编辑 ${prof.name}`}
                          onClick={() => onEditSpace(prof)}
                          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[10px] border"
                          style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--label-color)" }}
                        >
                          <Pencil className="h-3.5 w-3.5" />
                        </button>
                        {!prof.is_primary && (
                          <button
                            type="button"
                            title="删除空间"
                            aria-label={`删除 ${prof.name}`}
                            onClick={() => setConfirmDeleteId(prof.id)}
                            className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-[10px] border"
                            style={{ background: "var(--card-surface)", borderColor: "var(--card-border)", color: "var(--danger-red)" }}
                          >
                            <Trash2 className="h-3.5 w-3.5" />
                          </button>
                        )}
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          </ShieldCard>
        </div>
      )}
    </div>
  );
}
