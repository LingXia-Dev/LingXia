// Top-level build file where you can add configuration options common to all sub-projects/modules.
plugins {
    alias(libs.plugins.android.application) apply false
    alias(libs.plugins.kotlin.android) apply false
}

// Robolectric fetches the Android a test runs on from Maven Central in the middle of the run, and
// tries once. Gradle resolves the same jars before the tests and hands over a list of its files.
// Per level the build named in Robolectric's DefaultSdkProvider; a level without one fails its test.
val androidBuilds = mapOf(
    21 to "5.0.2_r3-robolectric-r0", 22 to "5.1.1_r9-robolectric-r2", 23 to "6.0.1_r3-robolectric-r1",
    28 to "9-robolectric-4913185-2", 29 to "10-robolectric-5803371", 31 to "12-robolectric-7732740",
    34 to "14-robolectric-10818077", 35 to "15-robolectric-12650502",
)
val testedLevels = mapOf("lingxia-core" to androidBuilds.keys, "lingxia-webview" to setOf(35))
subprojects {
    val levels = testedLevels[name] ?: return@subprojects
    // One resolution each: in a common one the newest version would replace the others.
    val androidJars = levels.map { "org.robolectric:android-all-instrumented:${androidBuilds[it]}-i7" }
        .associateWith { configurations.detachedConfiguration(dependencies.create("$it@jar")) }
    tasks.withType<Test>().configureEach {
        inputs.files(androidJars.values)
        doFirst {
            val list = temporaryDir.resolve("robolectric-deps.properties")
            list.writeText(androidJars.entries.joinToString("\n") { (name, jar) ->
                name.replace(":", "\\:") + "=" + jar.singleFile.invariantSeparatorsPath
            })
            systemProperty(list.name, list.path)
        }
    }
}
