#[path = "sys/cli_args.rs"]
mod cli_args;
use cli_args::{arg_value, upstream_arg};
use claude_shield_core::aegis::{
    aegis_status, handle_oauth_url, is_direct_oauth_url_arg, open_in_aegis, set_oauth_takeover,
    AegisLaunchOutcome,
};
use claude_shield_core::aegis_install::{find_embedded_aegis, sync_aegis_bundle};
use claude_shield_core::autopilot::ensure_protection;
use claude_shield_core::config::ShieldConfig;
use claude_shield_core::detect::{
    detect_environment, find_real_claude_cli, is_shield_managed_wrapper,
};
use claude_shield_core::exit_lease::check_verified_exit_lease;
use claude_shield_core::gate_ipc::{
    ensure_gate_daemon_started, ensure_gate_open_after_verified_exit, query_gate_status,
    query_gate_status_brief, send_gate_control,
};
#[cfg(target_os = "macos")]
use claude_shield_core::guard::escape_applescript;
use claude_shield_core::guard::{
    audit_local_defenses, hide_original_claude_app,
};
use claude_shield_core::patrol::{self, run_daily_patrol};
use claude_shield_core::pf_guard::{
    boot_reload_pf_guard, disable_pf_guard, enable_pf_guard, generate_anchor_rules, pf_guard_status,
};
use claude_shield_core::probe::{full_telemetry_probe, light_telemetry_probe};
use claude_shield_core::proxy_gate::run_gate_daemon;
use claude_shield_core::purity::run_purity_audit;
use claude_shield_core::setup::{run_setup, SetupOptions};
use claude_shield_core::uninstall::run_uninstall;
use claude_shield_core::worker;
use claude_shield_core::{build_telemetry_payload, verify_gate as evaluate_gate};
use std::env;
use std::path::Path;
use std::process::Command;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let args: Vec<String> = env::args().collect();
    let subcmd = args.get(1).map(|s| s.as_str()).unwrap_or("help");
    if matches!(subcmd, "--version" | "-V" | "version") {
        println!("claude-shield-core {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let json_mode = args.iter().any(|a| a == "--json");
    let cfg = ShieldConfig::load();

    match subcmd {
        url if is_direct_oauth_url_arg(url) => {
            let out = handle_oauth_url(&cfg, url);
            if !out.ok {
                eprintln!("{}", out.message);
                std::process::exit(1);
            }
        }
        "worker" => worker::run_worker_loop().await,
        "telemetry" => {
            let light = args.iter().any(|a| a == "--light");
            cmd_telemetry(&cfg, light).await;
        }
        "usage-guard" => println!("{}", claude_shield_core::usage_guard::cli(&cfg, &args[2..])),
        "defenses" => {
            let defenses = audit_local_defenses(&cfg);
            println!("{}", serde_json::to_string(&defenses).unwrap_or_default());
        }
        "pf-guard" => {
            let action = args.get(2).map(|s| s.as_str()).unwrap_or("status");
            let mut pf_cfg = cfg.clone();
            if let Some(p) = upstream_arg(&args) {
                pf_cfg.proxy_port = p;
                if pf_cfg.gate_port == p {
                    pf_cfg.gate_port = if p == 17897 { 17898 } else { 17897 };
                }
            }
            cmd_pf_guard(&pf_cfg, action, json_mode);
        }
        "gate-daemon" => {
            if let Err(err) = run_gate_daemon(&cfg).await {
                eprintln!("[{}] ❌ {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), err);
                std::process::exit(1);
            }
        }
        "gate-control" => {
            let action = args.get(2).map(|s| s.as_str()).unwrap_or("status");
            let reason = arg_value(&args, "--reason");
            cmd_gate_control(&cfg, action, reason.as_deref(), json_mode);
        }
        "aegis" => {
            let action = args.get(2).map(|s| s.as_str()).unwrap_or("status");
            cmd_aegis(&cfg, action, &args, json_mode);
        }
        // Legacy v3.8 alias kept so already-deployed OAuth interceptors keep working.
        "browser" => {
            let action = match args.get(2).map(|s| s.as_str()) {
                Some("open-oauth") => "open-oauth",
                Some("launch") => "open",
                _ => "status",
            };
            cmd_aegis(&cfg, action, &args, json_mode);
        }
        "gate" => cmd_gate(&cfg, json_mode).await,
        "purity" => cmd_purity(&cfg, json_mode).await,
        "patrol" => {
            let notify = args.iter().any(|a| a == "--notify");
            let auto_kill = !args.iter().any(|a| a == "--no-kill");
            // `--notify` is the LaunchAgent run: retry while the network is unmeasurable.
            let report = if notify {
                patrol::run_scheduled_patrol(&cfg, notify, auto_kill).await
            } else {
                run_daily_patrol(&cfg, notify, auto_kill).await
            };
            if json_mode {
                println!("{}", serde_json::to_string(&report).unwrap_or_default());
            } else {
                print_patrol_human(&report);
            }
            if !report.passed {
                std::process::exit(1);
            }
        }
        "hide-original" => {
            let actions = hide_original_claude_app(&cfg);
            if json_mode {
                println!("{}", serde_json::to_string(&actions).unwrap_or_default());
            } else if actions.is_empty() {
                println!("✅ 原版 Claude.app 已处于隐藏隔离状态");
            } else {
                for a in actions {
                    println!("✅ {}", a);
                }
            }
        }
        "exec-cli" => {
            let real_bin = args.get(2).cloned().unwrap_or_else(|| "/usr/local/bin/claude".to_string());
            let pass_args: Vec<String> = args.iter().skip(3).cloned().collect();
            cmd_exec_guarded(&cfg, &real_bin, &pass_args, true).await;
        }
        "run" => {
            let mut rest = args.iter().skip(2);
            let mut bin = rest.next().cloned();
            if bin.as_deref() == Some("--") {
                bin = rest.next().cloned();
            }
            let Some(bin) = bin else {
                eprintln!("Usage: claude-shield run [--] <command> [args...]");
                std::process::exit(2);
            };
            let pass_args: Vec<String> = rest.cloned().collect();
            cmd_exec_guarded(&cfg, &bin, &pass_args, false).await;
        }
        "launch-desktop" => cmd_launch_desktop(&cfg, json_mode).await,
        "detect" => {
            let preferred_port = upstream_arg(&args);
            let res = detect_environment(&cfg, preferred_port).await;
            if json_mode {
                println!("{}", serde_json::to_string(&res).unwrap_or_default());
            } else {
                println!("Claude API: {} | System canary: {}",
                    res.api_edge.as_ref().map_or("未核验", |c| &c.ip),
                    res.system_canary.as_ref().map_or(res.tun_ip.as_str(), |c| &c.ip));
                println!(
                    "Proxy :{} ({}) | Web IP: {} | TUN check: {} | TZ: {} | City: {}, {}",
                    res.proxy_port,
                    if res.proxy_reachable { "OK" } else { "OFF" },
                    if res.exit_ip.is_empty() { "-" } else { &res.exit_ip },
                    if res.tun_ip.is_empty() { "-" } else { &res.tun_ip },
                    res.detected_tz,
                    res.city,
                    res.country_code
                );
            }
        }
        "setup" => {
            let ip = arg_value(&args, "--ip").unwrap_or_else(|| cfg.expected_ip.clone());
            let port = upstream_arg(&args).unwrap_or(cfg.proxy_port);
            let tz = arg_value(&args, "--tz").unwrap_or_else(|| cfg.target_tz.clone());
            let hide_original = !args.iter().any(|a| a == "--no-hide");
            let enable_autostart = !args.iter().any(|a| a == "--no-autostart");
            let enable_daily_patrol = !args.iter().any(|a| a == "--no-patrol");
            let enable_proxy_gate = !args.iter().any(|a| a == "--no-gate");
            let gate_keep_alive = !args.iter().any(|a| a == "--no-gate-keepalive");
            let gate_block_telemetry = !args.iter().any(|a| a == "--no-telemetry-block");
            let oauth_browser_mode = arg_value(&args, "--oauth-mode")
                .unwrap_or_else(|| cfg.oauth_browser_mode.clone());
            let app_bundle_path = arg_value(&args, "--app-path")
                .unwrap_or_else(|| "/Applications/Claude Shield.app".to_string());
            let install_aegis = !args.iter().any(|a| a == "--no-aegis");
            let profile_name = arg_value(&args, "--profile-name");
            let opts = SetupOptions {
                expected_ip: ip,
                proxy_port: port,
                target_tz: tz,
                hide_original,
                enable_autostart,
                enable_daily_patrol,
                enable_proxy_gate,
                gate_keep_alive,
                gate_block_telemetry,
                oauth_browser_mode,
                app_bundle_path,
                install_aegis,
                profile_name,
            };
            let report = run_setup(&cfg, &opts);
            if json_mode {
                println!("{}", serde_json::to_string(&report).unwrap_or_default());
            } else if report.ok {
                println!("🛡️  Claude Shield 一键部署完成");
                for a in &report.actions {
                    println!("  ✅ {}", a);
                }
                for w in &report.warnings {
                    println!("  ⚠️  {}", w);
                }
            } else {
                for w in &report.warnings {
                    eprintln!("  ❌ {}", w);
                }
                std::process::exit(1);
            }
        }
        "purify" => {
            let pid = arg_value(&args, "--profile").unwrap_or_default();
            let apply = args.iter().any(|a| a == "--apply");
            let preserve_cli = !args.iter().any(|a| a == "--no-preserve-cli");
            let preserve_bm = !args.iter().any(|a| a == "--no-preserve-bookmarks");
            if apply {
                let opts = claude_shield_core::space_purify::PurifyOptions {
                    profile_id: pid,
                    preserve_cli_assets: preserve_cli,
                    preserve_aegis_bookmarks: preserve_bm,
                };
                let report = claude_shield_core::space_purify_exec::execute_space_purify(&cfg, &opts);
                if json_mode {
                    println!("{}", serde_json::to_string(&report).unwrap_or_default());
                } else {
                    println!("✨ {}", report.summary);
                    for s in &report.steps {
                        println!("  {} {} — {}", if s.ok { "✅" } else { "⚠️" }, s.title, s.detail);
                    }
                    if !report.ok {
                        std::process::exit(1);
                    }
                }
            } else {
                let pid_opt = (!pid.is_empty()).then_some(pid.as_str());
                let report = claude_shield_core::space_purify_scan::scan_space_traces(&cfg, pid_opt);
                if json_mode {
                    println!("{}", serde_json::to_string(&report).unwrap_or_default());
                } else {
                    println!("🔎 「{}」痕迹指数 {}/100 ({}) — {}", report.profile_name, report.risk_score, report.risk_grade, report.headline);
                    for c in &report.categories {
                        println!("  • {}：{} 项 ({} B) — {}", c.title, c.items.len(), c.bytes, c.summary);
                    }
                }
            }
        }
        "uninstall" => {
            let remove_app = args.iter().any(|a| a == "--remove-app");
            let report = run_uninstall(&cfg, remove_app);
            if json_mode {
                println!("{}", serde_json::to_string(&report).unwrap_or_default());
            } else {
                println!("♻️  Claude Shield 已一键卸载并还原系统环境");
                for r in &report.restored {
                    println!("  ✅ {}", r);
                }
                for w in &report.warnings {
                    println!("  ⚠️  {}", w);
                }
            }
        }
        "align-tz" => {
            let out = claude_shield_core::detect::align_active_profile_timezone_cli(&cfg, arg_value(&args, "--tz").as_deref()).await;
            if json_mode { println!("{}", serde_json::to_string(&out).unwrap_or_default()); }
            else if out.ok { println!("✅ {}", out.message); } else { eprintln!("❌ {}", out.message); }
            if !out.ok { std::process::exit(1); }
        }
        "profile" => {
            let store = claude_shield_core::profiles::load_profiles(&cfg);
            if json_mode {
                println!("{}", serde_json::to_string(&store).unwrap_or_default());
            } else {
                println!("身份空间（共 {} 个）", store.profiles.len());
                for p in &store.profiles {
                    let active = if p.id == store.active_profile_id { "● 当前" } else { "  " };
                    let node = p.mihomo_node.as_deref().filter(|s| !s.is_empty()).unwrap_or("未绑定节点");
                    println!("{} {} [{}] | IP={} | :{} | {} | {}", active, p.name, p.id, p.expected_ip, p.proxy_port, p.target_tz, node);
                }
            }
        }
        "--version" | "-V" | "version" => {
            println!("claude-shield-core {}", env!("CARGO_PKG_VERSION"));
        }
        _ => {
            println!("Claude Shield Core v{} (Native Rust Engine)", env!("CARGO_PKG_VERSION"));
            println!("Usage: claude-shield-core <telemetry|defenses|pf-guard|gate-daemon|gate-control|aegis|gate|purity|purify|profile|align-tz|patrol|usage-guard|hide-original|detect|setup|uninstall|exec-cli|run|launch-desktop|--version> [--json]");
        }
    }
}

fn cmd_gate_control(cfg: &ShieldConfig, action: &str, reason: Option<&str>, json_mode: bool) {
    let res = match action {
        "status" => Ok(query_gate_status(cfg)),
        "start" => ensure_gate_daemon_started(cfg),
        "telemetry-on" => send_gate_control(cfg, "telemetry_on", reason),
        "telemetry-off" => send_gate_control(cfg, "telemetry_off", reason),
        other => send_gate_control(cfg, other, reason),
    };
    match res {
        Ok(st) => {
            if json_mode {
                println!("{}", serde_json::to_string(&st).unwrap_or_default());
            } else {
                println!(
                    "0ms Gate 127.0.0.1:{} -> :{} | {} ({}) | Tunnels={} | TelemetryBlocked={}",
                    st.gate_port,
                    st.upstream_port,
                    if st.running { "RUNNING" } else { "STOPPED" },
                    st.mode,
                    st.active_tunnels,
                    st.blocked_telemetry
                );
            }
        }
        Err(err) => {
            if json_mode {
                println!("{}", serde_json::json!({ "ok": false, "error": err }));
            } else {
                eprintln!("❌ {}", err);
            }
            std::process::exit(1);
        }
    }
}

fn print_aegis_outcome(out: &AegisLaunchOutcome, json_mode: bool) {
    if json_mode {
        println!("{}", serde_json::to_string(out).unwrap_or_default());
    } else if out.ok {
        println!("✅ {}", out.message);
    } else {
        eprintln!("❌ {}", out.message);
    }
    if !out.ok {
        std::process::exit(1);
    }
}

fn cmd_aegis(cfg: &ShieldConfig, action: &str, args: &[String], json_mode: bool) {
    match action {
        #[cfg(windows)] "runtime" => {
            let rt=claude_shield_core::aegis::aegis_runtime(cfg);
            if arg_value(args,"--profile").is_some_and(|id|id!=rt.identity.profile_id){eprintln!("请求的空间不是当前活跃空间");std::process::exit(1);}
            println!("{}",serde_json::to_string(&rt).unwrap_or_default());
        }
        #[cfg(windows)] "mark-running" => { if !claude_shield_core::aegis_install::mark_aegis_running(cfg,args.get(3).is_some_and(|v|v=="true")){std::process::exit(1);} }
        #[cfg(windows)] "drain-inbox" => println!("{}",serde_json::json!(claude_shield_core::aegis::drain_inbox(cfg))),
        "open" => {
            let url = arg_value(args, "--url");
            print_aegis_outcome(&open_in_aegis(cfg, url.as_deref()), json_mode);
        }
        "open-oauth" => {
            let url = arg_value(args, "--url")
                .or_else(|| args.get(3).filter(|a| !a.starts_with("--")).cloned())
                .unwrap_or_else(|| "https://claude.ai/login".to_string());
            print_aegis_outcome(&handle_oauth_url(cfg, &url), json_mode);
        }
        "set-oauth" => {
            let raw = args.get(3).map(|s| s.to_ascii_lowercase()).unwrap_or_default();
            let enabled = matches!(raw.as_str(), "on" | "1" | "true" | "aegis");
            match set_oauth_takeover(cfg, enabled) {
                Ok(on) => println!(
                    "{}",
                    if json_mode {
                        serde_json::json!({ "ok": true, "oauth_takeover": on }).to_string()
                    } else if on {
                        "✅ Claude 登录将自动在 Aegis 中打开".to_string()
                    } else {
                        "✅ Claude 登录链接将仅复制到剪贴板".to_string()
                    }
                ),
                Err(err) => {
                    eprintln!("❌ {}", err);
                    std::process::exit(1);
                }
            }
        }
        "install" => {
            let from = arg_value(args, "--from").map(std::path::PathBuf::from);
            let Some(src) = find_embedded_aegis(from.as_deref()) else {
                eprintln!("❌ 未找到内置的 Aegis.app（Claude Shield.app/Contents/Helpers/Aegis.app）");
                std::process::exit(1);
            };
            match sync_aegis_bundle(cfg, &src) {
                Ok(Some(dst)) => println!("✅ 已安装 Aegis 至 {}", dst.display()),
                Ok(None) => println!("✅ Aegis 已是最新（或正在运行，下次启动时同步）"),
                Err(err) => {
                    eprintln!("❌ {}", err);
                    std::process::exit(1);
                }
            }
        }
        "ensure" => {
            let bundle = arg_value(args, "--app-path").map(std::path::PathBuf::from);
            let report = ensure_protection(cfg, bundle.as_deref());
            if json_mode {
                println!("{}", serde_json::to_string(&report).unwrap_or_default());
            } else {
                println!(
                    "Autopilot | configured={} gate={} (:{}) | aegis={}",
                    report.configured,
                    if report.gate_running { "RUNNING" } else { "STOPPED" },
                    report.gate_port,
                    report.aegis_path.as_deref().unwrap_or("not installed")
                );
                for a in &report.actions {
                    println!("  ✅ {}", a);
                }
                for w in &report.warnings {
                    println!("  ⚠️  {}", w);
                }
            }
        }
        _ => {
            let st = aegis_status(cfg);
            if json_mode {
                println!("{}", serde_json::to_string(&st).unwrap_or_default());
            } else {
                println!(
                    "{} | installed={} running={} supported={} | login-takeover={} | protected={} (:{}) | {} · {} · {}",
                    st.brand,
                    st.installed,
                    st.running,
                    st.supported,
                    st.oauth_takeover,
                    st.gate_ready,
                    st.gate_port,
                    st.identity.platform,
                    st.identity.timezone,
                    st.identity.language
                );
            }
        }
    }
}

fn cmd_pf_guard(cfg: &ShieldConfig, action: &str, json_mode: bool) {
    match action {
        "generate" => {
            print!("{}", generate_anchor_rules(cfg));
        }
        "enable" => match enable_pf_guard(cfg) {
            Ok(msg) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": true, "message": msg }));
                } else {
                    println!("✅ {}", msg);
                }
            }
            Err(err) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": false, "error": err }));
                } else {
                    eprintln!("❌ {}", err);
                }
                std::process::exit(1);
            }
        },
        "boot-reload" => match boot_reload_pf_guard(cfg) {
            Ok(msg) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": true, "message": msg }));
                } else {
                    println!("✅ {}", msg);
                }
            }
            Err(err) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": false, "error": err }));
                } else {
                    eprintln!("❌ {}", err);
                }
                std::process::exit(1);
            }
        },
        "disable" | "reset" => match disable_pf_guard() {
            Ok(msg) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": true, "message": msg }));
                } else {
                    println!("✅ {}", msg);
                }
            }
            Err(err) => {
                if json_mode {
                    println!("{}", serde_json::json!({ "ok": false, "error": err }));
                } else {
                    eprintln!("❌ {}", err);
                }
                std::process::exit(1);
            }
        },
        _ => {
            let status = pf_guard_status();
            if json_mode {
                println!("{}", serde_json::to_string(&status).unwrap_or_default());
            } else {
                println!(
                    "PF Anchor {} — {} ({})",
                    status.anchor_name,
                    if status.active { "ACTIVE ✅" } else { "INACTIVE" },
                    status.note
                );
            }
        }
    }
}

