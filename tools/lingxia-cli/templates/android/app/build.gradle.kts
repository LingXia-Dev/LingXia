import java.util.Properties

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.android)
}

val lingxiaApplicationIdSuffix = providers
    .gradleProperty("lingxia.applicationIdSuffix")
    .orElse("")
    .get()
val lingxiaAppName = providers
    .gradleProperty("lingxia.appName")
    .orElse("{{PRODUCT_NAME}}")
    .get()
// Optional res overlay dir injected by `lingxia build` for env-specific
// resources (e.g. the `dev` launcher-icon badge). The CLI generates files
// outside the source tree and points us at them so AGP merges them with the
// project's own resources. No source-tree mutation.
val lingxiaResOverlayDir = providers
    .gradleProperty("lingxia.resOverlayDir")
    .orNull
// Manifest icon refs. When `lingxia build` injects an env-specific overlay
// it also passes these so the manifest's `${lxAppIcon}` / `${lxAppRoundIcon}`
// placeholders point at the overlay-only drawables (avoiding duplicate-
// resource errors that come from overriding `ic_launcher.xml` in place).
val lingxiaAppIcon = providers
    .gradleProperty("lingxia.appIcon")
    .orElse("@mipmap/ic_launcher")
    .get()
val lingxiaAppRoundIcon = providers
    .gradleProperty("lingxia.appRoundIcon")
    .orElse("@mipmap/ic_launcher_round")
    .get()
// Launcher activity theme. `lingxia build` passes the generated splash theme
// when `splash:` is configured in lingxia.yaml; otherwise the manifest's
// `${lxSplashTheme}` placeholder resolves to the regular app theme.
val lingxiaSplashTheme = providers
    .gradleProperty("lingxia.splashTheme")
    .orElse("@style/Theme.AppCompat.DayNight.NoActionBar")
    .get()
// Launcher activity orientation. `lingxia build` derives it from the home
// lxapp's entry-page config; the fallback matches the runtime's own page
// default (portrait), so the OS splash never comes up sideways and rotates
// mid-launch on a device lying flat.
val lingxiaLaunchOrientation = providers
    .gradleProperty("lingxia.launchOrientation")
    .orElse("portrait")
    .get()
// Overridden by `lingxia build` from `app.productVersion`. Fallbacks are
// only for opening the project in Android Studio without the CLI.
val lingxiaVersionName = providers
    .gradleProperty("lingxia.versionName")
    .orElse("0.0.1")
    .get()
val lingxiaVersionCode = providers
    .gradleProperty("lingxia.versionCode")
    .orElse("1")
    .get()
    .toInt()

// Release signing — values come from keystore.properties (local) or matching
// env vars (CI). When none are set the build falls back to the debug keystore
// so it still produces an installable APK (local dev / a fork without secrets).
val keystorePropertiesFile = rootProject.file("keystore.properties")
val keystoreProperties = Properties()
if (keystorePropertiesFile.exists()) {
    keystorePropertiesFile.inputStream().use { stream -> keystoreProperties.load(stream) }
}
fun getSigningValue(name: String): String? {
    val fileValue = keystoreProperties.getProperty(name)?.trim()
    if (!fileValue.isNullOrEmpty()) {
        return fileValue
    }
    val envValue = System.getenv(name)?.trim()
    if (!envValue.isNullOrEmpty()) {
        return envValue
    }
    return null
}
val releaseStoreFile = getSigningValue("RELEASE_STORE_FILE")
val releaseStorePassword = getSigningValue("RELEASE_STORE_PASSWORD")
val releaseKeyAlias = getSigningValue("RELEASE_KEY_ALIAS")
val releaseKeyPassword = getSigningValue("RELEASE_KEY_PASSWORD")
val releaseSigningEnabled = releaseStoreFile != null &&
    releaseStorePassword != null &&
    releaseKeyAlias != null &&
    releaseKeyPassword != null

