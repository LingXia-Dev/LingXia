//! On the dev service the plugin a development host registered needs no signature, as no package does.

#[allow(dead_code)]
mod plugin_shop;
#[allow(dead_code)]
mod plugin_views;

use lxapp::plugin_page::{prepare_registered_plugin, register_owner};
use plugin_shop::{OWNER, PLUGIN, answers, launched_for, open_project};

#[test]
fn a_host_without_a_key_gets_its_plugin_from_the_dev_service() {
    launched_for("dev", async {
        let project = open_project(|| register_owner(OWNER, PLUGIN, "^1.0.0", &[]).unwrap());
        let here = lxapp::SDK_RUNTIME_VERSION;
        answers(PLUGIN, project.shop.package(PLUGIN, "1.2.0", here, None));
        assert_eq!(prepare_registered_plugin().await.unwrap().version, "1.2.0");
    });
}
