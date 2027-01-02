//! Optional local selection hint. Never authorizes traffic or supplies exit evidence.
use crate::{gate_policy::GateMode, json_object::JsonObject, proxy_gate::GateRuntime};
use std::sync::Arc;

use serde::Deserialize;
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

const MAX_SETTINGS_BYTES: u64 = 4096;
const MAX_REPLY_BYTES: u64 = 256 * 1024;
const SAMPLE_TIMEOUT: Duration = Duration::from_millis(400);
const ACTIVE_INTERVAL: Duration = Duration::from_millis(40);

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
        || meta.len() > MAX_SETTINGS_BYTES
    {
        return None;
    }
    // Keep each sample fresh without a read syscall per JSON byte. The extra
    // byte detects growth between the metadata check and the read.
    let mut bytes = Vec::with_capacity(meta.len() as usize + 1);
    file.take(MAX_SETTINGS_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_SETTINGS_BYTES {
        return None;
    }
    let JsonObject(bridge): JsonObject<Bridge> = serde_json::from_slice(&bytes).ok()?;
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

fn verified_peer(
    cached: i32,
    mut trusted: impl FnMut(i32) -> bool,
    discover: impl FnOnce() -> Option<i32>,
) -> Option<i32> {
    if cached > 1 {
        // connect() can win the race with accept(). Give the server one
        // scheduling turn before inspecting the system-wide listener table.
        // Both attempts verify the executable and this exact socket pair.
        if trusted(cached) {
            return Some(cached);
        }
        std::thread::yield_now();
        if trusted(cached) {
            return Some(cached);
        }
    }
    let pid = discover()?;
    wait_for_peer(|| trusted(pid))?;
    Some(pid)
}

// Project just the selection on the gate reactor. Active polling can run every
// 40 ms and a list_proxies reply may contain thousands of unrelated entries.
#[derive(Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Selection {
    connected: bool,
    primary_group: String,
    now: String,
    leaf: String,
}

#[derive(Deserialize)]
struct Status {
    engine: JsonObject<Engine>,
    proxy: JsonObject<Selection>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Engine {
    phase: String,
    mixed_port: u16,
}

fn decode_reply<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Option<T> {
    #[derive(Deserialize)]
    struct Reply<T> {
        ok: bool,
        result: JsonObject<T>,
    }
    if bytes.len() as u64 > MAX_REPLY_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let JsonObject(reply): JsonObject<Reply<T>> = serde_json::from_str(text).ok()?;
    reply.ok.then_some(reply.result.0)
}

enum Query {
    ListProxies,
    Status(u16),
}

impl Query {
    fn selection(self, bytes: &[u8]) -> Option<Selection> {
        let current: Selection = match self {
            Self::ListProxies => decode_reply(bytes)?,
            Self::Status(port) => {
                let Status {
                    engine: JsonObject(engine),
                    proxy: JsonObject(proxy),
                } = decode_reply(bytes)?;
                if engine.phase != "running" || engine.mixed_port != port {
                    return None;
                }
                proxy
            }
        };
        (current.connected
            && !current.primary_group.trim().is_empty()
            && !current.now.trim().is_empty()
            && !current.leaf.trim().is_empty())
        .then_some(current)
    }
}

// Check the connected server socket (not just a listener on a possibly reused port)
// before sending the bridge's local authorization. No redirects, proxy or network DNS.
async fn query(bridge: &Bridge, request: Query) -> Option<Selection> {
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
        let pid = verified_peer(LAST.load(Ordering::Relaxed), trusted, || {
            Some(crate::gate_net_watch::find_tcp_listener_process(port)?.pid as i32)
        })?;
        LAST.store(pid, Ordering::Relaxed);
        Some(())
    })
    .await
    .ok()??;
    let tool = match request {
        Query::ListProxies => "list_proxies",
        Query::Status(_) => "get_status",
    };
    let mut msg =
        serde_json::to_vec(&serde_json::json!({"tool":tool,"args":{},"token":bridge.token}))
            .ok()?;
    msg.push(b'\n');
    stream.write_all(&msg).await.ok()?;
    let mut buf = Vec::new();
    BufReader::new(stream.take(MAX_REPLY_BYTES + 1))
        .read_until(b'\n', &mut buf)
        .await
        .ok()?;
    request.selection(&buf)
}

