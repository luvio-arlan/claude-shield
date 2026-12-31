//! Optional local selection hint. Never authorizes traffic or supplies exit evidence.
use crate::{gate_policy::GateMode, proxy_gate::GateRuntime};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;
use std::{
    io::Read,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::Path,
    time::Duration,
};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

#[derive(Deserialize)]
struct Bridge {
    enabled: bool,
    port: u16,
    token: String,
}

fn settings(path: &Path) -> Option<Bridge> {
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o077 != 0
        || meta.len() > 4096
    {
        return None;
    }
    let bridge: Bridge = serde_json::from_reader(file.take(4097)).ok()?;
    (bridge.enabled && bridge.port != 0 && !bridge.token.is_empty()).then_some(bridge)
}

fn wait_for_peer(mut verified: impl FnMut() -> bool) -> Option<()> {
    for ms in [1, 2, 4, 8, 16] {
        if verified() {
            return Some(());
        }
        std::thread::sleep(Duration::from_millis(ms));
    }
    verified().then_some(())
}

// Check the connected server socket (not just a listener on a possibly reused port)
// before sending the bridge's local authorization. No redirects, proxy or network DNS.
async fn query(bridge: &Bridge, status: bool) -> Option<Value> {
    let mut stream = TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, bridge.port))
        .await
        .ok()?;
    let (port, local) = (bridge.port, stream.local_addr().ok()?.port());
    tokio::task::spawn_blocking(move || {
        use std::sync::atomic::{AtomicI32, Ordering};
        static LAST: AtomicI32 = AtomicI32::new(0);
        let trusted = |pid| {
            pid > 1
                && crate::proc_ancestry::exec_path_of(pid).as_deref()
                    == Some("/Applications/Clearpath.app/Contents/MacOS/native-isp-cockpit")
                && crate::gate_net_watch::owns_tcp_pair(pid, port, local)
        };
        if trusted(LAST.load(Ordering::Relaxed)) {
            return Some(());
        }
        let pid = crate::gate_net_watch::find_tcp_listener_process(port)?.pid as i32;
        // connect() may finish before accept() installs the server descriptor.
        // Keep the same socket and recheck both the process and exact port pair.
        wait_for_peer(|| trusted(pid))?;
        LAST.store(pid, Ordering::Relaxed);
        Some(())
    })
    .await
    .ok()??;
    let tool = if status { "get_status" } else { "list_proxies" };
    let mut msg =
        serde_json::to_vec(&serde_json::json!({"tool":tool,"args":{},"token":bridge.token}))
            .ok()?;
    msg.push(b'\n');
    stream.write_all(&msg).await.ok()?;
    let mut buf = Vec::new();
    BufReader::new(stream.take(256 * 1024))
        .read_until(b'\n', &mut buf)
        .await
        .ok()?;
    let mut response: Value = serde_json::from_slice(&buf).ok()?;
    if response["ok"] != true {
        return None;
    }
    Some(response["result"].take())
}

#[derive(PartialEq, Eq)]
struct Selection(String, String, String);

fn selection(v: &Value) -> Option<Selection> {
    if v["connected"] != true {
        return None;
    }
    let field = |key: &str| {
        v[key]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .map(String::from)
    };
    Some(Selection(
        field("primaryGroup")?,
        field("now")?,
        field("leaf")?,
    ))
}

async fn sample(path: &Path, port: u16, previous: Option<&Selection>) -> Option<Selection> {
    let file = path.to_owned();
    let bridge = tokio::task::spawn_blocking(move || settings(&file))
        .await
        .ok()??;
    if let Some(last) = previous {
        let current = selection(&query(&bridge, false).await?)?;
        if &current == last {
            return Some(current);
        }
    }
    // Confirm a changed selection belongs to the configured mixed port.
    let status = query(&bridge, true).await?;
    if status["engine"]["phase"] != "running" || status["engine"]["mixedPort"] != port {
        return None;
    }
    selection(&status["proxy"])
}

async fn selection_changed(rt: &GateRuntime, seq: u64) {
    let mode = rt.fast_control().0;
    if !(mode.is_open()
        || matches!(mode, GateMode::FrozenSleep | GateMode::TrippedDrift)
            && matches!(
                rt.current_reason().as_deref(),
                Some(
                    "exit_verifying"
                        | "ip_drift"
                        | "api_drift"
                        | "drift"
                        | "network_unverified"
                        | "api_unverified"
                        | "offline"
                        | "upstream_wave_drop"
                )
            ))
    {
        return;
    }
    // Re-cut an eligible hold too: invalidate any restore still in flight for
    // the previous selection, even if the two nodes share one interface.
    if matches!(
        rt.cut_checked(
            GateMode::FrozenSleep,
            Some("exit_verifying".into()),
            None,
            Some(seq),
            true
        )
        .await,
        Ok(true)
    ) {
        rt.supervisor_wake().notify_one();
    }
}

fn retry_delay(failures: u32) -> Duration {
    Duration::from_millis((100_u64 << failures.min(5)).min(2000))
}

pub(crate) static CONNECTING: tokio::sync::Notify = tokio::sync::Notify::const_new();

