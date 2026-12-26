//! 同地区自动换节点 — policy half (pure, unit-tested): triggers, same-region filtering, ranking,
//! rate limiting and the plan the Swift `MihomoNodeSwitcher` executes.
//!
//! NON-NEGOTIABLE PRINCIPLES:
//! 1. SAME COUNTRY ONLY. One account's exit hopping between countries is itself a risk signal —
//!    worse than a slightly slower node. A candidate whose country cannot be established from its
//!    name or from verified history is NEVER chosen (fail closed).
//! 2. The gate stays closed for the whole switch; traffic resumes only after the new exit passes
//!    the three-point check (node_switch_exec.rs). The verified-exit lease is invalidated.
//! 3. Rate limited per identity: at most 1 switch per 30 minutes and 3 per rolling 24 hours.
//!    Beyond that Shield only notifies.
//! 4. Default is notify-only; switching happens only after the user enables 「同地区自动切换节点」,
//!    because it changes the selection inside the user's own proxy app.

use crate::config::ShieldConfig;
use crate::node_reputation::{self, NodeReputation};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::sync::{Mutex, OnceLock};

pub const MIN_SWITCH_INTERVAL_SECS: i64 = 30 * 60;
pub const MAX_SWITCHES_PER_DAY: usize = 3;
pub const NOTIFY_INTERVAL_SECS: i64 = 30 * 60;
const DAY_SECS: i64 = 24 * 3600;
const LATENCY_DEGRADED_SECS: i64 = 5 * 60;
const EXIT_UNVERIFIED_SECS: i64 = 2 * 60;
const MAX_CANDIDATE_DELAY_MS: u64 = 3000;
const KNOWN_GOOD_SCORE: u8 = crate::risk_level::GRADE_A_MIN;
const HISTORY_FILE: &str = "node-switch-history.json";

// MARK: - Region from a node name

const REGION_KEYWORDS: &[(&str, &[&str])] = &[
    ("US", &["美国", "美國", "洛杉矶", "圣何塞", "西雅图", "硅谷", "纽约", "达拉斯", "芝加哥", "凤凰城", "波特兰", "弗里蒙特", "加州", "united states", "america", "california", "fremont", "silicon valley", "los angeles", "san jose", "seattle", "new york", "dallas", "chicago"]),
    ("JP", &["日本", "东京", "東京", "大阪", "japan", "tokyo", "osaka"]),
    ("SG", &["新加坡", "狮城", "singapore"]),
    ("TW", &["台湾", "台灣", "台北", "taiwan", "taipei"]),
    ("HK", &["香港", "hong kong", "hongkong"]),
    ("KR", &["韩国", "韓國", "首尔", "korea", "seoul"]),
    ("GB", &["英国", "英國", "伦敦", "united kingdom", "london"]),
    ("DE", &["德国", "德國", "法兰克福", "germany", "frankfurt"]),
    ("FR", &["法国", "法國", "巴黎", "france", "paris"]),
    ("NL", &["荷兰", "荷蘭", "阿姆斯特丹", "netherlands", "amsterdam"]),
    ("CA", &["加拿大", "多伦多", "温哥华", "canada", "toronto", "vancouver"]),
    ("AU", &["澳大利亚", "澳洲", "悉尼", "australia", "sydney"]),
];
const REGION_CODES: &[(&str, &str)] = &[("US", "US"), ("USA", "US"), ("JP", "JP"), ("SG", "SG"), ("TW", "TW"), ("HK", "HK"), ("KR", "KR"), ("UK", "GB"), ("GB", "GB"), ("DE", "DE"), ("FR", "FR"), ("NL", "NL"), ("CA", "CA"), ("AU", "AU")];
/// Subscription pseudo-entries that are not real nodes (aligned with `MihomoNodeSwitcher.pseudoKeywords`).
const NOT_A_NODE: &[&str] = &[
    "剩余流量", "流量剩余", "剩余:", "剩余：", "到期", "过期", "官网", "网址",
    "套餐到期", "重置日", "下次重置", "订阅更新", "订阅地址", "距离下次",
    "expire", "remaining", "reset date", "traffic left",
];

