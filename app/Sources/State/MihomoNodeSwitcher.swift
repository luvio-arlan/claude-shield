import Combine
import Foundation

struct MihomoNodeMeta: Equatable, Sendable {
    let type: String
    let lastDelayMs: Int?

    var isBuiltInNonProxy: Bool {
        let lower = type.lowercased()
        return lower == "direct"
            || lower == "reject"
            || lower == "rejectdrop"
            || lower == "pass"
            || lower == "compatible"
    }

    var shortProtocolLabel: String? {
        switch type.lowercased() {
        case "shadowsocks", "ss": return "SS"
        case "shadowsocksr", "ssr": return "SSR"
        case "vmess": return "VMess"
        case "vless": return "VLESS"
        case "trojan": return "Trojan"
        case "hysteria": return "Hy1"
        case "hysteria2": return "Hy2"
        case "tuic": return "TUIC"
        case "wireguard": return "WG"
        case "anytls": return "AnyTLS"
        case "snell": return "Snell"
        case "socks5": return "SOCKS5"
        case "http": return "HTTP"
        case "selector": return "策略组"
        case "urltest": return "自动测速"
        case "fallback": return "故障转移"
        case "loadbalance": return "负载均衡"
        default:
            return type.isEmpty || isBuiltInNonProxy ? nil : type
        }
    }
}

@MainActor
final class MihomoNodeSwitcher: ObservableObject {
    static let shared = MihomoNodeSwitcher()

    private static let autoKey = "sameRegionAutoSwitch"
    private static let groupKey = "nodeSwitchPreferredGroup"
    private static let evaluateEvery: TimeInterval = 60
    private static let claudeHosts = ["anthropic.com", "claude.ai", "claude.com"]
    private nonisolated static let pseudoKeywords = [
        "剩余流量", "流量剩余", "剩余:", "剩余：", "到期", "过期", "官网", "网址",
        "套餐到期", "重置日", "下次重置", "订阅更新", "订阅地址", "距离下次",
        "expire", "remaining", "reset date", "traffic left"
    ]

    @Published var autoSwitchEnabled: Bool {
        didSet { UserDefaults.standard.set(autoSwitchEnabled, forKey: Self.autoKey) }
    }
    @Published var preferredGroup: String? {
        didSet { UserDefaults.standard.set(preferredGroup, forKey: Self.groupKey) }
    }
    @Published private(set) var selectorGroups: [String] = []
    @Published private(set) var groupNodes: [String: [String]] = [:]
    @Published private(set) var groupCurrentNode: [String: String] = [:]
    @Published private(set) var nodeMeta: [String: MihomoNodeMeta] = [:]
    @Published private(set) var isLoadingGroups: Bool = false
    @Published private(set) var detectedGroup: String?
    @Published private(set) var liveListenPort: Int?
    @Published private(set) var isSwitching = false

    private weak var vm: ShieldViewModel?
    private var cancellables = Set<AnyCancellable>()
    private var lastEvaluation = Date.distantPast
    private var isEvaluating = false
    private var hadDegradedSignal = false
    private var currentNode: String?
    private var lastVerifiedCountryByProfile: [String: String] = [:]

    private init() {
        autoSwitchEnabled = UserDefaults.standard.object(forKey: Self.autoKey) as? Bool ?? false
        preferredGroup = UserDefaults.standard.string(forKey: Self.groupKey)
    }

    func attach(vm: ShieldViewModel) {
        guard self.vm == nil else { return }
        self.vm = vm
        vm.$snapshot
            .receive(on: RunLoop.main)
            .sink { [weak self] _ in self?.evaluateIfDue() }
            .store(in: &cancellables)
        vm.$purity
            .compactMap { $0 }
            .receive(on: RunLoop.main)
            .sink { [weak self] p in self?.rememberReputation(p) }
            .store(in: &cancellables)
        recoverInterruptedSwitch()
    }

    // MARK: Controller access (local only; transport + whitelist in core/src/mihomo_ctl.rs)

    private func request(_ path: String, method: String = "GET", body: Data? = nil) async -> (Int, Data)? {
        let bodyText = body.flatMap { String(data: $0, encoding: .utf8) }
        let r = await Task.detached(priority: .utility) { CoreWorkerClient.shared.mihomoRequest(method: method, path: path, body: bodyText) }.value
        guard let r, r.status > 0 else { return nil }
        return (Int(r.status), Data(r.body.utf8))
    }

    private func json(_ path: String) async -> [String: Any]? {
        guard let (code, data) = await request(path), (200..<300).contains(code) else { return nil }
        return (try? JSONSerialization.jsonObject(with: data)) as? [String: Any]
    }

    private static func encode(_ name: String) -> String {
        name.addingPercentEncoding(withAllowedCharacters: .urlPathAllowed.subtracting(CharacterSet(charactersIn: "/?#"))) ?? name
    }

