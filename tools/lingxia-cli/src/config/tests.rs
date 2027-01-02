#[test]
fn windows_publisher_name_comes_from_the_publisher_never_the_app() {
    assert_eq!(
        distinguished_name_owner("CN=Contoso Ltd, O=Contoso, C=US"),
        "Contoso"
    );
    assert_eq!(distinguished_name_owner("CN=示例公司"), "示例公司");
    assert_eq!(
        distinguished_name_owner(r#"CN="Acme, Inc.", C=US"#),
        "Acme, Inc."
    );
    assert_eq!(
        distinguished_name_owner(r"CN=Acme\, Inc., C=US"),
        "Acme, Inc."
    );
    assert_eq!(distinguished_name_owner("Contoso"), "Contoso");

    let mut windows = WindowsConfig::default();
    assert_eq!(windows.publisher_name(), None);
    windows.publisher = Some("CN=Contoso Ltd, O=Contoso".into());
    assert_eq!(windows.publisher_name().as_deref(), Some("Contoso"));
    windows.publisher_display_name = Some(" 示例公司 ".into());
    assert_eq!(windows.publisher_name().as_deref(), Some("示例公司"));
}

use super::*;
use tempfile::TempDir;

fn load_config_yaml(source: &str) -> Result<LingXiaConfig> {
    let mut config: LingXiaConfig = yaml::from_str(source)?;
    config.apply_surfaces()?;
    config.validate()?;
    Ok(config)
}

#[test]
fn android_gpu_is_built_per_abi() {
    let android = |yaml: &str| {
        load_config_yaml(&format!(
            "app:\n  projectName: a\n  packageId: com.example.a\n  productName: A\n  \
                 productVersion: 0.0.1\n  platforms: [android]\n  controlAppId: a\n\
                 android:\n  gpu: {yaml}\n"
        ))
        .map(|config| config.android.unwrap().gpu.unwrap())
    };
    let listed = android("[arm64-v8a]").unwrap();
    assert!(listed.built_for("arm64-v8a"));
    assert!(!listed.built_for("armeabi-v7a"));
    assert!(!android("false").unwrap().built_for("arm64-v8a"));
    assert!(android("[x86]").is_err());
}

#[test]
fn test_android_api_level_derivation() {
    let config = AndroidConfig {
        package_id: Some("com.example.app".to_string()),
        min_sdk: Some(28),
        target_sdk: Some(35),
        compile_sdk: Some(35),
        ndk_version: None,
        api_level: None,
        google_play_store: None,
        oppo_store: None,
        honor_store: None,
        gpu: None,
    };
    assert_eq!(config.get_api_level(), 28);

    let config_explicit = AndroidConfig {
        package_id: Some("com.example.app".to_string()),
        min_sdk: Some(28),
        target_sdk: Some(35),
        compile_sdk: Some(35),
        ndk_version: None,
        api_level: Some(33),
        google_play_store: None,
        oppo_store: None,
        honor_store: None,
        gpu: None,
    };
    assert_eq!(config_explicit.get_api_level(), 33);

    let without_min = AndroidConfig {
        min_sdk: None,
        target_sdk: Some(36),
        ..config
    };
    assert_eq!(without_min.get_api_level(), 35);
}

#[test]
fn test_config_serialization() {
    let config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let yaml = yaml::to_string(&config).unwrap();
    println!("{}", yaml);

    let parsed: LingXiaConfig = yaml::from_str(&yaml).unwrap();
    let app = parsed.app.unwrap();
    assert_eq!(app.product_name, "my-app");
    assert_eq!(app.home_app_id.as_deref(), Some("my-app"));
    assert_eq!(app.package_id, "com.example.myapp");
    assert_eq!(parsed.android.unwrap().package_id, None);
    let resources = parsed.resources.unwrap();
    assert_eq!(resources.bundles[0].app_id, "my-app");
    assert_eq!(resources.bundles[0].path.as_deref(), Some("my-app"));
}

#[test]
fn update_yaml_accepts_per_platform_channel() {
    let config = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 0.0.1
  platforms: [android, ios]
  controlAppId: my-app
android: {}
ios: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
update:
  trustedPublicKeys: ["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"]
  channel: direct
  checkInterval: 6h
  platforms:
    ios: store
    android: direct
"#,
    )
    .unwrap();
    let update = config.update.unwrap();
    assert_eq!(update.check_interval_secs().unwrap(), Some(21_600));
    assert_eq!(
        update.channel,
        Some(lingxia_host_config::UpdateChannel::Direct)
    );
    assert_eq!(
        update.platforms.get("ios").copied(),
        Some(lingxia_host_config::UpdateChannel::Store)
    );
}

#[test]
fn update_yaml_rejects_unknown_platform_channel() {
    let err = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
update:
  trustedPublicKeys: ["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"]
  platforms:
    linux: direct
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("update.platforms.linux"), "{err}");
}

#[test]
fn update_yaml_rejects_a_bad_check_interval() {
    let err = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
update:
  trustedPublicKeys: ["6kpsY-KcUgq-9VB7Ey7F-ZVHdq6-vnuSQh7qaRRG0iw"]
  checkInterval: 2w
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("update.checkInterval `2w`"), "{err}");
}

#[test]
fn update_check_interval_parses_units_and_enforces_minimum() {
    let interval = |raw: &str| UpdateSigningConfig {
        check_interval: Some(raw.to_string()),
        ..Default::default()
    };
    assert_eq!(
        UpdateSigningConfig::default()
            .check_interval_secs()
            .unwrap(),
        None
    );
    assert_eq!(interval("15m").check_interval_secs().unwrap(), Some(900));
    assert_eq!(interval("6h").check_interval_secs().unwrap(), Some(21_600));
    assert_eq!(interval("1d").check_interval_secs().unwrap(), Some(86_400));
    for bad in ["", "1", "h", "1.5h", "-1h", "1w", "1 h", "一h"] {
        let error = interval(bad).validate().unwrap_err().to_string();
        assert!(error.contains("update.checkInterval"), "{bad}: {error}");
    }
    let error = interval("10m").validate().unwrap_err().to_string();
    assert!(error.contains("15m minimum"), "{error}");
}

#[test]
fn store_update_config_allows_no_trusted_keys() {
    let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");
    config.update = Some(UpdateSigningConfig {
        channel: Some(lingxia_host_config::UpdateChannel::Store),
        ..Default::default()
    });
    assert!(config.validate().is_ok());

    config.update.as_mut().unwrap().channel = Some(lingxia_host_config::UpdateChannel::Direct);
    let error = config.validate().unwrap_err().to_string();
    assert!(error.contains("update.trustedPublicKeys"), "{error}");
}

#[test]
fn package_id_inherits_from_app_and_accepts_platform_override() {
    let inherited = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 0.0.1
  platforms: [android, ios]
  controlAppId: my-app
android: {}
ios: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"#,
    )
    .unwrap();
    assert_eq!(
        inherited.resolved_package_id("android").unwrap(),
        "com.example.myapp"
    );
    assert_eq!(
        inherited.resolved_package_id("ios").unwrap(),
        "com.example.myapp"
    );
    let env = inherited.resolve_env(AppEnv::Dev).unwrap();
    assert_eq!(
        inherited
            .resolved_package_id_with_suffix("android", &env)
            .unwrap(),
        "com.example.myapp.dev"
    );

    let overridden = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 0.0.1
  platforms: [android, ios]
  controlAppId: my-app
android:
  packageId: com.example.android
ios:
  bundleId: app.example.ios
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"#,
    )
    .unwrap();
    assert_eq!(
        overridden.resolved_package_id("android").unwrap(),
        "com.example.android"
    );
    assert_eq!(
        overridden.resolved_package_id("ios").unwrap(),
        "app.example.ios"
    );
}

#[test]
fn package_id_missing_on_enabled_platform_fails() {
    let err = load_config_yaml(
        r#"
app:
  projectName: my-app
  productName: My App
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("app.packageId is required"), "{err}");
}

#[test]
fn platform_only_package_id_is_not_enough() {
    let err = load_config_yaml(
        r#"
app:
  projectName: my-app
  productName: My App
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android:
  packageId: com.example.android
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("app.packageId is required"), "{err}");
    assert!(err.contains("android.packageId"), "{err}");
}

#[test]
fn a_product_lists_its_languages_once_each() {
    let yaml = |languages: &str| {
        format!(
            "app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  languages: {languages}
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android: {{}}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"
        )
    };
    let parsed = load_config_yaml(&yaml("[zh-CN, en-US, ja-JP]")).unwrap();
    assert_eq!(parsed.app.unwrap().languages, ["zh-CN", "en-US", "ja-JP"]);
    let twice = load_config_yaml(&yaml("[en-US, en-us]"))
        .unwrap_err()
        .to_string();
    assert!(twice.contains("twice"), "{twice}");
}

