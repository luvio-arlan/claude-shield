package com.claudeshield.mobile.ui.viewmodel

import com.claudeshield.mobile.core.MobileAuditReport

/** Honest progress of the one-tap "write protection into my proxy app" flow. */
enum class OneTapStage {
    /** Generating the complete profile from the user's subscription. */
    PREPARING,

    /** Proxy app opened; waiting for it to fetch the profile from the loopback handoff. */
    WAITING_CLIENT,

    /** The proxy app actually downloaded the profile (confirmed by the handoff server). */
    RECEIVED,

    /** Handoff expired without any download — never shown as success. */
    NOT_CONFIRMED,

    FAILED,
}

enum class OneTapVerify { IDLE, RUNNING, PASSED, FAILED }

data class OneTapSetupState(
    val appName: String,
    val stage: OneTapStage,
    val airportHost: String = "",
    val rulesCount: Int = 0,
    val message: String = "",
    val verify: OneTapVerify = OneTapVerify.IDLE,
    val verifyDetail: String = "",
)

/**
 * Pure JVM-testable validator for http(s) proxy subscription URLs.
 * Returns the trimmed URL ONLY when it starts with `http://` or `https://`, contains no whitespace,
 * line breaks, or quotes, and has a valid non-empty host — rejecting YAML fragments such as
 * `# Claude Shield — Clash Meta...` cleanly.
 */
fun extractHttpSubscriptionUrl(raw: String?): String? {
    val trimmed = raw?.trim().orEmpty()
    if (trimmed.isEmpty()) return null
    val lower = trimmed.lowercase()
    val schemeLen = when {
        lower.startsWith("https://") -> 8
        lower.startsWith("http://") -> 7
        else -> return null
    }
    if (trimmed.any { it.isWhitespace() || it == '"' || it == '\'' || it == '`' || it == '<' || it == '>' }) {
        return null
    }
    val remainder = trimmed.substring(schemeLen)
    if (remainder.isEmpty()) return null
    val authority = remainder.substringBefore('/').substringBefore('?').substringBefore('#')
    val hostPort = authority.substringAfter('@')
    if (hostPort.isEmpty()) return null
    val host = if (hostPort.startsWith("[")) {
        hostPort.substringAfter('[').substringBefore(']')
    } else {
        hostPort.substringBefore(':')
    }
    if (host.isBlank()) return null
    val isValidHost = host.contains('.') || host.equals("localhost", ignoreCase = true) || host.contains(':')
    if (!isValidHost || host.startsWith('.') || host.endsWith('.')) return null
    return trimmed
}

/** Host part only — the full subscription token is never rendered in UI. */
fun subscriptionHost(url: String?): String {
    val raw = url?.trim().orEmpty()
    if (raw.isEmpty()) return ""
    return raw.substringAfter("://", raw).substringBefore('/').substringBefore('?').substringAfter('@')
}

/** Pass = Claude-supported exit, no DNS leak, no IPv6 leak; anything unmeasured is not a pass. */
fun judgeOneTapVerification(report: MobileAuditReport): Pair<Boolean, String> {
    val place = listOf(report.country, report.city).filter { it.isNotBlank() }.joinToString(" · ")
    return when {
        report.grade == "?" -> false to "检测没有完成，请确认代理已开启后重试"
        !report.regionSupported -> false to "当前出口在 ${place.ifBlank { report.countryCode }}，不在 Claude 支持地区，请在代理软件里换一个节点"
        report.dnsLeak || report.dnsEcsLeak -> false to "域名解析仍走本地网络，请确认代理软件已切换到「Claude Shield 防护版」配置"
        report.ipv6Leak -> false to "检测到 IPv6 直连，请在代理软件中开启 IPv6 拦截"
        else -> true to "出口 ${place.ifBlank { report.countryCode }} · 纯净度 ${report.grade} 级 · 无泄露"
    }
}
