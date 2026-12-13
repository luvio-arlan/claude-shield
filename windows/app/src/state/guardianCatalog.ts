// ============================================================================
// 九品宋韵卡册 · 三卷九景 Collectible Card Catalog (1:1 Mirror of GuardianRankCatalog.swift)
// ============================================================================

export interface GuardianRealm {
  name: string;
  motto: string;
}

export interface GuardianRankEdition {
  level: number;
  title: string;
  editionName: string;
  soundName: string;
  inscription: string;
  minPower: number;
  lightName: string;
  sealGlyph: string;
  realm: GuardianRealm;
}

export function realmForLevel(level: number): GuardianRealm {
  if (level <= 3) return { name: "卷一 · 人间", motto: "一灯一雨，守此方寸" };
  if (level <= 6) return { name: "卷二 · 山水", motto: "晴川星野，万壑松风" };
  return { name: "卷三 · 云霄", motto: "虎啸深山，龙行九霄" };
}

export const GUARDIAN_RANK_EDITIONS: readonly [GuardianRankEdition, ...GuardianRankEdition[]] = [
  {
    level: 1,
    title: "雪夜明灯",
    editionName: "檐下",
    soundName: "檐铃",
    inscription: "雪压千山静，一灯知客归",
    minPower: 0,
    lightName: "烛影摇红",
    sealGlyph: "壹",
    realm: realmForLevel(1),
  },
  {
    level: 2,
    title: "烟雨人家",
    editionName: "江南",
    soundName: "雨滴",
    inscription: "春雨过桥去，半声留小楼",
    minPower: 40,
    lightName: "雨丝流光",
    sealGlyph: "贰",
    realm: realmForLevel(2),
  },
  {
    level: 3,
    title: "疏影照溪",
    editionName: "孤山",
    soundName: "琴弦",
    inscription: "月从溪底出，照见一枝寒",
    minPower: 100,
    lightName: "暗香浮动",
    sealGlyph: "叁",
    realm: realmForLevel(3),
  },
  {
    level: 4,
    title: "鹤渡晴川",
    editionName: "春水",
    soundName: "风铃",
    inscription: "双翼分晴色，一江流翠微",
    minPower: 200,
    lightName: "云破天光",
    sealGlyph: "肆",
    realm: realmForLevel(4),
  },
  {
    level: 5,
    title: "星河入梦",
    editionName: "夜泊",
    soundName: "星音",
    inscription: "舟轻疑在梦，星落满衣襟",
    minPower: 350,
    lightName: "星尘流光",
    sealGlyph: "伍",
    realm: realmForLevel(5),
  },
  {
    level: 6,
    title: "万壑松风",
    editionName: "层峦",
    soundName: "山鼓",
    inscription: "瀑落千寻白，松留一壑秋",
    minPower: 550,
    lightName: "山岚出岫",
    sealGlyph: "陆",
    realm: realmForLevel(6),
  },
  {
    level: 7,
    title: "白虎啸月",
    editionName: "霜崖",
    soundName: "洞箫",
    inscription: "一啸千峰雪，松间月满弦",
    minPower: 800,
    lightName: "霜月凝银",
    sealGlyph: "柒",
    realm: realmForLevel(7),
  },
  {
    level: 8,
    title: "丹凤朝阳",
    editionName: "丹霞",
    soundName: "编钟",
    inscription: "丹羽裁朝日，飞红染万山",
    minPower: 1200,
    lightName: "泥金闪烁",
    sealGlyph: "捌",
    realm: realmForLevel(8),
  },
  {
    level: 9,
    title: "飞龙在天",
    editionName: "云海",
    soundName: "云磬",
    inscription: "长风开碧落，俯首见山河",
    minPower: 1800,
    lightName: "云海流金",
    sealGlyph: "玖",
    realm: realmForLevel(9),
  },
] as const;

export function getGuardianEdition(level: number): GuardianRankEdition {
  return GUARDIAN_RANK_EDITIONS.find((e) => e.level === level) ?? GUARDIAN_RANK_EDITIONS[0];
}

export function rankCssVars(level: number): {
  bg1: string;
  bg2: string;
  bg3: string;
  foil1: string;
  foil2: string;
  rim: string;
  surfaceAccent: string;
} {
  const lv = Math.max(1, Math.min(9, level));
  let surfaceAccent = "var(--warn-amber)";
  if (lv === 2 || lv === 4 || lv === 5) surfaceAccent = "var(--titanium-accent)";
  else if (lv === 3 || lv === 7) surfaceAccent = "var(--claude-spark)";
  else if (lv === 8) surfaceAccent = "var(--safe-green)";
  return {
    bg1: `var(--rank${lv}-bg-1)`,
    bg2: `var(--rank${lv}-bg-2)`,
    bg3: `var(--rank${lv}-bg-3)`,
    foil1: `var(--rank${lv}-foil-1)`,
    foil2: `var(--rank${lv}-foil-2)`,
    rim: `var(--rank${lv}-rim)`,
    surfaceAccent,
  };
}