#[test]
fn product_names_map_is_optional_and_validates_locales() {
    let parsed = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productNames:
    zh-CN: 我的应用
  productVersion: 0.0.1
  platforms: [android]
  controlAppId: my-app
android: {}
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
"#,
    )
    .unwrap();
    let app = parsed.app.as_ref().unwrap();
    assert_eq!(app.product_name, "My App");
    assert_eq!(
        app.product_names.get("zh-CN").map(String::as_str),
        Some("我的应用")
    );
    assert_eq!(app.product_names.len(), 1);

    let bad_locale = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productNames:
    zh_CN: 我的应用
  productVersion: 0.0.1
  platforms: [android]
android: {}
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(bad_locale.contains("BCP-47"), "{bad_locale}");
}

#[test]
fn settings_destination_authoring_round_trips_and_validates() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let yaml_without_destination = yaml::to_string(&config).unwrap();
    assert!(!yaml_without_destination.contains("settingsDestination"));

    config.settings_destination = Some(SettingsDestination::ControlAppPage {
        app_id: "my-app".to_string(),
        page: "settings".to_string(),
        query: Some(BTreeMap::from([
            ("tab".to_string(), json!("general")),
            ("preview".to_string(), json!(true)),
            ("empty".to_string(), Value::Null),
        ])),
    });
    let serialized = yaml::to_string(&config).unwrap();
    assert!(serialized.contains("kind: controlAppPage"));
    let parsed: LingXiaConfig = yaml::from_str(&serialized).unwrap();
    assert_eq!(parsed.settings_destination, config.settings_destination);
    parsed.validate().expect("valid settings destination");

    config.settings_destination = Some(SettingsDestination::BrowserControlPage {
        route: "/settings".to_string(),
        query: None,
    });
    let missing = config.validate().unwrap_err().to_string();
    assert!(
        missing.contains("browserControlPage") && missing.contains("browser.webui"),
        "{missing}"
    );
    config.capabilities.as_mut().unwrap().webview = true;
    config.capabilities.as_mut().unwrap().browser = true;
    config.browser = Some(BrowserConfig {
        platforms: Vec::new(),
        webui: Some(LxappSourceConfig {
            path: Some("./browser".to_string()),
            package: None,
            version: None,
        }),
    });
    config.validate().expect("valid browser destination");
    // Destinations that leave the browser's pages alone work without them.
    config.browser.as_mut().unwrap().webui = None;
    for destination in [
        SettingsDestination::ControlAppPage {
            app_id: "my-app".to_string(),
            page: "settings".to_string(),
            query: None,
        },
        SettingsDestination::NativeAction {
            action_id: "openPreferences".to_string(),
        },
    ] {
        config.settings_destination = Some(destination);
        config
            .validate()
            .expect("destination without browser.webui");
    }
    config.browser = None;

    config.settings_destination = Some(SettingsDestination::NativeAction {
        action_id: "openPreferences".to_string(),
    });
    config.validate().expect("valid native destination");
}

#[test]
fn settings_destination_authoring_rejects_unknown_and_invalid_values() {
    let unknown = r#"
kind: nativeAction
actionId: openPreferences
route: /wrong
"#;
    assert!(yaml::from_str::<SettingsDestination>(unknown).is_err());

    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    for destination in [
        SettingsDestination::ControlAppPage {
            app_id: " ".to_string(),
            page: "settings".to_string(),
            query: None,
        },
        SettingsDestination::BrowserControlPage {
            route: "/settings".to_string(),
            query: Some(BTreeMap::from([(
                "nested".to_string(),
                json!({ "no": true }),
            )])),
        },
        SettingsDestination::NativeAction {
            action_id: String::new(),
        },
    ] {
        config.settings_destination = Some(destination);
        assert!(config.validate().is_err());
    }
}

#[test]
fn rejects_sdk_reserved_app_id_in_resources_bundles() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config
        .resources
        .as_mut()
        .unwrap()
        .bundles
        .push(ResourceBundleConfig {
            bundle_type: ResourceBundleType::Lxapp,
            app_id: "app.lingxia.browser".to_string(),
            lx_plugin_id: None,
            path: Some("./my-browser-shell-webui".to_string()),
            package: None,
            version: None,
            permissions: None,
        });

    let err = config
        .validate()
        .expect_err("validate must reject reserved appId");
    let msg = err.to_string();
    assert!(
        msg.contains("app.lingxia.browser") && msg.contains("browser.webui"),
        "error must point at the new customization API; got: {msg}"
    );
}

#[test]
fn lxplugin_bundles_are_named_by_lx_plugin_id() {
    let with_bundle = |yaml: &str| {
        let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
        let bundle: ResourceBundleConfig = yaml::from_str(yaml).unwrap();
        config.resources.as_mut().unwrap().bundles.push(bundle);
        config.validate().err().map(|err| err.to_string())
    };
    let ok = with_bundle("type: lxplugin\nlxPluginId: com.example.account\npath: account\n");
    assert_eq!(ok, None);
    let parsed: ResourceBundleConfig =
        yaml::from_str("type: lxplugin\nlxPluginId: com.example.account\npackage: '@x/a'\n")
            .unwrap();
    assert_eq!(parsed.plugin_id(), Some("com.example.account"));
    assert!(!parsed.is_lxapp());

    for (yaml, expected) in [
        (
            "type: lxplugin\nappId: com.example.account\npath: account\n",
            "lxPluginId must not be empty",
        ),
        (
            "type: lxplugin\nlxPluginId: com.example.account\nappId: x\npath: account\n",
            "not appId",
        ),
        (
            "type: lxplugin\nlxPluginId: com.example.account\n",
            "must set path or package",
        ),
        (
            "type: lxplugin\nlxPluginId: ../escape\npath: account\n",
            "not a valid plugin id",
        ),
        (
            "type: lxplugin\nlxPluginId: com.example.account\npath: account\npermissions:\n  network: ['*']\n",
            "applies only to `type: lxapp`",
        ),
        (
            "type: lxapp\nappId: other\nlxPluginId: com.example.account\npath: other\n",
            "only `type: lxplugin` bundles name a plugin",
        ),
        (
            "type: lxapp\nappId: lxplugin\npath: other\n",
            "reserved asset directory",
        ),
    ] {
        let err = with_bundle(yaml).unwrap_or_default();
        assert!(err.contains(expected), "{yaml}: {err}");
    }
}

#[test]
fn a_plugin_and_an_lxapp_may_share_an_id() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let bundles = &mut config.resources.as_mut().unwrap().bundles;
    for yaml in [
        "type: lxapp\nappId: com.example.account\npath: app\n",
        "type: lxplugin\nlxPluginId: com.example.account\npath: plugin\n",
    ] {
        bundles.push(yaml::from_str(yaml).unwrap());
    }
    config.validate().unwrap();
    config.resources.as_mut().unwrap().bundles.push(
        yaml::from_str("type: lxplugin\nlxPluginId: com.example.account\npath: again\n").unwrap(),
    );
    let msg = config.validate().unwrap_err().to_string();
    assert!(msg.contains("lxPluginId must be unique"), "{msg}");
}

#[test]
fn terminal_settings_app_id_is_supplied_through_its_own_key() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config
        .resources
        .as_mut()
        .unwrap()
        .bundles
        .push(ResourceBundleConfig {
            bundle_type: ResourceBundleType::Lxapp,
            app_id: "app.lingxia.terminal-settings".to_string(),
            lx_plugin_id: None,
            path: Some("terminal-settings".to_string()),
            package: None,
            version: None,
            permissions: None,
        });
    let msg = config.validate().unwrap_err().to_string();
    assert!(msg.contains("terminal.settings.path"), "{msg}");
}

#[test]
fn the_host_template_terminal_example_validates_once_uncommented() {
    let template = include_str!("../../templates/host-config/lingxia.yaml");
    let example: String = template
        .lines()
        .skip_while(|line| !line.starts_with("# When capabilities.terminal is true"))
        .skip(1)
        .take_while(|line| line.starts_with("# "))
        .map(|line| format!("{}\n", &line[2..]))
        .collect();
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Section {
        terminal: Option<TerminalConfig>,
    }
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.terminal = serde_yaml_ng::from_str::<Section>(&example)
        .unwrap()
        .terminal;
    assert!(config.terminal.is_some(), "{example}");
    config.validate().unwrap();
}

#[test]
fn terminal_settings_takes_one_source() {
    let parsed: TerminalConfig =
        serde_yaml_ng::from_str("settings: { path: terminal-settings }").unwrap();
    assert_eq!(
        parsed.settings.unwrap().path.as_deref(),
        Some("terminal-settings")
    );

    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.terminal = Some(serde_yaml_ng::from_str("settings: { path: a, package: b }").unwrap());
    let msg = config.validate().unwrap_err().to_string();
    assert!(
        msg.contains("terminal.settings must use either path or package"),
        "{msg}"
    );
}

