use lingxia_error::Error;
pub trait SecureStore: Send + Sync + 'static {
    /// Read a persisted value from a secure, app-scoped store that survives reinstall where supported.
    fn read(&self, key: &str) -> Result<Option<Vec<u8>>, Error>;

    /// Check whether a value exists in the secure store.
    fn contains(&self, key: &str) -> Result<bool, Error>;

    /// Persist a value into the secure store.
    fn write(&self, key: &str, value: &[u8]) -> Result<(), Error>;

    /// Delete a value from the secure store.
    fn delete(&self, key: &str) -> Result<(), Error>;
}
