//! Stable, context-scoped feature contracts. Permissions and layout stay live
//! at their own API boundaries, never in a supports lookup.

use crate::i18n::js_internal_error;
use lxapp::LxApp;
use rong::{HostError, JSContext, JSContextService, JSFunc, JSObject, JSResult, Promise};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock, Weak};

#[derive(Debug, Deserialize)]
struct FeatureEntry {
    key: String,
    #[serde(default)]
    requires: Vec<String>,
    predicate: Predicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
enum Predicate {
    Always,
    Terminal,
    WindowsOs,
    Autostart,
    Notifications,
    Banner,
    WebView,
    Browser,
    Proxy,
    SelfUpdate,
    AppUse,
    ComputerUse,
    BrowserUse,
    MediaCapture,
    Window,
    FullChrome,
    Tray,
    Badge,
    SensorAccelerometer,
    SensorGyroscope,
    SensorCompass,
    SensorMotion,
    SensorShake,
    Haptics,
    PermissionLocation,
    PermissionCamera,
    PermissionPhotos,
    PermissionMicrophone,
    PickDirectory,
    PickCamera,
    SaveToLibrary,
    Automation,
    Audio,
    AudioRecord,
    AudioEarpiece,
    AudioProximity,
    AppSheet,
}

fn registry() -> &'static Result<Vec<FeatureEntry>, String> {
    static REGISTRY: OnceLock<Result<Vec<FeatureEntry>, String>> = OnceLock::new();
    REGISTRY.get_or_init(|| {
        let entries: Vec<FeatureEntry> = serde_json::from_str(include_str!("features.json"))
            .map_err(|error| error.to_string())?;
        // Validate every dependency, including branches unsupported on this OS.
        resolve(&entries, |_| true)?;
        Ok(entries)
    })
}

fn resolve(
    entries: &[FeatureEntry],
    evaluate: impl Fn(Predicate) -> bool,
) -> Result<BTreeSet<String>, String> {
    let mut index = BTreeMap::new();
    for entry in entries {
        if index.insert(entry.key.as_str(), entry).is_some() {
            return Err(format!("duplicate feature {}", entry.key));
        }
    }
    fn visit<'a>(
        key: &'a str,
        index: &BTreeMap<&'a str, &'a FeatureEntry>,
        visiting: &mut BTreeSet<&'a str>,
        resolved: &mut BTreeMap<&'a str, bool>,
        evaluate: &impl Fn(Predicate) -> bool,
    ) -> Result<bool, String> {
        if let Some(value) = resolved.get(key) {
            return Ok(*value);
        }
        let entry = index
            .get(key)
            .ok_or_else(|| format!("missing feature {key}"))?;
        if !visiting.insert(key) {
            return Err(format!("cyclic feature dependency at {key}"));
        }
        let mut supported = evaluate(entry.predicate);
        for dependency in &entry.requires {
            supported &= visit(dependency, index, visiting, resolved, evaluate)?;
        }
        visiting.remove(key);
        resolved.insert(key, supported);
        Ok(supported)
    }
    let mut resolved = BTreeMap::new();
    for key in index.keys() {
        visit(key, &index, &mut BTreeSet::new(), &mut resolved, &evaluate)?;
    }
    Ok(resolved
        .into_iter()
        .filter(|(_, yes)| *yes)
        .map(|(key, _)| key.to_string())
        .collect())
}

struct FeatureSnapshot {
    supported: BTreeSet<String>,
    app: Weak<LxApp>,
    context_id: String,
}

impl JSContextService for FeatureSnapshot {
    fn on_shutdown(&self) {
        if let Some(app) = self.app.upgrade() {
            app.remove_logic_feature_snapshot(&self.context_id);
        }
    }
}

/// Whether the host lets `app` record. Its registry grant is settled before its Logic starts.
fn records(app: &LxApp) -> bool {
    let granted = lxapp::LxAppSecurityPrivilege::new("microphone")
        .is_ok_and(|microphone| app.is_granted_security_privilege(&microphone));
    lingxia_host_config::capability::audio_record(&app.appid, granted)
}