#[test]
fn rejects_sdk_reserved_app_id_as_home_app_id() {
    let mut config =
        LingXiaConfig::new_android("my-app", "com.example.myapp", "app.lingxia.browser");
    // Drop the resources.bundles entry that new_android wrote pointing at the
    // reserved appId so the controlAppId check is the one that fires (not the
    // resources.bundles check).
    config.resources.as_mut().unwrap().bundles.clear();

    let err = config
        .validate()
        .expect_err("validate must reject reserved controlAppId");
    let msg = err.to_string();
    assert!(
        msg.contains("controlAppId") && msg.contains("app.lingxia.browser"),
        "error must mention controlAppId and the reserved id; got: {msg}"
    );
}

#[test]
fn desktop_runtime_is_baseline_on_desktop_only() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");

    // The layout host is baseline on desktop, with no opt-in flag required.
    // The browser is NOT baseline — without the `browser` capability there
    // is no browser-shell anywhere.
    assert!(config.desktop_runtime_enabled("macos"));
    assert!(config.desktop_runtime_enabled("windows"));
    assert!(!config.desktop_runtime_enabled("android"));
    assert!(!config.desktop_runtime_enabled("ios"));
    assert!(!config.desktop_runtime_enabled("harmony"));

    // Without the webview capability no platform links WebView code;
    // iOS, Harmony, macOS, and Windows enable their GPU feature by default
    // (Android passes `android-gpu` per ABI in the Android builder).
    assert_eq!(
        config.native_features_for_platform("android"),
        vec!["standard".to_string()]
    );
    assert_eq!(
        config.native_features_for_platform("ios"),
        vec!["standard".to_string(), "ios-gpu".to_string()]
    );
    assert_eq!(
        config.native_features_for_platform("harmony"),
        vec!["standard".to_string(), "harmony-gpu".to_string()]
    );
    assert_eq!(
        config.native_features_for_platform("macos"),
        vec!["standard".to_string(), "macos-gpu".to_string()]
    );
    assert_eq!(
        config.native_features_for_platform("windows"),
        vec!["standard".to_string(), "windows-gpu".to_string()]
    );
    // With it, desktop also takes WebView input.
    config.capabilities.as_mut().unwrap().webview = true;
    assert_eq!(
        config.native_features_for_platform("macos"),
        vec![
            "standard".to_string(),
            "webview".to_string(),
            "webview-input".to_string(),
            "macos-gpu".to_string()
        ]
    );
    assert_eq!(
        config.native_features_for_platform("harmony"),
        vec![
            "standard".to_string(),
            "webview".to_string(),
            "harmony-gpu".to_string()
        ]
    );
}

#[test]
fn platform_gpu_defaults_on_and_can_be_disabled_per_platform() {
    let ios_gpu = "ios-gpu".to_string();
    let harmony_gpu = "harmony-gpu".to_string();
    let macos_gpu = "macos-gpu".to_string();
    let windows_gpu = "windows-gpu".to_string();
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");

    // Default: each platform enables only its own GPU feature (Android is per-ABI).
    for (platform, expected) in [
        ("ios", &ios_gpu),
        ("harmony", &harmony_gpu),
        ("macos", &macos_gpu),
        ("windows", &windows_gpu),
    ] {
        let features = config.native_features_for_platform(platform);
        assert!(features.contains(expected), "{platform}");
        for other in [&ios_gpu, &harmony_gpu, &macos_gpu, &windows_gpu] {
            if other != expected {
                assert!(!features.contains(other), "{platform} leaked {other}");
            }
        }
    }
    let android_features = config.native_features_for_platform("android");
    for feature in [&ios_gpu, &harmony_gpu, &macos_gpu, &windows_gpu] {
        assert!(!android_features.contains(feature));
    }

    // Disabling per-platform gpu drops only that platform's GPU feature, keeping webview.
    config.capabilities.as_mut().unwrap().webview = true;
    config.ios = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    let ios_features = config.native_features_for_platform("ios");
    assert!(!ios_features.contains(&ios_gpu));
    assert!(ios_features.contains(&"webview".to_string()));
    assert!(
        config
            .native_features_for_platform("harmony")
            .contains(&harmony_gpu)
    );
    assert!(
        config
            .native_features_for_platform("macos")
            .contains(&macos_gpu)
    );

    config.ios = Some(serde_yaml_ng::from_str("gpu: true").unwrap());
    config.harmony = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    let harmony_features = config.native_features_for_platform("harmony");
    assert!(!harmony_features.contains(&harmony_gpu));
    assert!(harmony_features.contains(&"webview".to_string()));
    assert!(
        config
            .native_features_for_platform("ios")
            .contains(&ios_gpu)
    );

    config.harmony = Some(serde_yaml_ng::from_str("gpu: true").unwrap());
    config.macos = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    let macos_features = config.native_features_for_platform("macos");
    assert!(!macos_features.contains(&macos_gpu));
    assert!(macos_features.contains(&"webview".to_string()));
    assert!(
        config
            .native_features_for_platform("windows")
            .contains(&windows_gpu)
    );

    config.macos = Some(serde_yaml_ng::from_str("gpu: true").unwrap());
    config.windows = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    let windows_features = config.native_features_for_platform("windows");
    assert!(!windows_features.contains(&windows_gpu));
    assert!(windows_features.contains(&"webview".to_string()));
    assert!(
        config
            .native_features_for_platform("macos")
            .contains(&macos_gpu)
    );
}

#[test]
fn a_platform_leaves_out_the_gpu_renderer_only_when_told_to() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    for platform in ["android", "ios", "macos", "harmony", "windows"] {
        assert!(!config.leaves_out_gpu(platform), "{platform}");
    }
    config.windows = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    config.ios = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    assert!(config.leaves_out_gpu("windows") && config.leaves_out_gpu("ios"));
    assert!(!config.leaves_out_gpu("macos"));
    let android = config.android.as_mut().unwrap();
    android.gpu = Some(AndroidGpu::Abis(vec!["arm64-v8a".into()]));
    assert!(config.leaves_out_gpu("android"), "the other ABIs");
}

#[test]
fn cpu_desktops_drop_terminal_surfaces_and_features_independently() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.capabilities.as_mut().unwrap().terminal = true;
    config.surfaces = Some(serde_yaml_ng::from_str(
        "- {lxapp: my-app, role: main, launch: true}\n- {native: terminal, role: aside, edge: bottom}"
    ).unwrap());
    for (mac, win) in [(false, true), (true, false), (false, false)] {
        config.macos = Some(serde_yaml_ng::from_str(&format!("gpu: {mac}")).unwrap());
        config.windows = Some(serde_yaml_ng::from_str(&format!("gpu: {win}")).unwrap());
        for (target, enabled) in [("macos", mac), ("windows", win)] {
            let features = config
                .native_features_for_platform_with_extra(target, &["terminal-runtime".into()]);
            assert_eq!(features.iter().any(|f| f == "terminal-runtime"), enabled);
            let ui = config.resolved_ui_for_platform(target).unwrap().unwrap();
            assert_eq!(
                ui["surfaces"].as_array().unwrap().len(),
                if enabled { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn cpu_terminal_only_host_needs_an_alternative_root() {
    let mut config = LingXiaConfig::new_android("demo", "com.example.demo", "demo");
    config.capabilities.as_mut().unwrap().terminal = true;
    config.macos = Some(serde_yaml_ng::from_str("gpu: false").unwrap());
    config.surfaces =
        Some(serde_yaml_ng::from_str("- {native: terminal, role: main, launch: true}").unwrap());
    assert!(
        config
            .resolved_ui_for_platform("macos")
            .unwrap_err()
            .to_string()
            .contains("non-terminal root")
    );
}

#[test]
fn script_interrupt_is_a_macos_opt_in() {
    let interrupt = "jscore-interrupt".to_string();
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.macos = Some(serde_yaml_ng::from_str("deploymentTarget: \"12.0\"").unwrap());
    assert!(
        !config
            .native_features_for_platform("macos")
            .contains(&interrupt)
    );

    config.macos = Some(serde_yaml_ng::from_str("scriptInterrupt: true").unwrap());
    assert!(
        config
            .native_features_for_platform("macos")
            .contains(&interrupt)
    );
    // Never on iOS, where App Store review would see the SPI.
    for platform in ["ios", "android", "harmony", "windows"] {
        assert!(
            !config
                .native_features_for_platform(platform)
                .contains(&interrupt),
            "{platform}"
        );
    }
}

#[test]
fn windows_js_engine_is_the_hosts_choice() {
    let jscore = "windows-jscore".to_string();
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.windows = Some(serde_yaml_ng::from_str("appId: demo").unwrap());
    assert!(
        !config
            .native_features_for_platform("windows")
            .contains(&jscore)
    );

    config.windows = Some(serde_yaml_ng::from_str("jsEngine: jscore").unwrap());
    assert!(
        config
            .native_features_for_platform("windows")
            .contains(&jscore)
    );
    for platform in ["macos", "ios", "android", "harmony"] {
        assert!(
            !config
                .native_features_for_platform(platform)
                .contains(&jscore),
            "{platform}"
        );
    }
    assert!(serde_yaml_ng::from_str::<WindowsConfig>("jsEngine: v8").is_err());
}

#[test]
fn browser_capability_enables_runtime_cross_platform() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");

    // Off by default — no browser runtime on any platform.
    assert!(!config.browser_enabled());
    assert!(
        !config
            .native_features_for_platform("ios")
            .contains(&"browser-shell".to_string())
    );
    assert!(
        !config
            .native_features_for_platform("macos")
            .contains(&"browser-shell".to_string())
    );

    // Opt in: the browser runtime ships everywhere, mobile included.
    config.capabilities.as_mut().unwrap().webview = true;
    config.capabilities.as_mut().unwrap().browser = true;
    assert!(config.browser_enabled());
    for platform in ["ios", "android", "macos", "windows", "harmony"] {
        assert!(
            config
                .native_features_for_platform(platform)
                .contains(&"browser-shell".to_string()),
            "browser runtime missing on {platform}"
        );
    }
}

#[test]
fn phone_browser_does_not_enable_desktop_runtime() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.capabilities.as_mut().unwrap().webview = true;
    config.capabilities.as_mut().unwrap().browser = true;
    config.browser = Some(serde_yaml_ng::from_str("platforms: [ios, android]").unwrap());
    for platform in ["ios", "android"] {
        assert!(
            config
                .native_features_for_platform(platform)
                .contains(&"browser-shell".to_string())
        );
    }
    // The proxy feature implies browser-shell, so it must follow the list.
    config.capabilities.as_mut().unwrap().proxy = true;
    for platform in ["macos", "windows", "harmony"] {
        let features = config.native_features_for_platform(platform);
        assert!(!features.contains(&"browser-shell".to_string()));
        assert!(!features.contains(&"proxy".to_string()));
        assert!(!config.browser_enabled_for(platform));
    }
    config
        .browser
        .as_mut()
        .unwrap()
        .platforms
        .push("typo".to_string());
    assert!(config.validate().is_err());
}

#[test]
fn proxy_capability_adds_proxy_feature_on_desktop() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    // Proxy serves the browser, so it requires the browser capability.
    config.capabilities.as_mut().unwrap().webview = true;
    config.capabilities.as_mut().unwrap().browser = true;
    config.capabilities.as_mut().unwrap().proxy = true;

    assert!(config.proxy_enabled("macos"));
    assert!(!config.proxy_enabled("android"));
    assert_eq!(
        config.native_features_for_platform("macos"),
        vec![
            "standard".to_string(),
            "webview".to_string(),
            "browser-shell".to_string(),
            "webview-input".to_string(),
            "proxy".to_string(),
            "macos-gpu".to_string(),
        ]
    );
}

#[test]
fn proxy_requires_browser_capability() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.capabilities.as_mut().unwrap().proxy = true;
    // Browser off: proxy has nothing to serve, so it stays disabled.
    assert!(!config.proxy_enabled("macos"));
}

