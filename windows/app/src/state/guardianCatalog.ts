// ============================================================================
// 九品宋韵卡册 · 三境九品 Collectible Card Catalog (1:1 Mirror of GuardianRankCatalog.swift)
// ============================================================================

export interface GuardianRealm {
  name: string;
  motto: string;
}

export interface GuardianRankEdition {
  level: number;
  title: string;
  editionName: string;
  gearDescription: string;
  inscription: string;
  inscriptionSource: string;
  minPower: number;
  lightName: string;
  sealGlyph: string;
  realm: GuardianRealm;
  isLightFace: boolean;
}

export function realmForLevel(level: number): GuardianRealm {
  if (level <= 3) return { name: "初境 · 守一隅", motto: "一灯一雨，守此方寸" };
  if (level <= 6) return { name: "中境 · 御八方", motto: "瓷盏为器，山岳为骨" };
  return { name: "上境 · 镇山河", motto: "江山万里，海晏河清" };
}

export const GUARDIAN_RANK_EDITIONS: readonly [GuardianRankEdition, ...GuardianRankEdition[]] = [
  {
    level: 1,
    title: "秉烛巡夜",
    editionName: "定窑月白",
    gearDescription: "提灯小 C · 一盏暖烛 · 牙白瓷面刻花与金扣芒口",
    inscription: "一灯如豆，长夜可守",
    inscriptionSource: "卡面自题",
    minPower: 0,
    lightName: "烛影摇红",
    sealGlyph: "壹",
    realm: realmForLevel(1),
    isLightFace: true,
  },
  {
    level: 2,
    title: "听雨司更",
    editionName: "米家烟雨",
    gearDescription: "斗笠小 C · 招手报更 · 米点云山与斜风细雨",
    inscription: "小楼一夜听春雨",
    inscriptionSource: "陆游《临安春雨初霁》",
    minPower: 40,
    lightName: "雨丝流光",
    sealGlyph: "贰",
    realm: realmForLevel(2),
    isLightFace: false,
  },
  {
    level: 3,
    title: "寒梅守岁",
    editionName: "孤山疏影",
    gearDescription: "簪花小 C · 鬓边一朵红梅 · 绢本梅枝横斜",
    inscription: "疏影横斜水清浅",
    inscriptionSource: "林逋《山园小梅》",
    minPower: 100,
    lightName: "暗香浮动",
    sealGlyph: "叁",
    realm: realmForLevel(3),
    isLightFace: true,
  },
  {
    level: 4,
    title: "天青执盾",
    editionName: "汝窑天青",
    gearDescription: "天青瓷盾小 C · 冰裂开片 · 雨霁云破天光",
    inscription: "雨过天青云破处",
    inscriptionSource: "古人咏天青釉色",
    minPower: 200,
    lightName: "云破天光",
    sealGlyph: "肆",
    realm: realmForLevel(4),
    isLightFace: true,
  },
  {
    level: 5,
    title: "曜变观星",
    editionName: "建窑曜变",
    gearDescription: "星瞳小 C · 手捧建盏 · 黑釉盏心星斑流转",
    inscription: "人间有味是清欢",
    inscriptionSource: "苏轼《浣溪沙》",
    minPower: 350,
    lightName: "曜变虹彩",
    sealGlyph: "伍",
    realm: realmForLevel(5),
    isLightFace: false,
  },
  {
    level: 6,
    title: "千仞镇岳",
    editionName: "溪山行旅",
    gearDescription: "展脚幞头小 C · 手持笏板 · 雨点皴巨嶂飞瀑",
    inscription: "千仞壁立，风雨不移",
    inscriptionSource: "卡面自题 · 致范宽",
    minPower: 550,
    lightName: "山岚出岫",
    sealGlyph: "陆",
    realm: realmForLevel(6),
    isLightFace: false,
  },
  {
    level: 7,
    title: "赤壁横江",
    editionName: "赤壁夜游",
    gearDescription: "幞头小 C · 振臂朱盾 · 朱崖明月与一叶孤舟",
    inscription: "惟江上之清风，与山间之明月",
    inscriptionSource: "苏轼《前赤壁赋》",
    minPower: 800,
    lightName: "月涌大江",
    sealGlyph: "柒",
    realm: realmForLevel(7),
    isLightFace: false,
  },
  {
    level: 8,
    title: "坐镇江山",
    editionName: "千里青绿",
    gearDescription: "金边幞头小 C · 青绿玉盾 · 石青石绿千里江山",
    inscription: "江山如画，一时多少豪杰",
    inscriptionSource: "苏轼《赤壁怀古》",
    minPower: 1200,
    lightName: "泥金闪烁",
    sealGlyph: "捌",
    realm: realmForLevel(8),
    isLightFace: false,
  },
  {
    level: 9,
    title: "海晏河清",
    editionName: "瑞鹤祥云",
    gearDescription: "金翅幞头小 C · 仙鹤相随 · 天青瑞鹤泥金描边",
    inscription: "仙禽告瑞忽来仪",
    inscriptionSource: "宋徽宗《瑞鹤图》题诗",
    minPower: 1800,
    lightName: "瑞鹤流金",
    sealGlyph: "玖",
    realm: realmForLevel(9),
    isLightFace: false,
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
