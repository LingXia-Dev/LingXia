import com.vanniktech.maven.publish.AndroidSingleVariantLibrary

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
    id("maven-publish")
    id("com.vanniktech.maven.publish") version "0.34.0" apply false
}

// WebView pages and the View `<webview>` element. A host without them leaves this module out.
android {
    namespace = "com.lingxia.webview"
    compileSdk = 35
    defaultConfig {
        minSdk = 21
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        consumerProguardFiles("consumer-rules.pro")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
    kotlinOptions {
        jvmTarget = "11"
        freeCompilerArgs += listOf("-Xjvm-default=all")
    }
    testOptions.unitTests.isIncludeAndroidResources = true
    sourceSets {
        getByName("main") {
            java.srcDirs(
                "src/main/java",
                "../../../crates/lingxia-webview/src/android/java"
            )
        }
    }
}

dependencies {
    implementation(project(":lingxia-core"))
    implementation(libs.androidx.appcompat.compat)
    implementation(libs.androidx.webkit.compat)
    testImplementation(libs.junit)
    testImplementation(libs.robolectric)
    androidTestImplementation(libs.androidxTestRunner)
    androidTestImplementation(libs.androidxTestCore)
    androidTestImplementation(libs.androidxTestExtJunit)
}

if (rootProject.name == "lingxia-sdk") {
    apply(plugin = "com.vanniktech.maven.publish")
    extensions.configure<com.vanniktech.maven.publish.MavenPublishBaseExtension> {
        coordinates("io.github.lingxia-dev", "lingxia-webview", (project.findProperty("version") as String?) ?: "0.0.1")
        configure(AndroidSingleVariantLibrary(variant = "release", sourcesJar = true, publishJavadocJar = true))
    }
}
publishing {
    repositories {
        maven {
            name = "localExample"
            url = uri(project.findProperty("LOCAL_MAVEN_REPO_DIR") as String?
                ?: File(rootProject.projectDir, "../../target/maven").absolutePath)
        }
    }
}
