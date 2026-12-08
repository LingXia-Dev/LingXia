use crate::{DeviceInfo, ScreenInfo};
use lingxia_error::Error;

pub trait Device: Send + Sync + 'static {
    fn device_info(&self) -> DeviceInfo;
    fn screen_info(&self) -> ScreenInfo;
    fn vibrate(&self, long: bool) -> Result<(), Error>;
    fn make_phone_call(&self, phone_number: &str) -> Result<(), Error>;
}

pub trait DeviceHardware: Send + Sync + 'static {
    /// Get total physical memory in bytes.
    fn get_memory_info(&self) -> Result<u64, Error>;

    /// Get the number of logical CPU cores available.
    fn get_cpu_count(&self) -> usize;

    /// Get total ROM storage in bytes.
    fn get_storage_total_bytes(&self) -> Result<u64, Error>;
}
