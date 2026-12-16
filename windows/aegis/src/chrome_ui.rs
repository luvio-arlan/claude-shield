//! Self-contained BoardUI views for the Windows toolbar, fail-closed interception and start page.

use crate::settings_ui::{search_engine_options, text, theme, toolbar_titles, NEW_TAB, SEARCH_PLACEHOLDER};
use crate::store::{AegisStore, UiLanguage};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeTabSummary {
    pub id: u64,
    pub title: String,
    pub url: String,
    pub is_loading: bool,
    pub is_active: bool,
    pub is_secure: bool,
    pub is_bookmarked: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChromeStatePayload {
    pub tabs: Vec<ChromeTabSummary>,
    pub active_url: String,
    pub active_title: String,
    pub is_secure: bool,
    pub is_bookmarked: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub shield_count: usize,
    pub shield_total: usize,
    pub guard_status_title: String,
    pub guard_status_detail: String,
    pub guard_ready: bool,
    pub space_name: String,
    pub space_color: String,
    pub search_engine: String,
    pub ui_language: String,
    pub settings_visible: bool,
    pub find_visible: bool,
    pub dark_mode: bool,
    pub is_private: bool,
}

/// Commands posted from the top Chrome Strip WebView2 to the Win32 shell via `window.chrome.webview.postMessage`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum ChromeCommand {
    NewTab,
    NewPrivateWindow,
    CloseTab { id: u64 },
    SelectTab { id: u64 },
    GoBack,
    GoForward,
    Reload,
    Stop,
    Navigate { input: String },
    ToggleBookmark,
    ShowDownloads,
    ShowBookmarks,
    RecheckExit,
    OpenConsole,
    RelaunchForSpace,
    SetSearchEngine { engine: String },
    ToggleSettings,
    SetUiLanguage { language: String },
    ClearHistory,
    RestoreDefaultFavorites,
    Find { query: String, backwards: bool },
    CloseFind,
}

