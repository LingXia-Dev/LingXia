/// Visual state of the dev mark overlay:
/// `0` = hidden, `1` = `DEV`, `2` = `PAIR`, `3` = disconnected (red dot), `4` = connected (green dot).
///
/// Kept out of `ffi.rs`: swift-bridge parses that file and rejects
/// `#[unsafe(no_mangle)]`.
#[unsafe(no_mangle)]
pub extern "C" fn lingxia_dev_mark() -> i32 {
    lingxia_host_config::dev_mark() as i32
}
