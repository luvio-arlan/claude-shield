//! Aegis bundle lifecycle: locate the app, sync it from the copy embedded in
//! `Claude Shield.app/Contents/Helpers/`, track the running instance via a verified pid file,
//! and remove it completely (app + WebKit identity data) on uninstall.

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

#[cfg(target_os = "macos")]
fn find_live_aegis_process_fallback() -> Option<(i32, String)> {
    extern "C" {
        fn proc_listallpids(buffer: *mut std::ffi::c_void, buffersize: i32) -> i32;
    }
    let count = unsafe { proc_listallpids(std::ptr::null_mut(), 0) };
    if count <= 0 { return None; }
    let mut pids = vec![0i32; (count as usize).saturating_add(64)];
    let bytes = unsafe { proc_listallpids(pids.as_mut_ptr().cast(), (pids.len() * std::mem::size_of::<i32>()) as i32) };
    if bytes <= 0 { return None; }
    let n = (bytes as usize) / std::mem::size_of::<i32>();
    let suffix = format!("/{}/{}", AEGIS_APP_DIR_NAME, AEGIS_EXEC_REL).to_ascii_lowercase();
    for &pid in &pids[..n.min(pids.len())] {
        if pid <= 0 { continue; }
        if let Some(exe) = pid_executable_path(pid) {
            if exe.to_ascii_lowercase().ends_with(&suffix) {
                return Some((pid, exe));
            }
        }
    }
    None
}

fn running_aegis_process(cfg: &ShieldConfig) -> Option<(i32, String)> {
    let suffix = format!("/{}/{}", AEGIS_APP_DIR_NAME, AEGIS_EXEC_REL).to_ascii_lowercase();
    if let Some(pid) = fs::read_to_string(pid_file(cfg)).ok().and_then(|s| s.trim().parse::<i32>().ok()) {
        if let Some(exe) = pid_executable_path(pid) {
            if exe.to_ascii_lowercase().ends_with(&suffix) {
                return Some((pid, exe));
            }
        }
    }
    #[cfg(target_os = "macos")]
    if is_real_home(cfg) {
        return find_live_aegis_process_fallback();
    }
    None
}

/// Running = pid file names a live process whose executable really is an Aegis bundle
/// (a stale pid recycled by another process never counts).
pub fn is_aegis_running(cfg: &ShieldConfig) -> bool {
    running_aegis_pid(cfg).is_some()
}

pub fn running_aegis_pid(cfg: &ShieldConfig) -> Option<i32> {
    running_aegis_process(cfg).map(|(pid, _)| pid)
}

fn path_present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_bundle_running(cfg: &ShieldConfig, bundle: &Path) -> bool {
    let Some((_, exe)) = running_aegis_process(cfg) else {
        return false;
    };
    let exe_path = Path::new(&exe);
    let expected = bundle.join(AEGIS_EXEC_REL);
    exe_path == expected
        || match (fs::canonicalize(exe_path), fs::canonicalize(&expected)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        }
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
            .is_some_and(|pid| pid == std::process::id());
        mine && fs::remove_file(&path).is_ok()
    }
}

fn bundles_identical(a: &Path, b: &Path) -> bool {
    let plist_ok = crate::fs_atomic::files_identical_streaming(
        &a.join("Contents/Info.plist"),
        &b.join("Contents/Info.plist"),
    );
    let exe_ok = crate::fs_atomic::files_identical_streaming(
        &a.join(AEGIS_EXEC_REL),
        &b.join(AEGIS_EXEC_REL),
    );
    if !plist_ok || !exe_ok {
        return false;
    }
    let sig_a = a.join("Contents/_CodeSignature/CodeResources");
    let sig_b = b.join("Contents/_CodeSignature/CodeResources");
    match (sig_a.is_file(), sig_b.is_file()) {
        (true, true) => crate::fs_atomic::files_identical_streaming(&sig_a, &sig_b),
        (false, false) => true,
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
        let expected_suffix = format!("/{}/{}", AEGIS_APP_DIR_NAME, AEGIS_EXEC_REL).to_ascii_lowercase();
        if pid_executable_path(pid).is_some_and(|e| e.to_ascii_lowercase().ends_with(&expected_suffix)) {
            let _ = unsafe { kill(pid, SIGKILL) };
            std::thread::sleep(std::time::Duration::from_millis(100));
            let _ = fs::remove_file(pid_file(cfg));
        }
    }
}

