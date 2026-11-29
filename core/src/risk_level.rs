//! The ONE exposure-risk scale for every score Claude Shield shows (Mac purity audit, phone check).
//! Same thresholds, grade letters, labels, tones and one-line verdicts on Mac and phone.
//!
//! Copy contract (README「能力边界」): we only judge the NETWORK layer. Headlines may reassure
//! ("从网络这一层看，被风控的可能性很低") but never promise an account will not be banned.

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
    /// Short form for tight spots (Popover, chips): "极低风险 · 环境几乎无懈可击"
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
        s if s >= GRADE_S_MIN => level("S", "极低风险", "good", "环境几乎无懈可击", "放心用吧：网络环境几乎挑不出毛病，从网络这一层看，被风控的可能性很低。"),
        s if s >= GRADE_A_MIN => level("A", "低风险", "good", "干净，可放心使用", "整体很干净，可以正常使用；把提示里的小问题顺手处理掉，会更稳。"),
        s if s >= GRADE_B_MIN => level("B", "中等风险", "warn", "建议先处理提示项", "有几处细节露了破绽，暂时不至于出事，但建议处理完再登录 Claude。"),
        s if s >= GRADE_C_MIN => level("C", "较高风险", "danger", "建议立即更换节点", "风险已经偏高，现在登录容易触发风控验证，建议先换节点或按提示修复。"),
        _ => level("F", "高风险", "danger", "封号红线，请勿登录", "这是封号高危环境，请先不要登录 Claude，按下面的提示逐项修复。"),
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
