import SwiftUI

// MARK: - 九品宋韵卡册 · 三境九品 Collectible Card Catalog

/// 三境：守一隅（一灯、一雨、一梅）→ 御八方（瓷、盏、山）→ 镇山河（江、山、天）。
struct GuardianRealm: Equatable {
    let name: String
    let motto: String

    static func forLevel(_ level: Int) -> GuardianRealm {
        switch level {
        case ...3: return GuardianRealm(name: "初境 · 守一隅", motto: "一灯一雨，守此方寸")
        case 4...6: return GuardianRealm(name: "中境 · 御八方", motto: "瓷盏为器，山岳为骨")
        default: return GuardianRealm(name: "上境 · 镇山河", motto: "江山万里，海晏河清")
        }
    }
}

struct GuardianRankEdition: Identifiable, Equatable {
    let level: Int
    let title: String
    let editionName: String
    let gearDescription: String
    let inscription: String
    let inscriptionSource: String
    let minPower: Int

    var id: Int { level }
    var realm: GuardianRealm { GuardianRealm.forLevel(level) }

    /// 每张卡独有的光效名（见 GuardianCardSheen）。
    var lightName: String {
        ["烛影摇红", "雨丝流光", "暗香浮动", "云破天光", "曜变虹彩", "山岚出岫", "月涌大江", "泥金闪烁", "瑞鹤流金"][max(0, min(8, level - 1))]
    }

    /// 朱印上的品级大写数字（壹 … 玖）。
    var sealGlyph: String {
        let glyphs = ["壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"]
        return glyphs[max(0, min(glyphs.count - 1, level - 1))]
    }

    static let all: [GuardianRankEdition] = [
        GuardianRankEdition(
            level: 1,
            title: "秉烛巡夜",
            editionName: "定窑月白",
            gearDescription: "提灯小 C · 一盏暖烛 · 牙白瓷面刻花与金扣芒口",
            inscription: "一灯如豆，长夜可守",
            inscriptionSource: "卡面自题",
            minPower: 0
        ),
        GuardianRankEdition(
            level: 2,
            title: "听雨司更",
            editionName: "米家烟雨",
            gearDescription: "斗笠小 C · 招手报更 · 米点云山与斜风细雨",
            inscription: "小楼一夜听春雨",
            inscriptionSource: "陆游《临安春雨初霁》",
            minPower: 40
        ),
        GuardianRankEdition(
            level: 3,
            title: "寒梅守岁",
            editionName: "孤山疏影",
            gearDescription: "簪花小 C · 鬓边一朵红梅 · 绢本梅枝横斜",
            inscription: "疏影横斜水清浅",
            inscriptionSource: "林逋《山园小梅》",
            minPower: 100
        ),
        GuardianRankEdition(
            level: 4,
            title: "天青执盾",
            editionName: "汝窑天青",
            gearDescription: "天青瓷盾小 C · 冰裂开片 · 雨霁云破天光",
            inscription: "雨过天青云破处",
            inscriptionSource: "古人咏天青釉色",
            minPower: 200
        ),
        GuardianRankEdition(
            level: 5,
            title: "曜变观星",
            editionName: "建窑曜变",
            gearDescription: "星瞳小 C · 手捧建盏 · 黑釉盏心星斑流转",
            inscription: "人间有味是清欢",
            inscriptionSource: "苏轼《浣溪沙》",
            minPower: 350
        ),
        GuardianRankEdition(
            level: 6,
            title: "千仞镇岳",
            editionName: "溪山行旅",
            gearDescription: "展脚幞头小 C · 手持笏板 · 雨点皴巨嶂飞瀑",
            inscription: "千仞壁立，风雨不移",
            inscriptionSource: "卡面自题 · 致范宽",
            minPower: 550
        ),
        GuardianRankEdition(
            level: 7,
            title: "赤壁横江",
            editionName: "赤壁夜游",
            gearDescription: "幞头小 C · 振臂朱盾 · 朱崖明月与一叶孤舟",
            inscription: "惟江上之清风，与山间之明月",
            inscriptionSource: "苏轼《前赤壁赋》",
            minPower: 800
        ),
        GuardianRankEdition(
            level: 8,
            title: "坐镇江山",
            editionName: "千里青绿",
            gearDescription: "金边幞头小 C · 青绿玉盾 · 石青石绿千里江山",
            inscription: "江山如画，一时多少豪杰",
            inscriptionSource: "苏轼《赤壁怀古》",
            minPower: 1200
        ),
        GuardianRankEdition(
            level: 9,
            title: "海晏河清",
            editionName: "瑞鹤祥云",
            gearDescription: "金翅幞头小 C · 仙鹤相随 · 天青瑞鹤泥金描边",
            inscription: "仙禽告瑞忽来仪",
            inscriptionSource: "宋徽宗《瑞鹤图》题诗",
            minPower: 1800
        )
    ]
}