/// Called before namespace injection and before any product Logic runs.
pub(crate) fn init(ctx: &JSContext) -> JSResult<()> {
    if ctx.get_service::<FeatureSnapshot>().is_some() {
        return Ok(());
    }
    let app = LxApp::from_ctx(ctx)?;
    #[cfg(feature = "terminal")]
    let focused = crate::terminal::owns_context(ctx)?;
    #[cfg(not(feature = "terminal"))]
    let focused = false;
    use lingxia_platform::sensors::Sensors;
    use lingxia_platform::traits::capabilities::{HostCapabilities, Os};
    use lingxia_platform::traits::prelude::*;
    let caps = app.platform.capabilities();
    let desktop = caps.desktop;
    let handheld = caps.handheld;
    let audio = (!focused)
        .then(|| crate::media::audio::device_capabilities(&app))
        .flatten();
    let entries = registry().as_ref().map_err(js_internal_error)?;
    let supported = resolve(entries, |predicate| {
        if focused && !matches!(predicate, Predicate::Terminal | Predicate::WindowsOs) {
            return false;
        }
        match predicate {
            Predicate::Always => true,
            // Whether the host has a terminal, not whether this is its settings runtime:
            // the Control app opens it.
            Predicate::Terminal => {
                cfg!(feature = "terminal")
                    && lingxia_host_config::capability::build::terminal()
                    && lingxia_host_config::terminal_enabled()
            }
            Predicate::WindowsOs => caps.os == Os::Windows,
            Predicate::Autostart => {
                lingxia_host_config::autostart_enabled() && desktop.is_some_and(|d| d.autostart)
            }
            Predicate::Notifications => lingxia_host_config::capability::notifications(),
            Predicate::Banner => desktop.is_some_and(|d| d.banner),
            Predicate::WebView => lingxia_host_config::capability::webview(),
            Predicate::Browser => lingxia_host_config::capability::browser(),
            Predicate::Proxy => lingxia_host_config::capability::proxy(),
            Predicate::SelfUpdate => lingxia_host_config::update::self_update_allowed(
                app.platform.installer().is_some(),
                app.platform.installed_from_store(),
            ),
            Predicate::AppUse => lingxia_host_config::capability::app_use(),
            Predicate::ComputerUse => lingxia_host_config::capability::computer_use(),
            Predicate::BrowserUse => lingxia_host_config::capability::browser_use(),
            Predicate::MediaCapture => lingxia_host_config::capability::media_capture(),
            Predicate::Window => crate::surface::window_placement_available(&caps),
            Predicate::FullChrome => desktop.is_some_and(|d| d.full_chrome),
            Predicate::Tray => desktop.is_some_and(|d| d.tray),
            Predicate::Badge => caps.badge.app_icon || caps.badge.tray,
            Predicate::SensorAccelerometer => app
                .platform
                .sensors()
                .supports(lingxia_platform::sensors::Kind::Accelerometer),
            Predicate::SensorGyroscope => app
                .platform
                .sensors()
                .supports(lingxia_platform::sensors::Kind::Gyroscope),
            Predicate::SensorCompass => app
                .platform
                .sensors()
                .supports(lingxia_platform::sensors::Kind::Compass),
            Predicate::SensorMotion => app
                .platform
                .sensors()
                .supports(lingxia_platform::sensors::Kind::Motion),
            Predicate::SensorShake => app
                .platform
                .sensors()
                .supports(lingxia_platform::sensors::Kind::Shake),
            Predicate::Haptics => handheld.is_some_and(|h| h.haptics),
            Predicate::PermissionLocation => caps.permissions.location,
            Predicate::PermissionCamera => caps.permissions.camera,
            Predicate::PermissionPhotos => caps.permissions.photos,
            Predicate::PermissionMicrophone => caps.permissions.microphone && records(&app),
            Predicate::PickDirectory => caps.pickers.directory,
            Predicate::PickCamera => caps.pickers.camera,
            Predicate::SaveToLibrary => handheld.is_some_and(|h| h.save_to_photo_library),
            Predicate::AppSheet => lxapp::host_class::presents_sheets(),
            Predicate::Automation => lingxia_host_config::capability::build::automation(),
            Predicate::Audio => audio.is_some(),
            Predicate::AudioRecord => records(&app),
            Predicate::AudioEarpiece => audio.is_some_and(|caps| caps.earpiece),
            Predicate::AudioProximity => audio.is_some_and(|caps| caps.proximity),
        }
    })
    .map_err(js_internal_error)?;
    let context_id = uuid::Uuid::new_v4().to_string();
    app.record_logic_feature_snapshot(context_id.clone(), supported.iter().cloned().collect());
    ctx.set_service(FeatureSnapshot {
        supported,
        app: Arc::downgrade(&app),
        context_id,
    });
    register_api(ctx)
}

pub(crate) fn exposes(ctx: &JSContext, key: &str) -> bool {
    ctx.get_service::<FeatureSnapshot>()
        .is_some_and(|snapshot| snapshot.supported.contains(key))
}

/// Members that return a value rather than a promise, so their stubs throw. Every stubbed
/// member is asynchronous today.
const SYNCHRONOUS: &[&str] = &[];