#[test]
fn terminal_capability_enables_macos_and_windows_runtime() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.capabilities.as_mut().unwrap().terminal = true;

    assert!(config.desktop_runtime_enabled("macos"));
    assert!(config.terminal_enabled("windows"));
    assert!(!config.control_enabled("macos"));
    assert!(!config.desktop_runtime_enabled("android"));
    assert_eq!(
        config.native_features_for_platform("macos"),
        vec![
            "standard".to_string(),
            "terminal-runtime".to_string(),
            "macos-gpu".to_string(),
        ]
    );
    assert_eq!(
        config.native_features_for_platform("windows"),
        vec![
            "standard".to_string(),
            "terminal-runtime".to_string(),
            "windows-gpu".to_string(),
        ]
    );
}

#[test]
fn resolve_env_applies_builtin_suffix_with_single_server() {
    // Single top-level server. Each env still gets its built-in suffix.
    let config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");

    let dev = config.resolve_env(AppEnv::Dev).unwrap();
    assert_eq!(dev.version, AppEnv::Dev);
    assert_eq!(dev.lingxia_server, "https://api.example.com");
    assert_eq!(dev.effective_package_id_suffix(), Some(".dev"));

    let release = config.resolve_env(AppEnv::Prod).unwrap();
    assert_eq!(release.lingxia_server, "https://api.example.com");
    assert_eq!(release.effective_package_id_suffix(), None);
}

#[test]
fn parse_cli_accepts_only_dev_and_prod() {
    assert_eq!(AppEnv::parse_cli("dev").unwrap(), AppEnv::Dev);
    assert_eq!(AppEnv::parse_cli("prod").unwrap(), AppEnv::Prod);
    for rejected in ["developer", "preview", "release", "develop"] {
        let err = AppEnv::parse_cli(rejected).unwrap_err().to_string();
        assert!(
            err.contains("channel")
                || err.contains("unknown env")
                || err.contains("not a host env"),
            "{rejected}: {err}"
        );
    }
}

#[test]
fn resolve_env_per_env_server_routes_by_version() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.lingxia_server = Some(LingxiaServer::PerEnv(PerEnvServer {
        dev: Some("http://localhost:8080".to_string()),
        prod: Some("https://prod.example.com".to_string()),
    }));

    let dev = config.resolve_env(AppEnv::Dev).unwrap();
    assert_eq!(dev.lingxia_server, "http://localhost:8080");

    let prod = config.resolve_env(AppEnv::Prod).unwrap();
    assert_eq!(prod.lingxia_server, "https://prod.example.com");
}

#[test]
fn package_id_suffix_yaml_is_rejected() {
    let yaml = r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 1.0.0
  platforms: [android]
  controlAppId: my-app
  packageIdSuffix:
    dev: ".internal"
android:
  packageId: com.example.myapp
"#;
    let err = yaml::from_str::<LingXiaConfig>(yaml)
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown field `packageIdSuffix`"), "{err}");
}

#[test]
fn resolve_env_no_server_config_is_empty_string() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.app.as_mut().unwrap().lingxia_server = None;

    let env = config.resolve_env(AppEnv::Prod).unwrap();
    assert_eq!(env.lingxia_server, "");
    assert!(env.app_link_hosts.is_empty());
}

#[test]
fn resolve_env_single_app_link_hosts_apply_to_every_env() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.app_links = Some(AppLinksConfig {
        hosts: AppLinkHosts::Single(vec!["app.example.com".to_string()]),
    });

    let dev = config.resolve_env(AppEnv::Dev).unwrap();
    assert_eq!(dev.app_link_hosts, ["app.example.com"]);
    let release = config.resolve_env(AppEnv::Prod).unwrap();
    assert_eq!(release.app_link_hosts, ["app.example.com"]);
}

#[test]
fn resolve_env_per_env_app_link_hosts_route_by_version() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.app_links = Some(AppLinksConfig {
        hosts: AppLinkHosts::PerEnv(PerEnvHosts {
            dev: Some(vec!["app-dev.example.com".to_string()]),
            prod: Some(vec!["app.example.com".to_string()]),
        }),
    });

    let dev = config.resolve_env(AppEnv::Dev).unwrap();
    assert_eq!(dev.app_link_hosts, ["app-dev.example.com"]);

    let prod = config.resolve_env(AppEnv::Prod).unwrap();
    assert_eq!(prod.app_link_hosts, ["app.example.com"]);
}

#[test]
fn app_links_hosts_accepts_single_list_and_per_env_map() {
    let single = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 1.0.0
  platforms: [android]
  controlAppId: my-app
android:
  packageId: com.example.myapp
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
appLinks:
  hosts:
    - app.example.com
"#,
    )
    .unwrap();
    assert_eq!(
        single.app_links.unwrap().hosts,
        AppLinkHosts::Single(vec!["app.example.com".to_string()])
    );

    let per_env = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 1.0.0
  platforms: [android]
  controlAppId: my-app
android:
  packageId: com.example.myapp
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
appLinks:
  hosts:
    dev:
      - app-dev.example.com
    prod:
      - app.example.com
"#,
    )
    .unwrap();
    assert_eq!(
        per_env.app_links.unwrap().hosts,
        AppLinkHosts::PerEnv(PerEnvHosts {
            dev: Some(vec!["app-dev.example.com".to_string()]),
            prod: Some(vec!["app.example.com".to_string()]),
        })
    );
}

#[test]
fn app_links_per_env_map_requires_at_least_one_env() {
    let err = load_config_yaml(
        r#"
app:
  projectName: my-app
  packageId: com.example.myapp
  productName: My App
  productVersion: 1.0.0
  platforms: [android]
  controlAppId: my-app
android:
  packageId: com.example.myapp
resources:
  bundles:
    - type: lxapp
      appId: my-app
      path: my-app
appLinks:
  hosts: {}
"#,
    )
    .unwrap_err()
    .to_string();
    assert!(
        err.contains("appLinks.hosts must configure at least one of dev or prod"),
        "{err}"
    );
}

#[test]
fn save_and_load_yaml() {
    let temp = TempDir::new().unwrap();
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.theme = Some(ProductTheme(ProductThemeFields {
        id: Some("ocean".into()),
        ..Default::default()
    }));

    config.save(temp.path()).unwrap();

    let loaded = LingXiaConfig::load(temp.path()).unwrap();
    assert_eq!(loaded.app.as_ref().unwrap().project_name, "my-app");
    assert_eq!(
        loaded.theme.as_ref().and_then(ProductTheme::id),
        Some("ocean")
    );
    assert!(temp.path().join(HOST_CONFIG_FILE).exists());
}

