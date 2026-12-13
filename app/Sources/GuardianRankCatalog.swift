import SwiftUI

// MARK: - 九景

struct GuardianRealm: Equatable {
    let name: String
    let motto: String

    static func forLevel(_ level: Int) -> GuardianRealm {
        switch level {
        case ...3: return GuardianRealm(name: "卷一 · 人间", motto: "一灯一雨，守此方寸")
        case 4...6: return GuardianRealm(name: "卷二 · 山水", motto: "晴川星野，万壑松风")
        default: return GuardianRealm(name: "卷三 · 云霄", motto: "虎啸深山，龙行九霄")
        }
    }
}

struct GuardianRankEdition: Identifiable, Equatable {
    let level: Int
    let title: String
    let editionName: String
    let soundName: String
    let inscription: String
    let minPower: Int

    var id: Int { level }
    var realm: GuardianRealm { GuardianRealm.forLevel(level) }

    /// 每张卡独有的光效名（见 GuardianCardSheen）。
    var lightName: String {
        ["烛影摇红", "雨丝流光", "暗香浮动", "云破天光", "星尘流光", "山岚出岫", "霜月凝银", "泥金闪烁", "云海流金"][max(0, min(8, level - 1))]
    }

    /// 朱印上的品级大写数字（壹 … 玖）。
    var sealGlyph: String {
        let glyphs = ["壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"]
        return glyphs[max(0, min(glyphs.count - 1, level - 1))]
    }

    static let all: [GuardianRankEdition] = [
        GuardianRankEdition(
            level: 1,
            title: "雪夜明灯",
            editionName: "檐下",
            soundName: "檐铃",
            inscription: "雪压千山静，一灯知客归",
            minPower: 0
        ),
        GuardianRankEdition(
            level: 2,
            title: "烟雨人家",
            editionName: "江南",
            soundName: "雨滴",
            inscription: "春雨过桥去，半声留小楼",
            minPower: 40
        ),
        GuardianRankEdition(
            level: 3,
            title: "疏影照溪",
            editionName: "孤山",
            soundName: "琴弦",
            inscription: "月从溪底出，照见一枝寒",
            minPower: 100
        ),
        GuardianRankEdition(
            level: 4,
            title: "鹤渡晴川",
            editionName: "春水",
            soundName: "风铃",
            inscription: "双翼分晴色，一江流翠微",
            minPower: 200
        ),
        GuardianRankEdition(
            level: 5,
            title: "星河入梦",
            editionName: "夜泊",
            soundName: "星音",
            inscription: "舟轻疑在梦，星落满衣襟",
            minPower: 350
        ),
        GuardianRankEdition(
            level: 6,
            title: "万壑松风",
            editionName: "层峦",
            soundName: "山鼓",
            inscription: "瀑落千寻白，松留一壑秋",
            minPower: 550
        ),
        GuardianRankEdition(
            level: 7,
            title: "白虎啸月",
            editionName: "霜崖",
            soundName: "洞箫",
            inscription: "一啸千峰雪，松间月满弦",
            minPower: 800
        ),
        GuardianRankEdition(
            level: 8,
            title: "丹凤朝阳",
            editionName: "丹霞",
            soundName: "编钟",
            inscription: "丹羽裁朝日，飞红染万山",
            minPower: 1200
        ),
        GuardianRankEdition(
            level: 9,
            title: "飞龙在天",
            editionName: "云海",
            soundName: "云磬",
            inscription: "长风开碧落，曙色上龙鳞",
            minPower: 1800
        )
    ]
}