// Loudly flag a release build that falls back to the debug keystore (no release
// keystore configured): it installs for testing but cannot be distributed.
if (!releaseSigningEnabled) {
    gradle.taskGraph.whenReady {
        val buildingRelease = allTasks.any {
            it.name.endsWith("Release") &&
                (it.name.startsWith("assemble") ||
                    it.name.startsWith("bundle") ||
                    it.name.startsWith("package"))
        }
        if (buildingRelease) {
            logger.warn(
                "No release keystore configured: the release build is DEBUG-signed " +
                    "and NOT distributable. Set keystore.properties or the RELEASE_* " +
                    "env vars to sign for release."
            )
        }
    }
}

android {
    namespace = "{{PACKAGE_ID}}"
    compileSdk = {{COMPILE_SDK}}

    // The default filter drops `_`-prefixed directories and dotfiles; lxapp bundles
    // (e.g. `_view/` View chunks) must ship verbatim. Only VCS/OS clutter is skipped.
    androidResources {
        ignoreAssetsPatterns.clear()
        ignoreAssetsPatterns += listOf("!.svn", "!.git", "!.ds_store", "!*.scc", "!CVS", "!thumbs.db", "!picasa.ini", "!*~")
    }

    defaultConfig {
        applicationId = providers
            .gradleProperty("lingxia.applicationId")
            .orElse("{{PACKAGE_ID}}")
            .get()
        if (lingxiaApplicationIdSuffix.isNotEmpty()) {
            applicationIdSuffix = lingxiaApplicationIdSuffix
        }
        manifestPlaceholders["lxAppName"] = lingxiaAppName
        manifestPlaceholders["lxAppIcon"] = lingxiaAppIcon
        manifestPlaceholders["lxAppRoundIcon"] = lingxiaAppRoundIcon
        manifestPlaceholders["lxSplashTheme"] = lingxiaSplashTheme
        manifestPlaceholders["lxLaunchOrientation"] = lingxiaLaunchOrientation
        minSdk = {{MIN_SDK}}
        targetSdk = {{TARGET_SDK}}
        versionCode = lingxiaVersionCode
        versionName = lingxiaVersionName
    }

    sourceSets.getByName("main") {
        lingxiaResOverlayDir?.let { dir ->
            res.srcDir(file(dir))
        }
    }

    signingConfigs {
        if (releaseSigningEnabled) {
            create("release") {
                storeFile = rootProject.file(requireNotNull(releaseStoreFile))
                storePassword = requireNotNull(releaseStorePassword)
                keyAlias = requireNotNull(releaseKeyAlias)
                keyPassword = requireNotNull(releaseKeyPassword)
            }
        }
    }

    buildTypes {
        release {
            // R8: the SDK's consumer rules keep what its native runtime reaches by name.
            isMinifyEnabled = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro"
            )
            // Real release keystore when configured (keystore.properties / env);
            // otherwise debug-sign so the build still yields an installable APK.
            signingConfig = if (releaseSigningEnabled) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }

    kotlinOptions {
        jvmTarget = "11"
    }
}

dependencies {
    // LingXia SDK. The Maven repo is injected by `lingxia build` (see
    // settings.gradle.kts). `lingxia.sdkVersion` is passed by the CLI to keep
    // the coordinate aligned with the fetched artifact; the baked default is
    // the fallback for direct Gradle invocations, and `lingxia upgrade`
    // rewrites it.
    val lingxiaSdkVersion = (findProperty("lingxia.sdkVersion") as String?) ?: "{{SDK_VERSION}}"
    // Add lingxia-camera / lingxia-scanner explicitly when the host needs them.
    val lingxiaSdkArtifact = providers.gradleProperty("lingxia.sdkArtifact").orElse("lingxia-core").get()
    implementation("io.github.lingxia-dev:$lingxiaSdkArtifact:$lingxiaSdkVersion")
    // WebView pages and `<webview>`; `lingxia build` passes lingxia.webview from capabilities.webview.
    if (providers.gradleProperty("lingxia.webview").orNull != "false") {
        implementation("io.github.lingxia-dev:lingxia-webview:$lingxiaSdkVersion")
    }

    // Android dependencies
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.appcompat)
    implementation(libs.material)
}
