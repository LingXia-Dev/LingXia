use crate::error;
use crate::info;
use crate::lxapp::LxApp;

impl LxApp {
    /// Emitted ahead of everything else injected into `<head>`, so the parser
    /// settles on UTF-8 while it is still sniffing for an encoding.
    const CHARSET_META: &'static str = r#"<meta charset="utf-8" />"#;

    /// Generate processed HTML content for a page
    ///
    /// This reads the HTML file. If it cannot be read, returns a 404 page.
    ///
    /// # Arguments
    /// * `path` - The page path (e.g., "pages/home/index.html")
    /// * `bridge_nonce` - Optional per-page nonce used for bridge wiring validation
    ///
    /// # Returns
    /// * `Vec<u8>` - Processed HTML content or 404 page
    pub fn generate_page_html(&self, path: &str, bridge_nonce: Option<&str>) -> Vec<u8> {
        // Try to read the file
        let data = match self.read_bytes(path) {
            Ok(data) => data,
            Err(e) => {
                error!(
                    "Failed to read page HTML: {} (root: {}) => {}",
                    path,
                    self.lxapp_dir.display(),
                    e
                )
                .with_appid(self.appid.clone());
                return self.get_404_page(path, bridge_nonce);
            }
        };

        let mut injected_data = self.inject_content_security_policy(&data);
        let content_lang = self.page_content_language(path, &super::display_language());
        injected_data =
            self.inject_bridge_config_for_language(&injected_data, bridge_nonce, &content_lang);
        injected_data = self.inject_role_style(&injected_data, path);

        // Inject global css if it exists (from plugin root for plugin pages, else host root)
        let css_path = if let Some((plugin_id, _)) = crate::plugin::parse_plugin_page_path(path) {
            crate::plugin::build_plugin_page_path(&plugin_id, "lxapp.css")
        } else {
            "lxapp.css".to_string()
        };
        if let Ok(app_css_data) = self.read_bytes(&css_path) {
            info!("Injecting global app.css").with_appid(self.appid.clone());
            injected_data = self
                .inject_css(&injected_data, &app_css_data, path)
                .unwrap_or_else(|e| {
                    error!("Failed to inject global CSS: {}, skipping", e)
                        .with_appid(self.appid.clone());
                    injected_data
                });
        }

        // The page script is the stable `./view.js` alias. WebView2 keeps that
        // module, so a dev reload would paint the previous bundle. A new query
        // is a different request; the scheme also sends `Cache-Control: no-store`.
        if let Some(src) = self.dev_view_script_src(path) {
            injected_data = rewrite_dev_view_script(&injected_data, &src);
        }

        injected_data
    }

    /// `./view.js?lxdev=<mtime>` while this app is served from a dev bundle.
    fn dev_view_script_src(&self, page_path: &str) -> Option<String> {
        let root = self.dev_bundle_root()?;
        let dir = std::path::Path::new(page_path).parent()?;
        let view = root.join(dir).join("view.js");
        let modified = std::fs::metadata(&view).ok()?.modified().ok()?;
        let millis = modified
            .duration_since(std::time::UNIX_EPOCH)
            .ok()?
            .as_millis();
        Some(format!("./view.js?lxdev={millis}"))
    }

    /// Get 404 page content with path injection
    fn get_404_page(&self, failed_path: &str, bridge_nonce: Option<&str>) -> Vec<u8> {
        let escaped_path = escape_js_string(failed_path);
        let bridge_script = build_bridge_config_script(
            bridge_nonce,
            Some(&self.content_language(&super::display_language())),
        );
        let csp_meta = self.content_security_policy_meta();
        let html = format!(
            r#"<!DOCTYPE html>
<html>
  <head>
    <meta charset="UTF-8" />
    {}
    <title>404</title>
  </head>
  <body>
    {}
    <script>
      window.__LX_RUNTIME_CONFIG = {{
        error: {{ failedPath: "{}", reason: "not_found" }}
      }};
    </script>
    <script src="lx://assets/bridge-runtime.js"></script>
  </body>
</html>"#,
            csp_meta, bridge_script, escaped_path
        );
        html.into_bytes()
    }