    private func discoverGroup() async -> (group: String, now: String, all: [String])? {
        if let bound = vm?.profileStore?.activeProfile?.mihomo_group?.trimmingCharacters(in: .whitespacesAndNewlines),
           !bound.isEmpty, let g = await selector(bound) {
            return (bound, g.now, g.all)
        }
        if let conns = await json("/connections")?["connections"] as? [[String: Any]] {
            for c in conns {
                let host = ((c["metadata"] as? [String: Any])?["host"] as? String ?? "").lowercased()
                guard Self.claudeHosts.contains(where: { host == $0 || host.hasSuffix("." + $0) }),
                      let chains = c["chains"] as? [String], chains.count >= 2 else { continue }
                for i in 1..<chains.count {
                    if let g = await selector(chains[i]), g.now == chains[i - 1] {
                        return (chains[i], g.now, g.all)
                    }
                }
            }
        }
        if let manual = preferredGroup, let g = await selector(manual) { return (manual, g.now, g.all) }
        if let detected = detectedGroup, let g = await selector(detected) { return (detected, g.now, g.all) }
        return nil
    }

    private func selector(_ name: String) async -> (now: String, all: [String])? {
        guard let p = await json("/proxies/\(Self.encode(name))"), (p["type"] as? String) == "Selector",
              let now = p["now"] as? String, let all = p["all"] as? [String] else { return nil }
        return (now, all)
    }

    private nonisolated static func isPseudoNode(_ name: String, meta: MihomoNodeMeta?) -> Bool {
        if meta?.isBuiltInNonProxy == true { return true }
        let lower = name.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if lower == "direct" || lower == "reject" || lower == "reject-drop" || lower == "pass" || lower == "compatible" {
            return true
        }
        return pseudoKeywords.contains { lower.contains($0) }
    }

    private nonisolated static func parseListenPort(_ cfg: [String: Any]?) -> Int? {
        guard let cfg else { return nil }
        for key in ["mixed-port", "port", "socks-port"] {
            if let p = cfg[key] as? Int, (1...65535).contains(p) { return p }
        }
        return nil
    }

    func refreshSelectorGroups() {
        guard !isLoadingGroups else { return }
        isLoadingGroups = true
        Task {
            defer { if isLoadingGroups { isLoadingGroups = false } }
            async let proxiesReq = request("/proxies")
            async let cfgJson = json("/configs")
            let (proxiesRes, cfgObj) = await (proxiesReq, cfgJson)
            let listenPort = Self.parseListenPort(cfgObj)
            if liveListenPort != listenPort { liveListenPort = listenPort }
            // An unavailable controller must not leave the previous client's picker active.
            @MainActor func clearSelectors() {
                selectorGroups = []
                groupNodes = [:]
                groupCurrentNode = [:]
                nodeMeta = [:]
                detectedGroup = nil
            }
            guard let (status, data) = proxiesRes, (200..<300).contains(status) else {
                return clearSelectors()
            }
            let parsed = await Task.detached(priority: .utility) { () -> ([String: MihomoNodeMeta], [String], [String: String], [String: [String]])? in
                guard let root = (try? JSONSerialization.jsonObject(with: data)) as? [String: Any],
                      let proxies = root["proxies"] as? [String: [String: Any]] else { return nil }
                var metaMap: [String: MihomoNodeMeta] = [:]
                for (name, info) in proxies {
                    let type = (info["type"] as? String) ?? ""
                    let history = info["history"] as? [[String: Any]]
                    let delay = history?.reversed().compactMap { $0["delay"] as? Int }.first(where: { $0 > 0 })
                    metaMap[name] = MihomoNodeMeta(type: type, lastDelayMs: delay)
                }
                let selectors = proxies.filter { ($0.value["type"] as? String) == "Selector" && $0.key != "GLOBAL" }
                let groups = selectors.map(\.key).sorted()
                let current = selectors.compactMapValues { $0["now"] as? String }
                let nodes = selectors.mapValues { info in
                    let raw = (info["all"] as? [String]) ?? []
                    return raw.filter { !Self.isPseudoNode($0, meta: metaMap[$0]) }
                }
                return (metaMap, groups, current, nodes)
            }.value
            guard let (metaMap, groups, current, nodes) = parsed else { return clearSelectors() }
            if let detectedGroup, nodes[detectedGroup] == nil { self.detectedGroup = nil }
            if nodeMeta != metaMap { nodeMeta = metaMap }
            if selectorGroups != groups { selectorGroups = groups }
            if groupCurrentNode != current { groupCurrentNode = current }
            if groupNodes != nodes { groupNodes = nodes }
            if detectedGroup == nil, let g = await discoverGroup(), detectedGroup != g.group {
                detectedGroup = g.group
            }
        }
    }