async fn cmd_telemetry(cfg: &ShieldConfig, light: bool) {
    let observed_ms = claude_shield_core::exit_lease::current_unix_ms();
    let net = if light {
        light_telemetry_probe(cfg).await
    } else {
        full_telemetry_probe(cfg).await
    };
    let defenses = audit_local_defenses(cfg);
    let payload = build_telemetry_payload(cfg, net, defenses);

    if !claude_shield_core::exit_lease::is_timestamp_revoked(cfg, observed_ms) {
        cfg.write_cache_json("last_telemetry.json", &payload);
    }
    println!("{}", serde_json::to_string(&payload).unwrap_or_default());
}

async fn cmd_gate(cfg: &ShieldConfig, json_mode: bool) {
    let res = evaluate_gate(cfg).await;
    if json_mode {
        println!("{}", serde_json::to_string(&res).unwrap_or_default());
    } else if let Some(ref err) = res.error {
        println!("CLAUDE_GUARD_ERR:{}", err);
    } else {
        println!(
            "OK ip={} loc={} colo={} ms={}",
            res.proxy_ip,
            res.claude_loc.as_deref().unwrap_or("?"),
            res.claude_colo.as_deref().unwrap_or("?"),
            res.elapsed_ms
        );
    }
    if !res.ok {
        std::process::exit(1);
    }
}

