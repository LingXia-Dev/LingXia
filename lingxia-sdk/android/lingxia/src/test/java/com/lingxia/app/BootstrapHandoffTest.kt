package com.lingxia.app

import org.junit.Assert.assertEquals
import org.junit.Test

class BootstrapHandoffTest {
    @Test
    fun coldStartKeepsTheBootstrap() {
        assertEquals(BootstrapHandoff.STAY, bootstrapHandoff(isTaskRoot = true, taskId = 7, liveAppTaskId = null))
    }

    @Test
    fun coldStartInsideAnotherTaskStillKeepsTheBootstrap() {
        assertEquals(BootstrapHandoff.STAY, bootstrapHandoff(isTaskRoot = false, taskId = 7, liveAppTaskId = null))
    }

    @Test
    fun theRootUnderTheLiveAppStays() {
        assertEquals(BootstrapHandoff.STAY, bootstrapHandoff(isTaskRoot = true, taskId = 7, liveAppTaskId = 7))
    }

    @Test
    fun aSecondBootstrapOverTheLiveAppFinishes() {
        // Launcher tap or a link that arrives while the app runs, same task.
        assertEquals(BootstrapHandoff.FINISH, bootstrapHandoff(isTaskRoot = false, taskId = 7, liveAppTaskId = 7))
    }

    @Test
    fun aBootstrapInAnotherTaskRaisesTheAppAndFinishes() {
        assertEquals(
            BootstrapHandoff.RAISE_APP_TASK_AND_FINISH,
            bootstrapHandoff(isTaskRoot = false, taskId = 9, liveAppTaskId = 7),
        )
        assertEquals(
            BootstrapHandoff.RAISE_APP_TASK_AND_FINISH,
            bootstrapHandoff(isTaskRoot = true, taskId = 9, liveAppTaskId = 7),
        )
    }

    @Test
    fun aLaunchLinkAlwaysGoesFirstEvenWhenHeldOrRefused() {
        for (reserved in listOf(true, false)) {
            val calls = mutableListOf<String>()
            var pending = false
            bootstrapHome(null, {
                calls.add("ask")
                if (!pending) calls.add("home")
                true
            }, { error("unexpected resume") }) {
                calls.add("deliver")
                pending = reserved
            }
            assertEquals(if (reserved) listOf("deliver", "ask") else listOf("deliver", "ask", "home"), calls)
        }
    }

    @Test
    fun aRebuiltBootstrapAsksTheRuntimeUntilTheFirstOpenFinishes() {
        var deciding = true
        val calls = mutableListOf<String>()
        fun launch(task: Int?) = bootstrapHome(task, { calls.add("ask"); deciding }, { calls.add("resume") })

        launch(null)
        launch(null)
        assertEquals(listOf("ask", "ask"), calls)
        deciding = false
        launch(7)
        launch(null)
        assertEquals(listOf("ask", "ask", "ask", "resume"), calls)
    }
}