    fn inject_content_security_policy(&self, html_data: &[u8]) -> Vec<u8> {
        let html_str = String::from_utf8_lossy(html_data);
        let html_str = strip_content_security_policy_meta(&html_str);
        let meta = self.content_security_policy_meta();

        if let Some(head_pos) = find_ascii_case_insensitive(&html_str, "<head")
            && let Some(head_end) = html_str[head_pos..].find('>')
        {
            let insert_pos = head_pos + head_end + 1;
            let (before, after) = html_str.split_at(insert_pos);
            // Charset first. Everything injected here lands ahead of the page's
            // own `<meta charset>`, and the CSP plus the bridge config easily
            // exceed the prescan window the parser uses to find an encoding —
            // past it the parser falls back to a legacy default and every
            // non-ASCII character in the markup renders as mojibake.
            return format!("{}\n{}\n{}\n{}", before, Self::CHARSET_META, meta, after).into_bytes();
        }

        if let Some(html_pos) = find_ascii_case_insensitive(&html_str, "<html")
            && let Some(html_end) = html_str[html_pos..].find('>')
        {
            let insert_pos = html_pos + html_end + 1;
            let (before, after) = html_str.split_at(insert_pos);
            return format!(
                "{}\n<head>\n{}\n{}\n</head>\n{}",
                before,
                Self::CHARSET_META,
                meta,
                after
            )
            .into_bytes();
        }

        format!(
            "<head>\n{}\n{}\n</head>\n{}",
            Self::CHARSET_META,
            meta,
            html_str
        )
        .into_bytes()
    }

    fn content_security_policy_meta(&self) -> String {
        format!(
            r#"<meta http-equiv="Content-Security-Policy" content="{}">"#,
            escape_html_attr(&self.content_security_policy())
        )
    }

    fn content_security_policy(&self) -> String {
        build_content_security_policy()
    }

    fn inject_bridge_config_for_language(
        &self,
        html_data: &[u8],
        bridge_nonce: Option<&str>,
        content_language: &str,
    ) -> Vec<u8> {
        // Seed the page's adaptive context, so `useEnv()` has a
        // value from the first frame; the host pushes changes after that.
        let seed = super::surface::view_surface_context_seed(&self.appid);
        inject_bridge_config_into(
            html_data,
            bridge_nonce,
            seed.as_deref(),
            Some(content_language),
        )
    }

    /// The theme's `--lx-<role>` variables. At the end of `<head>`: the charset meta must stay
    /// within the first bytes the parser sniffs.
    fn inject_role_style(&self, html_data: &[u8], path: &str) -> Vec<u8> {
        let tag = self.role_style_tag(path);
        let html = String::from_utf8_lossy(html_data);
        let (before, after) = html.split_at(role_style_position(&html));
        format!("{before}{tag}{after}").into_bytes()
    }

    /// Inject CSS into HTML content
    fn inject_css(
        &self,
        html_data: &[u8],
        css_data: &[u8],
        path: &str,
    ) -> Result<Vec<u8>, lingxia_error::Error> {
        // Convert CSS content to string
        let css_content = String::from_utf8_lossy(css_data);
        let style_tag = format!("<style>\n{}\n</style>", css_content);

        // Convert HTML content to string
        let html_str = String::from_utf8_lossy(html_data);

        // Try to insert before </head> tag (preferred location for styles)
        if let Some(head_pos) = find_ascii_case_insensitive(&html_str, "</head>") {
            let (before, after) = html_str.split_at(head_pos);
            info!("Injected CSS before </head> in {}", path).with_appid(self.appid.clone());
            return Ok(format!("{}{}{}", before, style_tag, after).into_bytes());
        }
        // If no </head> tag, try to insert at the beginning of <body> tag
        else if let Some(body_pos) = find_ascii_case_insensitive(&html_str, "<body") {
            if let Some(body_end) = html_str[body_pos..].find('>') {
                let insert_pos = body_pos + body_end + 1;
                let (before, after) = html_str.split_at(insert_pos);
                info!("Injected CSS after <body> in {}", path).with_appid(self.appid.clone());
                return Ok(format!("{}{}{}", before, style_tag, after).into_bytes());
            }
        }
        // If neither tag is found, insert at the beginning of the HTML
        else {
            info!("Injected CSS at beginning of HTML in {} (fallback)", path)
                .with_appid(self.appid.clone());
            return Ok(format!("{}{}", style_tag, html_str).into_bytes());
        }

        // If all injection attempts failed, return the original data
        error!("CSS injection failed for {}, returning original HTML", path)
            .with_appid(self.appid.clone());
        Ok(html_data.to_vec())
    }
}