    private func delay(_ name: String) async -> UInt64? {
        let q = "url=https%3A%2F%2Fapi.anthropic.com&timeout=3000"
        guard let r = await json("/proxies/\(Self.encode(name))/delay?\(q)"), let d = r["delay"] as? Int, d > 0 else { return nil }
        return UInt64(d)
    }

    // MARK: Evaluation

    private func evaluateIfDue() {
        guard let vm else { return }
        guard autoSwitchEnabled || vm.profileStore?.activeProfile?.mihomo_group?.isEmpty == false else { return }
        let snap = vm.snapshot
        let profileKey = vm.profileStore?.active_profile_id ?? "primary"
        if snap.isSafe,
           let loc = (snap.claude_edge.loc ?? snap.tun.loc)?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
           loc.count == 2 {
            lastVerifiedCountryByProfile[profileKey] = loc
        }
        guard !isEvaluating, !isSwitching, !vm.isSystemAsleep, vm.isPathSatisfied,
              Date().timeIntervalSince(lastEvaluation) >= Self.evaluateEvery,
              !vm.spaceTransitionActive else { return }
        let purity = vm.purity.flatMap { ($0.exit_ip == snap.expected_ip || $0.exit_ip == snap.proxy.ip) ? $0 : nil }
        let latencyBad = snap.api_latency.grade == "C" || (snap.api_latency.warm_rtt_ms ?? 0) >= 1000
        let purityBad = purity?.combined_fraud_score != nil && (purity?.purity_score ?? 100) < 75
        let exitBad = !(snap.proxy.reachable && snap.claude_edge.reachable)
        let isDegraded = latencyBad || purityBad || exitBad
        // Steady-state fast path: when healthy and no Rust trigger timer needs resetting, skip
        // 60s `/connections` + `/proxies` + Rust plan polling completely.
        guard isDegraded || hadDegradedSignal else { return }
        hadDegradedSignal = isDegraded
        lastEvaluation = Date()
        isEvaluating = true
        let resolvedCountry: String? = {
            if let live = (snap.claude_edge.loc ?? snap.tun.loc)?.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
               live.count == 2 {
                return live
            }
            if let cached = lastVerifiedCountryByProfile[profileKey] {
                return cached
            }
            if let pCC = purity?.country_code.trimmingCharacters(in: .whitespacesAndNewlines).uppercased(),
               pCC.count == 2 {
                return pCC
            }
            return nil
        }()
        Task {
            defer { isEvaluating = false }
            guard let g = await discoverGroup() else { return }
            detectedGroup = g.group
            currentNode = g.now
            var input: [String: Any] = [
                "group": g.group, "current": g.now,
                "candidates": g.all.map { ["name": $0] },
                "exit_country": resolvedCountry as Any,
                "auto_enabled": autoSwitchEnabled,
                "stage": "check",
                "signals": [
                    "purity_score": purity?.purity_score as Any,
                    "purity_complete": purity?.combined_fraud_score != nil,
                    "latency_grade": snap.api_latency.grade as Any,
                    "warm_rtt_ms": snap.api_latency.warm_rtt_ms as Any,
                    // "Node broken" = the proxy can't reach Claude at all. An exit-IP mismatch (e.g. right
                    // after an identity switch, before the user selects the node) is drift — the gate
                    // already handles it, and switching nodes would not fix it.
                    "exit_verified": snap.proxy.reachable && snap.claude_edge.reachable,
                ],
            ]
            guard let check = await planAsync(input), check.action == "probe" else { return }
            var timed: [[String: Any]] = []
            await withTaskGroup(of: (String, UInt64?).self) { group in
                for name in check.probe_names { group.addTask { (name, await self.delay(name)) } }
                for await (name, d) in group { timed.append(["name": name, "delay_ms": d as Any]) }
            }
            input["candidates"] = timed
            input["stage"] = "decide"
            let originProfile = profileKey
            let originNode = g.now
            guard let decision = await planAsync(input) else { return }
            guard let currentVM = self.vm,
                  (currentVM.profileStore?.active_profile_id ?? "primary") == originProfile,
                  !currentVM.isSystemAsleep,
                  !currentVM.spaceTransitionActive,
                  !self.isSwitching else { return }
            switch decision.action {
            case "switch":
                guard self.autoSwitchEnabled else { return }
                if let target = decision.target, let country = resolvedCountry {
                    if let freshGroup = await selector(g.group), freshGroup.now != originNode {
                        return
                    }
                    await performSwitch(group: g.group, from: originNode, to: target, country: country, announce: decision.message)
                }
            case "notify":
                currentVM.showToast(decision.message)
                ShieldEventsStore.notifySystem(title: "Claude Shield 节点提醒", body: decision.message)
            default:
                break
            }
        }
    }