fn escape_html(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// Renders the BoardUI-styled top browser chrome strip (height: 84px at 100% DPI).
pub fn render_chrome_html(dark_mode: bool) -> String {
    format!(
        r#"<!doctype html>
<html lang="zh-CN" data-theme="{theme}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>Aegis Chrome</title>
<style>
  :root {{
    --bg: #f6f4ef;
    --surface: #ffffff;
    --surface-muted: #ece8df;
    --border: rgba(24, 24, 27, 0.10);
    --text: #1b1a17;
    --muted: #6c685f;
    --accent: #c46b2d;
    --safe: #1e7d4c;
    --warn: #b45309;
    --danger: #b91c1c;
    --pill: #e8e3d8;
    --private: #6d4cd1;
    --private-soft: rgba(109, 76, 209, 0.12);
    --private-strip: rgba(109, 76, 209, 0.06);
  }}
  [data-theme="dark"] {{
    --bg: #17181b;
    --surface: #222429;
    --surface-muted: #2a2d34;
    --border: rgba(255, 255, 255, 0.10);
    --text: #f2f1ed;
    --muted: #9ca0aa;
    --accent: #e28d4f;
    --safe: #34d399;
    --warn: #fbbf24;
    --danger: #f87171;
    --pill: #2c2f36;
    --private: #a78bfa;
    --private-soft: rgba(167, 139, 250, 0.18);
    --private-strip: rgba(167, 139, 250, 0.09);
  }}
  [data-private="true"] .tabs-bar {{ background: var(--private-strip); }}
  .private-badge {{ display: none; align-items: center; gap: 4px; height: 22px; padding: 0 8px; border-radius: 999px; background: var(--private-soft); border: 1px solid var(--private); color: var(--private); font-size: 11px; font-weight: 600; margin-right: 4px; white-space: nowrap; }}
  [data-private="true"] .private-badge {{ display: inline-flex; }}
  * {{ box-sizing: border-box; user-select: none; margin: 0; padding: 0; }}
  body {{
    font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", sans-serif;
    background: var(--bg);
    color: var(--text);
    overflow: hidden;
    height: 100vh;
    display: flex;
    flex-direction: column;
    border-bottom: 1px solid var(--border);
  }}
  .tabs-bar {{ height: 36px; display: flex; align-items: center; gap: 4px; padding: 4px 10px 0 10px; overflow-x: auto; scrollbar-width: none; }}
  .tabs-bar::-webkit-scrollbar {{ display: none; }}
  .load-bar {{ height: 2px; width: 100%; background: var(--safe); opacity: 0; transform: scaleX(0); transform-origin: left center; transition: opacity 0.16s ease, transform 0.25s ease; }}
  .load-bar.active {{ opacity: 0.9; transform: scaleX(0.78); }}
  .tab {{
    display: flex;
    align-items: center;
    gap: 8px;
    max-width: 210px;
    min-width: 110px;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px 8px 0 0;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
    border: 1px solid transparent;
    border-bottom: none;
  }}
  .tab.active {{
    background: var(--surface);
    color: var(--text);
    border-color: var(--border);
    font-weight: 600;
  }}
  .tab-title {{
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }}
  .tab-close {{
    width: 16px;
    height: 16px;
    border-radius: 4px;
    border: none;
    background: transparent;
    color: var(--muted);
    cursor: pointer;
    font-size: 12px;
    line-height: 16px;
  }}
  .tab-close:hover {{ background: var(--surface-muted); color: var(--text); }}
  .icon-btn {{
    width: 28px;
    height: 28px;
    border-radius: 7px;
    border: none;
    background: transparent;
    color: var(--text);
    cursor: pointer;
    font-size: 14px;
    display: inline-flex;
    align-items: center;
    justify-content: center;
  }}
  .icon-btn:hover:not(:disabled) {{ background: var(--surface-muted); }}
  .icon-btn:disabled {{ opacity: 0.35; cursor: default; }}
  .toolbar {{
    height: 46px;
    background: var(--surface);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
  }}
  .omnibox-wrap {{
    flex: 1;
    height: 32px;
    border-radius: 9px;
    background: var(--bg);
    border: 1px solid var(--border);
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 0 10px;
  }}
  .omnibox-wrap:focus-within {{
    border-color: var(--accent);
    box-shadow: 0 0 0 2px rgba(196, 107, 45, 0.16);
  }}
  .lock-icon {{ font-size: 12px; color: var(--safe); }}
  #omnibox {{
    flex: 1;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 13px;
    user-select: text;
  }}
  .pill {{
    height: 26px;
    padding: 0 9px;
    border-radius: 999px;
    background: var(--pill);
    border: 1px solid var(--border);
    color: var(--text);
    font-size: 11.5px;
    font-weight: 600;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    cursor: pointer;
    white-space: nowrap;
  }}
  .dot {{ width: 7px; height: 7px; border-radius: 50%; background: var(--safe); }}
  .dot.warn {{ background: var(--warn); }}
  .find-bar {{ display: none; height: 36px; background: var(--surface); border-top: 1px solid var(--border); padding: 0 12px; gap: 6px; align-items: center; justify-content: flex-end; }}
  .find-bar.visible {{ display: flex; }}
  #find-input {{
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 12px;
    width: 160px;
    user-select: text;
  }}
