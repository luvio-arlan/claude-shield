export const APP_VERSION = "5.1.11";
export const APP_SHORT_VERSION = `v${APP_VERSION}`;
export const SAFE_PURITY_THRESHOLD = 78;

export const BLOCKED_CLAUDE_REGIONS = [
  "CN", "HK", "MO", "RU", "BY", "KP", "IR", "SY", "CU", "VE", "AF", "MM", "YE",
] as const;

export const EXTRA_UNSUPPORTED_REGIONS = ["T1", "XX", "A1", "A2", "O1"] as const;

/** Exact mirror of core/src/risk_level.rs GRADE_*_MIN constants. */
export const RISK_GRADE_THRESHOLDS = {
  S: 90,
  A: 78,
  B: 60,
  C: 40,
} as const;

/** Exact mirror of core/src/purity_intel.rs::fuse_fraud_scores weights. */
export const FRAUD_SOURCE_WEIGHTS = [
  { id: "scamalytics", name: "Scamalytics", weightPct: 34, weightLabel: "权重 34%" },
  { id: "proxycheck", name: "ProxyCheck", weightPct: 30, weightLabel: "权重 30%" },
  { id: "ipquery", name: "IPQuery", weightPct: 21, weightLabel: "权重 21%" },
  { id: "ippure", name: "IPPure", weightPct: 15, weightLabel: "权重 15%" },
] as const;
