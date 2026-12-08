use crate::{DeviceInfo, ScreenInfo};
use lingxia_error::Error;

#[doc(hidden)]
pub trait NativeDevice: Send + Sync + 'static {
    fn device_info(&self) -> DeviceInfo;
    fn screen_info(&self) -> ScreenInfo;
}

#[doc(hidden)]
pub trait NativeHardware: Send + Sync + 'static {
    /// Get total physical memory in bytes.
    fn get_memory_info(&self) -> Result<u64, Error>;

    /// Get the number of logical CPU cores available.
    fn get_cpu_count(&self) -> usize;

    /// Get total ROM storage in bytes.
    fn get_storage_total_bytes(&self) -> Result<u64, Error>;
}
