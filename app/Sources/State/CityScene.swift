import Foundation

/// Each sheet holds six rows of two panoramas in display order.
struct CityScene: Equatable {
    let title: String
    let index: Int

    private static let names = [
        "洛杉矶,Los Angeles",
        "纽约,New York,New York City",
        "旧金山,San Francisco",
        "西雅图,Seattle",
        "圣何塞,San Jose",
        "芝加哥,Chicago",
        "达拉斯,Dallas",
        "迈阿密,Miami",
        "华盛顿,Washington,Washington DC,Washington D.C.",
        "拉斯维加斯,Las Vegas",
        "波士顿,Boston",
        "亚特兰大,Atlanta",
        "东京,Tokyo,東京都",
        "大阪,Osaka,大阪市",
        "首尔,Seoul",
        "香港,Hong Kong",
        "台北,Taipei,Taipei City",
        "新加坡,Singapore",
        "上海,Shanghai",
        "北京,Beijing",
        "深圳,Shenzhen",
        "广州,Guangzhou",
        "曼谷,Bangkok",
        "吉隆坡,Kuala Lumpur",
        "伦敦,London",
        "巴黎,Paris",
        "法兰克福,Frankfurt,Frankfurt am Main",
        "柏林,Berlin",
        "阿姆斯特丹,Amsterdam",
        "都柏林,Dublin",
        "苏黎世,Zurich",
        "马德里,Madrid",
        "巴塞罗那,Barcelona",
        "罗马,Rome,Roma",
        "米兰,Milan,Milano",
        "维也纳,Vienna,Wien",
        "悉尼,Sydney",
        "墨尔本,Melbourne",
        "奥克兰,Auckland",
        "雅加达,Jakarta",
        "马尼拉,Manila",
        "胡志明市,Ho Chi Minh City,Ho Chi Minh",
        "河内,Hanoi",
        "孟买,Mumbai",
        "新德里,New Delhi",
        "班加罗尔,Bangalore,Bengaluru",
        "迪拜,Dubai",
        "多哈,Doha",
        "多伦多,Toronto",
        "温哥华,Vancouver",
        "蒙特利尔,Montreal",
        "墨西哥城,Mexico City,Ciudad de Mexico",
        "圣保罗,Sao Paulo",
        "里约热内卢,Rio de Janeiro",
        "布宜诺斯艾利斯,Buenos Aires",
        "圣地亚哥,Santiago",
        "利马,Lima",
        "波哥大,Bogota",
        "凤凰城,Phoenix",
        "波特兰,Portland",
        "斯德哥尔摩,Stockholm",
        "赫尔辛基,Helsinki",
        "奥斯陆,Oslo",
        "哥本哈根,Copenhagen",
        "华沙,Warsaw",
        "布拉格,Prague",
        "莫斯科,Moscow",
        "伊斯坦布尔,Istanbul",
        "开罗,Cairo",
        "开普敦,Cape Town",
        "约翰内斯堡,Johannesburg",
        "内罗毕,Nairobi",
    ]

    private static func key(_ name: String) -> String {
        name.folding(options: [.caseInsensitive, .diacriticInsensitive, .widthInsensitive],
                     locale: Locale(identifier: "en_US_POSIX"))
            .filter { $0.isLetter || $0.isNumber }
    }

    private static let lookup: [String: CityScene] = {
        var result = [String: CityScene]()
        for (index, row) in names.enumerated() {
            let names = row.components(separatedBy: ",")
            let scene = CityScene(title: names[0], index: index)
            for name in names { result[key(name)] = scene }
            result[names[0] + "市"] = scene
        }
        return result
    }()

    // Identity presets use the Berlin zone for Frankfurt. Never use this mapping for an observed exit.
    static func background(forTimeZone zone: String) -> CityScene {
        if zone == "Europe/Berlin" { return resolve("Frankfurt") }
        return resolve(zone.split(separator: "/").last.map(String.init))
    }

    static func resolve(_ city: String?) -> CityScene {
        let name = city?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        let normalized = key(name)
        let unknown = ["", "unknown", "na", "未知", "未检测"].contains(normalized)
        return lookup[normalized] ?? CityScene(title: unknown ? "位置未知" : name, index: 0)
    }
}