pub(crate) async fn watch(rt: Arc<GateRuntime>, home: std::path::PathBuf) {
    let path = home.join(".config/clearpath/ai_bridge.json");
    let mut stop = rt.subscribe_shutdown();
    let mut previous = None;
    let mut upstream = 0;
    let mut failures = 0_u32;
    let mut busy_until = std::time::Instant::now();
    while !*stop.borrow() {
        let seq = rt.current_mode_seq();
        let (mode, port, _) = rt.fast_control();
        if upstream != port {
            previous = None;
            failures = 0;
            upstream = port;
        }
        let mut delay = if previous.is_some() && rt.active_tunnels() > 0 {
            Duration::from_millis(100)
        } else {
            Duration::from_secs(2)
        };
        if port != 0
            && mode != GateMode::Paused
            && rt.current_reason().as_deref() != Some("system_sleep")
        {
            let current = tokio::time::timeout(
                Duration::from_millis(400),
                sample(&path, port, previous.as_ref()),
            )
            .await
            .ok()
            .flatten();
            if let Some(current) = current {
                failures = 0;
                if rt.current_mode_seq() != seq {
                    continue;
                }
                if previous.as_ref().is_some_and(|old| old != &current) {
                    selection_changed(&rt, seq).await;
                    busy_until = std::time::Instant::now() + Duration::from_secs(10);
                }
                previous = Some(current);
                delay = if rt.active_tunnels() > 0 || std::time::Instant::now() < busy_until {
                    Duration::from_millis(40)
                } else if !mode.is_open() {
                    Duration::from_millis(100)
                } else {
                    Duration::from_millis(300)
                };
            } else if previous.is_some() && rt.active_tunnels() == 0 {
                // Keep the last good selection. A failed read is never a cut.
                delay = retry_delay(failures);
                failures = failures.saturating_add(1);
            }
        }
        tokio::select! {
            _=stop.changed()=>return,
            _=CONNECTING.notified()=>busy_until=std::time::Instant::now()+Duration::from_secs(10),
            _=tokio::time::sleep(delay)=>{}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transient_read_retries_promptly_then_backs_off() {
        assert_eq!([0, 1, 2, 3, 4, 5, u32::MAX].map(|n| retry_delay(n).as_millis()),
                   [100, 200, 400, 800, 1600, 2000, 2000]);
    }

    #[test]
    fn delayed_accept_is_rechecked_and_an_unverified_peer_is_never_used() {
        let mut checks = 0;
        assert!(wait_for_peer(|| {
            checks += 1;
            checks == 3
        })
        .is_some());
        assert!(wait_for_peer(|| false).is_none());
    }

    #[test]
    fn ignore_delays_and_incomplete_samples() {
        let mut a = serde_json::json!({"connected":true,"primaryGroup":"p","now":"n","leaf":"a"});
        let old = selection(&a).unwrap();
        a["delayMs"] = 123.into();
        assert!(selection(&a) == Some(old));
        a["leaf"] = "".into();
        assert!(selection(&a).is_none());
        a["connected"] = false.into();
        assert!(selection(&a).is_none());
    }

    #[tokio::test]
    #[ignore = "manual local Clearpath integration"]
    async fn live_selection() {
        let cfg = crate::config::ShieldConfig::load();
        let path = cfg.home_dir.join(".config/clearpath/ai_bridge.json");
        assert!(settings(&path).is_some());
        let first = sample(&path, cfg.proxy_port, None)
            .await
            .expect("local status");
        for _ in 0..20 {
            assert!(sample(&path, cfg.proxy_port, Some(&first)).await.as_ref() == Some(&first));
        }
    }

    #[tokio::test]
    async fn change_interrupts_existing_connections_and_invalidates_pending_restore() {
        let rt = GateRuntime::new(17897, 7897, true);
        let mut cuts = rt.subscribe_cut();
        selection_changed(&rt, rt.current_mode_seq()).await;
        assert!(cuts.has_changed().unwrap());
        cuts.borrow_and_update();
        assert_eq!(rt.fast_control().0, GateMode::FrozenSleep);
        assert_eq!(rt.current_reason().as_deref(), Some("exit_verifying"));
        assert!(rt.current_observed_exit_ip().is_none());
        let before_return = rt.current_mode_seq();
        selection_changed(&rt, before_return).await;
        assert!(!rt
            .try_open_checked_async(Some(before_return), true, None, None)
            .await
            .unwrap());
        assert!(rt.flap_guard().auto_reopen_cooldown_remaining().is_none());
    }

    #[tokio::test]
    async fn selection_never_overrides_pause_sleep_or_newer_state() {
        let rt = GateRuntime::new(17897, 7897, true);
        for (mode, reason) in [
            (GateMode::Paused, "manual_pause"),
            (GateMode::FrozenSleep, "system_sleep"),
            (GateMode::TrippedDrift, "space_purify_done"),
        ] {
            let old = rt.current_mode_seq();
            rt.set_mode(mode, Some(reason.into()));
            let seq = rt.current_mode_seq();
            selection_changed(&rt, old).await;
            selection_changed(&rt, seq).await;
            assert_eq!(rt.current_mode_seq(), seq);
            assert_eq!(rt.current_reason().as_deref(), Some(reason));
        }
    }
}
