import { useEffect, useState } from "react";
import { Check, Info, Lock, Sparkles, Volume2 } from "lucide-react";
import { soundEngine } from "@/audio/soundEngine";
import { getDisplayEditionForWardrobe, type GuardianBoardSnapshot } from "@/state/eventsAnalytics";
import { GUARDIAN_RANK_EDITIONS, getGuardianEdition, rankCssVars } from "@/state/guardianCatalog";
import { ShieldChip, ShieldCloseButton, ShieldGhostButton, ShieldMeterBar, ShieldPrimaryButton } from "@/components/ui/ShieldPrimitives";
import { ClawdPixelMascot } from "./ClawdPixelMascot";
import { GuardianCardArtwork } from "./GuardianCardArtwork";
import { GuardianIdCard } from "./GuardianIdCard";

const POWER_RULES = "战力（近 30 天）：自动断流 +15 · 同区换节点 +20 · 守护一天 +12 · 自动巡检 +10 · 每次拦截 +1";

export function GuardianPromotionSheet({
  snapshot,
  serialText,
  holderLabel,
  initialLevel,
  equippedCardLevel,
  onEquipLevel,
  onClose,
}: {
  snapshot: GuardianBoardSnapshot;
  serialText: string;
  holderLabel: string;
  initialLevel: number;
  equippedCardLevel: number | null;
  onEquipLevel: (level: number | null) => void;
  onClose: () => void;
}) {
  const [selectedLevel, setSelectedLevel] = useState(initialLevel);
  const tier = snapshot.tier;
  const edition = getGuardianEdition(selectedLevel);
  const unlocked = tier.power >= edition.minPower;
  const currentWorn = getDisplayEditionForWardrobe(equippedCardLevel, tier);
  const wearing = unlocked && currentWorn.level === edition.level;
  const accent = rankCssVars(edition.level).surfaceAccent;
  const ownedCount = GUARDIAN_RANK_EDITIONS.filter((e) => tier.power >= e.minPower).length;

  useEffect(() => {
    soundEngine.play("sheetOpen");
    const timer = window.setTimeout(() => {
      soundEngine.playCardSignature(initialLevel, tier.power >= getGuardianEdition(initialLevel).minPower);
    }, 90);
    return () => {
      window.clearTimeout(timer);
      soundEngine.stopCardSound();
    };
  }, [initialLevel, tier.power]);

  const handleClose = () => {
    soundEngine.stopCardSound();
    soundEngine.play("sheetClose");
    onClose();
  };

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="守护者卡册"
      className="fixed inset-0 flex items-center justify-center p-6"
      style={{ zIndex: "var(--z-modal)", background: "var(--backdrop-scrim)" }}
      onClick={handleClose}
    >
      <div
        className="animate-condense-in max-h-[90vh] w-full max-w-[800px] overflow-y-auto rounded-[22px] border p-7"
        style={{
          background: "var(--card-surface)",
          borderColor: "var(--card-border)",
          boxShadow: "var(--modal-shadow)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        {/* Header */}
        <div className="flex items-center justify-between gap-3">
          <div>
            <h2 className="text-[20px] font-bold" style={{ color: "var(--ink-primary)" }}>
              守护者卡册
            </h2>
            <div className="font-mono-num mt-0.5 text-[12px]" style={{ color: "var(--subtle-label)" }}>
              LV.{tier.level} {tier.title} · 战力 {tier.power}
            </div>
          </div>
          <ShieldCloseButton size={28} onClick={handleClose} />
        </div>

        {/* Main Card + Fixed Detail */}
        <div className="mt-5 grid grid-cols-1 gap-7 md:grid-cols-[340px_1fr]">
          <div className="flex items-center justify-center">
            <GuardianIdCard
              edition={edition}
              serialText={serialText}
              holderLabel={holderLabel}
              isLocked={!unlocked}
              width={340}
            />
          </div>

          <div className="flex min-h-[212px] flex-col justify-between">
            <div>
              <div className="text-[12px] font-semibold" style={{ color: accent }}>
                {edition.realm.name}
              </div>
              <div className="mt-1 flex items-center gap-2.5">
                <span className="font-song text-[28px] font-extrabold" style={{ color: "var(--ink-primary)" }}>
                  {edition.title}
                </span>
                <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
                  LV.{edition.level}
                </span>
                <button
                  type="button"
                  title={`试听「${edition.editionName}」专属声景`}
                  onClick={() => soundEngine.playCardSignature(edition.level, unlocked)}
                  className="inline-flex h-6 w-6 cursor-pointer items-center justify-center rounded-full"
                  style={{ background: "var(--recessed-tray)", color: "var(--subtle-label)" }}
                >
                  <Volume2 className="h-3.5 w-3.5" />
                </button>
                <div className="ml-auto">
                  {wearing ? (
                    <ShieldChip text="佩戴中" icon={<Check className="h-3 w-3" />} tone="good" />
                  ) : !unlocked ? (
                    <ShieldChip text="未解锁" icon={<Lock className="h-3 w-3" />} tone="neutral" />
                  ) : tier.level === edition.level ? (
                    <ShieldChip text="当前等级" tone="neutral" />
                  ) : (
                    <ShieldChip text="已解锁" tone="neutral" />
                  )}
                </div>
              </div>

              <div className="font-song mt-1 text-[15px] font-semibold" style={{ color: "var(--label-color)" }}>
                「{edition.inscription}」
              </div>
            </div>

            <div className="my-3 overflow-hidden rounded-[12px]" style={{ background: "var(--recessed-tray)" }}>
              <div className="flex h-9 items-center justify-between px-3.5 text-[13px]">
                <span style={{ color: "var(--subtle-label)" }}>卡面</span>
                <span className="font-semibold" style={{ color: "var(--ink-primary)" }}>
                  {edition.editionName}
                </span>
              </div>
              <div className="ml-3.5 h-px" style={{ background: "var(--divider-color)" }} />
              <div className="flex h-9 items-center justify-between px-3.5 text-[13px]">
                <span style={{ color: "var(--subtle-label)" }}>光效</span>
                <span className="font-semibold" style={{ color: "var(--ink-primary)" }}>
                  {edition.lightName}
                </span>
              </div>
            </div>

            {unlocked ? (
              <div className="flex items-center gap-2.5">
                {wearing ? (
                  <span
                    className="inline-flex h-[38px] items-center rounded-[10px] px-4 text-[13.5px] font-medium"
                    style={{ background: "var(--recessed-tray)", color: "var(--subtle-label)" }}
                  >
                    正在佩戴
                  </span>
                ) : (
                  <ShieldPrimaryButton
                    title="佩戴此卡面"
                    icon={<Sparkles className="h-3.5 w-3.5" />}
                    onClick={() => {
                      soundEngine.play("equipChime");
                      onEquipLevel(edition.level);
                    }}
                  />
                )}
                {equippedCardLevel !== null && (
                  <ShieldGhostButton
                    title="跟随等级"
                    titleAttr="以后晋升时自动换上最新卡面"
                    onClick={() => onEquipLevel(null)}
                  />
                )}
                <span className="ml-auto inline-flex items-center" title={`只换卡面，等级与战力不变。\n${POWER_RULES}`}>
                  <Info className="h-3.5 w-3.5" style={{ color: "var(--subtle-label)" }} />
                </span>
              </div>
            ) : (
              <div className="flex flex-col gap-2" title={POWER_RULES}>
                <div className="flex items-center justify-between text-[12px]">
                  <span style={{ color: "var(--subtle-label)" }}>战力 {edition.minPower} 解锁</span>
                  <span className="font-mono-num font-semibold" style={{ color: accent }}>
                    还差 {Math.max(0, edition.minPower - tier.power)}
                  </span>
                </div>
                <ShieldMeterBar value={Math.min(1, tier.power / Math.max(1, edition.minPower))} color={accent} height={5} />
              </div>
            )}
          </div>
        </div>

        <div className="my-5 h-px" style={{ background: "var(--divider-color)" }} />

        {/* Nine-Rank Gallery */}
        <div>
          <div className="mb-3 flex items-baseline gap-2">
            <span className="text-[13px] font-semibold" style={{ color: "var(--ink-primary)" }}>
              全部卡面
            </span>
            <span className="font-mono-num text-[12px]" style={{ color: "var(--subtle-label)" }}>
              {ownedCount} / {GUARDIAN_RANK_EDITIONS.length}
            </span>
          </div>

          <div className="grid grid-cols-5 gap-2.5 md:grid-cols-9">
            {GUARDIAN_RANK_EDITIONS.map((item) => {
              const itemUnlocked = tier.power >= item.minPower;
              const itemWearing = itemUnlocked && currentWorn.level === item.level;
              const isSelected = selectedLevel === item.level;
              const v = rankCssVars(item.level);
              return (
                <button
                  key={item.level}
                  type="button"
                  onClick={() => {
                    soundEngine.playCardSignature(item.level, itemUnlocked);
                    setSelectedLevel(item.level);
                  }}
                  title={itemUnlocked ? item.title : `${item.title} · 战力 ${item.minPower} 解锁`}
                  className="flex cursor-pointer flex-col items-center gap-1.5"
                >
                  <div
                    className="relative flex aspect-[1.6] w-full items-center justify-center overflow-hidden rounded-[8px] border transition-transform hover:scale-[1.03]"
                    style={{
                      background: `linear-gradient(135deg, ${v.bg1}, ${v.bg2}, ${v.bg3})`,
                      borderColor: isSelected ? "var(--ink-primary)" : "var(--card-border)",
                      borderWidth: isSelected ? 1.8 : 1,
                    }}
                  >
                    <GuardianCardArtwork level={item.level} />
                    <div className="relative translate-y-0.5">
                      <ClawdPixelMascot level={item.level} pixelSize={1.5} showShadow={false} />
                    </div>
                    {!itemUnlocked && (
                      <div
                        className="absolute inset-0 flex items-start justify-end p-1"
                        style={{ background: "var(--card-locked-scrim)" }}
                      >
                        <Lock className="h-2.5 w-2.5" style={{ color: "var(--card-face-ink-light)" }} />
                      </div>
                    )}
                    {itemWearing && (
                      <span
                        className="absolute top-1 right-1 flex h-3.5 w-3.5 items-center justify-center rounded-full"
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
      </div>
    </div>
  );
}