async fn cmd_purity(cfg: &ShieldConfig, json_mode: bool) {
    let report = run_purity_audit(cfg).await;
    if json_mode {
        println!("{}", serde_json::to_string(&report).unwrap_or_default());
        return;
    }

    let grade_color = match report.grade.as_str() {
        "S" | "A" => "\x1b[1;32m",
        "B" => "\x1b[1;33m",
        _ => "\x1b[1;31m",
    };
    println!("\n\x1b[1m🛡️  Claude Shield IP 纯净度深度体检（4 源风控加权融合）\x1b[0m");
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━");
    println!(
        "综合评分: {}{}/100 ({} 级)\x1b[0m  —  {}",
        grade_color, report.purity_score, report.grade, report.verdict
    );
    println!(
        "出口 IP : {}  |  类型: {}  |  ASN: {}",
        report.exit_ip, report.ip_type, report.asn
    );
    println!(
        "地理位置: {} · {} ({})  |  运营商: {}",
        report.country, report.city, report.country_code, report.isp
    );
    println!(
        "Claude边: {} (colo={} | {} | warp={})",
        report.claude_edge_ip,
        report.claude_colo.as_deref().unwrap_or("-"),
        report.claude_tls.as_deref().unwrap_or("-"),
        report.claude_warp.as_deref().unwrap_or("-")
    );
    println!("Claude API: {}  |  系统通用出口: {}",
        report.api_edge.as_ref().map_or("未核验", |c| &c.ip),
        report.system_canary.as_ref().map_or(report.tun_ip.as_str(), |c| &c.ip));
    let dns_status_str = if report.dns_leak {
        "\x1b[31m存在泄露!\x1b[0m"
    } else if !report.dns_verified() {
        "\x1b[33m检测未完成(待复测)\x1b[0m"
    } else {
        "\x1b[32m安全\x1b[0m"
    };
    println!(
        "DNS 检测: {}  |  IPv6 隔离: {}  |  时区对齐: {}",
        dns_status_str,
        if report.ipv6_leak { "存在泄露" } else if report.ipv6_route_risk { "公网路由未隔离核验" } else if report.ipv6_rules_verified { "规则已核验" } else { "未核验" },
        if report.timezone_aligned { "\x1b[32m已对齐\x1b[0m" } else { "\x1b[33m不一致\x1b[0m" }
    );
    println!("──────────────────────────────────────────────────");
    for f in &report.factors {
        let icon = match f.severity.as_str() {
            "good" => "✅",
            "warn" => "⚠️ ",
            _ => "🚨",
        };
        let pen = if f.penalty < 0 {
            format!(" ({})", f.penalty)
        } else {
            String::new()
        };
        println!("{} {}{}: {}", icon, f.title, pen, f.detail);
    }
    println!("━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━\n");
}

