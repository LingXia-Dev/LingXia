//! The embedded blob serves rong's `Intl.Collator` on QuickJS, the engine a host without its own
//! `Intl` runs.
use lingxia_i18n::intl::INTL_DATA;
use rong::intl::{IntlData, IntlSettings};
use rong::quickjs::RongJS;
use rong::{JSEngine, Source};

#[test]
fn chinese_sorts_in_pinyin_order_through_the_embedded_data() {
    let runtime = RongJS::runtime();
    let context = runtime.context();
    let data = IntlData::try_from_static_blob(INTL_DATA).unwrap();
    rong::intl::configure(&context, data, IntlSettings::default());
    rong::quickjs::intl::init(&context).unwrap();
    let read = |script: &str| -> String { context.eval(Source::from_bytes(script)).unwrap() };
    let words = "['中', '阿', '爸', '长']";
    assert_eq!(
        read("new Intl.Collator('zh').resolvedOptions().locale"),
        "zh"
    );
    assert_eq!(
        read(&format!(
            "{words}.sort(new Intl.Collator('zh').compare).join(' ')"
        )),
        "阿 爸 长 中"
    );
    assert_eq!(
        read(&format!(
            "{words}.sort((a, b) => a.localeCompare(b, 'zh')).join(' ')"
        )),
        "阿 爸 长 中"
    );
    assert_eq!(
        read("['AE', 'Ä'].sort(new Intl.Collator('de', { usage: 'search' }).compare).join(' ')"),
        "AE Ä",
        "the search collations are in the blob"
    );
}
