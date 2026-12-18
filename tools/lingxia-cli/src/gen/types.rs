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

/// The `.lingxia/` files a build writes, for a fresh checkout or CI before any build: an
/// lxapp's theme tokens, page types and native clients, a host's lingxia.yaml schema.
pub fn run(config: TypesConfig) -> Result<()> {
    if config.dir.join(crate::config::HOST_CONFIG_FILE).is_file() {
        crate::config::write_editor_schema(&config.dir)?;
        if !config.dir.join("lxapp.json").is_file() {
            return Ok(());
        }
    }
    if !config.dir.join("lxapp.json").is_file() && !config.dir.join("lxplugin.json").is_file() {
        bail!(
            "{}: no lingxia.yaml, lxapp.json or lxplugin.json; run in the project directory or pass --dir",
            config.dir.display()
        );
    }
    let project = crate::lxapp::Project::discover(&config.dir)?;
    if config.no_native {
        return crate::lxapp::generate_page_types(&project);
    }
    crate::lxapp::generate_types(&project)?.report(|line| eprintln!("{line}"));
    Ok(())
}