fn ditto(src: &Path, dst: &Path) -> bool {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("/usr/bin/ditto");
        c.arg(src).arg(dst);
        c
    };
    #[cfg(not(target_os = "macos"))]
    let mut cmd = {
        let mut c = Command::new("cp");
        c.arg("-a").arg(src).arg(dst);
        c
    };
    cmd.stdout(Stdio::null())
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

fn install_into(src: &Path, dst: &Path, register: bool) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let parent = dst.parent().ok_or_else(|| "无效的 Aegis 安装路径".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("无法创建 {}: {}", parent.display(), e))?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let nonce = format!("{}.{}.{}", std::process::id(), seq, nanos);
    let stage = parent.join(format!(".Aegis.stage.{nonce}"));
    fs::create_dir(&stage).map_err(|e| format!("创建安全暂存目录失败: {}", e))?;
    let tmp = stage.join(AEGIS_APP_DIR_NAME);
    let old = parent.join(format!(".Aegis.old.{nonce}"));
    if !ditto(src, &tmp) {
        let _ = fs::remove_dir_all(&stage);
        return Err(format!("复制 Aegis 至 {} 失败", parent.display()));
    }
    if path_present(dst) && fs::rename(dst, &old).is_err() {
        let _ = fs::remove_dir_all(&stage);
        return Err(format!("无法替换旧版 {}", dst.display()));
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        if path_present(&old) {
            let _ = fs::rename(&old, dst);
        }
        let _ = fs::remove_dir_all(&stage);
        return Err(format!("安装 Aegis 失败: {}", e));
    }
    let _ = fs::remove_dir_all(&stage);
    let _ = fs::remove_dir_all(&old);
    if register {
        lsregister(&["-f"], dst);
    }
    Ok(())
}

// A concurrently spawned child may retain a duplicate until exec. Release
// ownership at the end of the operation even when that duplicate is still open.
fn acquire_sync_lock(file: fs::File) -> Result<crate::platform::OperationLock, fs::TryLockError> {
    crate::platform::OperationLock::try_acquire(file)
}

fn prune_duplicate_bundle(cfg: &ShieldConfig, dup: &Path, keep: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(dup) else {
        return false;
    };
    if !meta.file_type().is_symlink()
        && matches!((fs::canonicalize(dup), fs::canonicalize(keep)), (Ok(a), Ok(b)) if a == b)
    {
        return false;
    }
    if is_bundle_running(cfg, dup) {
        return false;
    }
    if is_real_home(cfg) {
        lsregister(&["-u"], dup);
    }
    remove_path(dup)
}

