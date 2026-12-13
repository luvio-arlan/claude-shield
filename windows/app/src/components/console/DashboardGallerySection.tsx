import { useEffect, useState } from "react";
import { Check, Info, Lock, Move3d, RefreshCw, Sparkles, Volume2 } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { useShield } from "@/state/useShield";
import { getDisplayEditionForWardrobe } from "@/state/eventsAnalytics";
import { GUARDIAN_RANK_EDITIONS, getGuardianEdition, rankCssVars } from "@/state/guardianCatalog";
import { ShieldCard } from "@/components/ui/ShieldPrimitives";
import { GuardianCardArtwork } from "@/components/guardian/GuardianCardArtwork";
import { GuardianFlipCard3D } from "@/components/guardian/GuardianIdCard";
import { GuardianAchievementWallCard } from "./DashboardEventsWidgets";

const POWER_RULES = "积分（近 30 天）：自动断流 +15 · 切换节点 +20 · 有记录的每一天 +12 · 巡检通过 +10 · 每次拦截 +1";

const REALM_GROUPS = [
  { title: "卷一 · 人间", motto: "一灯一雨，守此方寸", levels: [1, 2, 3] },
  { title: "卷二 · 山水", motto: "晴川星野，万壑松风", levels: [4, 5, 6] },
  { title: "卷三 · 云霄", motto: "虎啸深山，龙行九霄", levels: [7, 8, 9] },
] as const;

