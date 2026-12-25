//! `lingxia store` — submit installables to OS app stores (Microsoft Store,
//! App Store, AppGallery, Google Play, Xiaomi, OPPO, Honor). Talks to OS stores
//! only; never the LingXia server (that's `publish`) and never builds (that's
//! `build`). Credentials come from the wallet (`lingxia account login <provider>`)
//! or the per-provider env groups; package identity comes from `app.packageId`
//! in `lingxia.yaml` (platform blocks may override).

mod appgallery;
mod appstore;
mod artifact_identity;
mod automation;
mod backend;
pub(crate) mod creds;
mod googleplay;
mod honor;
mod msstore;
mod oppo;
mod processing;
mod xiaomi;

use anyhow::{Context, Result, bail};
use clap::Subcommand;
use colored::Colorize;
use std::env;

use crate::config::{AppEnv, LingXiaConfig};
use crate::resolver::{self, AppleChannel, AppleNeed, AscMaterial};
pub use backend::StorePlatform;
use backend::{SubmitOptions, find_artifact};
use creds::{resolve_googleplay, resolve_honor, resolve_msstore, resolve_oppo, resolve_xiaomi};

#[derive(Subcommand)]
pub enum StoreAction {
    /// Upload the built artifact (dist/<platform>/) to the OS store.
    /// Does not submit for review — do that in the store console.
    Submit {
        #[arg(short, long)]
        platform: String,
        /// Release notes / "what's new" text
        #[arg(long)]
        release_notes: Option<String>,
        /// Store-specific release track (e.g. Google Play: internal; Harmony: production/apptest)
        #[arg(long)]
        track: Option<String>,
        /// Existing Harmony AppTest draft to receive the package (requires --track apptest --wait)
        #[arg(long, requires = "track")]
        test_version_id: Option<String>,
        #[command(flatten)]
        processing: processing::ProcessingOptions,
        #[command(flatten)]
        build: processing::BuildSelection,
    },
    /// Poll submission / processing status
    Status {
        #[arg(short, long)]
        platform: String,
        /// Exact App Store build id or AGC packageId returned by submit.
        #[arg(long, conflicts_with_all = ["version", "build_number"])]
        submission_id: Option<String>,
        #[command(flatten)]
        processing: processing::ProcessingOptions,
        #[command(flatten)]
        build: processing::BuildSelection,
    },
}

pub fn run(action: StoreAction) -> Result<()> {
    match action {
        StoreAction::Submit {
            platform,
            release_notes,
            track,
            test_version_id,
            processing,
            build,
        } => {
            let opts = SubmitOptions {
                release_notes,
                track,
                test_version_id,
            };
            if opts.test_version_id.is_some()
                || automation::handles(&platform, &processing, &build, None)
            {
                automation::run(&platform, Some(opts), None, processing, build)
            } else {
                submit(StorePlatform::parse(&platform)?, opts)
            }
        }
        StoreAction::Status {
            platform,
            submission_id,
            processing,
            build,
        } => {
            if automation::handles(&platform, &processing, &build, submission_id.as_deref()) {
                automation::run(&platform, None, submission_id, processing, build)
            } else {
                status(StorePlatform::parse(&platform)?)
            }
        }
    }
}

fn load_config() -> Result<LingXiaConfig> {
    let root = env::current_dir().context("get current directory")?;
    LingXiaConfig::load(&root)
}

/// The platform-block identity the artifact must carry for this store. App
/// Store Connect finds the app by bundle id, so an Apple package of either
/// env goes to that env's app; the other stores upload into the listing
/// `lingxia.yaml` names, which is the prod app.
fn expected_identity(
    config: &LingXiaConfig,
    platform: StorePlatform,
    env: AppEnv,
) -> Result<String> {
    Ok(match platform {
        StorePlatform::Ios | StorePlatform::Macos => apple_bundle_id(config, platform, env)?,
        StorePlatform::GooglePlay
        | StorePlatform::Xiaomi
        | StorePlatform::Oppo
        | StorePlatform::Honor => android_package(config)?.to_string(),
        StorePlatform::Harmony => config.resolved_package_id("harmony")?,
        StorePlatform::Windows => crate::platform::windows::msix::identity_name(config)?,
    })
}

fn android_package(config: &LingXiaConfig) -> Result<String> {
    config.resolved_package_id("android")
}

fn apple_bundle_id(config: &LingXiaConfig, platform: StorePlatform, env: AppEnv) -> Result<String> {
    let name = match platform {
        StorePlatform::Ios => "ios",
        StorePlatform::Macos => "macos",
        _ => bail!("not an Apple platform"),
    };
    config.resolved_package_id_with_suffix(name, &config.resolve_env(env)?)
}

/// Resolve the ASC key for store use (env group → wallet, in-place login).
fn asc_material(platform: StorePlatform) -> Result<AscMaterial> {
    let channel = match platform {
        StorePlatform::Ios => AppleChannel::Ios,
        StorePlatform::Macos => AppleChannel::Macos,
        _ => bail!("not an Apple platform"),
    };
    match resolver::resolve_apple_auth(Some(channel), AppleNeed::Asc)?.auth {
        crate::platform::apple::auth::AuthCredentials::AppStoreConnect {
            key_id,
            issuer_id,
            private_key_pem,
            ..
        } => Ok(AscMaterial {
            key_id,
            issuer_id,
            private_key_pem,
        }),
        _ => unreachable!("Asc need resolves to an ASC key"),
    }
}