fn print_patrol_human(report: &patrol::PatrolReport) {
    println!(
        "🛡️  Claude Shield Patrol [{}] — {} (Purity: {}/100 {})",
        report.timestamp,
        if report.passed { "PASS ✅" } else { "ALERT 🚨" },
        report.purity_score,
        report.grade
    );
    for h in &report.auto_healed {
        println!("  🔧 Auto-Healed: {}", h);
    }
    for a in &report.alerts {
        println!("  ⚠️  Alert: {}", a);
    }
}

fn resolve_cli_target_bin(cfg: &ShieldConfig, real_bin: &str) -> String {
    #[cfg(windows)] if real_bin=="--discover" {return claude_shield_core::platform::windows::setup_win::original_cli(cfg).or_else(||find_real_claude_cli(&cfg.home_dir)).unwrap_or_else(||{eprintln!("找不到原始 Claude 命令");std::process::exit(127)});}
    let wrapper_self = cfg.home_dir.join(".local/bin/claude");
    let target_path = Path::new(real_bin);
    let missing_or_stale = real_bin.trim().is_empty() || !target_path.is_file();
    let points_to_self = !missing_or_stale && (is_shield_managed_wrapper(target_path)
        || (std::fs::canonicalize(target_path).ok() == std::fs::canonicalize(&wrapper_self).ok()
            && wrapper_self.exists()));
    if missing_or_stale || points_to_self {
        find_real_claude_cli(&cfg.home_dir).unwrap_or_else(|| {
            eprintln!("\x1b[1;31m[Claude Shield]\x1b[0m 未检测到有效的 Claude Code CLI，请先安装或重新部署 @anthropic-ai/claude-code。");
            std::process::exit(127);
        })
    } else {
        real_bin.to_string()
    }
}