#[test]
fn theme_is_an_id_or_a_map_and_colours_point_at_theme_files() {
    let theme: ProductTheme = yaml::from_str("ocean").unwrap();
    assert_eq!(theme.id(), Some("ocean"));
    let theme: ProductTheme = yaml::from_str("defaultAppearance: dark").unwrap();
    assert_eq!(theme.id(), None);
    assert!(theme.runtime().is_some());
    let error = yaml::from_str::<ProductTheme>("light:\n  accentColor: \"#a1b2c3\"")
        .unwrap_err()
        .to_string();
    assert!(error.contains("themes/<id>.json"), "{error}");
}

#[test]
fn browser_requires_webview() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    config.capabilities.as_mut().unwrap().browser = true;
    let error = config.validate().unwrap_err().to_string();
    assert!(
        error.contains("add `webview: true` or remove `browser`"),
        "{error}"
    );
    config.capabilities.as_mut().unwrap().webview = true;
    config.validate().expect("browser with webview");
}

#[test]
fn browser_use_requires_browser_without_surfaces() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let capabilities = config.capabilities.as_mut().unwrap();
    capabilities.browser_use = true;
    capabilities.browser = false;
    assert!(config.surfaces.is_none());

    let error = config.validate().unwrap_err().to_string();
    assert!(error.contains("capabilities.browserUse drives the in-app browser"));
}

#[test]
fn theme_yaml_rejects_alpha_and_unknown_tokens() {
    for theme in [
        "  light:\n    accentColor: '#80A1B2C3'",
        "  light:\n    sidebarBackgroundColor: '#A1B2C3'",
    ] {
        let yaml = format!(
            "app:\n  projectName: demo\n  packageId: com.example.demo\n  productName: Demo\n  productVersion: 0.1.0\n  platforms: [android]\n  controlAppId: home\ntheme:\n{theme}\n"
        );
        assert!(yaml::from_str::<LingXiaConfig>(&yaml).is_err(), "{theme}");
    }
}

#[test]
fn macos_host_requires_surfaces() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("surfaces is required for macOS host app projects"));
}

#[test]
fn rejects_root_ui_schema() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos]
  controlAppId: demo-home
ui:
  launch:
    initialSurface: main
  surfaces: []
  activators: []
"#;

    let err = yaml::from_str::<LingXiaConfig>(yaml)
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown field `ui`"));
}

#[test]
fn rejects_unknown_app_platform_token() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macoss]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("app.platforms[0]"), "{err}");
    assert!(err.contains("macoss"), "{err}");
}

#[test]
fn rejects_unknown_surface_platform_token() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, android]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
    platforms: [andriod]
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("surface 'home'"), "{err}");
    assert!(err.contains("unsupported platform 'andriod'"), "{err}");
}

#[test]
fn rejects_empty_surface_platforms() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
    platforms: []
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("platforms must not be empty"), "{err}");
}

#[test]
fn rejects_surface_platform_outside_app_platforms() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [ios]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
    platforms: [macos]
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("surface 'home'"), "{err}");
    assert!(err.contains("not listed in app.platforms"), "{err}");
}

#[test]
fn rejects_terminal_surface_on_mobile_platforms() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [ios, macos]
  controlAppId: home
capabilities:
  terminal: true
surfaces:
  - lxapp: home
    role: main
    launch: true
  - native: terminal
    role: aside
    edge: bottom
    platforms: [ios]
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("surface 'terminal'"), "{err}");
    assert!(
        err.contains("only supports platforms: macos, windows"),
        "{err}"
    );
}

#[test]
fn omitted_terminal_surface_platforms_follow_app_platforms() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [ios, macos]
  controlAppId: home
capabilities:
  terminal: true
surfaces:
  - lxapp: home
    role: main
    launch: true
  - native: terminal
    role: aside
    edge: bottom
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("surface 'terminal'"), "{err}");
    assert!(
        err.contains("only supports platforms: macos, windows"),
        "{err}"
    );
}

#[test]
fn macos_ui_accepts_current_runtime_subset() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "my-app"
            }
        }, {
            "id": "side",
            "role": "aside",
            "attachTo": "main",
            "edge": "end",
            "content": {
                "kind": "lxapp",
                "appId": "my-side-app"
            }
        }],
        "activators": [{
            "id": "sideButton",
            "kind": "sidebarItem",
            "hostSurface": "main",
            "action": {
                "kind": "toggleSurface",
                "surface": "side"
            }
        }]
    }));

    config.validate().unwrap();
}

#[test]
fn macos_ui_filters_non_macos_platform_surfaces() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "platforms": ["macos"],
            "content": {
                "kind": "lxapp",
                "appId": "my-app"
            }
        }, {
            "id": "windowsMain",
            "role": "main",
            "platforms": ["windows"],
            "content": {
                "kind": "lxapp",
                "appId": "win-app"
            }
        }, {
            "id": "windowsSide",
            "role": "aside",
            "attachTo": "windowsMain",
            "edge": "end",
            "platforms": ["windows"],
            "content": {
                "kind": "lxapp",
                "appId": "win-side"
            }
        }],
        "activators": [{
            "id": "windowsSideButton",
            "kind": "sidebarItem",
            "hostSurface": "windowsMain",
            "action": {
                "kind": "toggleSurface",
                "surface": "windowsSide"
            }
        }]
    }));

    config.validate().unwrap();
}

#[test]
fn macos_ui_rejects_duplicate_surface_id_before_platform_filter() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "platforms": ["macos"],
            "content": {
                "kind": "lxapp",
                "appId": "my-app"
            }
        }, {
            "id": "main",
            "role": "main",
            "platforms": ["windows"],
            "content": {
                "kind": "lxapp",
                "appId": "win-app"
            }
        }],
        "activators": []
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("duplicate ui surface id 'main'"), "{err}");
}

#[test]
fn macos_ui_accepts_terminal_aside_panel_bottom() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.capabilities.as_mut().unwrap().terminal = true;
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "my-app"
            }
        }, {
            "id": "terminal",
            "role": "aside",
            "attachTo": "main",
            "edge": "bottom",
            "content": {
                "kind": "native",
                "name": "terminal"
            }
        }],
        "activators": [{
            "id": "terminalSidebar",
            "kind": "sidebarItem",
            "hostSurface": "main",
            "action": {
                "kind": "toggleSurface",
                "surface": "terminal"
            }
        }]
    }));

    config.validate().unwrap();
}

#[test]
fn macos_ui_rejects_terminal_when_capability_disabled() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "my-app"
            }
        }, {
            "id": "terminal",
            "role": "aside",
            "attachTo": "main",
            "edge": "bottom",
            "content": {
                "kind": "native",
                "name": "terminal"
            }
        }],
        "activators": [{
            "id": "terminalSidebar",
            "kind": "sidebarItem",
            "hostSurface": "main",
            "action": {
                "kind": "toggleSurface",
                "surface": "terminal"
            }
        }]
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("capabilities.terminal is not enabled"));
}

#[test]
fn macos_ui_rejects_terminal_non_bottom_edge() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.capabilities.as_mut().unwrap().terminal = true;
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }, {
            "id": "terminal",
            "role": "aside",
            "attachTo": "main",
            "edge": "end",
            "content": {
                "kind": "native",
                "name": "terminal"
            }
        }],
        "activators": []
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("must use edge 'top' or 'bottom'"));
}

#[test]
fn macos_ui_rejects_terminal_backend() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.capabilities.as_mut().unwrap().terminal = true;
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }, {
            "id": "terminal",
            "role": "aside",
            "attachTo": "main",
            "edge": "bottom",
            "content": {
                "kind": "native",
                "name": "terminal",
                "backend": "xterm"
            }
        }],
        "activators": []
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("must not set content.backend"));
}

#[test]
fn macos_ui_accepts_titlebar_item() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }],
        "activators": [{
            "id": "titlebarAction",
            "kind": "titlebarItem",
            "hostSurface": "main",
            "action": {
                "kind": "openSurface",
                "surface": "main"
            }
        }]
    }));

    config.validate().unwrap();
}

#[test]
fn macos_ui_rejects_non_macos_activators() {
    for kind in ["trayItem", "deepLink"] {
        let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
        let app = config.app.as_mut().unwrap();
        app.platforms = vec!["macos".to_string()];
        config.generated_ui = Some(serde_json::json!({
            "launch": {
                "initialSurface": "main"
            },
            "surfaces": [{
                "id": "main",
                "role": "main",
                "content": {
                    "kind": "lxapp",
                    "appId": "main"
                }
            }],
            "activators": [{
                "id": kind,
                "kind": kind,
                "action": {
                    "kind": "openSurface",
                    "surface": "main"
                }
            }]
        }));

        let err = config.validate().unwrap_err().to_string();
        assert!(err.contains("unknown kind"), "{kind}: {err}");
    }
}

