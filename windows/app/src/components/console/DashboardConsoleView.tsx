import { Suspense, lazy, useEffect, useMemo, useRef, useState } from "react";
import { SETTINGS_OPEN_RECHECK_INTERVAL_MS } from "@/state/useAppUpdater";
import { computeGallerySealGlyph } from "@/state/shieldSync";
import {
  ArrowDownCircle,
  CheckCircle2,
  Clock,
  Globe,
  Layers,
  Loader2,
  Minimize2,
  Monitor,
  Play,
  Plus,
  RefreshCw,
  SearchCheck,
  Settings,
  Shield,
  Sparkles,
} from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { getShieldBridge } from "@/bridge/tauri";
import { useShield } from "@/state/useShield";
import { APP_SHORT_VERSION, type DashboardSection, type IdentityProfile } from "@/types/core";
import { computeTelemetryFlags, isPurityFreshForSnapshot, purityTone, resolveShieldStatusPresentation, resolveToastTone } from "@/types/helpers";
import { ShieldStatusBadge } from "@/components/ui/AegisEmblem";
import {
  ShieldAnnouncementBanner,
  ShieldPrimaryButton,
  ShieldSecondaryButton,
  ShieldTitleBadge,
  ShieldToastBanner,
} from "@/components/ui/ShieldPrimitives";
import { ShieldSpaceSwitcher } from "@/components/ui/ShieldSelectors";
import { toneColorVar, toneSoftBgVar } from "@/components/ui/toneStyles";
import { DashboardRadarSection } from "./DashboardRadarSection";

const AppUpdateView = lazy(() =>
  import("@/components/modals/AppUpdateView").then((m) => ({ default: m.AppUpdateView })),
);
const PhoneCheckSheet = lazy(() =>
  import("@/components/modals/PhoneCheckSheet").then((m) => ({ default: m.PhoneCheckSheet })),
);
const SpaceEditorSheet = lazy(() =>
  import("@/components/modals/SpaceEditorSheet").then((m) => ({ default: m.SpaceEditorSheet })),
);
const SpacePurifySheet = lazy(() =>
  import("@/components/modals/SpacePurifySheet").then((m) => ({ default: m.SpacePurifySheet })),
);
const OnboardingWizardView = lazy(() =>
  import("@/components/onboarding/OnboardingWizardView").then((m) => ({ default: m.OnboardingWizardView })),
);
const LaunchGuardView = lazy(() =>
  import("@/components/modals/LaunchGuardView").then((m) => ({ default: m.LaunchGuardView })),
);
const loadBrowser = () => import("./DashboardBrowserSection");
const loadEvents = () => import("./DashboardEventsSection");
const loadGallery = () => import("./DashboardGallerySection");
const loadProfiles = () => import("./DashboardProfilesSection");
const loadPurity = () => import("./DashboardPuritySection");
const loadSettings = () => import("./DashboardSettingsSection");

const DashboardBrowserSection = lazy(() => loadBrowser().then((m) => ({ default: m.DashboardBrowserSection })));
const DashboardEventsSection = lazy(() => loadEvents().then((m) => ({ default: m.DashboardEventsSection })));
const DashboardGallerySection = lazy(() => loadGallery().then((m) => ({ default: m.DashboardGallerySection })));
const DashboardProfilesSection = lazy(() => loadProfiles().then((m) => ({ default: m.DashboardProfilesSection })));
const DashboardPuritySection = lazy(() => loadPurity().then((m) => ({ default: m.DashboardPuritySection })));
const DashboardSettingsSection = lazy(() => loadSettings().then((m) => ({ default: m.DashboardSettingsSection })));

const PRIMARY_SECTIONS: ReadonlyArray<{ id: DashboardSection; title: string; icon: typeof Shield }> = [
  { id: "radar", title: "防护概览", icon: Shield },
  { id: "spaces", title: "身份空间", icon: Layers },
  { id: "browser", title: "隔离浏览器", icon: Globe },
];

