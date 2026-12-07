//! Aegis bundle lifecycle: locate the app, sync it from the copy embedded in
//! `Claude Shield.app/Contents/Helpers/`, track the running instance via a verified pid file,
//! and remove it completely (app + WebKit identity data) on uninstall.

use crate::aegis::plist_string_value;
use crate::config::ShieldConfig;
#[cfg(target_os = "macos")]
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const AEGIS_BUNDLE_ID: &str = "com.local.claude.shield.aegis";
pub const AEGIS_APP_DIR_NAME: &str = "Aegis.app";
const AEGIS_EXEC_REL: &str = "Contents/MacOS/Aegis";
const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

fn is_valid_bundle(path: &Path) -> bool {
    path.join(AEGIS_EXEC_REL).is_file() && path.join("Contents/Info.plist").is_file()
}

/// `/Applications` for the real user; configs rooted anywhere else (tests, previews) are
/// hermetic and never touch system locations or real defaults.
pub(crate) fn is_real_home(cfg: &ShieldConfig) -> bool {
    crate::platform::is_real_home_path(&cfg.home_dir)
}

fn system_apps_dir(cfg: &ShieldConfig) -> PathBuf {
    if is_real_home(cfg) {
        PathBuf::from("/Applications")
    } else {
        cfg.home_dir.join(".system-Applications")
    }
}

/// User-visible install locations (Launchpad / Spotlight / Dock), in priority order.
pub fn installed_app_candidates(cfg: &ShieldConfig) -> [PathBuf; 2] {
    [
        system_apps_dir(cfg).join(AEGIS_APP_DIR_NAME),
        cfg.home_dir.join("Applications").join(AEGIS_APP_DIR_NAME),
    ]
}

/// The pristine copy shipped inside Claude Shield.app (`Contents/Helpers/Aegis.app`).
pub fn find_embedded_aegis(app_bundle: Option<&Path>) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(bundle) = app_bundle {
        candidates.push(bundle.join("Contents/Helpers").join(AEGIS_APP_DIR_NAME));
    }
    if let Ok(exe) = std::env::current_exe() {
        // .../Claude Shield.app/Contents/MacOS/<exe> -> .../Contents/Helpers/Aegis.app
        if let Some(contents) = exe.parent().and_then(Path::parent) {
            candidates.push(contents.join("Helpers").join(AEGIS_APP_DIR_NAME));
        }
    }
    candidates.push(PathBuf::from("/Applications/Claude Shield.app/Contents/Helpers").join(AEGIS_APP_DIR_NAME));
    candidates.into_iter().find(|p| is_valid_bundle(p))
}

pub fn find_aegis_app(cfg: &ShieldConfig) -> Option<PathBuf> {
    installed_app_candidates(cfg)
        .into_iter()
        .find(|p| is_valid_bundle(p))
        .or_else(|| find_embedded_aegis(None))
}

fn pid_file(cfg: &ShieldConfig) -> PathBuf {
    cfg.config_dir.join("aegis").join("aegis.pid")
}

#[cfg(target_os = "macos")]
fn pid_executable_path(pid: i32) -> Option<String> {
    extern "C" {
        // Same signature as `proc_audit` (avoids clashing extern declarations).
        fn proc_pidpath(pid: i32, buffer: *mut c_void, buffersize: u32) -> i32;
    }
    if pid <= 1 {
        return None;
    }
    let mut buf = vec![0u8; 4096];
    let n = unsafe { proc_pidpath(pid, buf.as_mut_ptr().cast::<c_void>(), buf.len() as u32) };
    if n <= 0 {
        return None;
    }
    buf.truncate(n as usize);
    String::from_utf8(buf).ok()
}

#[cfg(not(target_os = "macos"))]
fn pid_executable_path(_pid: i32) -> Option<String> {
    None
}

/// Running = pid file names a live process whose executable really is an Aegis bundle
/// (a stale pid recycled by another process never counts).
pub fn is_aegis_running(cfg: &ShieldConfig) -> bool {
    running_aegis_pid(cfg).is_some()
}

