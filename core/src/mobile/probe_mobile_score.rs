//! Honest scoring engine for mobile purity audits.
//! Uses `crate::risk_level::level_for` and `unknown_level()` verbatim — zero fake green.

use crate::purity::{DnsProbeInfo, RiskFactor};
use crate::risk_level::level_for;

pub(crate) struct MobileScoreSignals<'a> {
    pub exit_ip: &'a str,
    pub expected_ip: Option<&'a str>,
    pub ip_matched: bool,
    pub country_code: &'a str,
    pub country: &'a str,
    pub city: &'a str,
    pub isp: &'a str,
    pub asn: &'a str,
    pub ip_type: &'a str,
    pub is_hosting: bool,
    pub is_proxy_or_vpn: bool,
    pub is_tor: bool,
    pub is_blacklisted: bool,
    pub region_supported: bool,
    pub ip_timezone: Option<&'a str>,
    pub device_timezone: Option<&'a str>,
    pub timezone_aligned: bool,
    pub scamalytics_score: Option<u64>,
    pub ippure_fraud_score: Option<u64>,
    pub proxycheck_risk: Option<u64>,
    pub ipquery_risk: Option<u64>,
    pub combined_fraud_score: Option<u64>,
    pub dns_info: &'a DnsProbeInfo,
    pub dns_ecs_leak: bool,
    pub dns_verified: bool,
    pub ipv6_leak: bool,
    pub ipv6_exposed_ip: Option<&'a str>,
    pub ipv6_status: &'a str,
}

