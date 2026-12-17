// The dialog operator: a dex `app_process` runs as the shell user, never installed.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val compileSdkProp = (project.findProperty("compileSdk") as String?)?.toIntOrNull() ?: 35
// The identity the CLI checks in the operator's `ready` line and hello.
val operatorBuild = (project.findProperty("lingxia.operator.build") as String?) ?: "unset"

android {
    namespace = "com.lingxia.dialogoperator"
    compileSdk = compileSdkProp

    defaultConfig {
        applicationId = "com.lingxia.dialogoperator"
        minSdk = 29
        targetSdk = 35
        versionCode = 1
        versionName = "1"
        buildConfigField("String", "OPERATOR_BUILD", "\"$operatorBuild\"")
    }
    buildFeatures { buildConfig = true }

    buildTypes {
        release {
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // AGP needs a key to package; nothing on the device checks it.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    packaging { resources.excludes += "kotlin/**" }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
    kotlinOptions { jvmTarget = "11" }
}

dependencies {
    testImplementation(libs.junit)
}