pub fn running_aegis_pid(cfg: &ShieldConfig) -> Option<i32> {
    let pid = fs::read_to_string(pid_file(cfg)).ok()?.trim().parse::<i32>().ok()?;
    let exe = pid_executable_path(pid)?;
    exe.ends_with(&format!("{}/{}", AEGIS_APP_DIR_NAME, AEGIS_EXEC_REL)).then_some(pid)
}

pub fn mark_aegis_running(cfg: &ShieldConfig, running: bool) -> bool {
    let path = pid_file(cfg);
    if running {
        let content = format!("{}\n", std::process::id());
        crate::fs_atomic::write_atomic(&path, content.as_bytes(), 0o600).is_ok()
    } else {
        let mine = fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.trim().parse::<u32>().ok())
            .map(|pid| pid == std::process::id())
            .unwrap_or(false);
        mine && fs::remove_file(&path).is_ok()
    }
}

fn file_fnv1a_streaming(path: &Path) -> Option<u64> {
    use std::io::Read;
    let mut f = fs::File::open(path).ok()?;
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        for &b in &buf[..n] {
            hash ^= b as u64;
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }
    Some(hash)
}

fn cached_exe_hash(exe_path: &Path, len: u64, mtime_nanos: u128) -> Option<u64> {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    type ExeHashMap = HashMap<PathBuf, (u64, u128, u64)>;
    static CACHE: OnceLock<Mutex<ExeHashMap>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(g) = cache.lock() {
        if let Some(&(clen, cmtime, chash)) = g.get(exe_path) {
            if clen == len && cmtime == mtime_nanos {
                return Some(chash);
            }
        }
    }
    let hash = file_fnv1a_streaming(exe_path)?;
    if let Ok(mut g) = cache.lock() {
        if g.len() > 16 {
            g.clear();
        }
        g.insert(exe_path.to_path_buf(), (len, mtime_nanos, hash));
    }
    Some(hash)
}

fn bundle_fingerprint(bundle: &Path) -> Option<(String, u64, u64)> {
    let plist = fs::read_to_string(bundle.join("Contents/Info.plist")).ok()?;
    let version = plist_string_value(&plist, "CFBundleVersion").unwrap_or_default();
    let exe_path = bundle.join(AEGIS_EXEC_REL);
    let meta = fs::metadata(&exe_path).ok()?;
    let mtime_nanos = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let hash = cached_exe_hash(&exe_path, meta.len(), mtime_nanos)?;
    Some((version, meta.len(), hash))
}

fn bundles_identical(a: &Path, b: &Path) -> bool {
    match (bundle_fingerprint(a), bundle_fingerprint(b)) {
        (Some(x), Some(y)) => x == y,
        _ => false,
    }
}

pub(crate) fn files_identical(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (fs::metadata(a), fs::metadata(b)) else { return false };
    if !ma.is_file() || !mb.is_file() || ma.len() != mb.len() {
        return false;
    }
    let mtime = |m: &fs::Metadata| {
        m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0)
    };
    match (cached_exe_hash(a, ma.len(), mtime(&ma)), cached_exe_hash(b, mb.len(), mtime(&mb))) {
        (Some(ha), Some(hb)) => ha == hb,
        _ => false,
    }
}