/// Install or refresh `/Applications/Aegis.app` (falling back to `~/Applications` only when
/// `/Applications/Aegis.app` is absent) from the embedded copy, and deduplicate if copies exist
/// in both locations so Launchpad / Spotlight never show two Aegis icons.
pub fn sync_aegis_bundle(cfg: &ShieldConfig, src: &Path) -> Result<Option<PathBuf>, String> {
    if !is_valid_bundle(src) {
        return Err(format!("Aegis 安装包不完整: {}", src.display()));
    }
    let [system_dst, user_dst] = installed_app_candidates(cfg);
    let sys_present = path_present(&system_dst);
    let usr_present = path_present(&user_dst);
    let sys_fresh = is_valid_bundle(&system_dst) && bundles_identical(src, &system_dst);
    let usr_fresh = is_valid_bundle(&user_dst) && bundles_identical(src, &user_dst);

    if (sys_fresh && !usr_present) || (usr_fresh && !sys_present) {
        return Ok(None);
    }

    let lock_file = crate::platform::open_private_lock(&cfg.config_dir.join("aegis/sync.lock"))
        .map_err(|e| format!("无法获取 Aegis 同步锁: {}", e))?;
    let _sync_lock = match acquire_sync_lock(lock_file) {
        Ok(guard) => guard,
        Err(fs::TryLockError::WouldBlock) => return Ok(None),
        Err(e) => return Err(format!("无法锁定 Aegis 同步状态: {}", e)),
    };

    let sys_present = path_present(&system_dst);
    let usr_present = path_present(&user_dst);
    let sys_fresh = is_valid_bundle(&system_dst) && bundles_identical(src, &system_dst);
    let usr_fresh = is_valid_bundle(&user_dst) && bundles_identical(src, &user_dst);

    if sys_fresh {
        if usr_present {
            prune_duplicate_bundle(cfg, &user_dst, &system_dst);
        }
        return Ok(None);
    }
    if usr_fresh && !sys_present {
        return Ok(None);
    }
    if is_aegis_running(cfg) {
        return Ok(None);
    }

    let register = is_real_home(cfg);

    if usr_present && !sys_present {
        install_into(src, &user_dst, register)?;
        return Ok(Some(user_dst));
    }

    if sys_present {
        match install_into(src, &system_dst, register) {
            Ok(()) => {
                if usr_present {
                    prune_duplicate_bundle(cfg, &user_dst, &system_dst);
                }
                return Ok(Some(system_dst));
            }
            Err(e) => {
                // Never fall back to creating a second copy in ~/Applications while
                // /Applications/Aegis.app still exists.
                if usr_present && prune_duplicate_bundle(cfg, &system_dst, &user_dst) {
                    if usr_fresh {
                        return Ok(None);
                    }
                    install_into(src, &user_dst, register)?;
                    return Ok(Some(user_dst));
                }
                return Err(e);
            }
        }
    }

    match install_into(src, &system_dst, register) {
        Ok(()) => Ok(Some(system_dst)),
        Err(sys_err) => {
            if path_present(&system_dst) {
                return Err(sys_err);
            }
            install_into(src, &user_dst, register).map(|()| Some(user_dst))
        }
    }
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
        if path_present(&app) {
            if is_real_home(cfg) {
                lsregister(&["-u"], &app);
            }
            if remove_path(&app) {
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

    #[test]
    fn sync_prunes_stale_user_duplicate_when_system_bundle_is_fresh() {
        let root = crate::TestTempPath(temp_root("dedup-fresh"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src = fake_bundle(&root.join("embedded"), "7.2.1", b"aegis-v721");
        let [sys_dst, usr_dst] = installed_app_candidates(&cfg);
        fake_bundle(sys_dst.parent().unwrap(), "7.2.1", b"aegis-v721");
        fake_bundle(usr_dst.parent().unwrap(), "5.2.1", b"aegis-v521");

        assert_eq!(sync_aegis_bundle(&cfg, &src).unwrap(), None);
        assert!(sys_dst.exists());
        assert!(!usr_dst.exists(), "stale ~/Applications/Aegis.app duplicate must be pruned");
    }

    #[test]
    fn sync_updates_system_and_prunes_user_duplicate_when_both_exist() {
        let root = crate::TestTempPath(temp_root("dedup-update"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src = fake_bundle(&root.join("embedded"), "7.2.1", b"aegis-v721");
        let [sys_dst, usr_dst] = installed_app_candidates(&cfg);
        fake_bundle(sys_dst.parent().unwrap(), "5.2.0", b"aegis-v520");
        fake_bundle(usr_dst.parent().unwrap(), "7.2.1", b"aegis-v721");

        assert_eq!(sync_aegis_bundle(&cfg, &src).unwrap().as_deref(), Some(sys_dst.as_path()));
        assert!(bundles_identical(&src, &sys_dst));
        assert!(!usr_dst.exists(), "user duplicate must be removed once /Applications is updated");
    }

    #[test]
    fn sync_never_creates_user_duplicate_when_system_replace_fails() {
        use std::os::unix::fs::PermissionsExt;
        let root = crate::TestTempPath(temp_root("no-split-fallback"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src = fake_bundle(&root.join("embedded"), "7.2.1", b"aegis-v721");
        let [sys_dst, usr_dst] = installed_app_candidates(&cfg);
        let sys_parent = sys_dst.parent().unwrap();
        fake_bundle(sys_parent, "5.2.0", b"aegis-v520");

        fs::set_permissions(sys_parent, fs::Permissions::from_mode(0o555)).unwrap();
        let res = sync_aegis_bundle(&cfg, &src);
        let _ = fs::set_permissions(sys_parent, fs::Permissions::from_mode(0o755));

        assert!(res.is_err(), "failed replace on existing /Applications bundle must return Err");
        assert!(sys_dst.exists());
        assert!(!usr_dst.exists(), "must never create ~/Applications duplicate while /Applications exists");
    }

    #[test]
    fn sync_falls_back_to_user_apps_only_on_fresh_install_and_updates_in_place() {
        let root = crate::TestTempPath(temp_root("fresh-fallback"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src_v1 = fake_bundle(&root.join("embedded-v1"), "7.2.1", b"aegis-v1");
        let [sys_dst, usr_dst] = installed_app_candidates(&cfg);
        let sys_parent = sys_dst.parent().unwrap();
        fs::create_dir_all(sys_parent.parent().unwrap()).unwrap();
        // Blocking file at .system-Applications guarantees create_dir_all fails even as root.
        fs::write(sys_parent, b"blocked").unwrap();

        assert_eq!(sync_aegis_bundle(&cfg, &src_v1).unwrap().as_deref(), Some(usr_dst.as_path()));
        assert!(bundles_identical(&src_v1, &usr_dst));

        // Even once /Applications becomes writable later, keep user's single location in place.
        fs::remove_file(sys_parent).unwrap();
        let src_v2 = fake_bundle(&root.join("embedded-v2"), "7.2.2", b"aegis-v2");
        assert_eq!(sync_aegis_bundle(&cfg, &src_v2).unwrap().as_deref(), Some(usr_dst.as_path()));
        assert!(bundles_identical(&src_v2, &usr_dst));
        assert!(!sys_dst.exists(), "must not create a second copy in /Applications");
    }

    #[test]
    fn inherited_descriptor_cannot_delay_the_next_aegis_update() {
        let root = crate::TestTempPath(temp_root("inherited"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src = fake_bundle(&root.join("embedded"), "7.2.2", b"updated");
        let [dst, _] = installed_app_candidates(&cfg);
        fake_bundle(dst.parent().unwrap(), "7.2.1", b"old");
        let file = crate::platform::open_private_lock(&cfg.config_dir.join("aegis/sync.lock")).unwrap();
        let inherited = file.try_clone().unwrap();
        let guard = acquire_sync_lock(file).unwrap();
        assert!(sync_aegis_bundle(&cfg, &src).unwrap().is_none());
        drop(guard);
        assert_eq!(sync_aegis_bundle(&cfg, &src).unwrap(), Some(dst.clone()));
        assert!(bundles_identical(&src, &dst));
        drop(inherited);
    }

    #[test]
    fn sync_skips_when_lock_is_held_by_concurrent_sync() {
        let root = crate::TestTempPath(temp_root("concurrent-lock"));
        let cfg = ShieldConfig::from_home(root.join("home"));
        let src = fake_bundle(&root.join("embedded"), "7.2.1", b"aegis-v721");
        let [sys_dst, usr_dst] = installed_app_candidates(&cfg);
        let lock = crate::platform::open_private_lock(&cfg.config_dir.join("aegis/sync.lock")).unwrap();
        lock.try_lock().unwrap();

        assert_eq!(sync_aegis_bundle(&cfg, &src).unwrap(), None);
        assert!(!sys_dst.exists());
        assert!(!usr_dst.exists());
    }
}