fn submit(platform: StorePlatform, opts: SubmitOptions) -> Result<()> {
    let config = load_config()?;
    let root = env::current_dir()?;
    // Validate the artifact before touching credentials or the network, so a
    // wrong/missing package fails before any login flow starts.
    let packaged = find_artifact(&root, platform)?;
    let artifact = packaged.path;
    artifact_identity::verify(
        &artifact,
        &expected_identity(&config, platform, packaged.env)?,
    )?;
    if artifact.extension().is_some_and(|ext| ext == "aab") {
        artifact_identity::verify_bundle_signature(&artifact)?;
    }

    println!(
        "{} uploading {} to {}",
        "→".cyan(),
        artifact.display(),
        platform.store_name()
    );

    match platform {
        StorePlatform::Windows => {
            let cfg = config
                .windows
                .as_ref()
                .and_then(|w| w.store.as_ref())
                .context("missing `windows.store` (appId) in lingxia.yaml")?;
            msstore::submit(&resolve_msstore()?, cfg, &artifact, &opts)?;
        }
        StorePlatform::Ios | StorePlatform::Macos => {
            let channel = match platform {
                StorePlatform::Ios => AppleChannel::Ios,
                _ => AppleChannel::Macos,
            };
            appstore::submit(
                &resolver::resolve_apple_upload(Some(channel))?,
                platform,
                &artifact,
                &opts,
            )?;
        }
        StorePlatform::Harmony => {
            let cfg = config
                .harmony
                .as_ref()
                .and_then(|h| h.store.as_ref())
                .context("missing `harmony.store` (appId) in lingxia.yaml")?;
            let agc = resolver::resolve_harmony_agc(true)?.credentials;
            appgallery::submit(&agc, cfg, &artifact, &opts)?;
        }
        StorePlatform::GooglePlay => {
            let default_track = config
                .android
                .as_ref()
                .and_then(|a| a.google_play_store.as_ref())
                .and_then(|s| s.default_track.as_deref());
            googleplay::submit(
                &resolve_googleplay()?,
                &android_package(&config)?,
                default_track,
                &artifact,
                &opts,
            )?;
        }
        StorePlatform::Xiaomi => {
            xiaomi::submit(
                &resolve_xiaomi()?,
                &android_package(&config)?,
                &artifact,
                &opts,
            )?;
        }
        StorePlatform::Oppo => {
            let app_id = config
                .android
                .as_ref()
                .and_then(|a| a.oppo_store.as_ref())
                .and_then(|s| s.app_id.as_deref());
            oppo::submit(
                &resolve_oppo()?,
                &android_package(&config)?,
                app_id,
                &artifact,
                &opts,
            )?;
        }
        StorePlatform::Honor => {
            let cfg = config
                .android
                .as_ref()
                .and_then(|a| a.honor_store.as_ref())
                .context("missing `android.honorStore` (appId) in lingxia.yaml")?;
            honor::submit(&resolve_honor()?, &cfg.app_id, &artifact, &opts)?;
        }
    }
    println!(
        "{} uploaded — submit for review in the store console",
        "✓".green()
    );
    Ok(())
}

fn status(platform: StorePlatform) -> Result<()> {
    let config = load_config()?;
    match platform {
        StorePlatform::Windows => {
            let cfg = config
                .windows
                .as_ref()
                .and_then(|w| w.store.as_ref())
                .context("missing `windows.store` (appId) in lingxia.yaml")?;
            msstore::status(&resolve_msstore()?, cfg)?;
        }
        StorePlatform::Ios | StorePlatform::Macos => {
            let bundle_id = apple_bundle_id(&config, platform, AppEnv::Prod)?;
            appstore::status(&asc_material(platform)?, &bundle_id)?;
        }
        StorePlatform::Harmony => {
            let cfg = config
                .harmony
                .as_ref()
                .and_then(|h| h.store.as_ref())
                .context("missing `harmony.store` (appId) in lingxia.yaml")?;
            let agc = resolver::resolve_harmony_agc(true)?.credentials;
            appgallery::status(&agc, cfg)?;
        }
        StorePlatform::GooglePlay => {
            googleplay::status(&resolve_googleplay()?, &android_package(&config)?)?;
        }
        StorePlatform::Xiaomi => {
            xiaomi::status(&resolve_xiaomi()?, &android_package(&config)?)?;
        }
        StorePlatform::Oppo => {
            oppo::status(&resolve_oppo()?, &android_package(&config)?)?;
        }
        StorePlatform::Honor => {
            let cfg = config
                .android
                .as_ref()
                .and_then(|a| a.honor_store.as_ref())
                .context("missing `android.honorStore` (appId) in lingxia.yaml")?;
            honor::status(&resolve_honor()?, &cfg.app_id)?;
        }
    }
    Ok(())
}