#[test]
fn macos_ui_rejects_invalid_host_surface_usage() {
    let mut missing_host = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    missing_host.app.as_mut().unwrap().platforms = vec!["macos".to_string()];
    missing_host.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }],
        "activators": [{
            "id": "sidebar",
            "kind": "sidebarItem",
            "action": {
                "kind": "openSurface",
                "surface": "main"
            }
        }]
    }));
    let err = missing_host.validate().unwrap_err().to_string();
    assert!(err.contains("hostSurface"));

    let mut app_level_host = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    app_level_host.app.as_mut().unwrap().platforms = vec!["macos".to_string()];
    app_level_host.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }],
        "activators": [{
            "id": "dock",
            "kind": "appActivation",
            "hostSurface": "main",
            "action": {
                "kind": "openSurface",
                "surface": "main"
            }
        }]
    }));
    let err = app_level_host.validate().unwrap_err().to_string();
    assert!(err.contains("cannot set hostSurface"));
}

#[test]
fn macos_ui_rejects_duplicate_content_app_id() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "shared"
            }
        }, {
            "id": "panel",
            "role": "aside",
            "attachTo": "main",
            "edge": "end",
            "content": {
                "kind": "lxapp",
                "appId": "shared"
            }
        }],
        "activators": []
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("unique lxapp content.appId"));
}

/// Empty declaration with the given role; set exactly one content key.
fn surface_decl(role: SurfaceRole) -> SurfaceDecl {
    SurfaceDecl {
        lxapp: None,
        page: None,
        query: None,
        url: None,
        native: None,
        role,
        launch: false,
        edge: None,
        size: None,
        tray: None,
        platforms: None,
        guests: false,
    }
}

fn lxapp_decl(app_id: &str, role: SurfaceRole) -> SurfaceDecl {
    SurfaceDecl {
        lxapp: Some(app_id.into()),
        ..surface_decl(role)
    }
}

#[test]
fn surfaces_maps_showcase_to_internal_ui() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("lingxia-showcase", SurfaceRole::Main)
        },
        SurfaceDecl {
            edge: Some("end".into()),
            ..lxapp_decl("lingxia-chat", SurfaceRole::Aside)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            // No edge: the terminal defaults to bottom.
            ..surface_decl(SurfaceRole::Aside)
        },
    ];

    let ui = surfaces_to_ui(&surfaces, true, false).unwrap();
    let expected = serde_json::json!({
        "launch": {
            "initialSurface": "lingxia-showcase",
            "openOnLaunch": true
        },
        "surfaces": [
            {
                "id": "lingxia-showcase",
                "role": "main",
                "content": { "kind": "lxapp", "appId": "lingxia-showcase" }
            },
            {
                "id": "lingxia-chat",
                "role": "aside",
                "attachTo": "lingxia-showcase",
                "edge": "end",
                "content": { "kind": "lxapp", "appId": "lingxia-chat" }
            },
            {
                "id": "terminal",
                "role": "aside",
                "attachTo": "lingxia-showcase",
                "edge": "bottom",
                "size": { "height": 320 },
                "content": { "kind": "native", "name": "terminal" }
            }
        ],
        "activators": []
    });
    assert_eq!(ui, expected);

    // Full config round-trip: apply_surfaces + validate must accept it.
    let mut config = LingXiaConfig::new_android("lingxia", "com.example", "lingxia-showcase");
    config.app.as_mut().unwrap().platforms = vec!["macos".to_string()];
    config.capabilities.as_mut().unwrap().terminal = true;
    config.generated_ui = None;
    config.surfaces = Some(surfaces);
    config.apply_surfaces().unwrap();
    config.validate().unwrap();
}

#[test]
fn guests_opt_in_reaches_ui_and_skips_floats() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            guests: true,
            ..surface_decl(SurfaceRole::Aside)
        },
        SurfaceDecl {
            edge: Some("end".into()),
            ..lxapp_decl("chat", SurfaceRole::Aside)
        },
    ];
    let ui = surfaces_to_ui(&surfaces, true, false).unwrap();
    let declared = ui["surfaces"].as_array().unwrap();
    assert_eq!(declared[1]["guests"], serde_json::json!(true));
    assert!(declared[2].get("guests").is_none());

    let float = vec![SurfaceDecl {
        guests: true,
        tray: Some(SurfaceTray {
            icon: Some("icons/tray.svg".into()),
            label: None,
            action: None,
            exclusive: false,
            size: None,
        }),
        ..lxapp_decl("home", SurfaceRole::Float)
    }];
    let err = surfaces_to_ui(&float, false, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("guests is only valid on a main or aside"),
        "{err}"
    );
}

#[test]
fn surfaces_maps_tray_to_menubar_item_and_no_launch() {
    let surfaces = vec![SurfaceDecl {
        tray: Some(SurfaceTray {
            icon: Some("icons/tray.svg".into()),
            label: Some("Demo".into()),
            action: Some(SurfaceTrayAction::Activate),
            exclusive: false,
            size: None,
        }),
        ..lxapp_decl("home", SurfaceRole::Main)
    }];

    let ui = surfaces_to_ui(&surfaces, false, false).unwrap();
    let expected = serde_json::json!({
        "launch": {
            "initialSurface": "home",
            "openOnLaunch": false
        },
        "surfaces": [{
            "id": "home",
            "role": "main",
            "content": { "kind": "lxapp", "appId": "home" }
        }],
        "activators": [{
            "id": "homeTray",
            "kind": "menuBarItem",
            "icon": "icons/tray.svg",
            "label": "Demo",
            "action": { "kind": "openSurface", "surface": "home" }
        }]
    });
    assert_eq!(ui, expected);

    let mut config = LingXiaConfig::new_android("demo", "com.example", "home");
    config.app.as_mut().unwrap().platforms = vec!["macos".to_string()];
    config.generated_ui = None;
    config.surfaces = Some(surfaces);
    config.apply_surfaces().unwrap();
    config.validate().unwrap();
}

#[test]
fn surfaces_maps_float_tray_to_anchored_popover() {
    // A pure tray-popover app: one float surface with a tray, no main. It must
    // emit role: float + anchor: activator (the runtime's anchored panel) and
    // launch into the tray with no dock icon.
    let surfaces = vec![SurfaceDecl {
        tray: Some(SurfaceTray {
            icon: Some("icons/tray.svg".into()),
            label: Some("Panel".into()),
            action: None,
            exclusive: true,
            size: Some(SurfaceSize {
                width: Some(320),
                height: Some(480),
            }),
        }),
        ..lxapp_decl("panel", SurfaceRole::Float)
    }];

    let ui = surfaces_to_ui(&surfaces, false, false).unwrap();
    let expected = serde_json::json!({
        "launch": {
            "initialSurface": "panel",
            "openOnLaunch": false,
            "hideDockIcon": true
        },
        "surfaces": [{
            "id": "panel",
            "role": "float",
            "anchor": "activator",
            "content": { "kind": "lxapp", "appId": "panel" },
            "size": { "width": 320, "height": 480 }
        }],
        "activators": [{
            "id": "panelTray",
            "kind": "menuBarItem",
            "icon": "icons/tray.svg",
            "label": "Panel",
            "action": { "kind": "toggleSurface", "surface": "panel" }
        }]
    });
    assert_eq!(ui, expected);
}

#[test]
fn surfaces_maps_url_declarations_to_url_content() {
    let surfaces = vec![SurfaceDecl {
        url: Some("https://example.com/docs".into()),
        launch: true,
        ..surface_decl(SurfaceRole::Main)
    }];

    let ui = surfaces_to_ui(&surfaces, false, true).unwrap();
    assert_eq!(
        ui["surfaces"][0],
        serde_json::json!({
            "id": "https://example.com/docs",
            "role": "main",
            "content": { "kind": "url", "url": "https://example.com/docs" }
        })
    );
}

#[test]
fn surfaces_rejects_url_without_browser_capability() {
    let surfaces = vec![SurfaceDecl {
        url: Some("https://example.com".into()),
        launch: true,
        ..surface_decl(SurfaceRole::Main)
    }];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("browser capability"), "{err}");
}

#[test]
fn surfaces_reject_url_asides_on_every_platform() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            url: Some("https://example.com/docs".into()),
            ..surface_decl(SurfaceRole::Aside)
        },
    ];

    for &platform in AUTHORING_PLATFORMS {
        let err = surfaces_to_ui_for_target(&surfaces, false, true, platform, "home")
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("role: aside")
                && err.contains("lx.nav.open({ url }, { placement: 'aside' })"),
            "{platform}: {err}"
        );
    }
}

#[test]
fn editor_schema_limits_url_declarations_to_main() {
    let validator = jsonschema::options().build(&schema()).unwrap();
    let mut host = json!({ "surfaces": [
        { "url": "https://example.com", "role": "main" },
        { "lxapp": "assistant", "role": "aside" }
    ] });
    assert!(validator.is_valid(&host));
    host["surfaces"][0]["role"] = json!("aside");
    assert!(!validator.is_valid(&host));
}

