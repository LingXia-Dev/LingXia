package com.lingxia.app

import android.content.Context
import android.content.res.Configuration
import android.text.format.DateUtils
import com.lingxia.lxapp.APIs.file.relativeTime
import com.lingxia.lxapp.R
import java.io.File
import java.util.Locale
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config

/** A person reads the SDK's texts in the language of the app, whatever the phone's is. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [29, 35], manifest = Config.NONE)
class AppLanguageTest {
    private val processLocale = Locale.getDefault()

    /** A context in English; before the runtime is up the app's language is the process locale. */
    private fun englishPhone(): Context {
        val app = RuntimeEnvironment.getApplication()
        return app.createConfigurationContext(Configuration(app.resources.configuration).apply { setLocale(Locale.US) })
    }

    @Before fun appInChinese() = Locale.setDefault(Locale.SIMPLIFIED_CHINESE)
    @After fun restore() = Locale.setDefault(processLocale)

    @Test
    fun aTextAndItsArgumentsFollowTheAppNotThePhone() {
        val phone = englishPhone()
        assertEquals("Update ready", phone.getString(R.string.lx_update_ready_title))
        assertEquals("更新已就绪", Lingxia.localizedString(phone, R.string.lx_update_ready_title))
        assertEquals("筛选：PDF", Lingxia.localizedString(phone, R.string.lx_file_chooser_filter_label, "PDF"))
    }

    @Test
    fun aFilesAgeIsWordedInTheLanguageAskedFor() {
        Locale.setDefault(Locale.US)
        val now = 1_760_000_000_000L
        val chinese = Locale.SIMPLIFIED_CHINESE
        assertEquals("5分钟前", relativeTime(now - 5 * DateUtils.MINUTE_IN_MILLIS, now, chinese))
        assertEquals("3小时前", relativeTime(now - 3 * DateUtils.HOUR_IN_MILLIS, now, chinese))
        assertEquals("2天前", relativeTime(now - 2 * DateUtils.DAY_IN_MILLIS, now, chinese))
        assertEquals("9月29日", relativeTime(now - 10 * DateUtils.DAY_IN_MILLIS, now, chinese))
        assertEquals("2024年9月4日", relativeTime(now - 400 * DateUtils.DAY_IN_MILLIS, now, chinese))
        assertEquals("5 min. ago", relativeTime(now - 5 * DateUtils.MINUTE_IN_MILLIS, now, Locale.US))
    }

    @Test
    fun noSourceReadsATextPastTheAppsLanguage() {
        val plain = Regex(
            """\b(context|activity|ctx|appCtx|resources|getContext\(\)|getResources\(\))\.get(String|Text)\(""" +
                """|(?<!resources\.)\bget(String|Text)\(\s*(if \([^)]*\)+ )?([\w.]+\.)?R\.string\.""" +
                """|\b(setText|setTitle|setMessage|set\w+Button|makeText)\(([\w.@]+, )?([\w.]+\.)?R\.string\.""" +
                """|[cC]ontentDescription( = |\()"[A-Z]""" +
                """|\b(add|NotificationChannel)\([^)"]*"[A-Z]""" +
                """|\btext = "[A-Z][a-z]""",
        )
        val allowed = setOf(
            // The one way itself, the name automation finds a component by, and a developer's card.
            "Lingxia.kt", "NativeComponentManager.kt", "DevPairingManager.kt",
        )
        val sources = listOf("lingxia", "lingxia-webview", "lingxia-camera", "lingxia-scanner")
            .map { File("..", "$it/src/main/java") }
        sources.forEach { assertTrue("no sources in ${it.absolutePath}", it.isDirectory) }
        val found = sources.flatMap { it.walkTopDown() }
            .filter { it.extension in setOf("kt", "java") && it.name !in allowed }
            .flatMap { file -> plain.findAll(file.readText()).map { "${file.name}: ${it.value}" } }
        assertEquals("use Lingxia.localizedString", emptyList<String>(), found)
    }
}
