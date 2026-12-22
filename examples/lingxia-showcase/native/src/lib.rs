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
}
