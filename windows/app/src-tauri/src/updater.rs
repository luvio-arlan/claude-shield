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
pub(crate) async fn client(proxy_port: u16, redirects: Policy) -> Reply<Client> {
    let mut builder = Client::builder()
        .no_proxy()
        .https_only(true)
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("Claude-Shield/", env!("CARGO_PKG_VERSION")))
        .redirect(redirects);
    if proxy_port != 0
        && matches!(
            tokio::time::timeout(
                Duration::from_millis(250),
                tokio::net::TcpStream::connect((std::net::Ipv4Addr::LOCALHOST, proxy_port))
            )
            .await,
            Ok(Ok(_))
        )
    {
        builder = builder
            .proxy(reqwest::Proxy::all(format!("http://127.0.0.1:{proxy_port}")).map_err(err)?);
    }
    builder.build().map_err(err)
}
pub(crate) async fn github_get(url: &str, proxy_port: u16) -> Reply<Response> {
    let url = Url::parse(url).map_err(err)?;
    if !github(&url) {
        return Err("更新下载地址不受信任".into());
    }
    let mut last = String::new();
    for port in [proxy_port, 0] {
        let policy = Policy::custom(|attempt| {
            if github(attempt.url()) && attempt.previous().len() < 8 {
                attempt.follow()
            } else {
                attempt.error("更新重定向地址不受信任")
            }
        });
        match client(port, policy).await?.get(url.clone()).send().await {
            Ok(response) if response.status().is_success() || response.status() == 404 => {
                return Ok(response)
            }
            Ok(response) => last = format!("GitHub HTTP {}", response.status()),
            Err(e) => last = err(e),
        }
    }
    Err(last)
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    body: Option<String>,
    html_url: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}
#[derive(Serialize, Deserialize)]
pub struct AppUpdateInfo {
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
        let summary = self
            .body
            .as_deref()
            .unwrap_or_default()
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty() && !s.starts_with('#') && !s.starts_with("---"))
            .take(2)
            .map(|s| s.trim_start_matches(['•', '-', '*', ' ']).replace("**", ""))
            .collect::<Vec<_>>()
            .join(" · ");
        AppUpdateInfo {
            version: normalized(&self.tag_name).into(),
            tag_name: self.tag_name.clone(),
            html_url: self.html_url.clone(),
            notes_summary: if summary.is_empty() {
                "包含最新安全防护优化与体验改进".into()
            } else {
                summary.chars().take(96).collect()
            },
            download_url: self
                .asset(&format!("{stem}-Setup.exe"))
                .or_else(|| self.asset(&format!("{stem}.zip")))
                .map(str::to_owned),
        }
    }
}
async fn latest() -> Reply<Option<Release>> {
    let response = github_get(LATEST, config().proxy_port).await?;
    if response.status() == 404 {
        return Ok(None);
    }
    let release: Release = response.json().await.map_err(err)?;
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
    let setup = release
        .asset(&name)
        .ok_or("此版本未附带安装程序，请手动下载便携版")?;
    let sums = release
        .asset("SHA256SUMS-Windows.txt")
        .or_else(|| release.asset("SHA256SUMS.txt"))
        .ok_or("此版本缺少校验文件")?;
    let port = config().proxy_port;
    let manifest = github_get(sums, port)
        .await?
        .error_for_status()
        .map_err(err)?
        .text()
        .await
        .map_err(err)?;
    let expected = checksum(&manifest, &name)?;
    emit_update_progress(&app, "downloading", 0.0, "正在连接下载服务器…");
    let mut response = github_get(setup, port)
        .await?
        .error_for_status()
        .map_err(err)?;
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
                emit_update_progress(&app, "downloading", ratio, "正在下载安装包…");
            }
        }
    }
    file.flush().map_err(err)?;
    emit_update_progress(&app, "installing", 1.0, "正在校验 SHA-256 签名…");
    if hex::encode(digest.finalize()) != expected {
        return Err("安装包 SHA-256 校验失败，更新已中止".into());
    }
    let path = file.into_temp_path();
    emit_update_progress(&app, "installing", 1.0, "正在启动安装程序…");
    launch_installer(&path, &expected)?;
    path.keep().map_err(err)?;
    app.exit(0);
    Ok(Message {
        ok: true,
        message: "安装程序已启动".into(),
    })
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
}
