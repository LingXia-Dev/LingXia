//! A page thread's own data, for the callbacks Windows may still make while that thread ends.
use std::collections::BTreeSet;
use std::sync::Mutex;
use std::thread::LocalKey;

/// `read` of this thread's `data`; `None` when the end of the thread took it already, so
/// `callback` came too late. That is logged once per callback. A plain `with` would panic there,
/// and a panic inside a system callback ends the process.
pub fn in_callback<T, R>(
    data: &'static LocalKey<T>,
    callback: &'static str,
    read: impl FnOnce(&T) -> R,
) -> Option<R> {
    let answer = data.try_with(read).ok();
    if answer.is_none() && first(callback) {
        log::warn!(
            target: "lingxia_view",
            "{callback}: called after its page thread's data was gone; ignored"
        );
    }
    answer
}

fn first(callback: &'static str) -> bool {
    static SAID: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());
    SAID.lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(callback)
}
