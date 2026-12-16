use crate::commands::{config, err, Message, Reply};
use reqwest::{redirect::Policy, Client, Response, Url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    io::Write,
    time::{Duration, Instant},
};
use tauri::Emitter;

const LATEST: &str = "https://api.github.com/repos/luvio-arlan/claude-shield/releases/latest";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const MAX_META_BYTES: usize = 512 * 1024;

fn log_update(msg: &str) {
    let path = config().config_dir.join("update.log");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() > 256 * 1024 {
            let _ = std::fs::remove_file(&path);
        }
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(file, "[{ts}] {msg}");
    }
}

/// Remove orphaned `%TEMP%\Claude-Shield-*-Setup.exe` installers older than 1 hour.
pub fn cleanup_stale_installers() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    let cutoff = Duration::from_secs(3600);
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("Claude-Shield-") || !name.ends_with("-Setup.exe") {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age >= cutoff);
        if stale {
            let _ = std::fs::remove_file(&path);
        }
    }
}

async fn read_bounded_bytes(mut response: Response, cap: usize) -> Reply<Vec<u8>> {
    let mut out = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        if out.len() + chunk.len() > cap {
            return Err("更新元数据超过安全大小限制".into());
        }
        out.extend_from_slice(&chunk);
    }
    Ok(out)
}

const RELEASES_PAGE: &str = "https://github.com/luvio-arlan/claude-shield/releases";

fn sanitize_release_html_url(raw: &str) -> String {
    match Url::parse(raw.trim()) {
        Ok(url)
            if github(&url)
                && url.host_str() == Some("github.com")
                && url.path().starts_with("/luvio-arlan/claude-shield/") =>
        {
            url.into()
        }
        _ => RELEASES_PAGE.to_owned(),
    }
}