/// The members of `path` a stub stands in for: the gated routes one level
/// below it, so a stub lists exactly what the real namespace authorizes.
fn stub_members(path: &str) -> impl Iterator<Item = &'static str> + '_ {
    crate::authorization::LogicRoute::ALL
        .iter()
        .map(|route| route.name())
        .filter(move |name| {
            name.strip_prefix(path)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|member| !member.contains('.'))
        })
}

/// Without the automation build, `lx.automation` still exists and throws, as the real one is
/// synchronous; with it, the automation extension installs the real member.
pub(crate) fn unsupported_automation(ctx: &JSContext) -> JSResult<()> {
    if lingxia_host_config::capability::build::automation() {
        return Ok(());
    }
    let lx = ctx.global().get::<_, JSObject>("lx")?;
    let stub = JSFunc::new(ctx, || -> JSResult<()> {
        Err(HostError::new(
            rong::error::E_NOT_SUPPORTED,
            "automation is not part of this build",
        )
        .into())
    })?;
    lx.set("automation", stub)?;
    Ok(())
}

/// A well-formed call to a member of `feature` on a host without it: checked after the
/// arguments, so a broken call answers `E_INVALID_ARG` on every host.
pub(crate) fn require(ctx: &JSContext, feature: &'static str) -> JSResult<()> {
    if exposes(ctx, feature) {
        return Ok(());
    }
    Err(HostError::new(
        rong::error::E_NOT_SUPPORTED,
        format!("{feature} is not supported by this host; check lx.supports('{feature}') first"),
    )
    .into())
}

/// A capability namespace stays present without the capability: each member
/// at `path` fails with `E_NOT_SUPPORTED` naming `feature`, by throwing when
/// it is synchronous and by rejecting otherwise.
pub(crate) fn unsupported_namespace(
    ctx: &JSContext,
    parent: &JSObject,
    path: &'static str,
    feature: &'static str,
) -> JSResult<JSObject> {
    let namespace = JSObject::new(ctx);
    for full in stub_members(path) {
        let member = &full[path.len() + 1..];
        let message = format!(
            "{feature} is not supported by this host; check lx.supports('{feature}') first"
        );
        let error = move || HostError::new(rong::error::E_NOT_SUPPORTED, message.clone());
        let func = if SYNCHRONOUS.contains(&full) {
            JSFunc::new(ctx, move || -> JSResult<()> { Err(error().into()) })?
        } else {
            JSFunc::new(ctx, move |ctx: JSContext| -> JSResult<Promise> {
                let error = error();
                Promise::from_future(&ctx, None, async move { Err::<(), _>(error.into()) })
            })?
        };
        namespace.set(member, func.name(member)?)?;
    }
    let name = path.rsplit('.').next().unwrap_or(path);
    parent.set(name, namespace.clone())?;
    Ok(namespace)
}

/// Frozen feature support, not permission or current layout. Unknown strings
/// return false; non-strings throw TypeError. Required features also need an
/// appropriate lxapp.json minRuntime. Control-only members are not features:
/// ask `lx.app.info.role === 'control'`.
///
/// @example
/// ```ts
/// if (lx.supports('control.tray')) await lx.control.tray.update({ visible: true });
/// ```
fn supports(ctx: JSContext, feature: String) -> JSResult<bool> {
    Ok(exposes(&ctx, &feature))
}

rong::js_api! {
    fn register_api(ctx) {
        namespace Lx = ctx.global().get::<_, rong::JSObject>("lx")?;
        fn supports(ts_params = "feature: LxFeature", ts_return = "boolean") = supports;
    }
}

// The per-context freeze itself lives in FeatureSnapshot/ctx.set_service and is
// covered by the showcase API test, not from here.
#[cfg(test)]
mod tests {
    use super::*;

    fn entries(json: &str) -> Vec<FeatureEntry> {
        serde_json::from_str(json).unwrap()
    }

    /// Every stubbed namespace, with what the published declarations say each
    /// member returns: a stub lists the same members and fails the same way.
    #[test]
    fn stubs_match_the_published_members() {
        let api: serde_json::Value =
            serde_json::from_str(include_str!("../../../packages/lingxia-logic/api.json")).unwrap();
        let published: BTreeMap<&str, &str> = api["members"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|member| {
                matches!(
                    member["kind"].as_str(),
                    Some("function" | "event" | "watcher")
                )
            })
            .map(|member| {
                let returns = member["signatures"][0]["returns"].as_str().unwrap();
                (member["path"].as_str().unwrap(), returns)
            })
            .collect();
        for path in STUBBED.iter().filter(|path| !UNPUBLISHED.contains(path)) {
            let stubbed: BTreeSet<&str> = stub_members(path).collect();
            let expected: BTreeSet<&str> = published
                .keys()
                .copied()
                .filter(|name| {
                    name.strip_prefix(path)
                        .and_then(|rest| rest.strip_prefix('.'))
                        .is_some_and(|member| !member.contains('.'))
                })
                .collect();
            assert_eq!(stubbed, expected, "stub members of {path}");
            for name in stubbed {
                assert_eq!(
                    SYNCHRONOUS.contains(&name),
                    !published[name].starts_with("Promise<"),
                    "stub call kind of {name}"
                );
            }
        }
    }

