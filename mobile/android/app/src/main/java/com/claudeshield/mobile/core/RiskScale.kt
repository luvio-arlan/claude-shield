package com.claudeshield.mobile.core

enum class RiskTone {
    GOOD,
    WARN,
    DANGER,
    UNKNOWN,
}

data class RiskLevelInfo(
    val grade: String,
    val label: String,
    val tone: RiskTone,
    val shortSummary: String,
    val headline: String,
)

/**
 * The ONE exposure-risk scale shared verbatim with `core/src/risk_level.rs`.
 * Network layer only; never promises immunity from account restrictions.
 */
object RiskScale {
    const val GRADE_S_MIN = 90
    const val GRADE_A_MIN = 78
    const val GRADE_B_MIN = 60
    const val GRADE_C_MIN = 40

    const val NETWORK_ONLY_DISCLAIMER =
        "仅检测网络层（出口 IP、归属地、DNS/IPv6 泄露与时区对齐），不涉及支付卡、手机号或账号行为。"

    fun levelFor(score: Int): RiskLevelInfo {
        val clamped = score.coerceIn(0, 100)
        return when {
            clamped >= GRADE_S_MIN -> RiskLevelInfo(
                grade = "S",
                label = "极低风险",
                tone = RiskTone.GOOD,
                shortSummary = "极低风险 · 环境几乎无懈可击",
                headline = "网络环境很干净，从网络这一层看，被风控的可能性很低。",
            )
            clamped >= GRADE_A_MIN -> RiskLevelInfo(
                grade = "A",
                label = "低风险",
                tone = RiskTone.GOOD,
                shortSummary = "低风险 · 干净，可放心使用",
                headline = "整体很干净，可以正常使用；把提示里的小问题顺手处理掉，会更稳。",
            )
            clamped >= GRADE_B_MIN -> RiskLevelInfo(
                grade = "B",
                label = "中等风险",
                tone = RiskTone.WARN,
                shortSummary = "中等风险 · 建议先处理提示项",
                headline = "有几处细节露了破绽，建议按提示处理后再登录 Claude。",
            )
            clamped >= GRADE_C_MIN -> RiskLevelInfo(
                grade = "C",
                label = "较高风险",
                tone = RiskTone.DANGER,
                shortSummary = "较高风险 · 建议立即更换节点",
                headline = "风险已经偏高，现在登录容易触发风控验证，建议先换节点或按提示修复。",
            )
            else -> RiskLevelInfo(
                grade = "F",
                label = "高风险",
                tone = RiskTone.DANGER,
                shortSummary = "高风险 · 封号红线，请勿登录",
                headline = "当前处于高危网络环境，请先不要登录 Claude，按下面的提示逐项修复。",
            )
        }
    }

    fun unknownLevel(): RiskLevelInfo = RiskLevelInfo(
        grade = "?",
        label = "无法评分",
        tone = RiskTone.UNKNOWN,
        shortSummary = "无法评分 · 关键项目未检测",
        headline = "关键项目没测出来，现在还不能下结论，请确认代理已开启后重新检测。",
    )

    fun toneForGrade(grade: String): RiskTone = when (grade.uppercase()) {
        "S", "A" -> RiskTone.GOOD
        "B" -> RiskTone.WARN
        "C", "F" -> RiskTone.DANGER
        else -> RiskTone.UNKNOWN
    }

    fun toneForSeverity(severity: String): RiskTone = when (severity.lowercase()) {
        "good", "pass" -> RiskTone.GOOD
        "warn" -> RiskTone.WARN
        "critical", "fail" -> RiskTone.DANGER
        else -> RiskTone.UNKNOWN
    }
}