</style>
</head>
<body>
  <div class="tabs-bar" id="tabs-bar">
    <span class="private-badge" id="private-badge" title="无痕模式：本地仅存内存、关窗即毁（共用当前空间出口 IP）">无痕</span>
    <button class="icon-btn" id="new-tab-btn" title="新建标签页 (Ctrl+T)">＋</button>
  </div>
  <div class="toolbar">
    <button class="icon-btn" id="btn-back" title="后退">←</button>
    <button class="icon-btn" id="btn-fwd" title="前进">→</button>
    <button class="icon-btn" id="btn-reload" title="刷新 (Ctrl+R)">↻</button>
    <div class="omnibox-wrap">
      <span class="lock-icon" id="lock-icon" title="HTTPS 安全连接">🔒</span>
      <input id="omnibox" type="text" spellcheck="false" placeholder="输入网址或本地搜索…" />
      <button class="icon-btn" id="btn-bookmark" title="本地书签">☆</button>
    </div>
    <button class="pill" id="shield-badge" title="Aegis 6 项防关联护盾状态">
      <span class="dot" id="shield-dot"></span>
      <span id="shield-text">护盾 0/6</span>
    </button>
    <button class="pill" id="space-pill" title="当前身份空间">
      <span id="space-text">主力空间</span>
    </button>
    <button class="icon-btn" id="btn-private" title="新建无痕窗口 (Ctrl+Shift+N)">
      <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9.88 9.88a3 3 0 1 0 4.24 4.24"/><path d="M10.73 5.08A10.43 10.43 0 0 1 12 5c7 0 10 7 10 7a13.16 13.16 0 0 1-1.67 2.68"/><path d="M6.61 6.61A13.526 13.526 0 0 0 2 12s3 7 10 7a9.74 9.74 0 0 0 5.39-1.61"/><line x1="2" y1="2" x2="22" y2="22"/></svg>
    </button>
    <button class="icon-btn" id="btn-downloads" title="下载记录">⬇</button>
    <button class="icon-btn" id="btn-settings" title="设置 (Ctrl+,)" aria-pressed="false">⚙</button>
  </div>
  <div class="load-bar" id="load-bar"></div>
  <div class="find-bar" id="find-bar">
    <input id="find-input" type="text" placeholder="页内查找…" />
    <button class="icon-btn" id="find-prev">↑</button>
    <button class="icon-btn" id="find-next">↓</button>
    <button class="icon-btn" id="find-close">✕</button>
  </div>