fn exec_cli(cmd: &mut Command) -> std::io::Error {
    #[cfg(unix)]
    { std::os::unix::process::CommandExt::exec(cmd) }
    #[cfg(windows)]
    { match cmd.status() { Ok(s) => std::process::exit(s.code().unwrap_or(1)), Err(e) => e } }
}

async fn cmd_exec_guarded(cfg: &ShieldConfig, real_bin: &str, pass_args: &[String], is_claude_cli: bool) {
    let resolved_bin = if is_claude_cli { resolve_cli_target_bin(cfg, real_bin) } else { real_bin.to_string() };

    // Local metadata flags (`--version` / `--help`) never need a live exit probe; still apply hardened env.
    let is_local_meta = is_claude_cli
        && pass_args.len() == 1
        && matches!(pass_args[0].as_str(), "--version" | "-v" | "-V" | "--help" | "-h");
    #[cfg(unix)]
    let profile_id = claude_shield_core::profiles::load_profiles_strict(cfg)
        .unwrap_or_else(|e| { eprintln!("[Claude Shield] {e}"); std::process::exit(1) }).active_profile_id;
    let apply_env = |cmd: &mut Command, config: &ShieldConfig| {
        #[cfg(unix)]
        if let Err(e) = claude_shield_core::guard::apply_cli_env(cmd, config, &profile_id, is_local_meta) {
            eprintln!("[Claude Shield] {e}");
            std::process::exit(1);
        }
        #[cfg(windows)]
        claude_shield_core::guard::apply_hardened_env(cmd, config);
    };
    if is_local_meta {
        let mut cmd = Command::new(&resolved_bin);
        cmd.args(pass_args);
        apply_env(&mut cmd, cfg);
        let err = exec_cli(&mut cmd);
        eprintln!("\x1b[1;31m[Claude Shield]\x1b[0m 无法执行 {}: {}", resolved_bin, err);
        std::process::exit(127);
    }

    // 用法守则: an AI/script driving the subscription headless is refused (strict) or warned at launch.
    if is_claude_cli {
        claude_shield_core::usage_guard::enforce_at_launch(cfg, pass_args);
    }

    // Fast-path (<5ms): when the 0ms gate is live & open AND a boot-bound verified exit lease is fresh,
    // skip cold 2-client TLS probes — the gate itself cuts connections in 0ms on any drift.
    let mut effective_cfg = cfg.clone();
    let fast_lease = if cfg.gate_enabled {
        let st = query_gate_status_brief(cfg);
        if st.running && st.mode == "open" && st.upstream_port == cfg.proxy_port && st.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION")) {
            if st.gate_port > 0 { effective_cfg.gate_port = st.gate_port; }
            check_verified_exit_lease(cfg)
        } else {
            None
        }
    } else { None };

    if let Some((_loc, colo)) = fast_lease {
        eprintln!(
            "\x1b[0;32m[Claude Shield v{}]\x1b[0m ✅ IP={} ({}) | TZ={} | Proxy=127.0.0.1:{} (0ms Gate) | Lease | IPv4-Only",
            env!("CARGO_PKG_VERSION"), effective_cfg.expected_ip, colo.as_deref().unwrap_or("CF"),
            effective_cfg.target_tz, effective_cfg.client_proxy_port(),
        );
    } else {
        let (observed_at, epoch) = (claude_shield_core::exit_lease::current_unix_ms(), claude_shield_core::exit_lease::current_lease_epoch());
        let gate = evaluate_gate(cfg).await;
        if !gate.ok {
            eprintln!("\x1b[1;31m[Claude Shield 熔断拦截]\x1b[0m {}", gate.error.unwrap_or_else(|| "IP 校验失败".into()));
            std::process::exit(1);
        }
        if cfg.gate_enabled {
            match ensure_gate_open_after_verified_exit(cfg, "cli_verified") {
                Ok(st) if st.running && st.mode == "open" && st.upstream_port == cfg.proxy_port && st.core_version.as_deref() == Some(env!("CARGO_PKG_VERSION")) => {
                    if st.gate_port > 0 { effective_cfg.gate_port = st.gate_port; }
                }
                Ok(st) => {
                    eprintln!("\x1b[1;31m[Claude Shield 0ms 闸门熔断]\x1b[0m 保护闸门当前未放行（{}，上游端口 {}），已中止启动。请在 Claude Shield 中检查出口后恢复。", st.mode, st.upstream_port);
                    std::process::exit(1);
                }
                Err(err) => {
                    eprintln!("\x1b[1;31m[Claude Shield 0ms 闸门熔断]\x1b[0m {}", err);
                    std::process::exit(1);
                }
            }
        }
        claude_shield_core::exit_lease::sync_verified_exit_lease_from_gate_at(&effective_cfg, &gate, observed_at, Some(epoch));
        eprintln!(
            "\x1b[0;32m[Claude Shield v{}]\x1b[0m ✅ IP={} ({}) | TZ={} | Proxy=127.0.0.1:{}{} | Gate={}ms | IPv4-Only",
            env!("CARGO_PKG_VERSION"), gate.proxy_ip, gate.claude_colo.as_deref().unwrap_or("CF"),
            effective_cfg.target_tz, effective_cfg.client_proxy_port(),
            if effective_cfg.gate_enabled { " (0ms Gate)" } else { "" }, gate.elapsed_ms
        );
    }

    let mut cmd = Command::new(&resolved_bin);
    cmd.args(pass_args);
    apply_env(&mut cmd, &effective_cfg);

    let err = exec_cli(&mut cmd);
    eprintln!("\x1b[1;31m[Claude Shield]\x1b[0m 无法执行 {}: {}", resolved_bin, err);
    std::process::exit(127);
}