fn inject_bridge_config_into(
    html_data: &[u8],
    bridge_nonce: Option<&str>,
    extra_config: Option<&str>,
    content_language: Option<&str>,
) -> Vec<u8> {
    let html_str = String::from_utf8_lossy(html_data);
    let mut script_tag = build_bridge_config_script(bridge_nonce, content_language);
    if let Some(extra) = extra_config {
        script_tag.push_str(extra);
    }

    // The config must run before the bridge runtime reads it.
    if let Some(script_start) = find_bridge_runtime_script_start(&html_str) {
        let (before, after) = html_str.split_at(script_start);
        return format!("{}\n{}\n{}", before, script_tag, after).into_bytes();
    }
    if let Some(head_pos) = find_ascii_case_insensitive(&html_str, "</head>") {
        let (before, after) = html_str.split_at(head_pos);
        return format!("{}{}\n{}", before, script_tag, after).into_bytes();
    }
    if let Some(body_pos) = find_ascii_case_insensitive(&html_str, "<body")
        && let Some(body_end) = html_str[body_pos..].find('>')
    {
        let insert_pos = body_pos + body_end + 1;
        let (before, after) = html_str.split_at(insert_pos);
        return format!("{}{}\n{}", before, script_tag, after).into_bytes();
    }

    format!("{}\n{}", script_tag, html_str).into_bytes()
}

/// The bridge-runtime tag the build pipeline emits.
const BRIDGE_RUNTIME_TAG: &str = r#"<script src="lx://assets/bridge-runtime.js">"#;

/// Locate the structured bridge-runtime element emitted by the build
/// pipeline. This is intentionally a small HTML tokenizer rather than a
/// substring search: comments, attributes, and raw script/style text can all
/// contain a convincing-looking literal which the browser will not execute.
fn find_bridge_runtime_script_start(html: &str) -> Option<usize> {
    let mut cursor = 0;
    while let Some(relative) = html[cursor..].find('<') {
        let start = cursor + relative;
        let remaining = &html[start..];
        if remaining.starts_with("<!--") {
            let end = remaining.find("-->")?;
            cursor = start + end + 3;
            continue;
        }

        let tag_end_relative = remaining.find('>')?;
        let tag_end = start + tag_end_relative;
        let opener = &html[start..=tag_end];
        if opener == BRIDGE_RUNTIME_TAG {
            return Some(start);
        }

        // HTML parses script and style contents as raw text. Skip them as a
        // browser would, so a literal tag in a string cannot be used as an
        // injection point.
        if opener
            .as_bytes()
            .get(..7)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"<script"))
            || opener
                .as_bytes()
                .get(..6)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"<style"))
        {
            let closing = if opener
                .as_bytes()
                .get(..7)
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"<script"))
            {
                "</script"
            } else {
                "</style"
            };
            let closing_relative = find_ascii_case_insensitive(&html[tag_end + 1..], closing)?;
            let closing_start = tag_end + 1 + closing_relative;
            let closing_end = html[closing_start..].find('>')? + closing_start;
            cursor = closing_end + 1;
        } else {
            cursor = tag_end + 1;
        }
    }
    None
}

fn build_content_security_policy() -> String {
    [
        "default-src 'self' lx: lingxia:".to_string(),
        // View passive content (images, media) loads over any https origin;
        // active network (connect, script, worker, frame) stays closed and
        // Logic network is gated by the hosts granted to the lxapp.
        "img-src 'self' lx: lingxia: data: blob: https:".to_string(),
        "media-src 'self' lx: lingxia: data: blob: https:".to_string(),
        build_connect_src_policy(),
        "script-src 'self' lx: lingxia: 'unsafe-inline'".to_string(),
        "style-src 'self' lx: lingxia: 'unsafe-inline'".to_string(),
        "font-src 'self' lx: lingxia: data:".to_string(),
        "worker-src 'none'".to_string(),
        "child-src 'none'".to_string(),
        "frame-src 'none'".to_string(),
        "object-src 'none'".to_string(),
        "base-uri 'none'".to_string(),
        "form-action 'none'".to_string(),
    ]
    .join("; ")
}

fn build_connect_src_policy() -> String {
    #[cfg(all(feature = "webview", any(target_os = "ios", target_os = "macos")))]
    {
        format!(
            "connect-src {}",
            lingxia_webview::platform::apple::BRIDGE_DOWNSTREAM_CSP_SOURCE
        )
    }

    #[cfg(not(all(feature = "webview", any(target_os = "ios", target_os = "macos"))))]
    {
        "connect-src 'none'".to_string()
    }
}