const UTILITY_SECTIONS: ReadonlyArray<{ id: DashboardSection; title: string; icon: typeof Shield }> = [
  { id: "purity", title: "网络体检", icon: SearchCheck },
  { id: "events", title: "防护记录", icon: Clock },
  { id: "gallery", title: "九景藏馆", icon: Sparkles },
  { id: "settings", title: "系统设置", icon: Settings },
];

const ALL_SECTIONS = [...PRIMARY_SECTIONS, ...UTILITY_SECTIONS];

const SECTION_PREFETCH: Partial<Record<DashboardSection, () => Promise<unknown>>> = {
  spaces: loadProfiles,
  browser: loadBrowser,
  purity: loadPurity,
  events: loadEvents,
  gallery: loadGallery,
  settings: loadSettings,
};

export function DashboardConsoleView() {
  const shield = useShield();
  const bridge = getShieldBridge();
  const { section, setSection, checkForUpdatesIfStale, refreshAll, refreshPurity, refreshEvents, showOnboarding } = shield;
  const scrollRef = useRef<HTMLDivElement | null>(null);

  const [phoneCheckOpen, setPhoneCheckOpen] = useState(false);
  const [spaceEditorMode, setSpaceEditorMode] = useState<{ open: true; editing: IdentityProfile | null } | null>(null);
  const [purifyingProfile, setPurifyingProfile] = useState<IdentityProfile | null>(null);
  const hasModalOpen = Boolean(
    phoneCheckOpen || spaceEditorMode || purifyingProfile || shield.launchGuardContext || shield.updateOverlayOpen || showOnboarding,
  );

  useEffect(() => {
    if (section === "settings") {
      checkForUpdatesIfStale(SETTINGS_OPEN_RECHECK_INTERVAL_MS);
    }
  }, [section, checkForUpdatesIfStale]);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = 0;
    }
  }, [section]);

  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (hasModalOpen || (!e.ctrlKey && !e.metaKey) || e.altKey) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === "INPUT" || target.tagName === "TEXTAREA" || target.isContentEditable)) return;
      const k = e.key.toLowerCase();
      const idx = Number(k);
      if (idx >= 1 && idx <= ALL_SECTIONS.length) {
        const targetSec = ALL_SECTIONS[idx - 1];
        if (targetSec) {
          e.preventDefault();
          if (targetSec.id !== section) soundEngine.play("softTap");
          setSection(targetSec.id);
        }
        return;
      }
      if (k === ",") {
        e.preventDefault();
        setSection("settings");
        return;
      }
      if (k === "r") {
        e.preventDefault();
        if (section === "purity") void refreshPurity(false);
        else if (section === "events" || section === "gallery") void refreshEvents();
        else void refreshAll({ full: true, userInitiated: true });
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [hasModalOpen, refreshAll, refreshEvents, refreshPurity, section, setSection]);

  const gallerySealGlyph = useMemo(
    () => (shield.eventsLoaded ? computeGallerySealGlyph(shield.events) : null),
    [shield.events, shield.eventsLoaded],
  );

  if (shield.showOnboarding) {
    return (
      <Suspense fallback={null}>
        <OnboardingWizardView
          onFinishToConsole={shield.completeOnboarding}
          onLaunchClaude={() => void shield.launchClaudeSafe()}
        />
      </Suspense>
    );
  }

  const flags = computeTelemetryFlags(shield.snapshot);
  const status = resolveShieldStatusPresentation(shield.snapshot, flags, shield.networkPhase, shield.gateStatus);
  const freshPurity = isPurityFreshForSnapshot(shield.snapshot, flags, shield.purity) ? shield.purity : null;
  const activeProfile =
    shield.profileStore?.profiles.find((p) => p.id === shield.profileStore?.active_profile_id) ??
    shield.profileStore?.profiles[0] ??
    null;

  const accentTone = status.tone;

  const currentSectionTitle = ALL_SECTIONS.find((s) => s.id === shield.section)?.title ?? "防护概览";
  const fw = shield.firewallStatus;
  const fwHasArtifact = Boolean(fw && (fw.anchor_file_exists || fw.pf_conf_hooked || fw.active_rules_count > 0 || fw.active));
  const crossTabUpdate =
    shield.availableUpdate &&
    shield.section !== "settings" &&
    shield.dismissedUpdateVersion !== shield.availableUpdate.version &&
    shield.updatePhase.kind !== "downloading" &&
    shield.updatePhase.kind !== "installing"
      ? shield.availableUpdate
      : null;

  const toastTone = resolveToastTone(shield.toastMessage);

  const renderNavButton = (item: { id: DashboardSection; title: string; icon: typeof Shield }) => {
    const active = shield.section === item.id;
    const Icon = item.icon;
    const score = item.id === "purity" ? freshPurity?.purity_score ?? null : null;
    const scoreTone = score !== null ? purityTone(score) : null;
    const aegisRunning = item.id === "browser" && shield.aegisStatus?.running === true;
    const profileCount = item.id === "spaces" ? (shield.profileStore?.profiles.length ?? 0) : 0;
    const gallerySeal = item.id === "gallery" ? gallerySealGlyph : null;
    const settingsDot =
      item.id === "settings"
        ? shield.availableUpdate
          ? "var(--titanium-accent)"
          : fw && !fw.active && fwHasArtifact
            ? "var(--warn-amber)"
            : null
        : null;

    return (
      <button
        key={item.id}
        aria-current={active ? "page" : undefined}
        type="button"
        onMouseEnter={() => {
          const prefetch = SECTION_PREFETCH[item.id];
          if (prefetch) void prefetch().catch(() => undefined);
        }}
        onClick={() => {
          if (!active) soundEngine.play("softTap");
          shield.setSection(item.id);
        }}
        className="flex h-[42px] w-full cursor-pointer items-center gap-2.5 rounded-[10px] border pr-2.5 pl-2 text-left transition-colors hover:bg-[var(--recessed-tray)]"
        style={{
          background: active ? "var(--card-surface)" : "transparent",
          borderColor: active ? "var(--card-border)" : "transparent",
          boxShadow: active ? "var(--card-shadow)" : "none",
        }}
      >
        <span
          className="h-4.5 w-[3px] shrink-0 rounded-full"
          style={{ background: active ? "var(--claude-spark)" : "transparent" }}
        />
        <Icon
          className="h-4 w-4 shrink-0"
          style={{ color: active ? "var(--ink-primary)" : "var(--label-color)" }}
        />
        <span
          className="truncate text-[13.5px]"
          style={{
            fontWeight: active ? 600 : 500,
            color: active ? "var(--ink-primary)" : "var(--label-color)",
          }}
        >
          {item.title}
        </span>

        <div className="ml-auto flex w-[38px] shrink-0 items-center justify-center">
          {score !== null && scoreTone && (
            <span
              className="font-mono-num rounded-full px-2 py-0.5 text-[11.5px] font-bold"
              style={{ color: toneColorVar(scoreTone), background: toneSoftBgVar(scoreTone) }}
            >
              {score}
            </span>
          )}
          {aegisRunning && <span className="h-2 w-2 rounded-full" style={{ background: "var(--safe-green)" }} />}
          {profileCount > 1 && (
            <span
              className="font-mono-num rounded-full px-2 py-0.5 text-[11.5px] font-semibold"
              style={{ background: "var(--recessed-tray)", color: "var(--label-color)" }}
            >
              {profileCount}
            </span>
          )}
          {gallerySeal && (
            <span
              className="font-song inline-flex h-5 w-5 items-center justify-center rounded-[5px] text-[11px] font-bold"
              style={{ background: "var(--claude-spark-soft)", color: "var(--claude-spark)" }}
            >
              {gallerySeal}
            </span>
          )}
          {settingsDot && <span className="h-2 w-2 rounded-full" style={{ background: settingsDot }} />}
        </div>
      </button>
    );
  };

  return (
    <div className="relative flex h-full min-h-[580px] w-full overflow-hidden" style={{ background: "var(--canvas-bg)" }}>
      {/* 224px Sidebar */}
      <aside
        className="flex w-[224px] shrink-0 flex-col border-r"
        style={{ background: "var(--sidebar-bg)", borderColor: "var(--divider-color)" }}
      >
        <div className="flex items-center gap-2.5 px-4 pt-6 pb-4">
          <ShieldStatusBadge isSafe={accentTone === "good"} tone={accentTone} size={36} />
          <div className="min-w-0">
            <div className="text-[15.5px] font-bold leading-tight" style={{ color: "var(--ink-primary)" }}>
              Claude Shield
            </div>
            <div className="font-mono-num mt-0.5 text-[11px]" style={{ color: "var(--subtle-label)" }}>
              {APP_SHORT_VERSION}
            </div>
          </div>
        </div>

        <nav className="flex-1 space-y-1 px-3" aria-label="控制台主导航">
          {PRIMARY_SECTIONS.map(renderNavButton)}
          <div className="mx-2 my-2 h-px" style={{ background: "var(--divider-color)" }} />
          {UTILITY_SECTIONS.map(renderNavButton)}
        </nav>

        <div className="space-y-3 border-t px-3 pt-3.5 pb-4.5" style={{ borderColor: "var(--divider-color)" }}>
          {shield.profileStore && activeProfile && (
            <ShieldSpaceSwitcher
              active={activeProfile}
              profiles={shield.profileStore.profiles}
              verifiedAt={shield.verifiedAtMap}
              isSwitching={shield.isSwitchingSpace}
              onSwitch={(target) => {
                if (target.id !== activeProfile.id) void shield.switchProfile(target.id);
              }}
              onCreateSpace={() => setSpaceEditorMode({ open: true, editing: null })}
              onManageSpaces={() => shield.setSection("spaces")}
            />
          )}

          <button
            type="button"
            disabled={shield.isCheckingLaunch}
            onClick={() => void shield.launchClaudeSafe()}
            className="shield-interactive-card flex h-9 w-full cursor-pointer items-center justify-center gap-2 rounded-[10px] border text-[13px] font-semibold disabled:opacity-50"
            style={{
              background: "var(--card-surface)",
              borderColor: "var(--card-border)",
              color: "var(--ink-primary)",
              boxShadow: "var(--card-shadow)",
            }}
          >
            {shield.isCheckingLaunch ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" style={{ color: toneColorVar(accentTone) }} />
            ) : flags.desktopRunning ? (
              <Monitor className="h-3.5 w-3.5" style={{ color: toneColorVar(accentTone) }} />
            ) : (
              <Play className="h-3.5 w-3.5" style={{ color: toneColorVar(accentTone) }} />
            )}
            <span>
              {shield.isCheckingLaunch
                ? "正在检测出口…"
                : flags.desktopRunning
                  ? "切回 Claude"
                  : "启动 Claude"}
            </span>
          </button>
        </div>
      </aside>

      {/* Main Canvas */}
      <main className="relative flex min-w-0 flex-1 flex-col overflow-hidden">
        <div
          className="pointer-events-none absolute inset-x-0 top-0 h-40"
          style={{
            background:
              accentTone === "good"
                ? "var(--glow-safe)"
                : accentTone === "danger"
                  ? "var(--glow-danger)"
                  : "var(--glow-warn)",
          }}
        />

        {/* Top Bar Header */}
        <header className="relative px-6 pt-6 pb-4">
          <div className="mx-auto flex w-full max-w-[1020px] items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <h1 className="text-[22px] font-bold" style={{ color: "var(--ink-primary)" }}>
              {currentSectionTitle}
            </h1>
            {status.headerChip && (
              <ShieldTitleBadge
                text={status.headerChip}
                tone={accentTone}
              />
            )}
            {(shield.section === "settings" ||
              shield.updatePhase.kind === "downloading" ||
              shield.updatePhase.kind === "installing") && (
              <button
                type="button"
                disabled={shield.updatePhase.kind === "checking"}
                title={shield.updateCheckHelpText}
                onClick={() => {
                  if (
                    shield.updatePhase.kind === "downloading" ||
                    shield.updatePhase.kind === "installing"
                  ) {
                    shield.setUpdateOverlayOpen(true);
                  } else if (shield.availableUpdate) {
                    void shield.installUpdate(shield.availableUpdate);
                  } else {
                    void shield.checkForUpdates(true);
                  }
                }}
                className="inline-flex h-6 cursor-pointer items-center gap-1 rounded-full px-2.5 text-[11px] font-semibold transition-opacity hover:opacity-90"
                style={{
                  background:
                    shield.updatePhase.kind === "downloading" ||
                    shield.updatePhase.kind === "installing"
                      ? "var(--titanium-accent-soft)"
                      : shield.updatePhase.kind === "upToDate"
                        ? "var(--safe-green-soft)"
                        : shield.availableUpdate
                          ? "var(--titanium-accent-soft)"
                          : "var(--recessed-tray)",
                  color:
                    shield.updatePhase.kind === "downloading" ||
                    shield.updatePhase.kind === "installing"
                      ? "var(--update-progress-start)"
                      : shield.updatePhase.kind === "upToDate"
                        ? "var(--safe-green)"
                        : shield.availableUpdate
                          ? "var(--titanium-accent)"
                          : "var(--label-color)",
                }}
              >
                {shield.updatePhase.kind === "checking" ||
                shield.updatePhase.kind === "downloading" ||
                shield.updatePhase.kind === "installing" ? (
                  <Loader2 className="h-3 w-3 animate-spin" />
                ) : shield.updatePhase.kind === "upToDate" ? (
                  <CheckCircle2 className="h-3 w-3" />
                ) : shield.availableUpdate ? (
                  <ArrowDownCircle className="h-3 w-3" />
                ) : (
                  <RefreshCw className="h-3 w-3" />
                )}
                <span className={shield.updatePhase.kind === "downloading" ? "font-mono-num" : undefined}>
                  {shield.updatePhase.kind === "checking"
                    ? "检查中"
                    : shield.updatePhase.kind === "downloading"
                      ? `更新中 ${Math.round(shield.updatePhase.progress * 100)}%`
                      : shield.updatePhase.kind === "installing"
                        ? "安全安装中"
                        : shield.updatePhase.kind === "upToDate"
                          ? "已是最新"
                          : shield.availableUpdate
                            ? `${shield.availableUpdate.download_url ? "升级" : "查看"} ${shield.availableUpdate.tag_name}`
                            : "检查更新"}
                </span>
              </button>
            )}
          </div>

          <div className="flex items-center gap-2">
            {shield.section === "radar" && (
              <ShieldSecondaryButton
                title={shield.isRefreshing ? "测速中" : "重新测速"}
                icon={<RefreshCw className="h-3.5 w-3.5" />}
                isLoading={shield.isRefreshing}
                height={32}
                onClick={() => void shield.refreshAll({ full: true, userInitiated: true })}
              />
            )}
            {shield.section === "spaces" && (
              <ShieldPrimaryButton
                title="新建空间"
                icon={<Plus className="h-3.5 w-3.5" />}
                height={32}
                onClick={() => setSpaceEditorMode({ open: true, editing: null })}
              />
            )}
            <ShieldSecondaryButton
              title="收至系统托盘"
              icon={<Minimize2 className="h-3.5 w-3.5" />}
              height={32}
              titleAttr="隐藏控制台至系统托盘继续后台守护"
              onClick={() => void bridge.window_hide()}
            />
          </div>
          </div>
        </header>

        {/* Scrollable Content */}
        <div ref={scrollRef} className="relative flex-1 overflow-y-auto px-6 pb-6">
          <div className="mx-auto max-w-[1020px] space-y-4">
            {crossTabUpdate && (
              <ShieldAnnouncementBanner
                icon={<ArrowDownCircle className="h-4 w-4" />}
                title={`发现新版本 ${crossTabUpdate.tag_name}`}
                detail={crossTabUpdate.notes_summary || "包含最新防泄露加固与界面体验升级"}
                tone="info"
                actionTitle={crossTabUpdate.download_url ? "立即更新" : "查看更新"}
                onAction={() => void shield.installUpdate(crossTabUpdate)}
                onDismiss={() => shield.dismissUpdateBanner(crossTabUpdate.version)}
              />
            )}
            {fw && !fw.active && !shield.dismissedFirewallReminder && shield.section !== "settings" && (
              <ShieldAnnouncementBanner
                icon={<Shield className="h-4 w-4" />}
                title={fwHasArtifact ? "WFP 系统级防泄露本次开机未生效" : "建议开启 WFP 系统级防泄露"}
                detail={
                  fwHasArtifact
                    ? "规则配置存在但内核未验证，点击一键重新激活"
                    : "在 Windows 防火墙层阻断 IPv6 / QUIC / WebRTC 旁路"
                }
                tone="warn"
                actionTitle={fwHasArtifact ? "重新激活" : "一键开启"}
                isBusy={shield.isTogglingFirewall}
                onAction={() => void shield.toggleFirewall(true)}
                onDismiss={shield.dismissFirewallReminder}
              />
            )}

            {shield.section === "radar" && <DashboardRadarSection />}
            <Suspense fallback={null}>
              {shield.section === "spaces" && (
                <DashboardProfilesSection
                  onEditSpace={(prof) => setSpaceEditorMode({ open: true, editing: prof })}
                  onPurifySpace={(prof) => setPurifyingProfile(prof)}
                />
              )}
              {shield.section === "browser" && <DashboardBrowserSection />}
              {shield.section === "purity" && (
                <DashboardPuritySection onOpenPhoneCheck={() => setPhoneCheckOpen(true)} />
              )}
              {shield.section === "events" && (
                <DashboardEventsSection onOpenGallery={() => shield.setSection("gallery")} />
              )}
              {shield.section === "gallery" && <DashboardGallerySection />}
              {shield.section === "settings" && <DashboardSettingsSection />}
            </Suspense>
          </div>
        </div>

        {/* Toast */}
        <div aria-live="polite" className="pointer-events-none absolute inset-x-0 bottom-4 flex justify-center">
          {shield.toastMessage && (
            <div className="pointer-events-auto">
              <ShieldToastBanner message={shield.toastMessage} tone={toastTone} />
            </div>
          )}
        </div>
      </main>

      {/* Modals */}
      <Suspense fallback={null}>
        {phoneCheckOpen && <PhoneCheckSheet onClose={() => setPhoneCheckOpen(false)} />}
        {spaceEditorMode && (
          <SpaceEditorSheet
            editing={spaceEditorMode.editing}
            onClose={() => setSpaceEditorMode(null)}
          />
        )}
        {purifyingProfile && (
          <SpacePurifySheet
            profile={purifyingProfile}
            onClose={() => setPurifyingProfile(null)}
          />
        )}
        {shield.launchGuardContext && (
          <div
            className="fixed inset-0 flex items-start justify-center overflow-y-auto p-4"
            style={{ zIndex: "var(--z-overlay)", background: "var(--backdrop-scrim)" }}
          >
            <div className="my-auto flex w-full justify-center">
              <LaunchGuardView
                context={shield.launchGuardContext}
                onCancel={() => shield.setLaunchGuardContext(null)}
                onForceLaunch={() => void shield.forceLaunchClaude(shield.launchGuardContext?.currentIP)}
              />
            </div>
          </div>
        )}
        {shield.updateOverlayOpen && (
          <AppUpdateView
            phase={shield.updatePhase}
            info={shield.availableUpdate}
            previewMode={shield.updatePreviewMode}
            onMinimize={() => shield.setUpdateOverlayOpen(false)}
            onRetry={() => {
              if (shield.availableUpdate) {
                void shield.installUpdate(shield.availableUpdate);
              } else {
                void shield.checkForUpdates(true);
              }
            }}
          />
        )}
      </Suspense>
    </div>
  );
}
