import { APP_VERSION, type AegisStatus, type IdentityProfile, type PfGuardStatus, type PhoneCheckSession, type ProfileStoreSnapshot, type ProxyGateStatus, type PurityReport, type PurifyExecutionReport, type PurifyScanReport, type ShieldEvent, type ShieldEventsWeeklySummary, type TelemetryJson } from "@/types/core";
import { cityFromTimezone } from "@/types/helpers";
import {
  defaultEvents,
  defaultFirewallStatus,
  defaultProfiles,
  defaultPurity,
  defaultTelemetry,
  nowSec,
} from "./mockFixtures";
import type { ShieldBridge, SpaceActionResults } from "./types";

export { createSamplePhoneResult } from "./mockFixtures";

export function createMockBridge(): ShieldBridge {
  let store: ProfileStoreSnapshot = defaultProfiles();
  let telemetry: TelemetryJson = defaultTelemetry();
  let purity: PurityReport = defaultPurity();
  let firewall: PfGuardStatus = defaultFirewallStatus(true);
  let oauthTakeover = true;
  let aegisRunning = true;
  let gateStatus: ProxyGateStatus = {
    running: true,
    mode: "open",
    reason: null,
    gate_port: 18793,
    upstream_port: 7897,
    active_tunnels: 3,
    total_allowed: 428,
    blocked_telemetry: 42,
    blocked_fail_closed: 24,
    telemetry_block_enabled: true,
    daemon_pid: 12084,
    recent_audit: [],
    observed_exit_ip: null,
    cooldown_remaining_secs: null,
  };
  let events: ShieldEvent[] = defaultEvents();
  let phoneSession: PhoneCheckSession = {
    phase: "idle",
    url: null,
    expires_at: 0,
    remaining_secs: 0,
    error: null,
    result: null,
  };
  const mihomoGroups: Record<string, string[]> = {
    Proxy: [
      "🇺🇸 美国 · 洛杉矶静态住宅 01",
      "🇺🇸 美国 · 圣何塞原生 ISP 02",
      "🇯🇵 日本 · 东京原生 ISP 02",
      "🇸🇬 新加坡 · 狮城家宽 01",
      "🇬🇧 英国 · 伦敦住宅 01",
    ],
    Claude: ["🇺🇸 美国 · 洛杉矶静态住宅 01", "🇯🇵 日本 · 东京原生 ISP 02"],
  };
  const mihomoSelected: Record<string, string> = {
    Proxy: "🇺🇸 美国 · 洛杉矶静态住宅 01",
    Claude: "🇺🇸 美国 · 洛杉矶静态住宅 01",
  };

  const activeProfile = (): IdentityProfile => {
    const found = store.profiles.find((p) => p.id === store.active_profile_id) ?? store.profiles[0];
    if (!found) {
      throw new Error("Mock profile store unexpectedly empty");
    }
    return found;
  };

  const buildAegisStatus = (): AegisStatus => {
    const active = activeProfile();
    return {
      brand: "Aegis",
      installed: true,
      app_path: "C:\\Program Files\\Claude Shield\\Aegis\\Aegis.exe",
      running: aegisRunning,
      supported: true,
      configured: true,
      oauth_takeover: oauthTakeover,
      gate_ready: gateStatus.running,
      gate_port: gateStatus.gate_port,
      identity: {
        profile_id: active.id,
        profile_name: active.name,
        profile_color: active.color,
        store_uuid: active.store_uuid,
        timezone: active.target_tz,
        language: "en-US",
        accept_language: "en-US,en;q=0.9",
        platform: "Win32",
        webrtc: "disabled",
      },
      proxy_mode: "global",
    };
  };

  const listeners = new Map<string, Set<(payload: unknown) => void>>();
  const emitEvent = (event: string, payload: unknown) => {
    const bucket = listeners.get(event);
    if (!bucket) return;
    for (const handler of bucket) {
      handler(payload);
    }
  };

  return {
    isTauriRuntime: () => false,

    async get_telemetry() {
      const active = activeProfile();
      telemetry = {
        ...telemetry,
        expected_ip: active.expected_ip,
        proxy_port: active.proxy_port,
        target_tz: active.target_tz,
        region_short: cityFromTimezone(active.target_tz).slice(0, 3).toUpperCase(),
        region_full: cityFromTimezone(active.target_tz),
        checked_at: new Date().toTimeString().slice(0, 8),
      };
      return telemetry;
    },

    async get_cached_snapshot() {
      return {
        telemetry,
        purity,
      };
    },

    async get_defenses() {
      return telemetry.defenses;
    },

    async evaluate_gate() {
      return {
        ok: true,
        error: null,
        expected_ip: telemetry.expected_ip,
        proxy_ip: telemetry.proxy.ip,
        tun_ip: telemetry.tun.ip,
        claude_edge_ip: telemetry.claude_edge.ip,
        claude_loc: telemetry.claude_edge.loc,
        claude_colo: telemetry.claude_edge.colo,
        elapsed_ms: 86,
      };
    },

    async run_purity_audit() {
      purity = {
        ...purity,
        exit_ip: telemetry.expected_ip,
        expected_ip: telemetry.expected_ip,
        claude_edge_ip: telemetry.expected_ip,
        tun_ip: telemetry.expected_ip,
        checked_at: new Date().toTimeString().slice(0, 8),
      };
      return purity;
    },

    async run_patrol() {
      return {
        timestamp: new Date().toISOString().replace("T", " ").slice(0, 19),
        passed: true,
        purity_score: purity.purity_score,
        grade: purity.grade,
        alerts: [],
        auto_healed: [],
        purity,
        defenses: telemetry.defenses,
        status: "passed",
        unix_ts: nowSec(),
      };
    },

    async detect_environment(params) {
      const port = params?.preferred_port ?? 7897;
      return {
        proxy_port: port,
        proxy_reachable: true,
        exit_ip: "45.77.128.42",
        tun_ip: "45.77.128.42",
        tun_matches: true,
        detected_tz: "America/Los_Angeles",
        country_code: "US",
        city: "Los Angeles",
        isp: "AT&T Residential Fiber",
        claude_app_installed: true,
        claude_app_hidden: false,
        claude_cli_path: "C:\\Users\\User\\AppData\\Roaming\\npm\\claude.cmd",
        already_configured: true,
      };
    },

    async run_setup(params) {
      telemetry = defaultTelemetry(params.expected_ip, params.proxy_port, params.target_tz);
      telemetry.defenses.original_hidden = params.hide_original;
      telemetry.defenses.hide_original_enabled = params.hide_original;
      telemetry.defenses.login_item_enabled = params.autostart;
      telemetry.defenses.daily_patrol_enabled = params.patrol;
      return {
        ok: true,
        actions: [
          `已绑定出口 IP ${params.expected_ip} 与端口 :${params.proxy_port}`,
          `已锁定目标时区 ${params.target_tz} 与 en-US 环境`,
          "已启动 0ms 本地断线保护闸门并同步 Aegis WebView2 容器",
          "已部署 Claude Code 终端门禁与环境变量隔离",
        ],
        warnings: [],
        expected_ip: params.expected_ip,
        proxy_port: params.proxy_port,
        target_tz: params.target_tz,
      };
    },

    async run_uninstall() {
      return {
        ok: true,
        restored: [
          "已卸载 WFP 防火墙过滤规则并恢复默认出站策略",
          "已恢复原版 Claude Desktop 快捷方式",
          "已移除开机守护与每日定时巡检任务",
        ],
        warnings: [],
      };
    },

    async launch_desktop() {
      telemetry.defenses.desktop_pid = "18420";
      telemetry.defenses.desktop_pids = ["18420"];
      return {
        ok: true,
        already_running: false,
        pid: 18420,
        message: "已通过安全代理通道启动 Claude 桌面版",
      };
    },

    async kill_claude(params) {
      telemetry.defenses.desktop_pid = null;
      telemetry.defenses.desktop_pids = [];
      if (params?.include_cli) telemetry.defenses.active_cli_pids = [];
      return { killed_desktop: 1, killed_cli: params?.include_cli ? 1 : 0 };
    },

    async kill_pids(params) {
      return { killed: params.pids.length };
    },

    async hide_original() {
      telemetry.defenses.original_hidden = true;
      telemetry.defenses.original_app_exposed = false;
      return { ok: true, message: "已安全隐藏原版 Claude 快捷方式" };
    },

    async get_gate_status() {
      return gateStatus;
    },

    async control_gate(params) {
      if (params.action === "pause" || params.action === "trip") {
        gateStatus = { ...gateStatus, running: true, mode: "paused", reason: params.reason ?? "manual" };
      } else if (params.action === "open" || params.action === "start") {
        gateStatus = { ...gateStatus, running: true, mode: "open", reason: null };
      }
      return gateStatus;
    },

    async set_auto_kill_on_breach({ enabled }) {
      return enabled;
    },

    async get_firewall_status() {
      return firewall;
    },

    async toggle_firewall(params) {
      firewall = defaultFirewallStatus(params.enable);
      telemetry.defenses.pf_guard_configured = params.enable;
      return {
        ok: true,
        message: params.enable ? "WFP 系统级防泄露已生效（9 条规则）" : "已还原 Windows 防火墙默认策略",
        status: firewall,
      };
    },

    async get_aegis_status() {
      return buildAegisStatus();
    },

    async open_aegis(params) {
      aegisRunning = true;
      return {
        ok: true,
        action: "launched",
        url: params?.url ?? "https://claude.ai/",
        message: "已在 Aegis 独立容器中打开页面",
      };
    },

    async set_oauth_takeover(params) {
      oauthTakeover = params.enabled;
      return buildAegisStatus();
    },

    async ensure_protection() {
      return {
        configured: true,
        gate_running: true,
        gate_port: gateStatus.gate_port,
        aegis_installed: true,
        aegis_path: "C:\\Program Files\\Claude Shield\\Aegis\\Aegis.exe",
        actions: ["0ms 本地闸门运行中", "Aegis 浏览器已就绪"],
        warnings: [],
      };
    },

    async get_profiles() {
      return store;
    },

    async upsert_profile(params) {
      const existingIdx = params.id ? store.profiles.findIndex((p) => p.id === params.id) : -1;
      const existing = existingIdx >= 0 ? store.profiles[existingIdx] : undefined;
      if (existing) {
        const updated: IdentityProfile = {
          ...existing,
          name: params.name,
          color: params.color,
          expected_ip: params.expected_ip,
          proxy_port: params.proxy_port,
          target_tz: params.target_tz,
          mihomo_group: params.mihomo_group === "" ? null : (params.mihomo_group ?? existing.mihomo_group),
          mihomo_node: params.mihomo_node === "" ? null : (params.mihomo_node ?? existing.mihomo_node),
        };
        const nextProfiles = [...store.profiles];
        nextProfiles[existingIdx] = updated;
        store = { ...store, profiles: nextProfiles };
        return { ok: true, message: "空间配置已更新", store };
      }
      const id = `space-${Date.now().toString(36)}`;
      const created: IdentityProfile = {
        id,
        name: params.name,
        color: params.color,
        expected_ip: params.expected_ip,
        proxy_port: params.proxy_port,
        target_tz: params.target_tz,
        store_uuid: `${id}-4e9a-88b1-92c0a81e7f01`,
        cli_config_dir: `C:\\Users\\User\\.config\\claude-guard\\profiles\\${id}\\cli`,
        is_primary: false,
        mihomo_group: params.mihomo_group || null,
        mihomo_node: params.mihomo_node || null,
      };
      store = { ...store, profiles: [...store.profiles, created] };
      return { ok: true, message: `已创建空间「${params.name}」`, store };
    },

    async take_switch_recovery() {
      return null;
    },

    async switch_space(params) {
      const from_name = activeProfile().name;
      const outcome = { from_name, to_name: "", expected_ip: null, observed_ip: null };
      const target = store.profiles.find((p) => p.id === params.id);
      if (!target) return { ...outcome, ok: false, stage: "failed", message: "未找到目标空间", store };
      store = { ...store, active_profile_id: target.id };
      telemetry = defaultTelemetry(target.expected_ip, target.proxy_port, target.target_tz);
      purity = defaultPurity(target.expected_ip, target.target_tz);
      events = [...events, { ts: nowSec(), kind: "profile_switch", profile_id: target.id, detail: target.name, count: 1 }];
      return { ...outcome, ok: true, stage: "verified", to_name: target.name, message: `已切换到「${target.name}」`, store };
    },

    async delete_profile(params) {
      const target = store.profiles.find((p) => p.id === params.id);
      if (!target || target.is_primary) return { ok: false, message: "主身份空间不可删除", store };
      store = {
        active_profile_id: store.active_profile_id === params.id ? "primary" : store.active_profile_id,
        profiles: store.profiles.filter((p) => p.id !== params.id),
      };
      return { ok: true, message: `已删除空间「${target.name}」`, store };
    },

    async space_action(params) {
      const actions: { [K in keyof SpaceActionResults]: () => SpaceActionResults[K] } = {
        measure: () => {
          const node = params.c ?? "";
          const isJP = node.includes("日本") || node.includes("东京");
          const isSG = node.includes("新加坡");
          const isGB = node.includes("英国");
          return {
            ok: true,
            message: "出口核验通过",
            exit_ip: isJP ? "103.152.220.88" : isSG ? "154.21.90.14" : isGB ? "185.209.84.19" : "45.77.194.101",
            country_code: isJP ? "JP" : isSG ? "SG" : isGB ? "GB" : "US",
            city: isJP ? "Tokyo" : isSG ? "Singapore" : isGB ? "London" : "San Jose",
            detected_tz: isJP ? "Asia/Tokyo" : isSG ? "Asia/Singapore" : isGB ? "Europe/London" : "America/Los_Angeles",
            isp: isJP ? "NTT Communications" : "AT&T Residential Fiber",
            proxy_port: Number(params.a) || 7897,
          };
        },
        verified: () => Object.fromEntries(store.profiles.map((p) => [p.id, nowSec() - 180])),
        inflight: () => null,
        adopt_current: () => ({
          ok: true,
          message: "已采用当前新出口，0ms 保护闸门已放行",
          store,
        }),
      };
      return actions[params.action]();
    },

    async get_events(params) {
      return events.filter((e) => e.ts >= params.since_ts);
    },

    async get_events_weekly_summary(): Promise<ShieldEventsWeeklySummary> {
      const now = new Date();
      const diffToMon = (now.getDay() + 6) % 7;
      const mon = new Date(now.getFullYear(), now.getMonth(), now.getDate() - diffToMon);
      return {
        week_start_ts: Math.floor(mon.getTime() / 1000),
        gate_trips: 2,
        leaks_blocked: 24,
        telemetry_blocked: 42,
        purity_changes: 1,
        protections: 26,
        last_week_protections: 19,
        last_node_switch_ts: nowSec() - 86400 - 1800,
        last_node_switch_to: "🇺🇸 美国 · 洛杉矶静态住宅 01",
        guard_since_ts: nowSec() - 6 * 86400,
        guarded_days: 7,
      };
    },

    async start_phone_check() {
      const exp = nowSec() + 300;
      phoneSession = {
        phase: "waiting",
        url: "http://192.168.1.28:48291/check?t=preview-token-128bit",
        expires_at: exp,
        remaining_secs: 300,
        error: null,
        result: null,
      };
      return phoneSession;
    },

    async get_phone_check_status() {
      if (phoneSession.phase === "waiting") {
        phoneSession = { ...phoneSession, remaining_secs: Math.max(0, phoneSession.expires_at - nowSec()) };
      }
      return phoneSession;
    },

    async stop_phone_check() {
      phoneSession = { phase: "idle", url: null, expires_at: 0, remaining_secs: 0, error: null, result: null };
    },

    async mihomo_request(params) {
      if (params.method === "GET" && params.path === "/proxies") {
        const proxies: Record<string, unknown> = {};
        for (const [group, list] of Object.entries(mihomoGroups)) {
          proxies[group] = { type: "Selector", name: group, now: mihomoSelected[group] ?? list[0], all: list };
          for (const node of list) {
            proxies[node] = {
              type: "Shadowsocks",
              name: node,
              history: [{ delay: node.includes("日本") ? 92 : node.includes("洛杉矶") ? 142 : 178 }],
            };
          }
        }
        return { ok: true, status: 200, body: JSON.stringify({ proxies }), error: null };
      }
      if (params.method === "PUT" && params.path.startsWith("/proxies/") && params.body) {
        const group = decodeURIComponent(params.path.slice("/proxies/".length));
        const parsed = JSON.parse(params.body) as { name?: string };
        if (parsed.name) mihomoSelected[group] = parsed.name;
        return { ok: true, status: 204, body: "", error: null };
      }
      if (params.method === "GET" && params.path === "/configs") {
        return {
          ok: true,
          status: 200,
          body: JSON.stringify({ mode: "rule", "mixed-port": activeProfile().proxy_port, tun: { enable: true } }),
          error: null,
        };
      }
      return { ok: true, status: 200, body: "{}", error: null };
    },

    async get_mihomo_selections() {
      return { ...mihomoSelected };
    },

    async is_mihomo_available() {
      return true;
    },

    async evaluate_node_switch(params) {
      return {
        action: "none",
        trigger: null,
        target: params.input.current_node,
        target_delay_ms: 142,
        message: "当前节点状态良好，无需切换",
        probe_names: [],
      };
    },

    async purify_scan(params): Promise<PurifyScanReport> {
      const target = store.profiles.find((p) => p.id === params?.profile_id) ?? activeProfile();
      return {
        profile_id: target.id,
        profile_name: target.name,
        is_primary: target.is_primary,
        store_uuid: target.store_uuid,
        expected_ip: target.expected_ip,
        last_purified_from_ip: null,
        risk_score: 42,
        risk_grade: "elevated",
        headline: "检出 5 项旧账号本地痕迹与浏览器容器缓存，建议先净尘再启用新账号",
        total_items: 5,
        tier1_items: 3,
        tier2_items: 2,
        total_bytes: 18_432_000,
        preservable_assets: ["CLAUDE.md", "skills/", "commands/"],
        aegis_bookmark_count: 4,
        categories: [
          {
            id: "aegis",
            title: "Aegis 浏览器容器",
            summary: "旧 Cookie、IndexedDB、本地存储与 WebView2 会话缓存",
            tier1_count: 1,
            tier2_count: 1,
            bytes: 11_200_000,
            items: [{ id: "aegis-store", label: "WebView2 数据容器", tier: 1, bytes: 11_200_000, count: 1, kind: "store" }],
          },
          {
            id: "desktop",
            title: "Claude 桌面端缓存",
            summary: "AppData 登录凭据、LocalStorage 与 Electron 追踪缓存",
            tier1_count: 1,
            tier2_count: 1,
            bytes: 6_800_000,
            items: [{ id: "desktop-cache", label: "AppData\\Roaming\\Claude", tier: 1, bytes: 6_800_000, count: 1, kind: "dir" }],
          },
          {
            id: "cli",
            title: "Claude Code 终端指纹",
            summary: "旧账号 OAuth 凭据与设备标识（自动保全 CLAUDE.md 与 skills/）",
            tier1_count: 1,
            tier2_count: 0,
            bytes: 432_000,
            items: [{ id: "cli-auth", label: ".claude.json 登录态", tier: 1, bytes: 432_000, count: 1, kind: "file" }],
          },
          {
            id: "credentials",
            title: "Windows 凭据管理器",
            summary: "Windows 凭据保管库中遗留的 Claude / Anthropic 令牌",
            tier1_count: 0,
            tier2_count: 0,
            bytes: 0,
            items: [],
          },
        ],
        env_warnings: [],
        pending_webkit_purges: 0,
      };
    },

    async purify_execute(params): Promise<PurifyExecutionReport> {
      const target = store.profiles.find((p) => p.id === params.profile_id) ?? activeProfile();
      const newUuid = `f92a7c10-${Math.random().toString(16).slice(2, 6)}-4a81-9b3e-55d1c0a29108`;
      store = {
        ...store,
        profiles: store.profiles.map((p) => (p.id === target.id ? { ...p, store_uuid: newUuid } : p)),
      };
      return {
        ok: true,
        verified_clean: true,
        profile_id: target.id,
        profile_name: target.name,
        before_score: 42,
        after_score: 0,
        freed_bytes: 18_432_000,
        removed_items: 5,
        preserved_assets: params.preserve_cli_assets ? ["CLAUDE.md", "skills/", "commands/"] : [],
        previous_expected_ip: target.expected_ip,
        old_store_uuid: target.store_uuid,
        new_store_uuid: newUuid,
        webkit_purged_immediately: true,
        steps: [
          { id: "gate", title: "拉下断流闸门", detail: "本地 0ms 闸门已进入暂停隔离态", ok: true, freed_bytes: 0, removed_count: 0, duration_ms: 18 },
          { id: "processes", title: "请出旧会话进程", detail: "已平滑退出桌面版与旧 Aegis 实例", ok: true, freed_bytes: 0, removed_count: 2, duration_ms: 140 },
          { id: "desktop", title: "清净桌面端缓存", detail: "已清空 AppData 登录缓存并重钉 en-US 环境", ok: true, freed_bytes: 6_800_000, removed_count: 2, duration_ms: 95 },
          { id: "cli", title: "剥离终端身份指纹", detail: "已剥离旧凭据并完整还原 CLAUDE.md、skills/", ok: true, freed_bytes: 432_000, removed_count: 1, duration_ms: 62 },
          { id: "aegis", title: "换发全新 Aegis 容器", detail: `已换发全新 WebView2 容器 ${newUuid.slice(0, 8)}`, ok: true, freed_bytes: 11_200_000, removed_count: 1, duration_ms: 110 },
          { id: "verify", title: "二次复检取证", detail: "目录、WebView2 容器与 Windows 凭据管理器复检 0 残留", ok: true, freed_bytes: 0, removed_count: 0, duration_ms: 48 },
        ],
        residuals: [],
        env_warnings: [],
        summary: "已释放 17.6 MB 旧账号痕迹，并换发全新独立浏览器容器，复检零残留。",
      };
    },

    async check_app_update() {
      return null;
    },

    async install_app_update(params) {
      const steps: ReadonlyArray<{ phase: "downloading" | "installing"; progress: number; stage: string; delayMs: number }> = [
        { phase: "downloading", progress: 0.0, stage: "正在连接下载服务器…", delayMs: 20 },
        { phase: "downloading", progress: 0.14, stage: "正在下载安装包…", delayMs: 90 },
        { phase: "downloading", progress: 0.32, stage: "正在下载安装包…", delayMs: 110 },
        { phase: "downloading", progress: 0.56, stage: "正在下载安装包…", delayMs: 120 },
        { phase: "downloading", progress: 0.78, stage: "正在下载安装包…", delayMs: 110 },
        { phase: "downloading", progress: 0.94, stage: "正在下载安装包…", delayMs: 90 },
        { phase: "downloading", progress: 1.0, stage: "正在下载安装包…", delayMs: 70 },
        { phase: "installing", progress: 1.0, stage: "正在校验 SHA-256 签名…", delayMs: 110 },
        { phase: "installing", progress: 1.0, stage: "正在启动安装程序…", delayMs: 90 },
      ];
      for (const step of steps) {
        await new Promise((resolve) => {
          globalThis.setTimeout(resolve, step.delayMs);
        });
        emitEvent("app-update-progress", {
          phase: step.phase,
          progress: step.progress,
          stage: step.stage,
        });
      }
      return { ok: true, message: `正在安装 ${params.info.tag_name}（当前 ${APP_VERSION}）` };
    },

    async usage_guard_action({ action, arg }) {
      const usage = telemetry.defenses.usage ?? { strict: false, findings: [], hourly_output_tokens: null, concurrent_sessions: 0 };
      if (action === "alert") return { ok: true };
      if (action === "set_strict") {
        const strict = arg === "1" || arg === "true";
        telemetry.defenses = { ...telemetry.defenses, usage: { ...usage, strict } };
        return { ok: true, strict };
      }
      const targets = new Set(arg?.split(","));
      const killed = new Set<string>();
      const findings = usage.findings.flatMap((finding) => {
        if (finding.kind !== "orchestrated") return [finding];
        const pids = finding.pids.filter((pid) => {
          if (!targets.has(pid)) return true;
          killed.add(pid);
          return false;
        });
        return pids.length ? [{ ...finding, pids }] : [];
      });
      telemetry.defenses = { ...telemetry.defenses, usage: { ...usage, findings } };
      return { killed: killed.size };
    },

    async claim_guardian_serial() {
      return { serial: 1, source: "founder" };
    },

    async window_hide() {},
    async window_open_console() {},
    async window_open_launch_guard() {},
    async get_launch_guard_context() {
      return null;
    },

    async get_wsl_bridge_status() {
      return {
        wsl_detected: true,
        distros: ["Ubuntu-24.04"],
        bridge_configured: true,
        proxy_port: telemetry.proxy_port,
      };
    },

    async subscribe<T>(event: string, handler: (payload: T) => void) {
      let bucket = listeners.get(event);
      if (!bucket) {
        bucket = new Set();
        listeners.set(event, bucket);
      }
      const wrapped = handler as (payload: unknown) => void;
      bucket.add(wrapped);
      return () => {
        bucket?.delete(wrapped);
      };
    },
  };
}