#[test]
fn surfaces_reject_plain_http_url() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities:
  webview: true
  browser: true
surfaces:
  - url: http://example.com
    role: main
    launch: true
"#;

    let err = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(err.contains("url scheme must be https"), "{err}");
}

#[test]
fn surfaces_rejects_entry_without_content_key() {
    let surfaces = vec![surface_decl(SurfaceRole::Main)];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("exactly one content key"), "{err}");
}

#[test]
fn surfaces_rejects_multiple_content_keys() {
    let surfaces = vec![SurfaceDecl {
        url: Some("https://example.com".into()),
        ..lxapp_decl("home", SurfaceRole::Main)
    }];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("more than one content key"), "{err}");
}

#[test]
fn surfaces_rejects_page_selector_without_lxapp_content() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            url: Some("https://example.com".into()),
            page: Some("inspector".into()),
            tray: Some(SurfaceTray {
                icon: None,
                label: None,
                action: None,
                exclusive: false,
                size: None,
            }),
            ..surface_decl(SurfaceRole::Float)
        },
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("page is only valid for lxapp content"),
        "{err}"
    );
}

#[test]
fn surfaces_rejects_native_float_for_now() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            tray: Some(SurfaceTray {
                icon: None,
                label: None,
                action: None,
                exclusive: false,
                size: None,
            }),
            ..surface_decl(SurfaceRole::Float)
        },
    ];
    let err = surfaces_to_ui(&surfaces, true, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("native surfaces do not support role: float"),
        "{err}"
    );
}

#[test]
fn surfaces_accepts_launch_on_url_main() {
    let surfaces = vec![SurfaceDecl {
        url: Some("https://example.com".into()),
        launch: true,
        ..surface_decl(SurfaceRole::Main)
    }];
    let ui = surfaces_to_ui(&surfaces, false, true).unwrap();
    assert_eq!(ui["launch"]["initialSurface"], "https://example.com");
    assert_eq!(ui["launch"]["openOnLaunch"], true);
    assert_eq!(ui["surfaces"][0]["content"]["kind"], "url");
}

#[test]
fn surfaces_resolve_macos_main_separately_from_windows_home() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, windows]
  controlAppId: home
capabilities:
  webview: true
  browser: true
surfaces:
  - url: https://example.com/macos
    role: main
    launch: true
    platforms: [macos]
  - lxapp: home
    role: main
    launch: true
    platforms: [windows]
"#;

    let config = load_config_yaml(yaml).unwrap();
    let macos = config.resolved_ui_for_platform("macos").unwrap().unwrap();
    let windows = config.resolved_ui_for_platform("windows").unwrap().unwrap();

    assert_eq!(
        macos["launch"]["initialSurface"],
        "https://example.com/macos"
    );
    assert_eq!(macos["surfaces"][0]["content"]["kind"], "url");
    assert_eq!(windows["launch"]["initialSurface"], "home");
    assert_eq!(windows["surfaces"][0]["content"]["kind"], "lxapp");
    assert_eq!(windows["surfaces"][0]["content"]["appId"], "home");
}

#[test]
fn surfaces_accepts_native_terminal_main_on_windows() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities:
  terminal: true
surfaces:
  - native: terminal
    role: main
    launch: true
"#;

    let config = load_config_yaml(yaml).unwrap();
    let windows = config.resolved_ui_for_platform("windows").unwrap().unwrap();
    assert_eq!(windows["launch"]["initialSurface"], "terminal");
    assert_eq!(windows["surfaces"][0]["content"]["kind"], "native");
    assert_eq!(windows["surfaces"][0]["content"]["name"], "terminal");
}

#[test]
fn desktop_native_main_accepts_omitted_home_lxapp() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, windows]
features:
  appService: false
capabilities:
  terminal: true
surfaces:
  - native: terminal
    role: main
    launch: true
"#;

    let config = load_config_yaml(yaml).unwrap();
    assert!(config.app.unwrap().home_app_id.is_none());
}

#[test]
fn host_without_home_rejects_mobile_targets() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows, android]
features:
  appService: false
capabilities:
  terminal: true
surfaces:
  - native: terminal
    role: main
    launch: true
    platforms: [windows]
"#;

    let error = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(
        error.contains("controlAppId is required for android"),
        "{error}"
    );
}

#[test]
fn host_without_home_rejects_app_service() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
capabilities:
  webview: true
  browser: true
surfaces:
  - native: browser
    role: main
    launch: true
"#;

    let error = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(
        error.contains("features.appService must be false"),
        "{error}"
    );
}

#[test]
fn host_without_home_rejects_non_native_main() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
features:
  appService: false
capabilities:
  webview: true
  browser: true
surfaces:
  - url: https://example.com
    role: main
    launch: true
"#;

    let error = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(error.contains("main must be native"), "{error}");
}

#[test]
fn surfaces_accepts_url_main_on_windows() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities:
  webview: true
  browser: true
surfaces:
  - url: https://example.com/windows
    role: main
    launch: true
"#;

    let config = load_config_yaml(yaml).unwrap();
    assert!(config.generated_ui.is_some());
    assert!(config.browser.is_none());
    let windows = config.resolved_ui_for_platform("windows").unwrap().unwrap();
    assert_eq!(
        windows["launch"]["initialSurface"],
        "https://example.com/windows"
    );
    assert_eq!(windows["surfaces"][0]["content"]["kind"], "url");
}

#[test]
fn static_settings_schema_survives_six_desktop_host_shapes() {
    let cases = [
        (
            "Logic home",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
features: { appService: true }
settingsDestination: { kind: controlAppPage, appId: home, page: settings }
surfaces: [{ lxapp: home, role: main, launch: true }]
"#,
            Some("controlAppPage"),
        ),
        (
            "logic:false home",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
features: { appService: false }
settingsDestination: { kind: controlAppPage, appId: home, page: settings }
surfaces: [{ lxapp: home, role: main, launch: true }]
"#,
            Some("controlAppPage"),
        ),
        (
            "browser main",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities: { webview: true, browser: true }
browser: { webui: { path: ./browser } }
settingsDestination: { kind: browserControlPage, route: /settings }
surfaces: [{ native: browser, role: main, launch: true }]
"#,
            Some("browserControlPage"),
        ),
        (
            "terminal main",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities: { terminal: true }
settingsDestination: { kind: nativeAction, actionId: openPreferences }
surfaces: [{ native: terminal, role: main, launch: true }]
"#,
            Some("nativeAction"),
        ),
        (
            "URL main",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
  controlAppId: home
capabilities: { webview: true, browser: true }
browser: { webui: { path: ./browser } }
settingsDestination: { kind: browserControlPage, route: /settings }
surfaces: [{ url: https://example.com, role: main, launch: true }]
"#,
            Some("browserControlPage"),
        ),
        (
            "pure native",
            r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [windows]
features: { appService: false }
capabilities: { terminal: true }
surfaces: [{ native: terminal, role: main, launch: true }]
"#,
            None,
        ),
    ];

    for (shape, yaml, expected_kind) in cases {
        let config =
            load_config_yaml(yaml).unwrap_or_else(|error| panic!("{shape} config failed: {error}"));
        let actual_kind =
            config
                .settings_destination
                .as_ref()
                .map(|destination| match destination {
                    SettingsDestination::ControlAppPage { .. } => "controlAppPage",
                    SettingsDestination::BrowserControlPage { .. } => "browserControlPage",
                    SettingsDestination::NativeAction { .. } => "nativeAction",
                });
        assert_eq!(actual_kind, expected_kind, "{shape}");
    }
}

#[test]
fn surfaces_keep_mobile_home_launch_separate_from_desktop_native_main() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, android]
  controlAppId: home
capabilities:
  webview: true
  browser: true
surfaces:
  - native: browser
    role: main
    launch: true
    platforms: [macos]
  - lxapp: home
    role: main
    launch: true
    platforms: [android]
"#;

    let config = load_config_yaml(yaml).unwrap();
    let macos = config.resolved_ui_for_platform("macos").unwrap().unwrap();
    let android = config.resolved_ui_for_platform("android").unwrap().unwrap();

    assert_eq!(macos["launch"]["initialSurface"], "browser");
    assert_eq!(android["launch"]["initialSurface"], "home");
    assert_eq!(android["surfaces"][0]["content"]["appId"], "home");
}

#[test]
fn surfaces_allow_same_home_lxapp_for_disjoint_platform_roots() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, windows, ios, android, harmony]
  controlAppId: home
surfaces:
  - lxapp: home
    role: float
    platforms: [macos, windows]
    page: tray
    query:
      source: tray
      compact: true
    tray:
      action: toggle
  - lxapp: home
    role: main
    launch: true
    platforms: [ios, android, harmony]
