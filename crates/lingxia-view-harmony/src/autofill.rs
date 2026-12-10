//! Password autofill. Password Vault fills and saves only ArkUI text inputs, so the SDK lays an
//! ArkUI input over each credential field of a page (see `ime::Credential`), and the focused one
//! takes the keyboard in place of the IME connection. The core still owns the text: this sends
//! the SDK the fields, and `ime` turns what a proxy holds into edits.
use crate::Shell;
use lingxia_view::interaction::ime::credential_fields;
use lingxia_view::session::host::FrameSnapshot;
use std::collections::HashMap;
use std::sync::Mutex;

/// The last field list each page sent, so an unchanged frame sends nothing.
static SENT: Mutex<Option<HashMap<i64, String>>> = Mutex::new(None);

/// Sends page `page` its credential fields when they changed since the last frame.
pub(crate) fn reconcile(page: i64, frame: &FrameSnapshot, shell: &dyn Shell) {
    let fields = credential_fields(&frame.frame.nodes);
    let payload = serde_json::to_string(&fields).unwrap_or_else(|_| "[]".into());
    let mut sent = SENT.lock().unwrap_or_else(|p| p.into_inner());
    let sent = sent.get_or_insert_with(HashMap::new);
    if sent.get(&page) == Some(&payload) {
        return;
    }
    // A page that never had a credential field sends nothing.
    if fields.is_empty() && !sent.contains_key(&page) {
        return;
    }
    sent.insert(page, payload.clone());
    shell.autofill_fields(page, &payload);
}

/// The page ended: its proxies go with it.
pub(crate) fn reset(page: i64) {
    if let Some(sent) = SENT.lock().unwrap_or_else(|p| p.into_inner()).as_mut() {
        sent.remove(&page);
    }
}
