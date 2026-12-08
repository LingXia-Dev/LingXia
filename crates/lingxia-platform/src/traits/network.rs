use lingxia_error::Error;
use std::future::Future;

pub trait Network: Send + Sync + 'static {
    fn get_network_info(&self) -> impl Future<Output = Result<String, Error>> + Send;

    /// Add listener for network changes. Keeps callback_id for stream callbacks.
    fn add_network_change_listener(&self, callback_id: u64) -> Result<(), Error>;

    /// Remove a previously registered network change listener.
    fn remove_network_change_listener(&self, callback_id: u64) -> Result<(), Error>;
}