async fn cmd_launch_desktop(cfg: &ShieldConfig, json_mode: bool) {
    // Even legacy wrappers passing --force must verify the current route.
    #[cfg(unix)]
    let profile = claude_shield_core::profiles::load_profiles_strict(cfg).map(|s| s.active_profile_id);
    let gate = evaluate_gate(cfg).await;
    let outcome = if gate.ok {
        #[cfg(unix)]
        match profile {
            Ok(id) => claude_shield_core::guard::launch_desktop_for_space(cfg, Some(&gate.proxy_ip), Some(&id), || true),
            Err(message) => claude_shield_core::guard::LaunchDesktopOutcome { ok: false, already_running: false, pid: None, message },
        }
        #[cfg(windows)]
        claude_shield_core::guard::spawn_hardened_claude_desktop(cfg, Some(&gate.proxy_ip))
    } else {
        claude_shield_core::guard::LaunchDesktopOutcome {
            ok: false, already_running: false, pid: None,
            message: gate.error.unwrap_or_else(|| "出口 IP 校验未通过".into()),
        }
    };
    if json_mode {
        println!("{}", serde_json::to_string(&outcome).unwrap_or_default());
    } else if !outcome.ok {
        show_launch_alert(&outcome.message, !outcome.message.contains("未检测到 Claude 桌面版"));
    }
    if !outcome.ok { std::process::exit(1); }
}

fn show_launch_alert(message: &str, is_stop: bool) {
    #[cfg(target_os = "macos")]
    {
        let safe = escape_applescript(message);
        let icon = if is_stop { "stop" } else { "note" };
        let _ = Command::new("/usr/bin/osascript")
            .args(["-e", &format!("display dialog \"⚠️ {safe}\" buttons {{\"知道了\"}} default button 1 with icon {icon} with title \"Claude Shield\"")])
            .status();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = is_stop;
        eprintln!("[Claude Shield] {message}");
    }
}