export function DashboardGallerySection() {
  const shield = useShield();
  const snapshot = shield.boardSnapshot;
  const tier = snapshot.tier;
  const currentWorn = getDisplayEditionForWardrobe(shield.equippedCardLevel, tier);

  const [selectedLevel, setSelectedLevel] = useState<number | null>(null);
  const [flipped, setFlipped] = useState(false);

  const activeLevel = selectedLevel ?? currentWorn.level;
  const edition = getGuardianEdition(activeLevel);
  const unlocked = tier.power >= edition.minPower;
  const wearing = unlocked && currentWorn.level === edition.level;
  const vars = rankCssVars(edition.level);
  const ownedCount = GUARDIAN_RANK_EDITIONS.filter((e) => tier.power >= e.minPower).length;
  const activeProfileName =
    shield.profileStore?.profiles.find((p) => p.id === shield.profileStore?.active_profile_id)?.name ?? "主力身份";

  useEffect(() => {
    return () => soundEngine.stopCardSound();
  }, []);

  useEffect(() => {
    const navigate = (event: KeyboardEvent) => {
      if (event.altKey || event.ctrlKey || event.metaKey) return;
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight") return;
      event.preventDefault();
      const next = ((activeLevel + (event.key === "ArrowRight" ? 9 : 7)) % 9) + 1;
      setFlipped(false);
      setSelectedLevel(next);
      soundEngine.playCardSignature(next, tier.power >= getGuardianEdition(next).minPower);
    };
    window.addEventListener("keydown", navigate);
    return () => window.removeEventListener("keydown", navigate);
  }, [activeLevel, tier.power]);

  const selectCard = (level: number) => {
    setFlipped(false);
    setSelectedLevel(level);
    soundEngine.playCardSignature(level, tier.power >= getGuardianEdition(level).minPower);
  };

  return (
    <div className="space-y-4.5">
      {/* Obsidian Spotlight Exhibition Vault */}
      <section
        aria-label="九景藏馆主展台"
        className="relative overflow-hidden rounded-[22px] border p-6 lg:p-7"
        style={{
          background: "linear-gradient(135deg, var(--obsidian-bg-1), var(--obsidian-bg-2) 52%, var(--obsidian-bg-3))",
          borderColor: `color-mix(in srgb, ${vars.rim} 32%, var(--obsidian-border))`,
          boxShadow: "var(--obsidian-shadow)",
        }}
      >
        {/* Dynamic Dual-Color Ambient Aura + Top Gallery Spotlight */}
        <div
          className="pointer-events-none absolute inset-0 transition-all duration-500"
          style={{
            background: `radial-gradient(circle at 26% 48%, color-mix(in srgb, ${vars.foil1} 26%, transparent), transparent 52%), radial-gradient(circle at 74% 18%, color-mix(in srgb, ${vars.rim} 18%, transparent), transparent 46%), var(--obsidian-spotlight)`,
          }}
        />

        <div className="relative grid grid-cols-1 items-center gap-7 lg:grid-cols-[384px_1fr]">
          {/* Left 3D Pedestal */}
          <div className="flex flex-col items-center gap-3.5">
            <div className="relative pb-2">
              <div
                className="pointer-events-none absolute right-6 -bottom-1 left-6 h-5 rounded-full blur-md"
                style={{ background: `color-mix(in srgb, ${vars.foil1} 30%, transparent)` }}
              />
              <GuardianFlipCard3D
                edition={edition}
                serialText={shield.serialFormatted}
                holderLabel={activeProfileName}
                unlocked={unlocked}
                guardedDays={snapshot.guardedDays}
                power30d={tier.power}
                isFlipped={flipped}
                onToggleFlip={() => setFlipped((f) => !f)}
                width={384}
              />
            </div>

            <div className="flex items-center gap-3.5 text-[11px]" style={{ color: "var(--obsidian-subtle)" }}>
              <span className="inline-flex items-center gap-1">
                <RefreshCw className="h-3 w-3" /> 单击翻面
              </span>
              <span className="inline-flex items-center gap-1">
                <Move3d className="h-3 w-3" /> 拖拽旋转
              </span>
              <span>← → 方向键切景</span>
            </div>
          </div>

          {/* Right Collector Plaque */}
          <div className="flex min-w-0 flex-col justify-between">
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-2 text-[12px]">
                  <span className="font-semibold" style={{ color: vars.rim }}>
                    {edition.realm.name}
                  </span>
                  <span style={{ color: "var(--obsidian-subtle)" }}>/</span>
                  <span style={{ color: "var(--obsidian-muted)" }}>
                    {edition.lightName} · {edition.soundName}
                  </span>
                </div>

                <span
                  className="inline-flex h-[22px] items-center gap-1 rounded-full border px-2.5 text-[11px] font-semibold"
                  style={
                    wearing
                      ? {
                          color: "var(--obsidian-wearing-fg)",
                          background: "var(--obsidian-wearing-bg)",
                          borderColor: "var(--obsidian-wearing-border)",
                        }
                      : !unlocked
                        ? {
                            color: "var(--obsidian-muted)",
                            background: "var(--obsidian-pill-bg)",
                            borderColor: "var(--obsidian-pill-border)",
                          }
                        : {
                            color: tier.level === edition.level ? vars.rim : "var(--obsidian-ink)",
                            background: "var(--obsidian-pill-bg)",
                            borderColor: "var(--obsidian-pill-border)",
                          }
                  }
                >
                  {wearing && <Check className="h-3 w-3" />}
                  {!unlocked && <Lock className="h-2.5 w-2.5" />}
                  {wearing ? "佩戴中" : !unlocked ? "未解锁" : tier.level === edition.level ? "当前等级" : "已解锁"}
                </span>
              </div>

              <div className="mt-2.5 flex flex-wrap items-center gap-3">
                <h2 className="font-song text-[32px] font-extrabold leading-tight tracking-[2.5px]" style={{ color: "var(--obsidian-ink)" }}>
                  {edition.title}
                </h2>
                <button
                  type="button"
                  title={`试听 · ${edition.soundName}`}
                  onClick={() => soundEngine.playCardSignature(edition.level, unlocked)}
                  className="inline-flex h-[26px] cursor-pointer items-center gap-1.5 rounded-full border px-2.5 text-[11.5px] font-medium transition-colors"
                  style={{
                    background: "var(--obsidian-pill-bg)",
                    borderColor: "var(--obsidian-pill-border)",
                    color: "var(--obsidian-muted)",
                  }}
                >
                  <Volume2 className="h-3 w-3" />
                  <span>试听{edition.soundName}</span>
                </button>
              </div>

              <div
                className="font-song mt-3 text-[20px] leading-relaxed tracking-[3.5px]"
                style={{ color: "var(--obsidian-ink)" }}
              >
                {edition.inscription.split("，").map((line) => (
                  <div key={line}>{line}</div>
                ))}
              </div>
            </div>

            <div className="my-4 h-px" style={{ background: "var(--obsidian-divider)" }} />

            {unlocked ? (
              <div className="flex flex-wrap items-center gap-2.5">
                {wearing && shield.equippedCardLevel === null ? (
                  <span
                    className="inline-flex h-[34px] items-center gap-1.5 rounded-[10px] px-3 text-[12px] font-medium"
                    style={{ background: "var(--obsidian-pill-bg)", color: "var(--obsidian-muted)" }}
                  >
                    <Sparkles className="h-3.5 w-3.5" style={{ color: vars.rim }} />
                    当前自动跟随最高等级
                  </span>
                ) : !wearing ? (
                  <button
                    type="button"
                    onClick={() => {
                      soundEngine.play("equipChime");
                      shield.equipCardLevel(edition.level);
                    }}
                    className="inline-flex h-[34px] cursor-pointer items-center gap-1.5 rounded-[10px] px-4 text-[13px] font-semibold transition-opacity hover:opacity-92"
                    style={{
                      background: "linear-gradient(180deg, var(--obsidian-cta-top), var(--obsidian-cta-bot))",
                      color: "var(--obsidian-cta-fg)",
                    }}
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    <span>佩戴此卡面</span>
                  </button>
                ) : null}

                <button
                  type="button"
                  onClick={() => {
                    soundEngine.play("softTap");
                    setFlipped((f) => !f);
                  }}
                  className="inline-flex h-[34px] cursor-pointer items-center gap-1.5 rounded-[10px] border px-3 text-[12px] font-semibold transition-colors"
                  style={{
                    background: "var(--obsidian-pill-bg)",
                    borderColor: "var(--obsidian-pill-border)",
                    color: "var(--obsidian-ink)",
                  }}
                >
                  <RefreshCw className="h-3 w-3" />
                  <span>{flipped ? "查看正面" : "翻转卡背"}</span>
                </button>

                {shield.equippedCardLevel !== null && (
                  <button
                    type="button"
                    title="以后晋升时自动换上最新卡面"
                    onClick={() => shield.equipCardLevel(null)}
                    className="h-[34px] cursor-pointer rounded-[10px] px-2.5 text-[12px] font-semibold"
                    style={{ color: "var(--obsidian-muted)" }}
                  >
                    跟随等级
                  </button>
                )}
              </div>
            ) : (
              <div className="space-y-2.5" title={POWER_RULES}>
                <div className="flex items-center justify-between text-[12px]">
                  <span style={{ color: "var(--obsidian-muted)" }}>近 30 天积分达 {edition.minPower.toLocaleString()} 分解锁</span>
                  <span className="font-mono-num font-semibold" style={{ color: vars.rim }}>
                    还差 {Math.max(0, edition.minPower - tier.power).toLocaleString()} 分
                  </span>
                </div>
                <div className="h-1.5 w-full overflow-hidden rounded-full" style={{ background: "var(--obsidian-pill-bg)" }}>
                  <div
                    className="h-full rounded-full"
                    style={{
                      width: `${Math.max(4, Math.min(100, Math.round((tier.power / Math.max(1, edition.minPower)) * 100)))}%`,
                      background: `linear-gradient(90deg, ${vars.foil1}, ${vars.rim})`,
                    }}
                  />
                </div>
                <button
                  type="button"
                  onClick={() => {
                    soundEngine.play("softTap");
                    setFlipped((f) => !f);
                  }}
                  className="inline-flex h-[32px] cursor-pointer items-center gap-1.5 rounded-[10px] border px-3 text-[12px] font-semibold"
                  style={{
                    background: "var(--obsidian-pill-bg)",
                    borderColor: "var(--obsidian-pill-border)",
                    color: "var(--obsidian-ink)",
                  }}
                >
                  <RefreshCw className="h-3 w-3" />
                  <span>{flipped ? "查看正面" : "翻转卡背"}</span>
                </button>
              </div>
            )}

            <div className="mt-3.5 flex items-center justify-between gap-2 text-[11px]" style={{ color: "var(--obsidian-subtle)" }}>
              <span className="font-mono-num">
                当前第 {tier.level} 级 · {tier.title} · 近 30 天积分 {tier.power.toLocaleString()}
              </span>
              <span title={`只换卡面，等级与积分不变。\n${POWER_RULES}`} className="inline-flex items-center">
                <Info className="h-3.5 w-3.5" />
              </span>
            </div>
          </div>
        </div>
      </section>

      {/* Three-Realm Gallery Shelf */}
      <div className="space-y-3">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <div className="flex items-baseline gap-2">
            <h3 className="text-[15.5px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              三卷九景
            </h3>
            <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
              已收集 {ownedCount} / {GUARDIAN_RANK_EDITIONS.length}
            </span>
          </div>
          <span
            className="font-mono-num text-[12px]"
            style={{ color: tier.remaining !== null ? "var(--subtle-label)" : "var(--safe-green)" }}
          >
            {tier.remaining !== null && tier.nextTitle
              ? `再得 ${tier.remaining.toLocaleString()} 分解锁「${tier.nextTitle}」`
              : "九景已全数集齐"}
          </span>
        </div>

        <div className="grid grid-cols-1 gap-3 lg:grid-cols-3">
          {REALM_GROUPS.map((group) => (
            <ShieldCard key={group.title} padding="p-3.5">
              <div className="space-y-2.5">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
                    {group.title}
                  </span>
                  <span className="truncate text-[11px]" style={{ color: "var(--subtle-label)" }}>
                    {group.motto}
                  </span>
                </div>

                <div className="grid grid-cols-3 gap-2">
                  {group.levels.map((lv) => {
                    const item = getGuardianEdition(lv);
                    const itemUnlocked = tier.power >= item.minPower;
                    const itemWearing = itemUnlocked && currentWorn.level === item.level;
                    const isSelected = activeLevel === item.level;
                    const v = rankCssVars(item.level);
                    return (
                      <button
                        key={item.level}
                        type="button"
                        aria-pressed={isSelected}
                        onClick={() => selectCard(item.level)}
                        title={itemUnlocked ? `${item.title} · ${item.lightName}` : `${item.title} · 积分 ${item.minPower} 解锁`}
                        className="flex cursor-pointer flex-col items-center gap-1.5"
                      >
                        <div
                          className="relative aspect-[1.6] w-full overflow-hidden rounded-[8px] border transition-transform hover:scale-[1.03]"
                          style={{
                            background: `linear-gradient(135deg, ${v.bg1}, ${v.bg2}, ${v.bg3})`,
                            borderColor: isSelected ? v.rim : "var(--card-border)",
                            borderWidth: isSelected ? 2 : 1,
                          }}
                        >
                          <div className={itemUnlocked ? "h-full w-full" : "h-full w-full grayscale-[70%]"}>
                            <GuardianCardArtwork level={item.level} />
                          </div>
                          {!itemUnlocked && (
                            <div
                              className="absolute inset-0 flex items-start justify-start p-1"
                              style={{ background: "var(--card-locked-scrim)" }}
                            >
                              <Lock className="h-2.5 w-2.5" style={{ color: "var(--card-face-ink-light)" }} />
                            </div>
                          )}
                          {itemWearing && (
                            <span
                              className="absolute top-1 left-1 flex h-3.5 w-3.5 items-center justify-center rounded-full"
                              style={{ background: "var(--safe-green)", color: "var(--solid-fill-fg)" }}
                            >
                              <Check className="h-2.5 w-2.5" />
                            </span>
                          )}
                        </div>
                        <span
                          className="truncate text-[11px] font-semibold"
                          style={{
                            color: isSelected
                              ? "var(--ink-primary)"
                              : itemUnlocked
                                ? "var(--label-color)"
                                : "var(--subtle-label)",
                          }}
                        >
                          {item.title}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            </ShieldCard>
          ))}
        </div>
      </div>

      {/* Guardian Milestones */}
      <GuardianAchievementWallCard
        achievements={snapshot.achievements}
        unlockedCount={snapshot.unlockedCount}
      />
    </div>
  );
}
