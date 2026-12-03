//! Local Settings panel and shared browser UI copy.

use crate::guard::{AegisGuardState, GuardPhase};
#[cfg(any(windows, test))]
use crate::store::AegisStore;
use crate::store::{SearchEngine, UiLanguage};

pub(crate) fn text(lang: UiLanguage, zh: &'static str, en: &'static str) -> &'static str {
    match lang {
        UiLanguage::ZhCn => zh,
        UiLanguage::En => en,
    }
}

pub(crate) fn guard_copy(guard: &AegisGuardState, lang: UiLanguage) -> (&'static str, String) {
    if lang == UiLanguage::ZhCn {
        if guard.is_ready() && !guard.can_load_remote() {
            return ("已暂停访问", "受保护的连接暂不可用。".into());
        }
        return (guard.status_title(), guard.status_detail());
    }
    let (title, detail) = match &guard.phase {
        GuardPhase::Preparing => (
            "Setting up protection",
            "Preparing the isolated browser and network checks…",
        ),
        GuardPhase::Verifying => (
            "Checking the network exit",
            "Pages will open after the exit and time zone are verified.",
        ),
        GuardPhase::Ready if guard.can_load_remote() => {
            return (
                "Protected",
                guard
                    .exit
                    .as_ref()
                    .map_or_else(|| "Exit verified".to_string(), |_| guard.status_detail()),
            );
        }
        GuardPhase::Ready => ("Access paused", "The protected connection is unavailable."),
        GuardPhase::Reconnecting(_) => (
            "Switching networks",
            "Remote access is paused until the network exit is verified.",
        ),
        GuardPhase::Paused(_) => (
            "Access paused",
            "The protected connection is unavailable. Check the Claude Shield console for details.",
        ),
        GuardPhase::ProfileChanged(_) => (
            "Identity space changed",
            "Restart Aegis to open the new space in its own isolated environment.",
        ),
        GuardPhase::NotConfigured(_) => (
            "Setup required",
            "Finish setting up protection in the Claude Shield console.",
        ),
    };
    (title, detail.to_string())
}

pub(crate) fn search_engine_options(engine: SearchEngine) -> String {
    SearchEngine::ALL
        .iter()
        .map(|&option| {
            let selected = if option == engine { " selected" } else { "" };
            format!(
                r#"<option value="{}"{selected}>{}</option>"#,
                option.id(),
                option.title()
            )
        })
        .collect()
}

pub(crate) fn toolbar_titles() -> String {
    serde_json::json!({
        "private-badge": ["无痕模式与当前空间共用出口 IP", "Private browsing shares this space’s exit IP"],
        "new-tab-btn": ["新建标签页 (Ctrl+T)", "New tab (Ctrl+T)"],
        "btn-back": ["后退", "Back"],
        "btn-fwd": ["前进", "Forward"],
        "btn-bookmark": ["本地书签", "Local bookmark"],
        "space-pill": ["当前身份空间", "Current identity space"],
        "btn-private": ["新建无痕窗口 (Ctrl+Shift+N)", "New private window (Ctrl+Shift+N)"],
        "btn-downloads": ["下载记录", "Downloads"],
        "btn-settings": ["设置 (Ctrl+,)", "Settings (Ctrl+,)"],
        "find-prev": ["上一个匹配项", "Previous match"],
        "find-next": ["下一个匹配项", "Next match"],
        "find-close": ["关闭查找", "Close find"],
    }).to_string()
}

pub(crate) fn theme(dark_mode: bool) -> &'static str {
    if dark_mode {
        "dark"
    } else {
        "light"
    }
}

pub(crate) const SEARCH_PLACEHOLDER: [&str; 2] =
    ["输入网址或本地搜索…", "Enter an address or search…"];
pub(crate) const NEW_TAB: [&str; 2] = ["新标签页", "New tab"];

