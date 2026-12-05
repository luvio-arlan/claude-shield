import type { TelemetryJson } from "@/types/core";

export interface MihomoNodeMeta {
  protocol: string | null;
  lastDelayMs: number | null;
}

export interface NodeRegionTag {
  code: string;
  flag: string;
  label: string;
}

const REGION_CATALOG: ReadonlyArray<{ code: string; flag: string; label: string; words: string[] }> = [
  { code: "US", flag: "🇺🇸", label: "美国", words: ["美国", "美國", "洛杉矶", "圣何塞", "西雅图", "硅谷", "纽约", "达拉斯", "los angeles", "san jose", "united states", "america"] },
  { code: "JP", flag: "🇯🇵", label: "日本", words: ["日本", "东京", "東京", "大阪", "japan", "tokyo", "osaka"] },
  { code: "SG", flag: "🇸🇬", label: "新加坡", words: ["新加坡", "狮城", "singapore"] },
  { code: "GB", flag: "🇬🇧", label: "英国", words: ["英国", "英國", "伦敦", "united kingdom", "london"] },
  { code: "DE", flag: "🇩🇪", label: "德国", words: ["德国", "德國", "法兰克福", "germany", "frankfurt"] },
  { code: "TW", flag: "🇹🇼", label: "台湾", words: ["台湾", "台灣", "台北", "taiwan", "taipei"] },
  { code: "KR", flag: "🇰🇷", label: "韩国", words: ["韩国", "韓國", "首尔", "korea", "seoul"] },
  { code: "CA", flag: "🇨🇦", label: "加拿大", words: ["加拿大", "多伦多", "温哥华", "canada", "toronto", "vancouver"] },
  { code: "NL", flag: "🇳🇱", label: "荷兰", words: ["荷兰", "荷蘭", "阿姆斯特丹", "netherlands", "amsterdam"] },
  { code: "FR", flag: "🇫🇷", label: "法国", words: ["法国", "法國", "巴黎", "france", "paris"] },
  { code: "AU", flag: "🇦🇺", label: "澳洲", words: ["澳大利亚", "澳洲", "悉尼", "australia", "sydney"] },
  { code: "HK", flag: "🇭🇰", label: "香港", words: ["香港", "hong kong", "hongkong"] },
];

export function detectNodeRegion(name: string): NodeRegionTag | null {
  const lower = name.toLowerCase();
  for (const item of REGION_CATALOG) {
    if (name.includes(item.flag) || item.words.some((w) => lower.includes(w))) {
      return { code: item.code, flag: item.flag, label: item.label };
    }
  }
  return null;
}

export function stripLeadingFlag(name: string): string {
  const trimmed = name.trim();
  for (const item of REGION_CATALOG) {
    if (trimmed.startsWith(item.flag)) {
      return trimmed.slice(item.flag.length).trim();
    }
  }
  return trimmed;
}

export const INITIAL_TELEMETRY: TelemetryJson = {
  expected_ip: "检测中...",
  proxy_port: 7897,
  target_tz: "America/Los_Angeles",
  region_short: "LA",
  region_full: "Los Angeles",
  proxy: { ip: "...", latency_ms: null, colo: null, loc: null, tls: null, http: null, warp: null, reachable: false },
  tun: { ip: "...", latency_ms: null, colo: null, loc: null, tls: null, http: null, warp: null, reachable: false },
  claude_edge: { ip: "...", latency_ms: null, colo: null, loc: null, tls: null, http: null, warp: null, reachable: false },
  api_latency: {
    warm_rtt_ms: null,
    cold_connect_ms: null,
    jitter_ms: null,
    status_code: null,
    p95_rtt_ms: null,
    sample_age_secs: null,
    recent_rtts: null,
    grade: null,
  },
  defenses: {
    oauth_locked: false,
    original_hidden: false,
    original_app_exposed: false,
    hide_original_enabled: true,
    sandbox_enabled: false,
    telemetry_disabled: false,
    desktop_pid: null,
    desktop_pids: [],
    desktop_proxy_bound: true,
    desktop_bypass_locked: true,
    desktop_quic_disabled: true,
    desktop_webrtc_locked: true,
    active_cli_pids: [],
    unprotected_cli_pids: [],
    unprotected_cli_details: [],
    cli_ready: false,
    login_item_enabled: false,
    daily_patrol_enabled: false,
    gate_running: false,
    gate_mode: "stopped",
    pf_guard_configured: false,
    usage: null,
  },
  checked_at: "--:--:--",
};