fn build_bridge_config_script(
    bridge_nonce: Option<&str>,
    content_language: Option<&str>,
) -> String {
    let bridge_os = lingxia_platform::os_id();
    let display_language = escape_js_string(&super::display_language());
    let content_kv = content_language.map_or_else(String::new, |language| {
        format!(r#",contentLanguage:"{}""#, escape_js_string(language))
    });

    #[cfg(all(feature = "webview", any(target_os = "ios", target_os = "macos")))]
    let apple_downstream_url = Some(escape_js_string(
        lingxia_webview::platform::apple::BRIDGE_DOWNSTREAM_URL,
    ));
    #[cfg(not(all(feature = "webview", any(target_os = "ios", target_os = "macos"))))]
    let apple_downstream_url: Option<String> = None;
    let apple_downstream_kv = match apple_downstream_url {
        Some(url) if !url.is_empty() => format!(r#",appleDownstreamURL:"{}""#, url),
        _ => String::new(),
    };

    let nonce_json = bridge_nonce.map(escape_js_string);
    let nonce_kv = match nonce_json {
        Some(nonce) if !nonce.is_empty() => format!(r#",nonce:"{}""#, nonce),
        _ => String::new(),
    };

    // Dev session = the `lingxia dev` runner (a devtool websocket is
    // configured). The bridge reads this to decide whether to surface its own
    // protocol/lifecycle trace: verbose in dev, quiet in shipped apps. Native
    // log capture forwards whatever the page emits, so this single flag governs
    // the framework's console noise across every platform.
    let dev_kv = if super::is_dev_session() {
        ",dev:true"
    } else {
        ""
    };

    // Runner marker: the bridge reads this to expose `platform.isRunner()` so
    // apps can hide Runner-unavailable surfaces (e.g. the terminal).
    let runner_kv = if super::is_runner() {
        ",runner:true"
    } else {
        ""
    };

    // Which kind of machine this is, mobile or desktop — the product
    // property a page branches on. Deliberately separate from `os` (which
    // names the actual system, and so the bridge transport) and from the
    // surface size class (which answers how much room there is): the runner
    // simulating a phone is still macOS, and a narrowed desktop window is
    // still a desktop.
    let host_class_kv = format!(
        r#",hostClass:"{}""#,
        super::host_class::host_class().as_str()
    );

    let generated_kv = format!(
        r#",displayLanguage:"{}"{}{}{}{}"#,
        display_language, content_kv, host_class_kv, nonce_kv, apple_downstream_kv
    );

    // Merge rather than overwrite so developer-provided config can coexist.
    format!(
        r#"<script>(function(){{var c=window.__LX_BRIDGE_CFG||{{}}; window.__LX_BRIDGE_CFG=Object.assign({{}},c,{{os:"{}"{}{}{}}});}})();</script>"#,
        bridge_os, generated_kv, dev_kv, runner_kv
    )
}

fn escape_js_string(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
        .replace('\t', "\\t")
}

fn escape_html_attr(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
}

fn strip_content_security_policy_meta(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut cursor = 0;

    while let Some(rel_start) = find_ascii_case_insensitive(&html[cursor..], "<meta") {
        let start = cursor + rel_start;
        let Some(rel_end) = html[start..].find('>') else {
            break;
        };
        let end = start + rel_end + 1;
        let meta = &html[start..end];
        let meta_lower = meta.to_ascii_lowercase();

        if meta_lower.contains("http-equiv") && meta_lower.contains("content-security-policy") {
            out.push_str(&html[cursor..start]);
        } else {
            out.push_str(&html[cursor..end]);
        }
        cursor = end;
    }

    out.push_str(&html[cursor..]);
    out
}

/// Where the role `<style>` goes: first in `<head>` (after a charset `<meta>`, which must stay
/// early), so a page stylesheet naming the same variables comes later and wins.
fn role_style_position(html: &str) -> usize {
    let Some(head) = find_ascii_case_insensitive(html, "<head").filter(|&at| {
        matches!(
            html.as_bytes().get(at + 5),
            Some(b'>' | b' ' | b'\t' | b'\n' | b'\r')
        )
    }) else {
        return 0;
    };
    let Some(head_open_end) = html[head..].find('>').map(|end| head + end + 1) else {
        return 0;
    };
    let head_end = find_ascii_case_insensitive(&html[head_open_end..], "</head")
        .map_or(html.len(), |end| head_open_end + end);
    let mut from = head_open_end;
    while let Some(meta) = find_ascii_case_insensitive(&html[from..head_end], "<meta") {
        let start = from + meta;
        let Some(end) = html[start..head_end].find('>').map(|end| start + end + 1) else {
            break;
        };
        if find_ascii_case_insensitive(&html[start..end], "charset").is_some() {
            return end;
        }
        from = end;
    }
    head_open_end
}

fn find_ascii_case_insensitive(haystack: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .as_bytes()
        .windows(needle.len())
        .position(|window| window.eq_ignore_ascii_case(needle))
}

/// The bundler keeps `./view.js` stable across rebuilds. A dev reload has to
/// change the request or WebView2 replays the module it already compiled.
fn rewrite_dev_view_script(html: &[u8], src: &str) -> Vec<u8> {
    String::from_utf8_lossy(html)
        .replace("src=\"./view.js\"", &format!("src=\"{src}\""))
        .into_bytes()
}

#[cfg(test)]
mod tests {
    use super::{
        BRIDGE_RUNTIME_TAG, build_content_security_policy, find_bridge_runtime_script_start,
        inject_bridge_config_into, rewrite_dev_view_script, role_style_position,
        strip_content_security_policy_meta,
    };

    #[test]
    fn the_role_style_goes_first_in_head_after_the_charset() {
        let html = r#"<!doctype html><html><head><meta charset="utf-8"><link rel=stylesheet href=a.css></head><body></body></html>"#;
        assert_eq!(
            &html[..role_style_position(html)],
            r#"<!doctype html><html><head><meta charset="utf-8">"#
        );
        let html = "<html><HEAD><title>t</title></head><header></header></html>";
        assert_eq!(&html[..role_style_position(html)], "<html><HEAD>");
        assert_eq!(role_style_position("<p>no head</p>"), 0);
    }

    #[test]
    fn csp_allows_all_https_images() {
        let csp = build_content_security_policy();

        assert!(csp.contains("img-src 'self' lx: lingxia: data: blob: https:"));
        #[cfg(any(target_os = "ios", target_os = "macos"))]
        assert!(csp.contains("connect-src lx-apple:"));
        #[cfg(not(any(target_os = "ios", target_os = "macos")))]
        assert!(csp.contains("connect-src 'none'"));
        assert!(csp.contains("frame-src 'none'"));
        assert!(csp.contains("object-src 'none'"));
        assert!(csp.contains("child-src 'none'"));
        assert!(csp.contains("worker-src 'none'"));
        assert!(csp.contains("base-uri 'none'"));
        assert!(csp.contains("form-action 'none'"));
        assert!(!csp.contains("default-src 'self' lx: data:"));
    }

    #[test]
    fn csp_allows_https_media() {
        let csp = build_content_security_policy();
        assert!(csp.contains("media-src 'self' lx: lingxia: data: blob: https:"));
        assert!(csp.contains("default-src 'self' lx: lingxia:"));
    }

    #[test]
    fn dev_reload_busts_the_stable_view_script() {
        let html = br#"<script type="module" crossorigin src="./view.js"></script>"#;
        let out = String::from_utf8(rewrite_dev_view_script(html, "./view.js?lxdev=5")).unwrap();
        assert_eq!(
            out,
            r#"<script type="module" crossorigin src="./view.js?lxdev=5"></script>"#
        );
    }

    #[test]
    fn strips_page_owned_csp_before_runtime_injection() {
        let html = r#"<html><head><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src *"><title>x</title></head></html>"#;
        let stripped = strip_content_security_policy_meta(html);

        assert!(stripped.contains(r#"<meta charset="utf-8">"#));
        assert!(
            !stripped
                .to_ascii_lowercase()
                .contains("content-security-policy")
        );
    }

    #[test]
    fn bridge_runtime_locator_ignores_fake_strings_before_the_real_script() {
        let html = r#"<SCRIPT>let fake='<script src="lx://assets/bridge-runtime.js">';</SCRIPT><STYLE>/* <script src="lx://assets/bridge-runtime.js"> */</STYLE><!-- <script src="lx://assets/bridge-runtime.js"> --><div title='<script src="lx://assets/bridge-runtime.js">'></div><script data-src="lx://assets/bridge-runtime.js"></script><script src="lx://assets/bridge-runtime.js"></script>"#;
        let start = find_bridge_runtime_script_start(html).unwrap();
        assert_eq!(start, html.rfind(BRIDGE_RUNTIME_TAG).unwrap());
        assert!(find_bridge_runtime_script_start("<html><head></head></html>").is_none());
        assert_eq!(
            find_bridge_runtime_script_start(
                r#"<script src="lx://assets/bridge-runtime.js"></script>"#
            ),
            Some(0)
        );
    }

    #[test]
    fn bridge_config_precedes_the_runtime_script() {
        let ordinary = inject_bridge_config_into(
            b"<html><head><script src=\"lx://assets/bridge-runtime.js\"></script></head></html>",
            None,
            None,
            None,
        );
        let ordinary = String::from_utf8(ordinary).unwrap();
        assert!(
            ordinary.find("__LX_BRIDGE_CFG").unwrap() < ordinary.find(BRIDGE_RUNTIME_TAG).unwrap()
        );
    }
}