<script>
  function send(msg) {{
    if (window.chrome && window.chrome.webview) {{
      window.chrome.webview.postMessage(msg);
    }}
  }}
  const omnibox = document.getElementById('omnibox');
  const findBar = document.getElementById('find-bar');
  const findInput = document.getElementById('find-input');
  const toolbarTitles = {toolbar_titles};

  let isLoadingNow = false;
  document.getElementById('new-tab-btn').onclick = () => send({{ cmd: 'new_tab' }});
  document.getElementById('btn-back').onclick = () => send({{ cmd: 'go_back' }});
  document.getElementById('btn-fwd').onclick = () => send({{ cmd: 'go_forward' }});
  document.getElementById('btn-reload').onclick = () => send({{ cmd: isLoadingNow ? 'stop' : 'reload' }});
  document.getElementById('btn-bookmark').onclick = () => send({{ cmd: 'toggle_bookmark' }});
  document.getElementById('btn-private').onclick = () => send({{ cmd: 'new_private_window' }});
  document.getElementById('btn-downloads').onclick = () => send({{ cmd: 'show_downloads' }});
  document.getElementById('btn-settings').onclick = () => send({{ cmd: 'toggle_settings' }});
  document.getElementById('shield-badge').onclick = () => send({{ cmd: 'toggle_settings' }});
  document.getElementById('space-pill').onclick = () => send({{ cmd: 'open_console' }});
  document.getElementById('find-next').onclick = () => send({{ cmd: 'find', query: findInput.value, backwards: false }});
  document.getElementById('find-prev').onclick = () => send({{ cmd: 'find', query: findInput.value, backwards: true }});
  document.getElementById('find-close').onclick = () => send({{ cmd: 'close_find' }});

  omnibox.addEventListener('keydown', e => {{
    if (e.key === 'Enter') {{
      send({{ cmd: 'navigate', input: omnibox.value }});
      omnibox.blur();
    }}
  }});
  findInput.addEventListener('keydown', e => {{
    if (e.key === 'Enter') {{
      send({{ cmd: 'find', query: findInput.value, backwards: e.shiftKey }});
    }} else if (e.key === 'Escape') {{
      send({{ cmd: 'close_find' }});
    }}
  }});

  window.__aegisFocusOmnibox = () => {{ omnibox.focus(); omnibox.select(); }};
  window.__aegisFocusFind = () => {{ findBar.classList.add('visible'); findInput.focus(); findInput.select(); }};
  window.__aegisUpdate = state => {{
    const en = state.ui_language === 'en';
    const text = (zh, enText) => en ? enText : zh;
    document.documentElement.lang = state.ui_language;
    for (const [id, labels] of Object.entries(toolbarTitles)) {{
      document.getElementById(id).title = text(...labels);
    }}
    document.getElementById('private-badge').textContent = text('无痕', 'Private');
    document.getElementById('btn-settings').setAttribute('aria-pressed', state.settings_visible);
    omnibox.placeholder = text({search_zh:?}, {search_en:?});
    findInput.placeholder = text('页内查找…', 'Find in page…');
    document.documentElement.setAttribute('data-theme', state.dark_mode ? 'dark' : 'light');
    document.documentElement.setAttribute('data-private', state.is_private ? 'true' : 'false');
    const bar = document.getElementById('tabs-bar');
    const newBtn = document.getElementById('new-tab-btn');
    const keepIds = new Set(state.tabs.map(t => String(t.id)));
    const existing = new Map();
    for (const el of Array.from(bar.querySelectorAll('.tab'))) {{
      const tid = el.dataset.id;
      if (!keepIds.has(tid)) el.remove(); else existing.set(tid, el);
    }}
    for (const t of state.tabs) {{
      const key = String(t.id);
      let el = existing.get(key);
      if (!el) {{
        el = document.createElement('div');
        el.dataset.id = key;
        const title = document.createElement('span');
        title.className = 'tab-title';
        const close = document.createElement('button');
        close.className = 'tab-close';
        close.textContent = '×';
        close.onclick = ev => {{ ev.stopPropagation(); send({{ cmd: 'close_tab', id: t.id }}); }};
        el.onclick = () => send({{ cmd: 'select_tab', id: t.id }});
        el.appendChild(title);
        el.appendChild(close);
        bar.insertBefore(el, newBtn);
      }}
      el.className = 'tab' + (t.is_active ? ' active' : '');
      el.firstChild.textContent = t.title || text({tab_zh:?}, {tab_en:?});
      el.lastChild.title = text('关闭标签页', 'Close tab');
    }}
    if (document.activeElement !== omnibox) {{
      omnibox.value = state.active_url || '';
    }}
    isLoadingNow = !!state.is_loading;
    document.getElementById('load-bar').classList.toggle('active', isLoadingNow);
    document.getElementById('btn-back').disabled = !state.can_go_back;
    document.getElementById('btn-fwd').disabled = !state.can_go_forward;
    document.getElementById('btn-reload').textContent = state.is_loading ? '✕' : '↻';
    document.getElementById('btn-reload').title = state.is_loading ? text('停止加载', 'Stop loading') : text('刷新 (Ctrl+R)', 'Reload (Ctrl+R)');
    const isStart = !state.active_url;
    document.getElementById('lock-icon').textContent = isStart ? '🔍' : (state.is_secure ? '🔒' : '○');
    document.getElementById('lock-icon').title = isStart ? text('搜索或输入网址', 'Search or enter URL') : (state.is_secure ? text('HTTPS 安全连接', 'Secure HTTPS connection') : text('无 HTTPS 连接', 'No HTTPS connection'));
    document.getElementById('btn-bookmark').textContent = state.is_bookmarked ? '★' : '☆';
    document.getElementById('shield-text').textContent = text('护盾 ', 'Shield ') + state.shield_count + '/' + state.shield_total;
    const dot = document.getElementById('shield-dot');
    dot.className = 'dot' + (state.guard_ready && state.shield_count === state.shield_total ? '' : ' warn');
    document.getElementById('shield-badge').title = state.guard_status_title + ' · ' + state.guard_status_detail;
    document.getElementById('space-text').textContent = state.space_name || text('主力空间', 'Primary space');
    findBar.classList.toggle('visible', !!state.find_visible);
  }};
</script>
</body>
</html>"#,
        theme = theme(dark_mode), toolbar_titles = toolbar_titles(),
        search_zh = SEARCH_PLACEHOLDER[0], search_en = SEARCH_PLACEHOLDER[1],
        tab_zh = NEW_TAB[0], tab_en = NEW_TAB[1],
    )
}

