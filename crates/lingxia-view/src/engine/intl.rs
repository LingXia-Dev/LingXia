//! `Intl` in View isolates. Where the engine has none (QuickJS, JSVM), rong's ECMA-402 over the
//! locale data every such host embeds, with its defaults on the page's language. JavaScriptCore
//! keeps its own, whose defaults follow the system.
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
use rong::intl::{HourCycle, IntlData, IntlSettings};

/// What a page's `Intl` defaults follow: the page language, time zone and clock setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub language: Option<String>,
    pub time_zone: Option<String>,
    pub hour_cycle: Option<String>,
}

#[cfg(not(any(target_os = "ios", target_os = "macos")))]
thread_local! {
    /// Parsed once per isolate thread; every page context shares it.
    static DATA: Result<IntlData, String> =
        IntlData::try_from_static_blob(lingxia_i18n::intl::INTL_DATA)
            .map_err(|e| format!("the embedded locale data does not load: {e}"));
}

/// Gives a fresh page context `Intl` before its module runs.
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub(crate) fn install(context: &super::JSContext) -> Result<(), String> {
    let data = DATA.with(Clone::clone)?;
    rong::intl::configure(context, data, IntlSettings::default());
    #[cfg(all(target_os = "linux", target_env = "ohos"))]
    return rong::jsvm::intl::init(context).map_err(|e| e.to_string());
    #[cfg(not(all(target_os = "linux", target_env = "ohos")))]
    rong::quickjs::intl::init(context).map_err(|e| e.to_string())
}

#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn install(_context: &super::JSContext) -> Result<(), String> {
    Ok(())
}

/// Points the context's defaults at the page's language and clock.
#[cfg(any(target_os = "ios", target_os = "macos"))]
pub(crate) fn update(_context: &super::JSContext, _settings: &Settings) {}

/// Points the context's defaults at the page's language and clock.
#[cfg(not(any(target_os = "ios", target_os = "macos")))]
pub(crate) fn update(context: &super::JSContext, settings: &Settings) {
    let hour_cycle = match settings.hour_cycle.as_deref() {
        Some("h12") => Some(HourCycle::H12),
        Some("h23") => Some(HourCycle::H23),
        _ => None,
    };
    rong::intl::set_settings(
        context,
        IntlSettings {
            locale: settings.language.clone(),
            time_zone: settings.time_zone.clone(),
            hour_cycle,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use rong::{JSEngine, Source};

    #[test]
    fn a_page_has_intl_that_follows_its_language_and_clock() {
        if !<super::super::Active as super::super::Engine>::PAGE_INTL {
            return;
        }
        let runtime = super::super::RongJS::runtime();
        let context = runtime.context();
        install(&context).unwrap();
        let read = |script: &str| -> String { context.eval(Source::from_bytes(script)).unwrap() };
        let locale = "new Intl.NumberFormat().resolvedOptions().locale";
        update(
            &context,
            &Settings {
                language: Some("he".into()),
                time_zone: None,
                hour_cycle: None,
            },
        );
        assert_eq!(read(locale), "he");
        update(
            &context,
            &Settings {
                language: Some("zh-Hans".into()),
                time_zone: Some("Asia/Shanghai".into()),
                hour_cycle: Some("h23".into()),
            },
        );
        assert_eq!(read(locale), "zh-Hans");
        assert_eq!(
            read("new Intl.DateTimeFormat(undefined,{hour:'numeric'}).resolvedOptions().hourCycle"),
            "h23"
        );
        assert_eq!(
            read("new Intl.DateTimeFormat().resolvedOptions().timeZone"),
            "Asia/Shanghai"
        );
        assert_eq!(read("(1234.5).toLocaleString('de')"), "1.234,5");
        assert_eq!(read("new Intl.PluralRules('ar').select(2)"), "two");
    }
}
