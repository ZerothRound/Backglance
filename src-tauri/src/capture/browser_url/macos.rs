//! macOS: read the foreground browser tab URL.
//!
//! - Safari & Chromium browsers (Chrome / Edge / Brave / Vivaldi / Opera / Arc / Chromium):
//!   run `/usr/bin/osascript -e <script>` (requires macOS Automation permission).
//! - Firefox & Gecko browsers (Firefox / Developer Edition / Nightly / ESR / Zen / LibreWolf /
//!   Waterfox / Floorp / Tor Browser): Firefox has no AppleScript scripting dictionary, so
//!   [`super::macos_ax::read_url_via_ax`] reads the URL via the macOS Accessibility API
//!   (`AXUIElement`, requires Accessibility permission).
//!
//! Failures (missing permission, no open window, unsupported browser) return `None`.

use std::process::Command;

use super::browsers::is_gecko_browser;
use super::url::normalize_url;
use crate::capture::focus::WindowInfo;

const OSASCRIPT: &str = "/usr/bin/osascript";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BrowserKind {
    Safari,
    Chromium,
    Gecko,
}

fn classify_browser(app_name: &str) -> Option<BrowserKind> {
    let lower = app_name.to_lowercase();
    if lower.contains("safari") {
        Some(BrowserKind::Safari)
    } else if is_chromium_macos(&lower) {
        Some(BrowserKind::Chromium)
    } else if is_gecko_browser(app_name) {
        Some(BrowserKind::Gecko)
    } else {
        None
    }
}

/// Synchronously reads the URL from the focused browser window on a background thread.
pub(super) fn read_url(window: &WindowInfo) -> Option<String> {
    match classify_browser(&window.app_name)? {
        BrowserKind::Gecko => super::macos_ax::read_url_via_ax(window),
        BrowserKind::Safari | BrowserKind::Chromium => {
            let script = build_script(&window.app_name)?;
            let output = Command::new(OSASCRIPT)
                .arg("-e")
                .arg(&script)
                .output()
                .ok()?;

            if !output.status.success() {
                return None;
            }

            let raw = String::from_utf8_lossy(&output.stdout);
            normalize_url(raw.trim())
        }
    }
}

/// Builds the AppleScript command for Safari or Chromium browsers. Returns `None` for Gecko or
/// non-browser apps.
fn build_script(app_name: &str) -> Option<String> {
    let lower = app_name.to_lowercase();

    match classify_browser(app_name)? {
        BrowserKind::Safari => {
            let target = if lower.contains("technology preview") {
                "Safari Technology Preview"
            } else {
                "Safari"
            };
            Some(format!(
                r#"tell application "{target}" to get URL of front document"#
            ))
        }
        BrowserKind::Chromium => Some(format!(
            r#"tell application "{}" to get URL of active tab of front window"#,
            escape_applescript(app_name)
        )),
        BrowserKind::Gecko => None,
    }
}

fn is_chromium_macos(lower: &str) -> bool {
    // Match short words (`edge` / `opera` / `arc`) on word boundaries so unrelated apps like
    // "Archive Utility" or "Ledger Live" never trigger macOS Automation prompts.
    lower.contains("chrome")
        || lower.contains("chromium")
        || lower.contains("brave")
        || lower.contains("vivaldi")
        || ["edge", "opera", "arc"]
            .iter()
            .any(|w| super::browsers::name_has_word(lower, w))
}

/// Escapes backslashes and double quotes for an AppleScript string literal.
fn escape_applescript(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chrome_脚本() {
        let s = build_script("Google Chrome").unwrap();
        assert!(s.contains(r#"tell application "Google Chrome""#));
        assert!(s.contains("active tab of front window"));
    }

    #[test]
    fn edge_脚本() {
        let s = build_script("Microsoft Edge").unwrap();
        assert!(s.contains(r#"tell application "Microsoft Edge""#));
    }

    #[test]
    fn brave_脚本() {
        let s = build_script("Brave Browser").unwrap();
        assert!(s.contains(r#"tell application "Brave Browser""#));
    }

    #[test]
    fn safari_脚本() {
        let s = build_script("Safari").unwrap();
        assert!(s.contains(r#"tell application "Safari""#));
        assert!(s.contains("front document"));
    }

    #[test]
    fn safari_tp_脚本() {
        let s = build_script("Safari Technology Preview").unwrap();
        assert!(s.contains(r#"tell application "Safari Technology Preview""#));
    }

    #[test]
    fn gecko_routes_to_ax_and_has_no_applescript() {
        for name in [
            "Firefox",
            "Firefox Developer Edition",
            "LibreWolf",
            "Zen",
            "Zen Browser",
            "Waterfox",
            "Floorp",
            "Tor Browser",
        ] {
            assert_eq!(classify_browser(name), Some(BrowserKind::Gecko), "{name}");
            assert!(
                build_script(name).is_none(),
                "{name} must not use AppleScript"
            );
        }
    }

    #[test]
    fn 转义引号() {
        assert_eq!(escape_applescript(r#"a"b"#), r#"a\"b"#);
        assert_eq!(escape_applescript(r"a\b"), r"a\\b");
    }

    #[test]
    fn 非浏览器返回_none() {
        assert_eq!(classify_browser("Slack"), None);
        assert_eq!(classify_browser("Code"), None);
        assert!(build_script("Slack").is_none());
        assert!(build_script("Code").is_none());
    }
}
