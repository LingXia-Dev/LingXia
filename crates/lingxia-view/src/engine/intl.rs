//! `Intl` in View isolates. Where the engine has none (QuickJS, JSVM), rong's ECMA-402 over the
//! locale data every such host embeds, with its defaults on the page's language. JavaScriptCore
//! keeps its own, whose defaults follow the system.
#[cfg(not(view_engine = "jscore"))]
use rong::intl::{HourCycle, IntlData, IntlSettings};

/// What a page's `Intl` defaults follow: the page language, time zone and clock setting.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Settings {
    pub language: Option<String>,
    pub time_zone: Option<String>,
    pub hour_cycle: Option<String>,
}

#[cfg(not(view_engine = "jscore"))]
thread_local! {
    /// Parsed once per isolate thread; every page context shares it.
    static DATA: Result<IntlData, String> =
        IntlData::try_from_static_blob(lingxia_i18n::intl::INTL_DATA)
            .and_then(|data| match lingxia_i18n::intl::CJ_DICTIONARY {
                Some(dictionary) => data.with_supplement(dictionary),
                None => Ok(data),
            })
            .map_err(|e| format!("the embedded locale data does not load: {e}"));
}

/// Gives a fresh page context `Intl` before its module runs.
#[cfg(not(view_engine = "jscore"))]
pub(crate) fn install(context: &super::JSContext) -> Result<(), String> {
    let data = DATA.with(Clone::clone)?;
    rong::intl::configure(context, data, IntlSettings::default());
    #[cfg(view_engine = "jsvm")]
    return rong::jsvm::intl::init(context).map_err(|e| e.to_string());
    #[cfg(view_engine = "quickjs")]
    rong::quickjs::intl::init(context).map_err(|e| e.to_string())
}

#[cfg(view_engine = "jscore")]
pub(crate) fn install(_context: &super::JSContext) -> Result<(), String> {
    Ok(())
}

/// Points the context's defaults at the page's language and clock.
#[cfg(view_engine = "jscore")]
pub(crate) fn update(_context: &super::JSContext, _settings: &Settings) {}

/// Points the context's defaults at the page's language and clock.
#[cfg(not(view_engine = "jscore"))]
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

    /// The parts `@lingxia/logic/time` reads (`dateParts`), on whichever engine this host runs.
    #[test]
    fn a_page_reads_numeric_date_parts_in_a_zone() {
        let runtime = super::super::RongJS::runtime();
        let context = runtime.context();
        install(&context).unwrap();
        let read = |script: &str| -> String { context.eval(Source::from_bytes(script)).unwrap() };
        let parts = |zone: &str| {
            read(&format!(
                "new Intl.DateTimeFormat('en-US', {{ timeZone: '{zone}', hourCycle: 'h23', \
                 weekday: 'short', year: 'numeric', month: 'numeric', day: 'numeric', \
                 hour: 'numeric', minute: 'numeric', second: 'numeric' }})\
                 .formatToParts(Date.UTC(2026, 11, 31, 16, 30, 5))\
                 .filter((p) => p.type !== 'literal')\
                 .map((p) => p.type + '=' + (p.type === 'weekday' ? p.value : p.type === 'hour' ? Number(p.value) % 24 : Number(p.value)))\
                 .sort().join(' ')"
            ))
        };
        assert_eq!(
            parts("Asia/Shanghai"),
            "day=1 hour=0 minute=30 month=1 second=5 weekday=Fri year=2027"
        );
        assert_eq!(
            parts("America/New_York"),
            "day=31 hour=11 minute=30 month=12 second=5 weekday=Thu year=2026"
        );
    }

    #[test]
    fn a_page_segments_text_with_the_embedded_rules() {
        if !<super::super::Active as super::super::Engine>::PAGE_INTL {
            return;
        }
        let runtime = super::super::RongJS::runtime();
        let context = runtime.context();
        install(&context).unwrap();
        let read = |script: &str| -> String { context.eval(Source::from_bytes(script)).unwrap() };
        let split = |granularity: &str, text: &str| {
            read(&format!(
                "[...new Intl.Segmenter('zh', {{ granularity: '{granularity}' }}).segment('{text}')]\
                 .map((d) => d.segment).join('|')"
            ))
        };
        assert_eq!(split("grapheme", "a👨‍👩‍👧🇨🇳"), "a|👨‍👩‍👧|🇨🇳");
        assert_eq!(split("sentence", "你好。走吧！"), "你好。|走吧！");
        assert_eq!(split("word", "Hi, you"), "Hi|,| |you");
        let words = if lingxia_i18n::intl::CJ_DICTIONARY.is_some() {
            "我们|今天|去|北京"
        } else {
            "我|们|今|天|去|北|京"
        };
        assert_eq!(split("word", "我们今天去北京"), words);
    }

    #[test]
    fn a_page_collates_with_the_embedded_data() {
        if !<super::super::Active as super::super::Engine>::PAGE_INTL {
            return;
        }
        let runtime = super::super::RongJS::runtime();
        let context = runtime.context();
        install(&context).unwrap();
        let read = |script: &str| -> String { context.eval(Source::from_bytes(script)).unwrap() };
        assert_eq!(
            read("new Intl.Collator('zh').resolvedOptions().locale"),
            "zh"
        );
        assert_eq!(
            read("['中', '阿', '爸', '长'].sort(new Intl.Collator('zh').compare).join(' ')"),
            "阿 爸 长 中"
        );
        assert_eq!(
            read("['中', '阿', '爸', '长'].sort((a, b) => a.localeCompare(b, 'zh')).join(' ')"),
            "阿 爸 长 中"
        );
    }
}
