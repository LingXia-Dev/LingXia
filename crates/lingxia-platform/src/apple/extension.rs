//! Delivers native extension calls to the Swift `NativeExtensions` registry.

use super::ffi;
use crate::extension_channel::{PlatformCall, PlatformFailure};

pub(crate) fn deliver_extension_call(call: PlatformCall) -> Result<(), PlatformFailure> {
    ffi::native_extension_call(&call.extension, &call.method, &call.payload, call.call_id);
    Ok(())
}