fn github(url: &Url) -> bool {
    url.scheme() == "https"
        && url.port().is_none()
        && matches!(
            url.host_str(),
            Some(
                "github.com"
                    | "api.github.com"
                    | "objects.githubusercontent.com"
                    | "release-assets.githubusercontent.com"
                    | "github-releases.githubusercontent.com"
            )
        )
}
async fn client(proxy_port: u16, redirects: Policy, timeout: Duration) -> Reply<(Client, bool)> {
    let mut builder = Client::builder()
        .no_proxy()
        .https_only(true)
        .connect_timeout(Duration::from_secs(12))
        .timeout(timeout)
        .user_agent(concat!("Claude-Shield/", env!("CARGO_PKG_VERSION")))
        .redirect(redirects);
    let proxied = proxy_port != 0
        && matches!(
            tokio::time::timeout(
                Duration::from_millis(250),
                tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, proxy_port))
            )
            .await,
            Ok(Ok(_))
        );
    if proxied {
        builder = builder
            .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{proxy_port}")).map_err(err)?);
    }
    Ok((builder.build().map_err(err)?, proxied))
}
async fn github_get(url: &str, proxy_port: u16, timeout: Duration) -> Reply<(Response, bool)> {
    let url = Url::parse(url).map_err(err)?;
    if !github(&url) {
        return Err("更新下载地址不受信任".into());
    }
    let mut last = String::new();
    let ports: &[u16] = if proxy_port != 0 {
        &[proxy_port, 0]
    } else {
        &[0]
    };
    for &port in ports {
        let policy = Policy::custom(|attempt| {
            if github(attempt.url()) && attempt.previous().len() < 8 {
                attempt.follow()
            } else {
                attempt.error("更新重定向地址不受信任")
            }
        });
        let (client, proxied) = client(port, policy, timeout).await?;
        match client
            .get(url.as_str())
            .header(reqwest::header::CACHE_CONTROL, "no-cache")
            .send()
            .await
        {
            Ok(response) if response.status().is_success() || response.status() == 404 => {
                return Ok((response, proxied))
            }
            Ok(response) => last = format!("GitHub HTTP {}", response.status()),
            Err(e) => last = err(e),
        }
    }
    Err(last)
}
#[derive(Deserialize)]
struct Release {
    name: Option<String>,
    tag_name: String,
    body: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    #[serde(default)]
    size: u64,
    name: String,
    browser_download_url: String,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUpdateHighlight {
    pub title: String,
    pub detail: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct AppUpdateInfo {
    #[serde(default)]
    title: String,
    #[serde(default)]
    highlights: Vec<AppUpdateHighlight>,
    #[serde(default)]
    installer_size: u64,
    #[serde(default)]
    checksum_url: Option<String>,
    version: String,
    tag_name: String,
    notes_summary: String,
    html_url: String,
    download_url: Option<String>,
}
#[derive(Clone, Serialize)]
struct UpdateProgressPayload {
    phase: String,
    progress: f64,
    stage: String,
}
fn emit_update_progress(app: &tauri::AppHandle, phase: &str, progress: f64, stage: &str) {
    let _ = app.emit(
        "app-update-progress",
        UpdateProgressPayload {
            phase: phase.into(),
            progress: progress.clamp(0.0, 1.0),
            stage: stage.into(),
        },
    );
}
fn normalized(raw: &str) -> &str {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
}
fn safe_version(version: &str) -> bool {
    let parts = version.split('.');
    (2..=4).contains(&parts.clone().count())
        && parts
            .into_iter()
            .all(|s| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit()))
}

fn asset_name(name: &str) -> bool {
    !matches!(name, "" | "." | "..")
        && !name.contains(['/', '\\', ':'])
        && !name.chars().any(char::is_control)
}

fn inline(raw: &str) -> String {
    let mut clean = String::new();
    let mut rest = raw;
    while let Some((before, after)) = rest.split_once('[') {
        clean.push_str(before);
        if let Some((label, tail)) = after.split_once("](") {
            if let Some((_, next)) = tail.split_once(')') {
                clean.push_str(label);
                rest = next;
                continue;
            }
        }
        clean.push('[');
        rest = after;
    }
    clean.push_str(rest);
    clean
        .replace("**", "")
        .replace("__", "")
        .replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_release_notes(raw: Option<&str>) -> (Vec<AppUpdateHighlight>, String) {
    let mut highlights: Vec<AppUpdateHighlight> = Vec::new();
    let mut fallback = Vec::new();
    let mut fenced = false;
    let mut previous = None;
    for line in raw.unwrap_or_default().lines() {
        let text = line.trim();
        if text.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced
            || text.is_empty()
            || text.starts_with('>')
            || ["---", "***", "___"].iter().any(|s| text.starts_with(s))
        {
            continue;
        }
        if text.starts_with('#') {
            let heading = text.to_lowercase();
            if [
                "发行文件",
                "安装镜像",
                "安装包",
                "校验",
                "下载说明",
                "assets",
                "checksum",
                "downloads",
                "sha256",
            ]
            .iter()
            .any(|s| heading.contains(s))
            {
                break;
            }
            continue;
        }
        let Some(body) = ["- ", "* ", "• "]
            .iter()
            .find_map(|prefix| text.strip_prefix(prefix))
        else {
            let title: String = inline(text).chars().take(64).collect();
            if fallback.len() < 3 && !title.is_empty() {
                fallback.push(AppUpdateHighlight {
                    title,
                    detail: None,
                });
            }
            continue;
        };
        let indent = &line[..line.len() - line.trim_start().len()];
        if indent.len() >= 2 || indent.contains('\t') {
            if let Some(item) = previous.and_then(|i: usize| highlights.get_mut(i)) {
                let detail = inline(body);
                if item.detail.is_none() && !detail.is_empty() {
                    item.detail = Some(detail.chars().take(96).collect());
                }
            }
            continue;
        }
        previous = None;
        if highlights.len() == 4 {
            continue;
        }
        let cleaned = inline(body);
        let (title, detail) = body
            .trim()
            .strip_prefix("**")
            .and_then(|s| s.split_once("**"))
            .or_else(|| cleaned.split_once('：'))
            .or_else(|| cleaned.split_once(": "))
            .unwrap_or((&cleaned, ""));
        let title: String = inline(title)
            .trim_matches([' ', ':', '：'])
            .chars()
            .take(64)
            .collect();
        if title.is_empty() {
            continue;
        }
        let detail: String = inline(detail)
            .trim_matches([' ', ':', '：', '—', '–', '-'])
            .chars()
            .take(96)
            .collect();
        previous = Some(highlights.len());
        highlights.push(AppUpdateHighlight {
            title,
            detail: (!detail.is_empty()).then_some(detail),
        });
    }
    if highlights.is_empty() {
        highlights = fallback;
    }
    let summary = if highlights.is_empty() {
        "包含最新安全防护优化与体验改进".into()
    } else {
        highlights
            .iter()
            .take(2)
            .map(|h| h.title.as_str())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    (highlights, summary)
}
fn newer(remote: &str, local: &str) -> bool {
    fn components(raw: &str) -> Option<Vec<u32>> {
        let mut v = normalized(raw)
            .split('.')
            .map(str::parse)
            .collect::<Result<Vec<u32>, _>>()
            .ok()?;
        while v.last() == Some(&0) {
            v.pop();
        }
        Some(v)
    }
    components(remote)
        .zip(components(local))
        .is_some_and(|(r, l)| r > l)
}
impl Release {
    fn checksum_candidates(&self) -> Vec<String> {
        let names = ["SHA256SUMS-Windows.txt", "SHA256SUMS.txt"];
        let mut candidates = Vec::new();
        let listed = names
            .iter()
            .filter_map(|name| self.asset(name).map(str::to_owned));
        let canonical = names.iter().filter_map(|name| {
            if !asset_name(&self.tag_name) {
                return None;
            }
            let mut url =
                Url::parse("https://github.com/luvio-arlan/claude-shield/releases/download")
                    .ok()?;
            url.path_segments_mut()
                .ok()?
                .extend([self.tag_name.as_str(), name]);
            Some(url.into())
        });
        for url in listed.chain(canonical) {
            if Url::parse(&url).is_ok_and(|url| github(&url)) && !candidates.contains(&url) {
                candidates.push(url);
            }
        }
        candidates
    }
    fn asset(&self, name: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.browser_download_url.as_str())
    }
    fn stem(&self) -> String {
        format!("Claude-Shield-v{}-Windows-x64", normalized(&self.tag_name))
    }
    fn info(&self) -> AppUpdateInfo {
        let stem = self.stem();
        let (highlights, notes_summary) = parse_release_notes(self.body.as_deref());
        let setup = format!("{stem}-Setup.exe");
        AppUpdateInfo {
            title: self
                .name
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or(&self.tag_name)
                .to_owned(),
            installer_size: self
                .assets
                .iter()
                .find(|a| a.name == setup)
                .map_or(0, |a| a.size),
            checksum_url: self.checksum_candidates().into_iter().next(),
            highlights,
            notes_summary,
            version: normalized(&self.tag_name).into(),
            tag_name: self.tag_name.clone(),
            html_url: sanitize_release_html_url(&self.html_url),
            download_url: self.asset(&setup).map(str::to_owned),
        }
    }
}
async fn latest() -> Reply<Option<Release>> {
    let (response, _) = github_get(LATEST, config().proxy_port, Duration::from_secs(12)).await?;
    if response.status() == 404 {
        return Ok(None);
    }
    let bytes = read_bounded_bytes(response, MAX_META_BYTES).await?;
    let release: Release = serde_json::from_slice(&bytes).map_err(err)?;
    Ok(
        (!release.draft && !release.prerelease && newer(&release.tag_name, VERSION))
            .then_some(release),
    )
}
#[tauri::command]
pub async fn check_app_update() -> Reply<Option<AppUpdateInfo>> {
    Ok(latest().await?.map(|r| r.info()))
}

fn checksum(manifest: &str, name: &str) -> Reply<String> {
    let mut found = None;
    for line in manifest.lines() {
        let mut parts = line.split_whitespace();
        let (Some(hash), Some(file)) = (parts.next(), parts.next()) else {
            continue;
        };
        let file = file.strip_prefix('*').unwrap_or(file);
        if file.strip_prefix("./").unwrap_or(file) != name {
            continue;
        }
        if parts.next().is_some()
            || hash.len() != 64
            || !hash.bytes().all(|c| c.is_ascii_hexdigit())
            || found.is_some()
        {
            return Err("安装包校验记录无效或重复".into());
        }
        found = Some(hash.to_ascii_lowercase());
    }
    found.ok_or_else(|| "未找到对应安装包的 SHA-256 校验值".into())
}

#[tauri::command]
pub async fn install_app_update(app: tauri::AppHandle, info: AppUpdateInfo) -> Reply<Message> {
    static INSTALL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _lock = INSTALL.try_lock().map_err(|_| "更新正在进行")?;
    // Re-resolve both assets from the official release. IPC-supplied URLs are never downloaded.
    let release = latest()
        .await?
        .filter(|r| r.tag_name == info.tag_name && normalized(&r.tag_name) == info.version)
        .ok_or("版本已变更，请重新检查更新")?;
    let name = format!("{}-Setup.exe", release.stem());
    if !safe_version(&info.version) || !asset_name(&name) {
        return Err("更新版本或安装文件名无效".into());
    }
    let setup = release
        .asset(&name)
        .ok_or("此版本未附带安装程序，请手动下载便携版")?;
    let port = config().proxy_port;
    let mut expected = None;
    for url in release.checksum_candidates() {
        if let Ok((response, _)) = github_get(&url, port, Duration::from_secs(12)).await {
            if response.status().is_success() {
                if let Ok(bytes) = read_bounded_bytes(response, MAX_META_BYTES).await {
                    if let Ok(manifest) = String::from_utf8(bytes) {
                        if let Ok(hash) = checksum(&manifest, &name) {
                            expected = Some(hash);
                            break;
                        }
                    }
                }
            }
        }
    }
    let expected = expected.ok_or("未找到对应安装包的有效 SHA-256 校验值")?;
    log_update(&format!("starting update to {}", release.tag_name));
    let mut port = port;
    let file = loop {
        let (file, hash, proxied) = match download_setup(&app, setup, port).await {
            Ok(v) => v,
            Err(e) if port != 0 => {
                log_update(&format!("proxy download failed ({e}); retrying direct"));
                port = 0;
                continue;
            }
            Err(e) => {
                log_update(&format!("download failed: {e}"));
                return Err(e);
            }
        };
        if hash == expected {
            break file;
        }
        if !proxied {
            log_update("sha256 mismatch on direct download");
            return Err("安装包 SHA-256 校验失败，更新已中止".into());
        }
        log_update("sha256 mismatch over proxy; retrying direct");
        port = 0;
    };
    let path = file.into_temp_path();
    emit_update_progress(&app, "installing", 1.0, "正在启动安装程序…");
    let launch_path = path.to_path_buf();
    let launch_expected = expected.clone();
    let launched = crate::commands::blocking(move || launch_installer(&launch_path, &launch_expected)).await;
    match launched {
        Ok(Ok(())) => {}
        Ok(Err(e)) | Err(e) => {
            log_update(&format!("launch_installer failed: {e}"));
            return Err(e);
        }
    }
    log_update(&format!("launched verified installer for {}", release.tag_name));
    path.keep().map_err(err)?;
    app.exit(0);
    Ok(Message {
        ok: true,
        message: "安装程序已启动".into(),
    })
}

async fn download_setup(
    app: &tauri::AppHandle,
    setup: &str,
    port: u16,
) -> Reply<(tempfile::NamedTempFile, String, bool)> {
    emit_update_progress(app, "downloading", 0.0, "正在连接下载服务器…");
    let (response, proxied) = github_get(setup, port, Duration::from_secs(180)).await?;
    let mut response = response.error_for_status().map_err(err)?;
    let total_bytes = response.content_length().filter(|&n| n > 0);
    let mut file = tempfile::Builder::new()
        .prefix("Claude-Shield-")
        .suffix("-Setup.exe")
        .tempfile()
        .map_err(err)?;
    let mut digest = Sha256::new();
    let mut size: usize = 0;
    let mut last_emitted_pct: f64 = 0.0;
    let mut last_emit_at = Instant::now();
    while let Some(chunk) = response.chunk().await.map_err(err)? {
        size += chunk.len();
        if size > 26214400 {
            return Err("安装包超过发布大小限制".into());
        }
        digest.update(&chunk);
        file.write_all(&chunk).map_err(err)?;
        if let Some(total) = total_bytes {
            let ratio = (size as f64 / total as f64).clamp(0.0, 1.0);
            let now = Instant::now();
            if ratio - last_emitted_pct >= 0.01
                || now.duration_since(last_emit_at) >= Duration::from_millis(80)
                || ratio >= 1.0
            {
                last_emitted_pct = ratio;
                last_emit_at = now;
                emit_update_progress(app, "downloading", ratio, "正在下载安装包…");
            }
        }
    }
    file.flush().map_err(err)?;
    emit_update_progress(app, "installing", 1.0, "正在校验 SHA-256…");
    Ok((file, hex::encode(digest.finalize()), proxied))
}
#[cfg(windows)]
fn launch_installer(path: &std::path::Path, expected: &str) -> Reply<()> {
    use std::os::windows::fs::OpenOptionsExt;
    // Deny writes and rename/delete between final verification and the Shell launch.
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(path)
        .map_err(err)?;
    let mut digest = Sha256::new();
    std::io::copy(&mut file, &mut digest).map_err(err)?;
    if hex::encode(digest.finalize()) != expected {
        return Err("安装包已更改".into());
    }
    crate::shell::elevated(path, "/S /SILENT", false)
}
#[cfg(not(windows))]
fn launch_installer(_: &std::path::Path, _: &str) -> Reply<()> {
    Err("此安装程序仅支持 Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn structured_notes_skip_noise_and_stop_at_assets() {
        let (items, summary) = parse_release_notes(Some("intro\n```\n- ignored\n```\n- **First**\n  • [link](https://example.com)\n* 第二：`细节`\n## Downloads\n- ignored"));
        assert_eq!(summary, "First · 第二");
        assert_eq!(items[0].detail.as_deref(), Some("link"));
        assert_eq!(items[1].detail.as_deref(), Some("细节"));
        assert_eq!(parse_release_notes(Some("A\nB\nC\nD")).0.len(), 3);
    }
    #[test]
    fn validates_versions_and_filenames() {
        assert!(safe_version("1.02.3.4") && asset_name("Setup.exe"));
        assert!(["1", "1.2.", "1.2.3.4.5", "v1.2", "+1.2"]
            .iter()
            .all(|v| !safe_version(v)));
        assert!([".", "..", "a/b", "c:d", "a\\b", "bad\n"]
            .iter()
            .all(|n| !asset_name(n)));
    }
    #[test]
    fn checksum_sources_are_ordered_trusted_and_unique() {
        let base = "https://github.com/luvio-arlan/claude-shield/releases/download/v1.2";
        let win = format!("{base}/SHA256SUMS-Windows.txt");
        let release: Release = serde_json::from_value(serde_json::json!({"tag_name":"v1.2", "html_url":base, "draft":false,"prerelease":false,"assets":[{"name":"SHA256SUMS-Windows.txt","browser_download_url":win},{"name":"SHA256SUMS.txt","browser_download_url":"https://github.com.evil.test/x"}]})).unwrap();
        assert_eq!(
            release.checksum_candidates(),
            [win, format!("{base}/SHA256SUMS.txt")]
        );
    }
    #[test]
    fn install_requires_setup_even_when_portable_zip_exists() {
        let mut r = Release {
            tag_name: "v1.2.3".into(), name: None, body: None, draft: false, prerelease: false,
            html_url: "https://github.com/luvio-arlan/claude-shield/releases/tag/v1.2.3".into(), assets: vec![],
        };
        assert!(r.info().download_url.is_none());
        r.assets.push(Asset { size: 10, name: format!("{}.zip", r.stem()), browser_download_url: "portable".into() });
        assert!(r.info().download_url.is_none());
        r.assets.push(Asset { size: 20, name: format!("{}-Setup.exe", r.stem()), browser_download_url: "setup".into() });
        assert_eq!(r.info().download_url.as_deref(), Some("setup"));
        assert_eq!(r.info().installer_size, 20);
    }
    #[test]
    fn compares_numeric_versions() {
        assert!(newer(" v4.10.0+1 ", "4.9.9"));
        assert!(!newer("V4.5.7-rc2", "4.5.7.0"));
        assert!(!newer("v4.bad.8", "4.5.7"));
        assert!(!newer("4.5.6", "4.5.7"));
    }
    #[test]
    fn manifest_requires_one_exact_valid_hash() {
        let h = "AB".repeat(32);
        for prefix in ["", "*", "./", "*./"] {
            assert_eq!(
                checksum(&format!("{h}  {prefix}Setup.exe\r\n"), "Setup.exe").ok(),
                Some(h.to_ascii_lowercase())
            );
        }
        for text in [
            format!("{h}  other.exe"),
            format!("{h} ../Setup.exe"),
            format!("{h} Setup.exe\n{h} Setup.exe"),
            "bad Setup.exe".into(),
        ] {
            assert!(checksum(&text, "Setup.exe").is_err());
        }
    }
    #[test]
    fn release_html_url_is_restricted_to_repo_github_https() {
        assert_eq!(
            sanitize_release_html_url("https://github.com/luvio-arlan/claude-shield/releases/tag/v7.0.0"),
            "https://github.com/luvio-arlan/claude-shield/releases/tag/v7.0.0"
        );
        for untrusted in [
            "javascript:alert(1)",
            "http://github.com/luvio-arlan/claude-shield/releases",
            "https://github.com:8443/luvio-arlan/claude-shield/releases",
            "https://evil.example/luvio-arlan/claude-shield/releases",
            "https://github.com/other-org/other-repo/releases",
        ] {
            assert_eq!(sanitize_release_html_url(untrusted), RELEASES_PAGE);
        }
    }
}