    private func planAsync(_ input: [String: Any]) async -> NodeSwitchPlanModel? {
        guard let data = try? JSONSerialization.data(withJSONObject: Self.nullify(input)),
              let s = String(data: data, encoding: .utf8) else { return nil }
        return await Task.detached(priority: .utility) { CoreWorkerClient.shared.planNodeSwitch(s) }.value
    }

    /// JSONSerialization cannot encode Swift `nil` inside `Any`; map them to NSNull recursively.
    private static func nullify(_ v: Any) -> Any {
        if let d = v as? [String: Any] { return d.mapValues { nullify($0) } }
        if let a = v as? [Any] { return a.map { nullify($0) } }
        let m = Mirror(reflecting: v)
        if m.displayStyle == .optional { return m.children.first.map { nullify($0.value) } ?? NSNull() }
        return v
    }

    // MARK: Switch (fail closed)

    /// Only ever called with a target chosen by the Rust same-region plan.
    private func performSwitch(group: String, from: String, to: String, country: String, announce: String) async {
        isSwitching = true
        defer { isSwitching = false }
        let begin = await Task.detached { CoreWorkerClient.shared.beginNodeSwitch(group: group, from: from, to: to, country: country) }.value
        guard begin?.ok == true else { return }
        vm?.showToast(announce)
        let body = try? JSONSerialization.data(withJSONObject: ["name": to])
        let put = await request("/proxies/\(Self.encode(group))", method: "PUT", body: body)
        var putOK = put.map { (200..<300).contains($0.0) } ?? false
        if putOK, group != "GLOBAL", let mode = (await json("/configs")?["mode"] as? String)?.lowercased(), mode == "global" {
            let gNode = await request("/proxies/GLOBAL", method: "PUT", body: body)
            if !(gNode.map { (200..<300).contains($0.0) } ?? false) {
                let gGroup = await request("/proxies/GLOBAL", method: "PUT", body: try? JSONSerialization.data(withJSONObject: ["name": group]))
                putOK = gGroup.map { (200..<300).contains($0.0) } ?? false
            }
        }
        var result: NodeSwitchOutcomeModel?
        if putOK {
            try? await Task.sleep(nanoseconds: 2_500_000_000)
            result = await Task.detached { CoreWorkerClient.shared.completeNodeSwitch() }.value
        }
        if result?.ok != true {
            _ = await request("/proxies/\(Self.encode(group))", method: "PUT", body: try? JSONSerialization.data(withJSONObject: ["name": from]))
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            let restored = await Task.detached { CoreWorkerClient.shared.restoreNodeSwitch() }.value
            let why = result?.message ?? "无法切换节点"
            vm?.showToast("\(why)。\(restored?.message ?? "已保持断开，等待出口恢复")")
        } else if let msg = result?.message {
            currentNode = to
            let freshStore = await Task.detached(priority: .utility) { CoreWorkerClient.shared.fetchProfiles() }.value
            if let freshStore { vm?.profileStore = freshStore }
            vm?.showToast(msg)
            ShieldEventsStore.notifySystem(title: "Claude Shield 已自动换节点", body: msg)
        }
        if let monitor = vm?.mihomoMonitor {
            await withCheckedContinuation { (cont: CheckedContinuation<Void, Never>) in
                monitor.adoptCurrentRoute { cont.resume() }
            }
        }
        vm?.scheduleRouteAudit()
        vm?.refresh(force: true, mode: .full, resetPool: true)
        ShieldEventsStore.shared.refreshSummary()
    }

    /// App crashed or quit mid-switch: the gate is still paused — verify and recover.
    private func recoverInterruptedSwitch() {
        Task.detached(priority: .utility) {
            guard CoreWorkerClient.shared.nodeSwitchInflight() != nil else { return }
            let r = CoreWorkerClient.shared.restoreNodeSwitch()
            await MainActor.run {
                if let msg = r?.message { MihomoNodeSwitcher.shared.vm?.showToast(msg) }
                MihomoNodeSwitcher.shared.vm?.refresh(force: true, mode: .full, resetPool: true)
            }
        }
    }

    private func rememberReputation(_ p: PurityReport) {
        guard p.combined_fraud_score != nil, p.country_code.count == 2, !p.exit_ip.isEmpty else { return }
        let (ip, cc, score) = (p.exit_ip, p.country_code, p.purity_score)
        Task {
            guard let live = await discoverGroup() else { return }
            detectedGroup = live.group
            currentNode = live.now
            // Only record reputation when live telemetry is safe and matches this report's exit IP.
            guard let snap = vm?.snapshot, snap.isSafe, snap.proxy.reachable, !snap.proxy.ip.isEmpty, snap.proxy.ip == ip else {
                return
            }
            await Task.detached(priority: .utility) {
                _ = CoreWorkerClient.shared.recordNodeReputation(node: live.now, exitIP: ip, country: cc, score: score)
            }.value
        }
    }
}
