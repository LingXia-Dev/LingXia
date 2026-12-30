use super::detect::{Detector, SystemProbe};
use lingxia::{Ext, Extension, ExtensionContext, Result};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};
use tokio::sync::Semaphore;

pub(crate) struct Processes {
    pub(crate) detector: Detector<SystemProbe>,
    pub(crate) files: PathBuf,
    pub(crate) permits: Arc<Semaphore>,
}

impl Extension for Processes {
    async fn activate(ctx: &ExtensionContext) -> Result<Self> {
        let files = ctx.data_dir().join("files");
        #[cfg(unix)]
        super::relay::clear_aliases(&files);
        // Finish cleanup before publishing the state, even if activation is cancelled.
        if let Err(error) = std::fs::remove_dir_all(&files)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(lingxia::Error::internal("cannot clear process files"));
        }
        let detector = Detector::new(SystemProbe);
        detector.set_cache_file(ctx.data_dir().join("programs.json"));
        Ok(Self {
            detector,
            files,
            permits: Arc::new(Semaphore::new(crate::MAX_PROCESSES)),
        })
    }
}

/// Keep the extension alive, read the login environment once and scan remembered programs.
pub async fn warm_up() -> Result<()> {
    static KEEP: OnceLock<Ext<Processes>> = OnceLock::new();
    let state = Ext::<Processes>::acquire(lingxia::extension_id!()).await?;
    KEEP.get_or_init(|| state)
        .detector
        .warm_up(|app| lingxia::host::host_names_app(lingxia::extension_id!(), app))
        .await;
    Ok(())
}
