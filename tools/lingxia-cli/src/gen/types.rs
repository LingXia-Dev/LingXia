use anyhow::{Result, bail};
use clap::Args;
use std::path::PathBuf;

#[derive(Args, Debug)]
pub struct TypesConfig {
    /// The lxapp or lxplugin directory, the one holding `lxapp.json` or `lxplugin.json`.
    #[arg(long, default_value = ".")]
    pub dir: PathBuf,

    /// Leave out the native clients, whose routes need `cargo` to resolve.
    #[arg(long)]
    pub no_native: bool,
}

/// The `.lingxia/` types and native clients a build writes, for a fresh checkout or CI
/// type-checking before any build.
pub fn run(config: TypesConfig) -> Result<()> {
    if !config.dir.join("lxapp.json").is_file() && !config.dir.join("lxplugin.json").is_file() {
        bail!(
            "{}: no lxapp.json or lxplugin.json; run in the project directory or pass --dir",
            config.dir.display()
        );
    }
    let project = crate::lxapp::Project::discover(&config.dir)?;
    if config.no_native {
        return crate::lxapp::generate_page_types(&project);
    }
    crate::lxapp::generate_types(&project)
}
