use lingxia_error::Error;
use std::future::Future;

/// The native half of [`super::connectivity::Connectivity`]: each platform's
/// callback-id calls. Callers use `Connectivity`.
#[doc(hidden)]
pub trait NativeNetwork: Send + Sync + 'static {
    fn get_network_info(&self) -> impl Future<Output = Result<String, Error>> + Send;

    /// Start reporting network changes to `callback_id`.
    fn add_network_change_listener(&self, callback_id: u64) -> Result<(), Error>;

    /// Stop reporting to `callback_id`.
    fn remove_network_change_listener(callback_id: u64) -> Result<(), Error>;
}