    /// A stub lists a namespace's members from the route table, so a route compiled only on some
    /// platforms leaves that namespace empty on the others; every stubbed path must name a
    /// namespace in `STUBBED`.
    #[test]
    fn stubbed_namespaces_have_routes_on_every_platform() {
        for path in STUBBED {
            assert!(stub_members(path).next().is_some(), "{path} has no routes");
        }
        let routes = include_str!("authorization.rs");
        let start = routes.find("pub(crate) enum LogicRoute").unwrap();
        let end = start + routes[start..].find("];").unwrap();
        assert!(
            !routes[start..end].contains("cfg"),
            "LogicRoute and LogicRoute::ALL are the same on every platform"
        );
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut sources = vec![dir.clone()];
        while let Some(path) = sources.pop() {
            if path.is_dir() {
                sources.extend(std::fs::read_dir(&path).unwrap().map(|e| e.unwrap().path()));
                continue;
            }
            if path.extension().is_none_or(|ext| ext != "rs") || path.ends_with("capability.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for (at, _) in text.match_indices("unsupported_namespace(") {
                let call = &text[at..at + text[at..].find(")?").unwrap()];
                let Some(open) = call.find("\"lx.") else {
                    continue;
                };
                let named = &call[open + 1..open + 1 + call[open + 1..].find('"').unwrap()];
                assert!(
                    STUBBED.contains(&named),
                    "{} stubs {named}, not in STUBBED",
                    path.display()
                );
            }
        }
    }

    const STUBBED: &[&str] = &["lx.control.autostart", "lx.control.terminal.conpty"];

    /// Stubbed but not published: only the bundled Terminal Settings lxapp sees them.
    const UNPUBLISHED: &[&str] = &["lx.control.terminal.conpty"];

    #[test]
    fn registry_is_valid_and_dependencies_are_derived() {
        let entries = registry().as_ref().unwrap();
        let supported = resolve(entries, |predicate| predicate != Predicate::Window).unwrap();
        assert!(!supported.contains("nav.window.fullChrome"));
        assert!(supported.contains("host.notification"));
        let without_browser =
            resolve(entries, |predicate| predicate != Predicate::Browser).unwrap();
        assert!(!without_browser.contains("host.browser"));
        assert!(!without_browser.contains("nav.tab"));
        assert!(without_browser.contains("webview"));
        let without_webview =
            resolve(entries, |predicate| predicate != Predicate::WebView).unwrap();
        assert!(!without_webview.contains("webview"));
    }

    #[test]
    fn invalid_graphs_fail_even_when_unsupported() {
        for json in [
            r#"[{"key":"a","requires":[],"predicate":"Always"},{"key":"a","requires":[],"predicate":"Always"}]"#,
            r#"[{"key":"a","requires":["missing"],"predicate":"Always"}]"#,
            r#"[{"key":"a","requires":["b"],"predicate":"Always"},{"key":"b","requires":["a"],"predicate":"Always"}]"#,
        ] {
            assert!(resolve(&entries(json), |_| false).is_err());
        }
    }

    #[test]
    fn the_terminal_predicate_alone_answers_control_terminal() {
        let snapshot = resolve(registry().as_ref().unwrap(), |predicate| {
            predicate == Predicate::Terminal
        })
        .unwrap();
        assert_eq!(
            snapshot.into_iter().collect::<Vec<_>>(),
            vec!["control.terminal"]
        );
    }

    #[test]
    fn resolved_keys_are_sorted_and_exclude_unknown_features() {
        let all = resolve(registry().as_ref().unwrap(), |_| true).unwrap();
        let keys = all.iter().collect::<Vec<_>>();
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        assert!(!all.contains(""));
        assert!(!all.contains("future.feature"));
        for baseline in ["app.cache", "surface.main", "surface.float"] {
            assert!(!all.contains(baseline));
        }
        assert!(all.contains("nav.window"));
        assert!(all.contains("nav.window.fullChrome"));

        let without_window = resolve(registry().as_ref().unwrap(), |predicate| {
            predicate != Predicate::Window
        })
        .unwrap();
        assert!(!without_window.contains("nav.window"));
        assert!(!without_window.contains("nav.window.fullChrome"));
    }
}