/// Renders the BoardUI Mineral Amber fail-closed Shield Interception overlay page.
pub fn render_interception_html(
    title: &str,
    detail: &str,
    profile_changed: bool,
    dark_mode: bool,
    lang: UiLanguage,
) -> String {
    let copy = |zh, en| text(lang, zh, en);
    let (command, action) = if profile_changed {
        ("relaunch_for_space", copy("重启进入新空间", "Restart into the new space"))
    } else {
        ("recheck_exit", copy("重新检测", "Check again"))
    };
    format!(
        r#"<!doctype html>
<html lang="{lang_id}" data-theme="{theme}">
<head>
<meta charset="utf-8" />
<title>{page_title}</title>
<style>
  :root {{
    --bg: #f6f3ec;
    --card: #ffffff;
    --border: rgba(196, 107, 45, 0.25);
    --text: #1c1917;
    --muted: #57534e;
    --amber: #c46b2d;
    --amber-soft: rgba(196, 107, 45, 0.10);
  }}
  [data-theme="dark"] {{
    --bg: #151619;
    --card: #1f2126;
    --border: rgba(226, 141, 79, 0.28);
    --text: #f5f5f4;
    --muted: #a8a29e;
    --amber: #e28d4f;
    --amber-soft: rgba(226, 141, 79, 0.14);
  }}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", sans-serif;
    background: var(--bg);
    color: var(--text);
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
  }}
  .card {{
    width: 100%;
    max-width: 560px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 18px;
    padding: 32px;
    box-shadow: 0 18px 48px rgba(0,0,0,0.08);
  }}
  .badge {{
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--amber-soft);
    color: var(--amber);
    font-size: 12px;
    font-weight: 600;
    margin-bottom: 18px;
  }}
  h1 {{ font-size: 22px; font-weight: 700; margin-bottom: 10px; }}
  p {{ font-size: 14px; line-height: 1.65; color: var(--muted); margin-bottom: 24px; }}
  .actions {{ display: flex; gap: 10px; flex-wrap: wrap; }}
  .btn {{
    height: 38px;
    padding: 0 18px;
    border-radius: 10px;
    font-size: 13.5px;
    font-weight: 600;
    cursor: pointer;
    border: 1px solid var(--border);
    background: transparent;
    color: var(--text);
  }}
  .btn.primary {{
    background: var(--amber);
    border-color: var(--amber);
    color: #ffffff;
  }}
  .note {{
    margin-top: 20px;
    padding-top: 14px;
    border-top: 1px solid var(--border);
    font-size: 12px;
    color: var(--muted);
  }}
</style>
</head>
<body>
  <div class="card">
    <div class="badge">🛡️ {badge}</div>
    <h1>{title}</h1>
    <p>{detail}</p>
    <div class="actions">
      <button class="btn primary" onclick="send({{cmd:'{command}'}})">{action}</button>
      <button class="btn" onclick="send({{cmd:'open_console'}})">{console}</button>
    </div>
    <div class="note">{note}</div>
  </div>
<script>
  function send(msg) {{
    if (window.chrome && window.chrome.webview) {{
      window.chrome.webview.postMessage(msg);
    }}
  }}
</script>
</body>
</html>"#,
        lang_id = lang.id(),
        theme = theme(dark_mode),
        title = escape_html(title),
        detail = escape_html(detail),
        page_title = copy("Aegis 安全拦截", "Aegis — Access paused"),
        badge = copy("Aegis 0ms 断线保护", "Aegis 0ms connection protection"),
        console = copy("打开主控台", "Open console"),
        note = copy("Aegis 仅保护网络出口、时区、语言与本地隔离层；出口未通过验证前不会发起任何远程联网请求。",
                    "Aegis protects the network exit, time zone, language and local isolation. It blocks remote requests until the exit is verified."),
    )
}