/// Country of a node from its name: flag emoji, Chinese/English place names, or a whole-word
/// ISO code. Several different countries (relay names like "香港→美国") ⇒ `None` (ambiguous).
pub fn region_from_name(name: &str) -> Option<String> {
    let mut found: Vec<String> = Vec::new();
    let chars: Vec<char> = name.chars().collect();
    let mut i = 0;
    while i + 1 < chars.len() {
        let (a, b) = (chars[i] as u32, chars[i + 1] as u32);
        if (0x1F1E6..=0x1F1FF).contains(&a) && (0x1F1E6..=0x1F1FF).contains(&b) {
            let cc: String = [a, b].iter().filter_map(|c| char::from_u32(c - 0x1F1E6 + 'A' as u32)).collect();
            found.push(if cc == "UK" { "GB".into() } else { cc });
            i += 2;
        } else {
            i += 1;
        }
    }
    let lower = name.to_lowercase();
    for (cc, words) in REGION_KEYWORDS {
        if words.iter().any(|w| lower.contains(w)) {
            found.push(cc.to_string());
        }
    }
    for token in name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|t| !t.is_empty()) {
        let head: String = token.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
        let tail_ok = token[head.len()..].chars().all(|c| c.is_ascii_digit());
        if tail_ok {
            if let Some((_, cc)) = REGION_CODES.iter().find(|(code, _)| head.eq_ignore_ascii_case(code) && head.chars().all(|c| c.is_ascii_uppercase())) {
                // `CA` inside a US node name (e.g. `US-CA-01`, `CA-Fremont-01`) means California, not Canada.
                if *cc == "CA" && found.iter().any(|x| x == "US") {
                    continue;
                }
                found.push(cc.to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    (found.len() == 1).then(|| found.remove(0))
}

fn is_pseudo_node(name: &str) -> bool {
    let lower = name.trim().to_lowercase();
    if matches!(lower.as_str(), "direct" | "reject" | "reject-drop" | "pass" | "compatible") {
        return true;
    }
    NOT_A_NODE.iter().any(|w| lower.contains(w))
}

// MARK: - Triggers

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct SwitchSignals {
    #[serde(default)]
    pub purity_score: Option<u8>,
    /// Purity audit had real fraud-engine coverage (never trigger on a fallback/offline report).
    #[serde(default)]
    pub purity_complete: bool,
    #[serde(default)]
    pub latency_grade: Option<String>,
    #[serde(default)]
    pub warm_rtt_ms: Option<u64>,
    #[serde(default)]
    pub exit_verified: bool,
}

#[derive(Debug, Clone, Default)]
pub struct TriggerState {
    degraded_since: Option<i64>,
    unverified_since: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    pub kind: &'static str,
    pub text: String,
}

pub fn evaluate_trigger(state: &mut TriggerState, s: &SwitchSignals, now: i64) -> Option<Trigger> {
    let degraded = s.latency_grade.as_deref() == Some("C") || s.warm_rtt_ms.map(|r| r >= 1000).unwrap_or(false);
    state.degraded_since = if degraded { state.degraded_since.or(Some(now)) } else { None };
    state.unverified_since = if s.exit_verified { None } else { state.unverified_since.or(Some(now)) };

    if let (true, Some(score)) = (s.purity_complete, s.purity_score) {
        if score < crate::risk_level::GRADE_B_MIN {
            return Some(Trigger { kind: "purity_low", text: format!("当前节点纯净度只有 {} 分", score) });
        }
    }
    if state.unverified_since.map(|t| now - t >= EXIT_UNVERIFIED_SECS).unwrap_or(false) {
        return Some(Trigger { kind: "exit_unverified", text: "当前节点持续无法通过出口核验".into() });
    }
    if state.degraded_since.map(|t| now - t >= LATENCY_DEGRADED_SECS).unwrap_or(false) {
        return Some(Trigger { kind: "latency_degraded", text: "当前节点延迟持续变差".into() });
    }
    None
}

fn trigger_states() -> &'static Mutex<HashMap<(String, String), TriggerState>> {
    static S: OnceLock<Mutex<HashMap<(String, String), TriggerState>>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

// MARK: - Candidates

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct NodeCandidate {
    pub name: String,
    #[serde(default)]
    pub delay_ms: Option<u64>,
}

/// SAME-REGION FILTER: keep only nodes provably in `country` (measured reputation country takes
/// precedence over provider name heuristics so mislabeled nodes never slip through), drop the
/// current node, pseudo entries, timeouts and nodes with a known-bad purity record; rank known-good
/// nodes first, then by measured delay.
pub fn same_region_candidates(country: &str, current: &str, candidates: &[NodeCandidate], reputation: &[NodeReputation]) -> Vec<NodeCandidate> {
    let mut kept: Vec<(bool, u64, NodeCandidate)> = candidates
        .iter()
        .filter(|c| c.name != current && !is_pseudo_node(&c.name))
        .filter_map(|c| {
            let rep = node_reputation::lookup(reputation, &c.name);
            let region_cow = match rep {
                Some(r) => std::borrow::Cow::Borrowed(r.country.as_str()),
                None => std::borrow::Cow::Owned(region_from_name(&c.name)?),
            };
            let region: &str = region_cow.as_ref();
            if region != country {
                return None;
            }
            let delay = c.delay_ms.filter(|&d| d > 0 && d < MAX_CANDIDATE_DELAY_MS)?;
            if rep.map(|r| r.score < crate::risk_level::GRADE_B_MIN).unwrap_or(false) {
                return None;
            }
            Some((rep.map(|r| r.score >= KNOWN_GOOD_SCORE).unwrap_or(false), delay, c.clone()))
        })
        .collect();
    kept.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    kept.into_iter().map(|(_, _, c)| c).collect()
}

// MARK: - Rate limit (per identity, persisted)

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SwitchHistory {
    #[serde(default)]
    pub switches: Vec<i64>,
    #[serde(default)]
    pub last_notify: i64,
}

pub fn rate_limit(h: &SwitchHistory, now: i64) -> Result<(), String> {
    if let Some(last) = h.switches.iter().max() {
        if now - last < MIN_SWITCH_INTERVAL_SECS {
            return Err(format!("距离上次自动换节点不到 {} 分钟", MIN_SWITCH_INTERVAL_SECS / 60));
        }
    }
    if h.switches.iter().filter(|&&t| now - t < DAY_SECS).count() >= MAX_SWITCHES_PER_DAY {
        return Err(format!("今天已经自动换过 {} 次节点", MAX_SWITCHES_PER_DAY));
    }
    Ok(())
}

pub(crate) fn load_history(cfg: &ShieldConfig) -> HashMap<String, SwitchHistory> {
    fs::read_to_string(cfg.config_dir.join(HISTORY_FILE)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn prune_history_entry(k: &str, h: &SwitchHistory, now: i64) -> (String, SwitchHistory) {
    let switches = h.switches.iter().copied().filter(|&t| now - t < DAY_SECS).collect();
    (k.to_owned(), SwitchHistory { switches, last_notify: h.last_notify })
}

pub(crate) fn update_history(cfg: &ShieldConfig, f: impl FnOnce(&mut HashMap<String, SwitchHistory>)) {
    let _ = crate::fs_atomic::ensure_dir_private(&cfg.config_dir);
    let _lock = crate::platform::open_private_lock(&cfg.config_dir.join("node-switch-history.lock"))
        .ok()
        .and_then(|lock| lock.lock().ok().map(|()| lock));
    let mut all = load_history(cfg);
    f(&mut all);
    let now = crate::shield_events::now_ts();
    let pruned: HashMap<String, SwitchHistory> = all
        .iter()
        .map(|(k, h)| prune_history_entry(k, h, now))
        .collect();
    if let Ok(json) = serde_json::to_string(&pruned) {
        let _ = crate::fs_atomic::write_atomic(&cfg.config_dir.join(HISTORY_FILE), json.as_bytes(), 0o600);
    }
}

// MARK: - Plan

#[derive(Debug, Clone, Deserialize)]
pub struct PlanInput {
    pub group: String,
    pub current: String,
    #[serde(default)]
    pub candidates: Vec<NodeCandidate>,
    #[serde(default)]
    pub exit_country: Option<String>,
    #[serde(default)]
    pub auto_enabled: bool,
    #[serde(default)]
    pub signals: SwitchSignals,
    /// `check`: only report whether a trigger fired and which same-region nodes are worth a delay
    /// test (no delay tests run otherwise — they cost real traffic). `decide`: final decision.
    #[serde(default)]
    pub stage: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct NodeSwitchPlan {
    /// `none` | `notify` | `switch`
    pub action: String,
    pub trigger: Option<String>,
    pub target: Option<String>,
    pub target_delay_ms: Option<u64>,
    pub message: String,
    /// Stage `check` only: same-region nodes to delay-test (capped at `MAX_PROBES`).
    #[serde(default)]
    pub probe_names: Vec<String>,
}

pub const MAX_PROBES: usize = 12;

fn as_untimed_candidate(c: &NodeCandidate) -> NodeCandidate {
    NodeCandidate { name: c.name.clone(), delay_ms: Some(1) }
}

fn none_plan(msg: &str) -> NodeSwitchPlan {
    NodeSwitchPlan { action: "none".into(), trigger: None, target: None, target_delay_ms: None, message: msg.into(), probe_names: Vec::new() }
}

/// Pure decision (no I/O): what to do for this identity right now. Every notification — including
/// "no same-region node available" for single-node (dedicated IP) users — is throttled to one per
/// `NOTIFY_INTERVAL_SECS`, so a degraded node never turns into a notification storm.
pub fn decide(input: &PlanInput, trigger: Option<Trigger>, history: &SwitchHistory, reputation: &[NodeReputation], now: i64) -> NodeSwitchPlan {
    let plan = decide_unthrottled(input, trigger, history, reputation, now);
    if plan.action == "notify" && now - history.last_notify < NOTIFY_INTERVAL_SECS {
        return none_plan("已提醒过，30 分钟内不再重复提醒");
    }
    plan
}

fn decide_unthrottled(input: &PlanInput, trigger: Option<Trigger>, history: &SwitchHistory, reputation: &[NodeReputation], now: i64) -> NodeSwitchPlan {
    let Some(trigger) = trigger else { return none_plan("节点状态正常") };
    let Some(country) = input.exit_country.as_deref().filter(|c| c.len() == 2) else {
        return none_plan("无法确认当前出口地区，为避免跨国切换，不自动换节点");
    };
    if input.stage == "check" {
        // Region filter only (delays unknown yet): pretend every node answered so nothing is dropped for timing.
        let untimed: Vec<NodeCandidate> = input.candidates.iter().map(as_untimed_candidate).collect();
        let names: Vec<String> = same_region_candidates(country, &input.current, &untimed, reputation).into_iter().take(MAX_PROBES).map(|c| c.name).collect();
        return NodeSwitchPlan { action: "probe".into(), trigger: Some(trigger.kind.into()), target: None, target_delay_ms: None, message: trigger.text, probe_names: names };
    }
    let ranked = same_region_candidates(country, &input.current, &input.candidates, reputation);
    let Some(best) = ranked.first() else {
        return NodeSwitchPlan { action: "notify".into(), trigger: Some(trigger.kind.into()), target: None, target_delay_ms: None, message: format!("{}，但同地区（{}）没有找到可用的其他节点", trigger.text, country), probe_names: Vec::new() };
    };
    let delay = best.delay_ms.unwrap_or(0);
    let notify = |msg: String| NodeSwitchPlan { action: "notify".into(), trigger: Some(trigger.kind.into()), target: Some(best.name.clone()), target_delay_ms: best.delay_ms, message: msg, probe_names: Vec::new() };
    if !input.auto_enabled {
        return notify(format!("{}。同地区有更好的节点「{}」（延迟 {} ms），可在「系统设置」开启「同地区自动切换节点」", trigger.text, best.name, delay));
    }
    if let Err(why) = rate_limit(history, now) {
        return notify(format!("{}，但{}，这次只提醒不切换。可以手动切到同地区节点「{}」", trigger.text, why, best.name));
    }
    NodeSwitchPlan { action: "switch".into(), trigger: Some(trigger.kind.into()), target: Some(best.name.clone()), target_delay_ms: best.delay_ms, message: format!("{}，正在切换到同地区节点「{}」（延迟 {} ms）", trigger.text, best.name, delay), probe_names: Vec::new() }
}

/// FFI entry: track trigger durations per (profile, node), decide, and remember notifications.
pub fn plan(cfg: &ShieldConfig, input: &PlanInput) -> NodeSwitchPlan {
    let now = crate::shield_events::now_ts();
    let profile = crate::profiles::active_profile(cfg).id;
    let trigger = trigger_states().lock().ok().and_then(|mut map| {
        if map.len() > 32 {
            map.clear();
        }
        let st = map.entry((profile.clone(), input.current.clone())).or_default();
        evaluate_trigger(st, &input.signals, now)
    });
    let history = load_history(cfg).get(&profile).cloned().unwrap_or_default();
    let burned_store = crate::purify_history::load_store(cfg);
    let mut reputation = node_reputation::load(cfg);
    for r in &mut reputation {
        if !r.exit_ip.is_empty()
            && crate::purify_history::check_burned_exit_at(&burned_store, &r.exit_ip, now)
                .is_some_and(|b| b.kind == "exact")
        {
            r.score = 0;
        }
    }
    let out = decide(input, trigger, &history, &reputation, now);
    // `check` must never consume the notify window; only real notifications do.
    if out.action == "notify" {
        update_history(cfg, |all| {
            all.entry(profile).or_default().last_notify = now;
        });
    }
    out
}

pub(crate) fn reset_triggers() {
    if let Ok(mut map) = trigger_states().lock() {
        map.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cands(list: &[(&str, Option<u64>)]) -> Vec<NodeCandidate> {
        list.iter().map(|(n, d)| NodeCandidate { name: n.to_string(), delay_ms: *d }).collect()
    }

    #[test]
    fn region_parsing_handles_flags_words_codes_and_ambiguity() {
        assert_eq!(region_from_name("🇺🇸 美国 01").as_deref(), Some("US"));
        assert_eq!(region_from_name("US-LA-02").as_deref(), Some("US"));
        assert_eq!(region_from_name("JP2 | Tokyo").as_deref(), Some("JP"));
        assert_eq!(region_from_name("🇬🇧 London").as_deref(), Some("GB"));
        assert_eq!(region_from_name("香港→美国 中转"), None);
        assert_eq!(region_from_name("Atlas premium"), None);
        assert_eq!(region_from_name("bus stop"), None);
    }

    #[test]
    fn same_region_filter_never_crosses_country_and_ranks_known_good_first() {
        let rep = vec![
            NodeReputation { node_name: "Node-X".into(), exit_ip: "1.1.1.1".into(), country: "US".into(), score: 95, ts: 1 },
            NodeReputation { node_name: "🇺🇸 美国 09".into(), exit_ip: "2.2.2.2".into(), country: "US".into(), score: 40, ts: 1 },
        ];
        let list = cands(&[("🇺🇸 美国 01", Some(80)), ("🇺🇸 美国 02", Some(300)), ("🇯🇵 日本 01", Some(20)), ("Node-X", Some(500)),
            ("Mystery", Some(10)), ("🇺🇸 美国 09", Some(30)), ("🇺🇸 美国 03", None), ("美国 剩余流量 10G", Some(5)), ("🇺🇸 美国 00", Some(50))]);
        let ranked: Vec<String> = same_region_candidates("US", "🇺🇸 美国 00", &list, &rep).into_iter().map(|c| c.name).collect();
        assert_eq!(ranked, vec!["Node-X", "🇺🇸 美国 01", "🇺🇸 美国 02"]);
    }

    #[test]
    fn rate_limit_is_30_minutes_and_3_per_day() {
        let now = 100_000;
        assert!(rate_limit(&SwitchHistory::default(), now).is_ok());
        assert!(rate_limit(&SwitchHistory { switches: vec![now - 10 * 60], last_notify: 0 }, now).is_err());
        assert!(rate_limit(&SwitchHistory { switches: vec![now - 31 * 60], last_notify: 0 }, now).is_ok());
        let three = SwitchHistory { switches: vec![now - 20_000, now - 10_000, now - 3_000], last_notify: 0 };
        assert!(rate_limit(&three, now).is_err());
        let old = SwitchHistory { switches: vec![now - 90_000, now - 10_000, now - 3_000], last_notify: 0 };
        assert!(rate_limit(&old, now).is_ok());
    }

    #[test]
    fn triggers_need_sustained_degradation_and_complete_purity() {
        let mut st = TriggerState::default();
        let slow = SwitchSignals { latency_grade: Some("C".into()), exit_verified: true, ..Default::default() };
        assert!(evaluate_trigger(&mut st, &slow, 0).is_none());
        assert!(evaluate_trigger(&mut st, &slow, 200).is_none());
        assert_eq!(evaluate_trigger(&mut st, &slow, 301).map(|t| t.kind), Some("latency_degraded"));
        let ok = SwitchSignals { latency_grade: Some("A".into()), exit_verified: true, ..Default::default() };
        assert!(evaluate_trigger(&mut st, &ok, 302).is_none());
        let fallback = SwitchSignals { purity_score: Some(0), purity_complete: false, exit_verified: true, ..Default::default() };
        assert!(evaluate_trigger(&mut st, &fallback, 400).is_none());
        let dirty = SwitchSignals { purity_score: Some(52), purity_complete: true, exit_verified: true, ..Default::default() };
        assert_eq!(evaluate_trigger(&mut st, &dirty, 401).map(|t| t.kind), Some("purity_low"));
    }

    #[test]
    fn decide_defaults_to_notify_and_respects_limits() {
        let input = PlanInput { group: "Proxy".into(), current: "🇺🇸 美国 00".into(), candidates: cands(&[("🇺🇸 美国 01", Some(90)), ("🇯🇵 日本 01", Some(10))]),
            exit_country: Some("US".into()), auto_enabled: false, signals: SwitchSignals::default(), stage: "decide".into() };
        let t = || Some(Trigger { kind: "purity_low", text: "当前节点纯净度只有 50 分".into() });
        let notify = decide(&input, t(), &SwitchHistory::default(), &[], 10_000);
        assert_eq!((notify.action.as_str(), notify.target.as_deref()), ("notify", Some("🇺🇸 美国 01")));
        let auto = PlanInput { auto_enabled: true, ..input.clone() };
        assert_eq!(decide(&auto, t(), &SwitchHistory::default(), &[], 10_000).action, "switch");
        let empty = PlanInput { candidates: Vec::new(), ..input.clone() };
        assert_eq!(decide(&empty, t(), &SwitchHistory::default(), &[], 10_000).action, "notify");
        assert_eq!(decide(&empty, t(), &SwitchHistory { switches: vec![], last_notify: 9_000 }, &[], 10_000).action, "none");
        let limited = SwitchHistory { switches: vec![9_500], last_notify: 0 };
        assert_eq!(decide(&auto, t(), &limited, &[], 10_000).action, "notify");
        let no_country = PlanInput { exit_country: None, ..auto.clone() };
        assert_eq!(decide(&no_country, t(), &SwitchHistory::default(), &[], 10_000).action, "none");
        assert_eq!(decide(&auto, None, &SwitchHistory::default(), &[], 10_000).action, "none");
        let check = PlanInput { stage: "check".into(), candidates: cands(&[("🇺🇸 美国 01", None), ("🇯🇵 日本 01", None), ("🇺🇸 美国 00", None)]), ..auto };
        let probe = decide(&check, t(), &SwitchHistory::default(), &[], 10_000);
        assert_eq!((probe.action.as_str(), probe.probe_names.clone()), ("probe", vec!["🇺🇸 美国 01".to_string()]));
    }
}
