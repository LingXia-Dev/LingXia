use lingxia_error::Error;

/// An app-scoped secret store that survives reinstall where the OS allows.
pub trait SecureStore: Send + Sync + 'static {
    fn secure_read(&self, key: &str) -> Result<Option<Vec<u8>>, Error>;

    fn secure_write(&self, key: &str, value: &[u8]) -> Result<(), Error>;

    /// Deleting an absent key succeeds.
    fn secure_delete(&self, key: &str) -> Result<(), Error>;
}
