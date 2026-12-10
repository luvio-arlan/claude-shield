//! `Aegis.exe` — Ultra-lightweight Native Win32 + WebView2 Isolated Browser for Claude Shield.
//!
//! Pure logic modules (`cli`, `rules`, `core_client`, `guard`, `self_test`, `store`, `purge`,
//! `chrome_ui`, `engine`, `window`) compile on BOTH macOS and Windows for 100% cross-platform
//! unit testing and typechecking.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

pub mod chrome_ui;
pub mod cli;
pub mod core_client;
pub mod engine;
pub mod guard;
pub mod purge;
pub mod rules;
pub mod self_test;
mod settings_ui;
pub mod store;
pub mod tz_alias;
#[cfg(windows)]
pub mod win_guards;
#[cfg(windows)]
pub mod win_smoke;
#[cfg(windows)]
pub mod win_tabs;
#[cfg(windows)]
mod win_views;
pub mod window;

use crate::cli::{parse_args, LaunchMode};
use crate::purge::run_headless_purge;
use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = match parse_args(args) {
        Ok(m) => m,
        Err(err) => {
            let _ = writeln!(std::io::stderr(), "Aegis CLI error: {}", err);
            std::process::exit(2);
        }
    };

    match mode {
        LaunchMode::PurgeStore { store_uuid } => {
            let result = run_headless_purge(&store_uuid);
            if let Ok(json) = serde_json::to_string(&result) {
                let _ = writeln!(std::io::stdout(), "{}", json);
            }
            std::process::exit(if result.ok { 0 } else { 1 });
        }
        LaunchMode::SmokeTest {
            profile,
            url,
            settle_secs,
            private,
        } => {
            #[cfg(windows)]
            {
                let code = window::win_shell::run_smoke_test(profile, url, settle_secs, private);
                std::process::exit(code);
            }
            #[cfg(not(windows))]
            {
                let _ = (profile, url, settle_secs, private);
                let _ = writeln!(
                    std::io::stderr(),
                    "Aegis WebView2 GUI/smoke-test runtime requires Windows (non-Windows build is for unit testing & cross-check)."
                );
                std::process::exit(1);
            }
        }
        LaunchMode::SelfTest { tz } => {
            #[cfg(windows)]
            {
                let code = win_smoke::run_standalone_self_test(tz);
                std::process::exit(code);
            }
            #[cfg(not(windows))]
            {
                let _ = tz;
                let _ = writeln!(
                    std::io::stderr(),
                    "Aegis WebView2 self-test requires Windows."
                );
                std::process::exit(1);
            }
        }
        LaunchMode::Normal {
            profile,
            urls,
            private,
        } => {
            #[cfg(windows)]
            {
                let code = window::win_shell::run_browser(profile, urls, private);
                std::process::exit(code);
            }
            #[cfg(not(windows))]
            {
                let _ = (profile, urls, private);
                let _ = writeln!(
                    std::io::stderr(),
                    "Aegis native Win32 + WebView2 browser runs on Windows; use `cargo test` on macOS."
                );
                std::process::exit(1);
            }
        }
    }
}
