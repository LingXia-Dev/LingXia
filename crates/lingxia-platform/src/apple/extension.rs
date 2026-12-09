//! Delivers native extension calls, and their cancels, to the Swift `NativeExtensions` registry.

use super::ffi;
use crate::extension_channel::{PlatformCall, PlatformFailure};

pub(crate) fn deliver_extension_call(call: PlatformCall) -> Result<(), PlatformFailure> {
    ffi::native_extension_call(&call.extension, &call.method, &call.payload, call.call_id);
    Ok(())
}

pub(crate) fn cancel_extension_call(call_id: u64) {
    ffi::native_extension_cancel(call_id);
}