#[cfg(any(windows, test))]
pub fn render_settings_html(store: &AegisStore, dark_mode: bool) -> String {
    let lang = store.ui_language;
    let copy = |zh, en| text(lang, zh, en);
    let (zh_selected, en_selected) = match lang {
        UiLanguage::ZhCn => (" selected", ""),
        UiLanguage::En => ("", " selected"),
    };
    let disabled = if store.is_read_only() {
        " disabled"
    } else {
        ""
    };
    let local_note = if store.is_read_only() {
        copy("无痕窗口内无法清除常规窗口的历史记录或修改已保存的偏好。搜索引擎仅在此窗口生效。",
             "Private windows can’t clear regular browsing history or change saved preferences. Search engine changes apply only to this window.")
    } else {
        copy("恢复默认快捷方式会替换此空间的自定义快捷方式。清除操作仅移除此空间的本地浏览历史。",
             "Restoring defaults replaces custom shortcuts. Clearing history removes only this space’s local browsing history.")
    };
    format!(r#"<!doctype html>
<html lang="{lang_id}" data-theme="{theme_attr}">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width,initial-scale=1" />
<title>{title} — Aegis</title>
<style>
  :root {{ color-scheme: light; --bg: #f6f4ef; --card: #fff; --text: #1b1a17; --muted: #6c685f; --border: #dedad1; --accent: #a45124; }}
  [data-theme="dark"] {{ color-scheme: dark; --bg: #17181b; --card: #222429; --text: #f2f1ed; --muted: #9ca0aa; --border: #42444b; --accent: #e28d4f; }}
  * {{ box-sizing: border-box; }}
  body {{ margin: 0; background: var(--bg); color: var(--text); font: 14px/1.55 "Segoe UI Variable", "Segoe UI", "Microsoft YaHei UI", sans-serif; }}
  main {{ max-width: 720px; margin: auto; padding: 24px 20px; }}
  header, .row, .actions {{ display: flex; flex-wrap: wrap; align-items: center; gap: 12px; }}
  header, .row {{ justify-content: space-between; }}
  section {{ margin-top: 12px; padding: 16px; border: 1px solid var(--border); border-radius: 14px; background: var(--card); }}
  h1, h2, p, dl, dd {{ margin: 0; }}
  h1 {{ font-size: 24px; }}
  h2 {{ font-size: 15px; margin-bottom: 8px; }}
  p, dd {{ color: var(--muted); }}
  p, .actions {{ margin-top: 8px; }}
  dt {{ font-weight: 600; }}
  dd {{ margin-bottom: 8px; overflow-wrap: anywhere; }}
  button, select {{ font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--border); border-radius: 8px; padding: 6px 12px; }}
  button:not(:disabled), select:not(:disabled) {{ cursor: pointer; }}
  button:disabled, select:disabled {{ color: var(--muted); }}
  :focus-visible {{ outline: 2px solid var(--accent); outline-offset: 2px; }}
</style>
</head>
<body>
<main>
  <header><h1>{title}</h1><button type="button" onclick="send({{cmd:'toggle_settings'}})">{close}</button></header>
  <section>
    <div class="row"><label for="ui-language">{ui_language}</label>
      <select id="ui-language" aria-describedby="language-note" onchange="send({{cmd:'set_ui_language',language:this.value}})"{disabled}>
        <option value="zh-CN"{zh_selected}>简体中文</option><option value="en"{en_selected}>English</option>
      </select>
    </div>
    <p id="language-note">{language_note}</p>
  </section>
  <section class="row"><label for="search-engine">{engine}</label>
    <select id="search-engine" onchange="send({{cmd:'set_search_engine',engine:this.value}})">{engines}</select>
  </section>
  <section>
    <h2>{local_data}</h2>
    <p id="local-note">{local_note}</p>
    <div class="actions">
      <button type="button" id="restore-favorites" onclick="send({{cmd:'restore_default_favorites'}})"{disabled}>{restore}</button>
      <button type="button" id="clear-history" onclick="send({{cmd:'clear_history'}})"{disabled}>{clear}</button>
    </div>
  </section>
  <section>
    <h2>{locked}</h2>
    <dl>
      <dt>{web_language}</dt><dd>English (US)</dd>
      <dt>WebRTC</dt><dd><code>disable_non_proxied_udp</code> + {stun}</dd>
      <dt>{proxy}</dt><dd>{proxy_note}</dd>
      <dt>{blocker}</dt><dd>{blocker_note}</dd>
    </dl>
  </section>
</main>
<script>
  function send(msg) {{ window.chrome?.webview?.postMessage(msg); }}
</script>
</body>
</html>"#,
        lang_id = lang.id(),
        theme_attr = theme(dark_mode),
        title = copy("设置", "Settings"),
        close = copy("关闭", "Close"),
        ui_language = copy("界面语言", "UI Language"),
        language_note = copy(
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。",
            "Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment.",
        ),
        engine = copy("默认搜索引擎", "Default Search Engine"),
        engines = search_engine_options(store.search_engine),
        local_data = copy("起始页与本地数据", "Start Page &amp; Local Data"),
        restore = copy("恢复默认快捷方式", "Restore Default Shortcuts"),
        clear = copy("清除本地历史记录", "Clear Local History"),
        locked = copy("已锁定的内核保护", "Locked Engine Protection"),
        web_language = copy("网页内核语言", "Web Engine Language"),
        stun = copy("Windows 防火墙拦截 STUN", "WFP STUN Block"),
        proxy = copy("0ms 断线保护", "0ms Fail-Closed Proxy Gate"),
        proxy_note = copy("出口未验证时禁止联网。", "Blocks remote connections when the exit is unverified."),
        blocker = copy("拦截本地端口扫描和跟踪器", "Local Port Scan &amp; Tracker Block"),
        blocker_note = copy("拦截相关网页请求。", "Blocks matching web requests."),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chrome_ui::{render_interception_html, render_start_page_html, ChromeCommand};

    #[test]
    fn settings_render_both_languages_with_the_engine_lock_notice() {
        let mut store = AegisStore::new_default();
        let zh = render_settings_html(&store, false);
        assert!(zh.contains(r#"lang="zh-CN" data-theme="light""#));
        assert!(zh.contains(
            "仅切换浏览器界面显示语言，网页内核始终锁定 English (US)，不会影响防关联环境。"
        ));
        store.ui_language = UiLanguage::En;
        store.search_engine = SearchEngine::Bing;
        let en = render_settings_html(&store, true);
        assert!(en.contains(r#"lang="en" data-theme="dark""#));
        assert!(en.contains("Changes browser UI text only. The web engine stays locked to English (US) to protect your isolated environment."));
        assert!(en.contains(r#"<option value="bing" selected>Bing</option>"#));
        assert!(en.contains("disable_non_proxied_udp"));
        assert!(!en.contains("<script src"));
        let cmd = ChromeCommand::SetUiLanguage {
            language: store.ui_language.id().into(),
        };
        assert_eq!(
            serde_json::to_value(cmd).unwrap(),
            serde_json::json!({"cmd":"set_ui_language","language":"en"})
        );
    }

    #[test]
    fn private_settings_disable_history_clear() {
        let mut store = AegisStore::new_default();
        let button = r#"id="clear-history" onclick="send({cmd:'clear_history'})" disabled"#;
        assert!(!render_settings_html(&store, false).contains(button));
        store.set_read_only(true);
        assert!(render_settings_html(&store, false).contains(button));
    }

    #[test]
    fn english_applies_to_the_start_page_and_interception_copy() {
        let mut store = AegisStore::new_default();
        store.ui_language = UiLanguage::En;
        let start = render_start_page_html("Test", 0, &store, false, false, "");
        assert!(start.contains("Aegis — New tab"));
        assert!(start.contains(SEARCH_PLACEHOLDER[1]));

        let mut guard = AegisGuardState::new();
        guard.pause("安全通道不可用");
        let (title, detail) = guard_copy(&guard, store.ui_language);
        let interception =
            render_interception_html(title, &detail, false, false, store.ui_language);
        assert!(interception.contains("<h1>Access paused</h1>"));
        assert!(interception.contains("Check again"));
        assert!(!interception.contains("安全通道不可用"));
    }
}
