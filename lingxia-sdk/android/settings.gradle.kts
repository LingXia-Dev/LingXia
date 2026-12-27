pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        // The Androids the unit tests run on, 880 MB in every CI run: Maven Central answers 429 to that.
        // This is Google's copy of it.
        exclusiveContent {
            forRepository {
                maven("https://maven-central.storage-download.googleapis.com/maven2/") { name = "MavenCentralMirror" }
            }
            filter { includeModule("org.robolectric", "android-all-instrumented") }
        }
        google()
        mavenCentral()
    }
}

rootProject.name = "lingxia-sdk"
include(":lingxia", ":lingxia-core", ":lingxia-webview", ":lingxia-camera", ":lingxia-scanner")

project(":lingxia-core").projectDir = file("lingxia")
project(":lingxia").projectDir = file("lingxia-full")
include(":compatibility")
// Built on its own by the CLI; hosts include SDK modules by projectDir, so they never configure it.
include(":lingxia-dialog-operator")
project(":lingxia-dialog-operator").projectDir = file("dialog-operator")