"#;

    let config = load_config_yaml(yaml).unwrap();
    for platform in ["macos", "windows"] {
        let ui = config.resolved_ui_for_platform(platform).unwrap().unwrap();
        assert_eq!(ui["surfaces"][0]["role"], "float");
        assert_eq!(ui["surfaces"][0]["content"]["page"], "tray");
        assert_eq!(ui["surfaces"][0]["content"]["query"]["source"], "tray");
        assert_eq!(ui["surfaces"][0]["content"]["query"]["compact"], true);
        assert_eq!(ui["launch"]["openOnLaunch"], false);
    }
    for platform in ["ios", "android", "harmony"] {
        let ui = config.resolved_ui_for_platform(platform).unwrap().unwrap();
        assert_eq!(ui["surfaces"][0]["role"], "main");
        assert_eq!(ui["launch"]["openOnLaunch"], true);
    }
}

#[test]
fn surfaces_reject_nested_lxapp_query_values() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
    page: home
    query:
      nested: { value: unsupported }
"#;

    let error = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(
        error.contains("query value for 'nested' must be a string, number, boolean, or null"),
        "{error}"
    );
}

#[test]
fn surfaces_still_reject_duplicate_ids_on_one_platform() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos]
  controlAppId: home
surfaces:
  - lxapp: home
    role: main
    launch: true
  - lxapp: home
    role: main
"#;

    let error = load_config_yaml(yaml).unwrap_err().to_string();
    assert!(
        error.contains("duplicate declaration for 'home' on macos"),
        "{error}"
    );
}

#[test]
fn surfaces_allow_platform_specific_trays() {
    let yaml = r#"
app:
  projectName: demo
  packageId: com.example.demo
  productName: Demo
  productVersion: 0.1.0
  platforms: [macos, windows]
  controlAppId: home
surfaces:
  - lxapp: home
    role: float
    platforms: [macos]
    tray: { action: toggle }
  - lxapp: home
    role: float
    platforms: [windows]
    tray: { action: toggle }
"#;

    let config = load_config_yaml(yaml).unwrap();
    for platform in ["macos", "windows"] {
        let ui = config.resolved_ui_for_platform(platform).unwrap().unwrap();
        assert_eq!(ui["surfaces"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn surfaces_rejects_size_on_main() {
    let surfaces = vec![SurfaceDecl {
        launch: true,
        size: Some(SurfaceSize {
            width: Some(320),
            height: None,
        }),
        ..lxapp_decl("home", SurfaceRole::Main)
    }];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("size is only valid on an aside"), "{err}");
}

#[test]
fn surfaces_rejects_float_without_tray() {
    let surfaces = vec![lxapp_decl("panel", SurfaceRole::Float)];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("tray-anchored popover"), "got: {err}");
}

#[test]
fn surfaces_rejects_unsupported_tray_action() {
    let yaml = r#"
surfaces:
  - lxapp: home
    role: main
    tray:
      action: open
"#;

    let err = yaml::from_str::<LingXiaConfig>(yaml)
        .unwrap_err()
        .to_string();
    assert!(err.contains("unknown variant"), "{err}");
    assert!(err.contains("toggle") && err.contains("activate"), "{err}");
}

#[test]
fn surfaces_rejects_multiple_tray_entries() {
    let empty_tray = SurfaceTray {
        icon: None,
        label: None,
        action: None,
        exclusive: false,
        size: None,
    };
    let surfaces = vec![
        SurfaceDecl {
            tray: Some(empty_tray.clone()),
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            edge: Some("end".into()),
            tray: Some(empty_tray),
            ..lxapp_decl("chat", SurfaceRole::Aside)
        },
    ];

    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("at most one surface may declare tray"),
        "{err}"
    );
}

#[test]
fn surfaces_rejects_native_terminal_without_capability() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            edge: Some("bottom".into()),
            ..surface_decl(SurfaceRole::Aside)
        },
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("capabilities.terminal"), "{err}");
}

#[test]
fn surfaces_rejects_two_launch_mains() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("a", SurfaceRole::Main)
        },
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("b", SurfaceRole::Main)
        },
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("at most one"), "{err}");
}

#[test]
fn surfaces_rejects_two_declared_mains_even_with_one_launch() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("a", SurfaceRole::Main)
        },
        lxapp_decl("b", SurfaceRole::Main),
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("exactly one declared main"), "{err}");
}

#[test]
fn surfaces_rejects_duplicate_content_key() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("dup", SurfaceRole::Main)
        },
        SurfaceDecl {
            edge: Some("end".into()),
            ..lxapp_decl("dup", SurfaceRole::Aside)
        },
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("duplicate declaration for 'dup'"), "{err}");
}

#[test]
fn surfaces_rejects_same_name_across_content_kinds() {
    // Surface ids share one namespace: an lxapp and a native capability
    // with the same name would emit two surfaces with identical ids.
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("terminal", SurfaceRole::Main)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            ..surface_decl(SurfaceRole::Aside)
        },
    ];
    let err = surfaces_to_ui(&surfaces, true, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("duplicate declaration for 'terminal'"),
        "{err}"
    );
}

#[test]
fn surfaces_terminal_partial_size_keeps_default_height() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("home", SurfaceRole::Main)
        },
        SurfaceDecl {
            native: Some("terminal".into()),
            size: Some(SurfaceSize {
                width: Some(400),
                height: None,
            }),
            ..surface_decl(SurfaceRole::Aside)
        },
    ];
    let ui = surfaces_to_ui(&surfaces, true, false).unwrap();
    assert_eq!(ui["surfaces"][1]["size"]["width"], 400);
    assert_eq!(ui["surfaces"][1]["size"]["height"], 320);
}

#[test]
fn surfaces_rejects_launch_on_aside() {
    let surfaces = vec![
        SurfaceDecl {
            launch: true,
            ..lxapp_decl("a", SurfaceRole::Main)
        },
        SurfaceDecl {
            launch: true,
            edge: Some("end".into()),
            ..lxapp_decl("b", SurfaceRole::Aside)
        },
    ];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("launch: true is only valid on a main"),
        "{err}"
    );
}

#[test]
fn surfaces_rejects_edge_on_main() {
    let surfaces = vec![SurfaceDecl {
        launch: true,
        edge: Some("end".into()),
        ..lxapp_decl("a", SurfaceRole::Main)
    }];
    let err = surfaces_to_ui(&surfaces, false, false)
        .unwrap_err()
        .to_string();
    assert!(err.contains("edge is only valid on an aside"), "{err}");
}

#[test]
fn macos_ui_rejects_unsupported_panel_edge() {
    let mut config = LingXiaConfig::new_android("my-app", "com.example.myapp", "my-app");
    let app = config.app.as_mut().unwrap();
    app.platforms = vec!["macos".to_string()];
    config.generated_ui = Some(serde_json::json!({
        "launch": {
            "initialSurface": "main"
        },
        "surfaces": [{
            "id": "main",
            "role": "main",
            "content": {
                "kind": "lxapp",
                "appId": "main"
            }
        }, {
            "id": "panel",
            "role": "aside",
            "attachTo": "main",
            "edge": "diagonal",
            "content": {
                "kind": "lxapp",
                "appId": "panel"
            }
        }],
        "activators": []
    }));

    let err = config.validate().unwrap_err().to_string();
    assert!(err.contains("unknown edge 'diagonal'"));
}

#[test]
fn network_entries_report_the_field_and_host() {
    let private = |hosts: &str| load_config_yaml(&format!("privateNetwork:\n  hosts: [{hosts}]"));
    let guest = |hosts: &str| {
        load_config_yaml(&format!(
            "resources:\n  bundles:\n    - appId: guest\n      permissions:\n        network: [{hosts}]"
        ))
    };
    for entry in [
        "",
        " api.example.com",
        "Api.example.com",
        "example.com.",
        "*.com",
        "*example.com",
        "api.*.example.com",
        "api..example.com",
        "api_internal.example.com",
        "-api.example.com",
        "api-.example.com",
        "https://api.example.com",
        "api.example.com:443",
        "api.example.com/path",
        "*.local",
        "*.localhost",
        "localhost",
        "api.localhost",
        "127.1",
        "[::1]",
        "2130706433",
        "0x7f.1",
        "*.127.0.0.1",
        "example.123",
        "example.0xff",
    ] {
        let quoted = format!("'{entry}'");
        for (field, error) in [
            ("privateNetwork.hosts", private(&quoted).unwrap_err()),
            (
                "resources.bundles[guest].permissions.network",
                guest(&quoted).unwrap_err(),
            ),
        ] {
            let message = error.to_string();
            assert!(
                message.contains(field) && message.contains(&quoted),
                "{message}"
            );
        }
    }
    for entry in [
        "*",
        "192.168.1.2",
        "1.1.1.1",
        "::1",
        "fd00::1",
        "api.local",
        "*.corp.local",
    ] {
        let quoted = format!("'{entry}'");
        let message = private(&quoted).unwrap_err().to_string();
        assert!(message.contains("privateNetwork.hosts") && message.contains(&quoted));
        assert!(
            message.contains("IP address")
                && message.contains(".local")
                && message.contains("wildcard")
        );
        guest(&quoted).unwrap();
    }
    guest("'*', erp.corp.example.com, '*.intra.example.com'").unwrap();
    guest("").unwrap();
    assert!(schema()["properties"]["privateNetwork"].is_object());
}