/// Gracefully terminate running Aegis (waiting up to 1.5s, falling back to SIGKILL) so
/// WebKit XPC helpers flush and exit before uninstall or profile switch.
pub fn stop_running_aegis(cfg: &ShieldConfig) {
    if let Some(pid) = running_aegis_pid(cfg) {
        extern "C" {
            fn kill(pid: i32, sig: i32) -> i32;
        }
        const SIGTERM: i32 = 15;
        const SIGKILL: i32 = 9;
        let _ = unsafe { kill(pid, SIGTERM) };
        for _ in 0..30 {
            if unsafe { kill(pid, 0) } != 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        // Re-verify executable identity before SIGKILL so a recycled PID is never killed.
        let expected_suffix = format!("{}/{}", AEGIS_APP_DIR_NAME, AEGIS_EXEC_REL);
        if pid_executable_path(pid).is_some_and(|e| e.ends_with(&expected_suffix)) {
            let _ = unsafe { kill(pid, SIGKILL) };
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
}

fn ditto(src: &Path, dst: &Path) -> bool {
    Command::new("/usr/bin/ditto")
        .arg(src)
        .arg(dst)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

fn lsregister(args: &[&str], path: &Path) {
    if Path::new(LSREGISTER).exists() {
        let _ = Command::new(LSREGISTER)
            .args(args)
            .arg(path)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn install_into(src: &Path, dst: &Path) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = dst.parent().ok_or_else(|| "无效的 Aegis 安装路径".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("无法创建 {}: {}", parent.display(), e))?;
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let tmp = parent.join(format!(".Aegis.app.{}.{}.tmp", std::process::id(), seq));
    let old = parent.join(format!(".Aegis.app.{}.{}.old", std::process::id(), seq));
    let _ = fs::remove_dir_all(&tmp);
    if !ditto(src, &tmp) {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("复制 Aegis 至 {} 失败", parent.display()));
    }
    if dst.exists() && fs::rename(dst, &old).is_err() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("无法替换旧版 {}", dst.display()));
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        if old.exists() {
            let _ = fs::rename(&old, dst);
        }
        let _ = fs::remove_dir_all(&tmp);
        return Err(format!("安装 Aegis 失败: {}", e));
    }
    let _ = fs::remove_dir_all(&old);
    lsregister(&["-f"], dst);
    Ok(())
}

/// Install or refresh `/Applications/Aegis.app` (falls back to `~/Applications`) from the
/// embedded copy. Byte-identical bundles are a no-op; a running Aegis is never replaced
/// underneath the user (the sync simply happens on the next launch).
pub fn sync_aegis_bundle(cfg: &ShieldConfig, src: &Path) -> Result<Option<PathBuf>, String> {
    if !is_valid_bundle(src) {
        return Err(format!("Aegis 安装包不完整: {}", src.display()));
    }
    let [system_dst, user_dst] = installed_app_candidates(cfg);
    for dst in [&system_dst, &user_dst] {
        if is_valid_bundle(dst) && bundles_identical(src, dst) {
            return Ok(None);
        }
    }
    if is_aegis_running(cfg) {
        return Ok(None);
    }
    // Keep the user's chosen location when Aegis already lives in ~/Applications.
    let targets: Vec<&PathBuf> = if user_dst.exists() && !system_dst.exists() {
        vec![&user_dst]
    } else {
        vec![&system_dst, &user_dst]
    };
    let mut last_err = String::new();
    for dst in targets {
        match install_into(src, dst) {
            Ok(()) => return Ok(Some(dst.clone())),
            Err(e) => last_err = e,
        }
    }
    Err(last_err)
}

/// Every on-disk trace of the Aegis identity (WebKit stores are keyed by bundle id).
pub fn aegis_data_paths(cfg: &ShieldConfig) -> Vec<PathBuf> {
    let lib = cfg.home_dir.join("Library");
    vec![
        lib.join("WebKit").join(AEGIS_BUNDLE_ID),
        lib.join("HTTPStorages").join(AEGIS_BUNDLE_ID),
        lib.join("HTTPStorages").join(format!("{}.binarycookies", AEGIS_BUNDLE_ID)),
        lib.join("Caches").join(AEGIS_BUNDLE_ID),
        lib.join("Saved Application State").join(format!("{}.savedState", AEGIS_BUNDLE_ID)),
        lib.join("Application Support").join("Aegis"),
        lib.join("Preferences").join(format!("{}.plist", AEGIS_BUNDLE_ID)),
        // Legacy v3.8 Chrome capsule profiles (superseded by Aegis).
        cfg.home_dir.join(".local/share/claude-shield"),
    ]
}

fn remove_path(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if meta.file_type().is_dir() {
        fs::remove_dir_all(path).is_ok()
    } else {
        fs::remove_file(path).is_ok()
    }
}

/// Uninstall: quit Aegis, remove the app bundles and wipe the isolated identity data.
pub fn remove_aegis(cfg: &ShieldConfig) -> (Vec<String>, Vec<String>) {
    let mut restored = Vec::new();
    let mut warnings = Vec::new();
    stop_running_aegis(cfg);
    let mut removed_app = false;
    for app in installed_app_candidates(cfg) {
        if app.exists() {
            lsregister(&["-u"], &app);
            if fs::remove_dir_all(&app).is_ok() {
                removed_app = true;
            } else {
                warnings.push(format!("未能移除 {}（请检查权限）", app.display()));
            }
        }
    }
    if removed_app {
        restored.push("已移除 Aegis 纯净浏览器".to_string());
    }
    if is_real_home(cfg) {
        let _ = Command::new("/usr/bin/defaults")
            .args(["delete", AEGIS_BUNDLE_ID])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    // Every path must be visited (no short-circuit): wipe all identity traces.
    let mut wiped = 0usize;
    for path in aegis_data_paths(cfg) {
        if remove_path(&path) {
            wiped += 1;
        }
    }
    if wiped > 0 {
        restored.push("已清除 Aegis 独立身份数据（Cookie、缓存、登录状态）".to_string());
    }
    (restored, warnings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("cs-aegis-inst-{}-{}-{}", tag, std::process::id(), nanos))
    }

    fn fake_bundle(root: &Path, version: &str, exe: &[u8]) -> PathBuf {
        let app = root.join(AEGIS_APP_DIR_NAME);
        fs::create_dir_all(app.join("Contents/MacOS")).expect("mkdir bundle");
        fs::write(
            app.join("Contents/Info.plist"),
            format!("<plist><dict><key>CFBundleVersion</key><string>{}</string></dict></plist>", version),
        )
        .expect("plist");
        fs::write(app.join(AEGIS_EXEC_REL), exe).expect("exe");
        app
    }

    #[test]
    fn embedded_bundle_is_found_and_identity_compare_is_byte_exact() {
        let root = temp_root("embed");
        let shield = root.join("Claude Shield.app");
        let helpers = shield.join("Contents/Helpers");
        let embedded = fake_bundle(&helpers, "4.0.0", b"aegis-v1");
        assert_eq!(find_embedded_aegis(Some(&shield)).as_deref(), Some(embedded.as_path()));

        let other_root = root.join("other");
        let same = fake_bundle(&other_root, "4.0.0", b"aegis-v1");
        assert!(bundles_identical(&embedded, &same));
        fs::write(same.join(AEGIS_EXEC_REL), b"aegis-v2").expect("rewrite");
        assert!(!bundles_identical(&embedded, &same));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn pid_file_never_trusts_foreign_or_stale_processes() {
        let root = temp_root("pid");
        let cfg = ShieldConfig::from_home(root.clone());
        assert!(!is_aegis_running(&cfg));
        // The test runner itself is alive but is not an Aegis bundle executable.
        assert!(mark_aegis_running(&cfg, true));
        assert!(!is_aegis_running(&cfg));
        assert!(mark_aegis_running(&cfg, false));
        assert!(!pid_file(&cfg).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn foreign_home_configs_are_hermetic_and_never_target_system_applications() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-aegis-hermetic"));
        for p in installed_app_candidates(&cfg) {
            assert!(p.starts_with("/tmp/nonexistent-aegis-hermetic"), "{}", p.display());
        }
    }

    #[test]
    fn data_paths_cover_webkit_stores_and_legacy_profiles() {
        let cfg = ShieldConfig::from_home(PathBuf::from("/tmp/nonexistent-aegis-home"));
        let paths: Vec<String> = aegis_data_paths(&cfg).iter().map(|p| p.display().to_string()).collect();
        assert!(paths.iter().any(|p| p.ends_with("Library/WebKit/com.local.claude.shield.aegis")));
        assert!(paths.iter().any(|p| p.ends_with("com.local.claude.shield.aegis.binarycookies")));
        assert!(paths.iter().any(|p| p.ends_with(".local/share/claude-shield")));
    }
}