/// Renders the 100% local Aegis Start Page with built-in search engine selector & shortcuts.
pub fn render_start_page_html(
    space_name: &str,
    shield_count: usize,
    store: &AegisStore,
    dark_mode: bool,
    is_private: bool,
    exit_ip: &str,
) -> String {
    let lang = store.ui_language;
    let copy = |zh, en| text(lang, zh, en);
    let heading = if is_private { copy("Aegis 无痕模式", "Aegis Private Browsing") } else { "Aegis" };
    let safe_ip = escape_html(if exit_ip.trim().is_empty() { copy("当前空间出口", "Current space’s exit") } else { exit_ip.trim() });
    let space = escape_html(space_name);
    let shield = copy("隔离护盾", "Isolation shield");
    let meta_text = if is_private {
        let label = copy("无痕窗口 · 共用出口", "Private window · Shared exit");
        format!("{label}: {space} ({safe_ip}) · {shield} {shield_count}/6")
    } else {
        let label = copy("当前空间", "Current space");
        let local = copy("无云端搜索建议", "No cloud search suggestions");
        format!("{label}: {space} · {shield} {shield_count}/6 · {local}")
    };
    let private_banner = if is_private {
        let shared = match lang {
            UiLanguage::ZhCn => format!("与当前空间共用出口 IP（{safe_ip}）"),
            UiLanguage::En => format!("Shares the current space’s exit IP ({safe_ip})"),
        };
        let note = copy("无痕窗口不会使用常规窗口的登录状态。关闭后清除该无痕窗口的浏览数据。",
                        "This window uses a separate sign-in session. Its browsing data is cleared when it closes.");
        format!(r#"<div class="notice"><strong>{shared}</strong> · {note}</div>"#)
    } else {
        String::new()
    };
    let mut fav_html = String::new();
    for fav in &store.favorites {
        fav_html.push_str(&format!(
            r#"<button class="tile" data-url="{url}" onclick="send({{cmd:'navigate',input:this.dataset.url}})">
                <div class="tile-title">{title}</div>
                <div class="tile-sub">{url_text}</div>
            </button>"#,
            url = escape_html(&fav.url),
            title = escape_html(&fav.title),
            url_text = escape_html(
                fav.url
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .trim_end_matches('/')
            ),
        ));
    }

    format!(
        r#"<!doctype html>
<html lang="{lang_id}" data-theme="{theme}">
<head>
<meta charset="utf-8" />
<title>Aegis — {new_tab}</title>
<style>
  :root {{
    --bg: #f6f4ef;
    --card: #ffffff;
    --border: rgba(24, 24, 27, 0.09);
    --text: #1b1a17;
    --muted: #6c685f;
    --accent: #c46b2d;
  }}
  [data-theme="dark"] {{
    --bg: #17181b;
    --card: #222429;
    --border: rgba(255, 255, 255, 0.10);
    --text: #f2f1ed;
    --muted: #9ca0aa;
    --accent: #e28d4f;
  }}
  * {{ box-sizing: border-box; margin: 0; padding: 0; }}
  body {{
    font-family: "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", sans-serif;
    background: var(--bg);
    color: var(--text);
    min-height: 100vh;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 32px 20px;
  }}
  .brand {{ text-align: center; margin-bottom: 24px; }}
  .brand h1 {{ font-size: 28px; letter-spacing: 0.04em; margin-bottom: 6px; }}
  .brand .meta {{ font-size: 13px; color: var(--muted); }}
  .search-box {{
    width: 100%;
    max-width: 580px;
    background: var(--card);
    border: 1px solid var(--border);
    border-radius: 14px;
    display: flex;
    align-items: center;
    padding: 6px 10px;
    gap: 8px;
    margin-bottom: 28px;
  }}
  .search-box select {{
    border: none;
    background: transparent;
    color: var(--muted);
    font-size: 12.5px;
    font-weight: 600;
    outline: none;
  }}
  .search-box input {{
    flex: 1;
    height: 36px;
    border: none;
    outline: none;
    background: transparent;
    color: var(--text);
    font-size: 14px;
  }}
  .tiles {{
    width: 100%;
    max-width: 580px;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(150px, 1fr));
    gap: 10px;
  }}
  .tile {{
    text-align: left;
    padding: 14px;
    border-radius: 12px;
    background: var(--card);
    border: 1px solid var(--border);
    color: var(--text);
    cursor: pointer;
  }}
  .tile:hover {{ border-color: var(--accent); }}
  .tile-title {{ font-size: 13.5px; font-weight: 600; margin-bottom: 4px; }}
  .tile-sub {{ font-size: 11.5px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
  .notice {{ width: 100%; max-width: 580px; margin-bottom: 20px; padding: 12px 14px; border-radius: 12px; background: rgba(196, 107, 45, 0.10); border: 1px solid rgba(196, 107, 45, 0.28); font-size: 12px; line-height: 1.6; color: var(--text); }}
</style>
</head>
<body>
  <div class="brand">
    <h1>{heading}</h1>
    <div class="meta">{meta_text}</div>
  </div>
  {private_banner}
  <div class="search-box">
    <select id="engine-sel" aria-label="{engine_label}">{engines}</select>
    <input id="q" type="text" autofocus placeholder="{placeholder}" />
  </div>
  <div class="tiles">{favs}</div>
<script>
  function send(msg) {{
    if (window.chrome && window.chrome.webview) {{
      window.chrome.webview.postMessage(msg);
    }}
  }}
  document.getElementById('engine-sel').onchange = e => send({{ cmd: 'set_search_engine', engine: e.target.value }});
  document.getElementById('q').addEventListener('keydown', e => {{
    if (e.key === 'Enter' && e.target.value.trim()) {{
      send({{ cmd: 'navigate', input: e.target.value }});
    }}
  }});
</script>
</body>
</html>"#,
        lang_id = lang.id(),
        theme = theme(dark_mode),
        new_tab = copy(NEW_TAB[0], NEW_TAB[1]),
        heading = heading,
        meta_text = meta_text,
        private_banner = private_banner,
        engines = search_engine_options(store.search_engine),
        engine_label = copy("搜索引擎", "Search engine"),
        placeholder = copy(SEARCH_PLACEHOLDER[0], SEARCH_PLACEHOLDER[1]),
        favs = fav_html
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_self_contained_chrome_interception_and_start_page_without_external_scripts() {
        let chrome = render_chrome_html(false);
        assert!(chrome.contains("__aegisUpdate"));
        assert!(!chrome.contains("<script src"));

        let intercept = render_interception_html(
            "已暂停访问",
            "检测到出口 IP 漂移，已自动断网保护",
            false,
            true,
            UiLanguage::ZhCn,
        );
        assert!(intercept.contains("重新检测"));
        assert!(intercept.contains("打开主控台"));
        assert!(!intercept.contains("<script src"));

        let start = render_start_page_html(
            "主力空间",
            6,
            &AegisStore::new_default(),
            false,
            false,
            "198.51.100.7",
        );
        assert!(start.contains("Claude.ai"));
        assert!(start.contains("Console"));
        assert!(start.contains("Docs"));
        assert!(start.contains("Billing"));
        assert!(start.contains("Status"));
        assert!(!start.contains("<script src"));

        let private_start = render_start_page_html(
            "主力空间",
            6,
            &AegisStore::new_default(),
            true,
            true,
            "198.51.100.7",
        );
        assert!(private_start.contains("Aegis 无痕模式"));
        assert!(private_start.contains("共用出口 IP（198.51.100.7）"));
        assert!(!private_start.contains("<script src"));
    }

    #[test]
    fn parses_chrome_bridge_commands() {
        let parsed: ChromeCommand =
            serde_json::from_str(r#"{"cmd":"navigate","input":"https://claude.ai"}"#).expect("nav");
        assert!(matches!(parsed, ChromeCommand::Navigate { .. }));
        let priv_cmd: ChromeCommand =
            serde_json::from_str(r#"{"cmd":"new_private_window"}"#).expect("private");
        assert!(matches!(priv_cmd, ChromeCommand::NewPrivateWindow));
        let find: ChromeCommand =
            serde_json::from_str(r#"{"cmd":"find","query":"claude","backwards":false}"#)
                .expect("find");
        assert!(matches!(find, ChromeCommand::Find { .. }));
    }
}