async fn sample(path: &Path, port: u16, previous: Option<&Selection>) -> Option<Selection> {
    let file = path.to_owned();
    let bridge = tokio::task::spawn_blocking(move || settings(&file))
        .await
        .ok()??;
    if let Some(last) = previous {
        let current = query(&bridge, Query::ListProxies).await?;
        if &current == last {
            return Some(current);
        }
    }
    // Confirm a changed selection belongs to the configured mixed port.
    query(&bridge, Query::Status(port)).await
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
            let current =
                tokio::time::timeout(SAMPLE_TIMEOUT, sample(&path, port, previous.as_ref()))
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
                    ACTIVE_INTERVAL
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
        assert_eq!(
            [0, 1, 2, 3, 4, 5, u32::MAX].map(|n| retry_delay(n).as_millis()),
            [100, 200, 400, 800, 1600, 2000, 2000]
        );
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
    fn late_accept_rechecks_the_cached_process_before_rediscovery() {
        let mut checks = 0;
        let accepted = verified_peer(
            42,
            |pid| {
                checks += 1;
                pid == 42 && checks == 2
            },
            || panic!("listener lookup on a late accept"),
        );
        assert_eq!(accepted, Some(42));
        assert_eq!(verified_peer(42, |pid| pid == 43, || Some(43)), Some(43));
        assert_eq!(verified_peer(42, |_| false, || None), None);
    }

    #[test]
    fn ignore_delays_and_incomplete_samples() {
        let decode =
            |v: &serde_json::Value| Query::ListProxies.selection(&serde_json::to_vec(v).unwrap());
        let mut a = serde_json::json!({"ok":true,"result":{"connected":true,"primaryGroup":"p","now":"n","leaf":"a"}});
        let old = decode(&a).unwrap();
        a["result"]["delayMs"] = 123.into();
        a["result"]["nodes"] = serde_json::json!([{"name":"other","leaf":"b"}]);
        assert!(decode(&a) == Some(old));
        for key in ["primaryGroup", "now", "leaf"] {
            let mut incomplete = a.clone();
            incomplete["result"][key] = " ".into();
            assert!(decode(&incomplete).is_none());
        }
        a["result"]["connected"] = false.into();
        assert!(decode(&a).is_none());
    }

    #[test]
    fn selection_requires_complete_named_response_and_matching_engine() {
        let list =
            br#"{"ok":true,"result":{"connected":true,"primaryGroup":"p","now":"n","leaf":"a"}}"#;
        let status = br#"{"ok":true,"result":{"engine":{"phase":"running","mixedPort":7897},"proxy":{"connected":true,"primaryGroup":"p","now":"n","leaf":"a"}}}"#;
        let expected = Query::ListProxies.selection(list).unwrap();
        assert!(Query::Status(7897).selection(status) == Some(expected));
        assert!(Query::Status(7898).selection(status).is_none());
        let stopped = std::str::from_utf8(status)
            .unwrap()
            .replace("running", "stopped");
        assert!(Query::Status(7897).selection(stopped.as_bytes()).is_none());
        for bad in [
            &list[..list.len() - 1],
            br#"{"ok":false,"result":{"connected":true,"primaryGroup":"p","now":"n","leaf":"a"}}"#,
            br#"{"ok":true,"result":{"connected":true,"primaryGroup":"p","now":"n"}}"#,
            br#"{"ok":true,"result":[true,"p","n","a"]}"#,
            br#"[true,{"connected":true,"primaryGroup":"p","now":"n","leaf":"a"}]"#,
        ] {
            assert!(Query::ListProxies.selection(bad).is_none());
        }
        let mut padded = list.to_vec();
        padded.resize(MAX_REPLY_BYTES as usize, b' ');
        assert!(Query::ListProxies.selection(&padded).is_some());
        padded.push(b' ');
        assert!(Query::ListProxies.selection(&padded).is_none());
    }

    #[test]
    fn settings_require_private_bounded_regular_file_and_are_read_fresh() {
        use std::{
            fs,
            os::unix::fs::{symlink, PermissionsExt},
        };
        let dir = std::env::temp_dir().join(format!("shield-bridge-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let dir = crate::TestTempPath(dir);
        let path = dir.join("bridge.json");
        let link = dir.join("link");
        let mut data = br#"{"enabled":true,"port":1234,"token":"test"}"#.to_vec();
        data.resize(MAX_SETTINGS_BYTES as usize, b' ');
        fs::write(&path, &data).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(settings(&path).unwrap().port, 1234);
        symlink(&path, &link).unwrap();
        assert!(settings(&link).is_none());
        data.push(b' ');
        fs::write(&path, data).unwrap();
        assert!(settings(&path).is_none());
        fs::write(&path, br#"[true,1234,"test"]"#).unwrap();
        assert!(settings(&path).is_none());
        fs::write(&path, br#"{"enabled":false,"port":1234,"token":"test"}"#).unwrap();
        assert!(settings(&path).is_none());
        fs::write(&path, br#"{"enabled":true,"port":1235,"token":"test"}"#).unwrap();
        assert_eq!(settings(&path).unwrap().port, 1235);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert!(settings(&path).is_none());
    }

    #[tokio::test]
    #[ignore = "manual local Clearpath integration"]
    async fn live_selection() {
        use std::time::Instant;
        use tokio::time::{sleep, timeout};

        let cfg = crate::config::ShieldConfig::load();
        let path = cfg.home_dir.join(".config/clearpath/ai_bridge.json");
        assert!(settings(&path).is_some());
        let start = Instant::now();
        let first = timeout(SAMPLE_TIMEOUT, sample(&path, cfg.proxy_port, None))
            .await
            .expect("status timeout")
            .expect("local status");
        eprintln!("initial status: {:?}", start.elapsed());
        // Only alter our local comparison value. Never change the live route
        // or print the bridge credentials, group, or node names.
        let stale = Selection {
            connected: true,
            primary_group: String::new(),
            now: String::new(),
            leaf: String::new(),
        };
        for (label, previous, count) in [("stable", &first, 80), ("reconfirm", &stale, 20)] {
            let mut times = Vec::with_capacity(count);
            for _ in 0..count {
                sleep(ACTIVE_INTERVAL).await;
                let start = Instant::now();
                let current = timeout(
                    SAMPLE_TIMEOUT,
                    sample(&path, cfg.proxy_port, Some(previous)),
                )
                .await
                .expect("selection timeout");
                times.push(start.elapsed());
                assert!(
                    current.as_ref() == Some(&first),
                    "selection changed or unavailable"
                );
            }
            times.sort_unstable();
            eprintln!(
                "{label} n={count} p50={:?} p95={:?} max={:?}",
                times[count / 2 - 1],
                times[count * 95 / 100 - 1],
                times[count - 1],
            );
        }
        assert!(timeout(SAMPLE_TIMEOUT, sample(&path, 0, Some(&stale)))
            .await
            .expect("port validation timeout")
            .is_none());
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
