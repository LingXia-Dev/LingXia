//! Native library for the example app (builds to .so/.a): its host addon, registered
//! with every platform SDK by `lingxia::host!`.

mod notes;
mod routes;
mod stream;

lingxia::host!(ExampleHostAddon {
    started: std::time::Instant::now(),
});

struct ExampleHostAddon {
    started: std::time::Instant,
}

impl lingxia::HostAddon for ExampleHostAddon {
    fn issue_devtools_app_resource_grants(
        &self,
        authority: &mut lingxia::NativeDevtoolsAuthority<'_>,
    ) {
        authority.grant_automation();
    }

    fn install_logic_extensions(&self) {
        stream::install();
        // Cloud provider (lx.cloud/auth + update/fingerprint/push). Must register in
        // this hook — the logic context is built before `start_services`. Injected via
        // `--with-provider cloud`.
        #[cfg(feature = "cloud")]
        if let Err(err) = lingxia_cloud_client::init(lingxia_cloud_client::CloudOptions::default())
        {
            log::error!("[cloud] provider init failed: {err}");
        }
    }

    /// A native route, so a notification can open something that is not a
    /// page — no lxapp, no product URL.
    fn install_navigation_routes(
        &self,
        routes: &mut lingxia::navigation::NavigationRoutes,
    ) -> Result<(), String> {
        use lingxia::navigation::{NavigationRoute, RouteParam};
        // Native: no lxapp, no home Logic, no configured App Link host.
        routes.add(
            NavigationRoute::new("showcase.native.note", |request| {
                let note = request.param_str("text").unwrap_or_default();
                log::info!("[showcase] native navigation route opened with: {note}");
                Ok(())
            })
            .param(RouteParam::string("text")),
        )
    }

    fn install_terminal_hooks(&self, hooks: &mut lingxia::terminal::Hooks) -> Result<(), String> {
        hooks.launch(|launch| {
            if let Some(key) = &launch.key {
                launch.env.push(("SHOWCASE_TERMINAL".into(), key.clone()));
            }
        })?;
        hooks.on_notification(|shown| {
            log::info!(
                target: "lingxia_showcase",
                "[showcase] terminal notification: {:?} {}",
                shown.title,
                shown.body
            );
        })?;
        hooks.on_program_status(|status| {
            log::info!(
                target: "lingxia_showcase",
                "[showcase] terminal programs of {:?}: {:?}",
                status.session.key,
                status.programs
            );
        })?;
        hooks.on_command_finished(|done| {
            log::info!(
                target: "lingxia_showcase",
                "[showcase] terminal command {:?}: exit {:?} after {:?}",
                done.command,
                done.exit_code,
                done.duration
            );
        })
    }

    /// The terminal has no links of its own. What a file opens in is the product's choice; this
    /// one has no viewer and only says what was clicked.
    fn install_terminal_links(&self, links: &mut lingxia::terminal::Links) -> Result<(), String> {
        links.scheme(["https", "http"], |link| {
            lingxia::spawn(async move {
                if let Err(error) = lingxia::app::open_url(&link.url).await {
                    log::warn!("[showcase] could not open {}: {error}", link.url);
                }
            });
        })?;
        links.file_type(["md", "markdown"], |link| {
            log::info!(
                target: "lingxia_showcase",
                "[showcase] terminal file link: {} line {:?}",
                link.path.display(),
                link.line
            );
        })?;
        links.directory(|link| {
            log::info!(
                target: "lingxia_showcase",
                "[showcase] terminal directory link: {}",
                link.path.display()
            );
        })
    }
}
