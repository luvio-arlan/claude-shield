//! The ONE exposure-risk scale for every score Claude Shield shows (Mac purity audit, phone check).
//! Same thresholds, grade letters, labels, tones and one-line verdicts on Mac and phone.
//!
//! Ratings describe observed network signals and coverage only.

use serde::{Deserialize, Serialize};

/// Lower bounds (inclusive) of each grade. Mac color/threshold code mirrors these exactly.
pub const GRADE_S_MIN: u8 = 90;
pub const GRADE_A_MIN: u8 = 78;
pub const GRADE_B_MIN: u8 = 60;
pub const GRADE_C_MIN: u8 = 40;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RiskLevel {
    /// `S` `A` `B` `C` `F`, or `?` when the score cannot be computed honestly.
    pub grade: String,
    /// 暴露风险标签：极低风险 / 低风险 / 中等风险 / 较高风险 / 高风险 / 无法评分
    pub label: String,
    /// `good` | `warn` | `danger` | `unknown` — the only color semantics both UIs use.
    pub tone: String,
    /// Short form for tight spots (Popover, chips): "极低风险 · 本次检测未见明显异常"
    pub short: String,
    /// One honest, human sentence for the hero area.
    pub headline: String,
}

fn level(grade: &str, label: &str, tone: &str, short_tail: &str, headline: &str) -> RiskLevel {
    RiskLevel {
        grade: grade.to_string(),
        label: label.to_string(),
        tone: tone.to_string(),
        short: format!("{} · {}", label, short_tail),
        headline: headline.to_string(),
    }
}

pub fn level_for(score: u8) -> RiskLevel {
    match score {
        s if s >= GRADE_S_MIN => level("S", "极低风险", "good", "本次检测未见明显异常", "本次检测未发现明显的网络风险。网络或线路变化后请重新核验。"),
        s if s >= GRADE_A_MIN => level("A", "低风险", "good", "请关注提示项", "本次网络风险较低，请查看提示项和未完成的检测。"),
        s if s >= GRADE_B_MIN => level("B", "中等风险", "warn", "建议先处理提示项", "部分检测有异常或证据不足，请查看下方结果并重新检测。"),
        s if s >= GRADE_C_MIN => level("C", "较高风险", "danger", "请检查线路配置", "本次检测发现较高的网络风险，请先检查出口和线路配置。"),
        _ => level("F", "高风险", "danger", "网络异常，请先排查", "当前网络环境存在明显异常或协议旁路，请先按下方提示逐项修复。"),
    }
}

/// When the key facts could not be measured: never guess a grade.
pub fn unknown_level() -> RiskLevel {
    level("?", "无法评分", "unknown", "关键项目未检测", "关键项目没测出来，现在还不能下结论，请确认代理已开启后重新检测。")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thresholds_are_monotonic_and_match_mac_colors() {
        let grades: Vec<String> = [100, 90, 89, 78, 77, 60, 59, 40, 39, 0].iter().map(|&s| level_for(s).grade).collect();
        assert_eq!(grades, ["S", "S", "A", "A", "B", "B", "C", "C", "F", "F"]);
        assert_eq!(level_for(78).tone, "good");
        assert_eq!(level_for(77).tone, "warn");
        assert_eq!(level_for(59).tone, "danger");
    }

    #[test]
    fn copy_never_promises_no_ban() {
        for s in [100u8, 80, 65, 45, 10] {
            let l = level_for(s);
            assert!(!l.headline.contains("不会封") && !l.headline.contains("100%") && !l.short.contains("99%"));
        }
        assert_eq!(unknown_level().grade, "?");
    }
}