pub(crate) fn evaluate_mobile_score(
    s: &MobileScoreSignals<'_>,
) -> (u8, String, String, String, Vec<RiskFactor>) {
    let mut score: i32 = 100;
    let mut factors: Vec<RiskFactor> = Vec::new();

    if !s.region_supported {
        score -= 60;
        factors.push(RiskFactor {
            severity: "critical".into(),
            title: "不支持地区红线".into(),
            detail: format!("当前出口地区 {} 位于 Anthropic 封禁区，严禁访问", s.country_code),
            penalty: -60,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".into(),
            title: "Claude 合规地区".into(),
            detail: format!("{} · {} ({})", s.country, s.city, s.country_code),
            penalty: 0,
        });
    }

    if let Some(exp) = s.expected_ip.filter(|e| !e.trim().is_empty()) {
        if !s.ip_matched {
            score -= 35;
            factors.push(RiskFactor {
                severity: "critical".into(),
                title: "出口 IP 与空间锚点不一致".into(),
                detail: format!("当前出口 {} ≠ 空间设定出口 {}", s.exit_ip, exp),
                penalty: -35,
            });
        } else {
            factors.push(RiskFactor {
                severity: "good".into(),
                title: "出口 IP 与空间锚点一致".into(),
                detail: format!("当前出口 {} 匹配本空间锚点", s.exit_ip),
                penalty: 0,
            });
        }
    }

    if s.dns_info.leaked || s.dns_ecs_leak {
        score -= 35;
        factors.push(RiskFactor {
            severity: "critical".into(),
            title: if s.dns_ecs_leak {
                "检测到 EDNS 子网 (ECS) 泄露"
            } else {
                "检测到 DNS 地区泄露"
            }
            .into(),
            detail: format!("域名解析位置: {}", s.dns_info.geo.as_deref().unwrap_or("未知")),
            penalty: -35,
        });
    } else if !s.dns_verified {
        score -= 5;
        factors.push(RiskFactor {
            severity: "warn".into(),
            title: "DNS 泄露检测未完成".into(),
            detail: "DNS 检测服务暂未回应，还不能确认解析位置".into(),
            penalty: -5,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".into(),
            title: "没有 DNS 泄露".into(),
            detail: format!("解析位置: {}", s.dns_info.geo.as_deref().unwrap_or("海外解析")),
            penalty: 0,
        });
    }

    if s.ipv6_leak || s.ipv6_status == "exposed" {
        score -= 25;
        factors.push(RiskFactor {
            severity: "critical".into(),
            title: "检测到原生 IPv6 绕过泄露".into(),
            detail: format!("直连暴露 IPv6: {}", s.ipv6_exposed_ip.unwrap_or("unknown")),
            penalty: -25,
        });
    } else if s.ipv6_status == "unreachable" {
        factors.push(RiskFactor {
            severity: "good".into(),
            title: "未检测到 IPv6 公网连通".into(),
            detail: "直连 IPv6 路由不可达或被拒绝，未发现公网 IPv6 暴露".into(),
            penalty: 0,
        });
    } else {
        score -= 2;
        factors.push(RiskFactor {
            severity: "warn".into(),
            title: "IPv6 泄露检测未完成".into(),
            detail: "IPv6 探测超时或未返回明确结果，暂不按已拦截处理".into(),
            penalty: -2,
        });
    }

    if s.is_tor {
        score -= 50;
        factors.push(RiskFactor {
            severity: "critical".into(),
            title: "Tor 匿名出口".into(),
            detail: "Tor 节点极易触发直接拦截".into(),
            penalty: -50,
        });
    } else if s.is_proxy_or_vpn {
        score -= 25;
        factors.push(RiskFactor {
            severity: "warn".into(),
            title: "命中公共代理 / VPN 库".into(),
            detail: format!("{} ({}) 被风控库标记为代理/VPN", s.asn, s.isp),
            penalty: -25,
        });
    } else if s.is_hosting {
        score -= 20;
        factors.push(RiskFactor {
            severity: "warn".into(),
            title: "数据中心 / 机房 IP".into(),
            detail: format!("{} ({}) 属于机房 ASN，建议优先使用住宅/原生 ISP", s.asn, s.isp),
            penalty: -20,
        });
    } else {
        factors.push(RiskFactor {
            severity: "good".into(),
            title: format!("{} · {}", s.ip_type, s.asn),
            detail: format!("运营商: {}", s.isp),
            penalty: 0,
        });
    }

    if s.is_blacklisted {
        score -= 25;
        factors.push(RiskFactor {
            severity: "critical".into(),
            title: "命中外部威胁黑名单".into(),
            detail: "出口 IP 被外部黑名单收录".into(),
            penalty: -25,
        });
    }

    let fraud_sources = [
        s.scamalytics_score,
        s.proxycheck_risk,
        s.ipquery_risk,
        s.ippure_fraud_score,
    ]
    .into_iter()
    .flatten()
    .count();
    if let Some(fraud) = s.combined_fraud_score {
        let mut pen = if fraud <= 15 {
            0
        } else if fraud <= 35 {
            (((fraud - 15) as f64) * 0.35).ceil() as i32
        } else if fraud <= 60 {
            7 + (((fraud - 35) as f64) * 0.55).round() as i32
        } else {
            (21 + (((fraud - 60) as f64) * 0.35).round() as i32).min(35)
        };
        if s.is_blacklisted {
            pen = pen.min(12);
        }
        score -= pen;
        let sev = if fraud <= 15 {
            "good"
        } else if fraud <= 60 {
            "warn"
        } else {
            "critical"
        };
        factors.push(RiskFactor {
            severity: sev.into(),
            title: format!("多源欺诈风险评估: {}/100", fraud),
            detail: format!("已汇聚 {} 个风控情报源", fraud_sources),
            penalty: -pen,
        });
    }
    if fraud_sources == 0 && !s.is_blacklisted {
        score = (score - 12).min(77);
        factors.push(RiskFactor {
            severity: "warn".into(),
            title: "风险情报源暂不可达".into(),
            detail: "第三方风控库未返回结果，已限制评级上限以防误判".into(),
            penalty: -12,
        });
    } else if fraud_sources == 1 && !s.is_blacklisted {
        score = (score - 5).min(85);
    }

    match (
        s.ip_timezone,
        s.device_timezone.filter(|d| !d.trim().is_empty()),
    ) {
        (Some(ip_tz), Some(dev_tz)) if s.timezone_aligned => {
            factors.push(RiskFactor {
                severity: "good".into(),
                title: "设备时区与出口一致".into(),
                detail: format!("设备时区 {} 与出口所在地 {} 一致", dev_tz, ip_tz),
                penalty: 0,
            });
        }
        (Some(ip_tz), Some(dev_tz)) => {
            score -= 10;
            factors.push(RiskFactor {
                severity: "warn".into(),
                title: "手机系统时区与出口不一致".into(),
                detail: format!(
                    "设备当前时区 {} ≠ 出口时区 {}（移动系统不允许注入假时区，建议在系统设置中手动对齐）",
                    dev_tz, ip_tz
                ),
                penalty: -10,
            });
        }
        _ => {
            score -= 4;
            factors.push(RiskFactor {
                severity: "warn".into(),
                title: "时区对齐状态待确认".into(),
                detail: "未获取到设备或出口完整时区，未做乐观通过处理".into(),
                penalty: -4,
            });
        }
    }

    let final_score = score.clamp(0, 100) as u8;
    let lv = level_for(final_score);
    (final_score, lv.grade, lv.short, lv.headline, factors)
}
