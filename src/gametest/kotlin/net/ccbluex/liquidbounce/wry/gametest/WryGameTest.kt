package net.ccbluex.liquidbounce.wry.gametest

import com.mojang.blaze3d.platform.InputConstants
import net.ccbluex.liquidbounce.integration.backend.BrowserBackendManager
import net.ccbluex.liquidbounce.integration.backend.BrowserSelectionScreen
import net.ccbluex.liquidbounce.integration.backend.browser.BrowserState
import net.ccbluex.liquidbounce.integration.screen.CustomScreenType
import net.ccbluex.liquidbounce.integration.screen.ScreenManager
import net.ccbluex.liquidbounce.integration.theme.ThemeManager
import net.ccbluex.liquidbounce.render.splash.Splash
import net.ccbluex.liquidbounce.render.splash.SplashPhaseScreen
import net.ccbluex.liquidbounce.render.splash.SplashTimeline
import net.ccbluex.liquidbounce.wry.backend.WryBrowserBackend
import net.ccbluex.liquidbounce.wry.natives.WryNative
import net.fabricmc.fabric.api.client.gametest.v1.FabricClientGameTest
import net.fabricmc.fabric.api.client.gametest.v1.context.ClientGameTestContext
import net.minecraft.client.Minecraft
import net.minecraft.client.gui.screens.TitleScreen

/**
 * Starts the client with the add-on, picks Wry on the selection screen and checks that it shows the client's pages and
 * takes clicks, taking the screenshots the README shows.
 */
class WryGameTest : FabricClientGameTest {

    override fun runTest(context: ClientGameTestContext) {
        if (BrowserBenchmark.backend != null) {
            return BrowserBenchmark.run(context)
        }

        context.input.resizeWindow(1600, 900)

        // The selection takes keys once its text shows
        context.waitFor(
            { it.gui.screen() is BrowserSelectionScreen && Splash.isSettled(SplashTimeline.Phase.CHOICE) },
            20 * 120
        )
        context.waitTicks(20)
        context.takeScreenshot("Selection")

        repeat(BrowserBackendManager.selectableBackends.indexOfFirst { it.name == "Wry" }) {
            context.input.pressKey(InputConstants.KEY_DOWN)
        }
        context.input.pressKey(InputConstants.KEY_RETURN)

        context.waitFor({ ScreenManager.mainBrowser?.state is BrowserState.Success }, 20 * 180)
        check(BrowserBackendManager.backend is WryBrowserBackend) {
            "The client uses ${BrowserBackendManager.backend} instead of Wry"
        }
        context.waitFor(
            {
                ScreenManager.mainBrowser?.texture != null && it.gui.screen() !is SplashPhaseScreen &&
                    it.gui.overlay() == null
            },
            20 * 60
        )
        context.waitTicks(60)
        context.takeScreenshot("Title")

        // The page's own Singleplayer button, see docs/title.png. Minecraft drops the first move of the cursor.
        context.input.setCursorPos(270.0, 220.0)
        context.input.setCursorPos(275.0, 225.0)
        context.waitTicks(5)
        context.input.pressMouse(InputConstants.MOUSE_BUTTON_LEFT)
        context.waitFor({ ScreenManager.screen?.type == CustomScreenType.SINGLEPLAYER }, 20 * 30)
        context.waitTicks(60)
        context.takeScreenshot("Singleplayer")

        context.client {
            BrowserBackendManager.stop()
            check(WryNative.isStarted()) { "The web views stopped with the backend" }
            BrowserBackendManager.backend = WryBrowserBackend().apply { start() }
            ScreenManager.restart()
        }
        context.waitFor(
            { ScreenManager.mainBrowser?.state is BrowserState.Success && ScreenManager.mainBrowser?.texture != null },
            20 * 60
        )
        context.waitTicks(60)
        context.takeScreenshot("Reloaded")

        context.input.pressKey(InputConstants.KEY_F12)
        context.waitTicks(60)
        check(context.computeOnClient<Boolean, RuntimeException> { ScreenManager.mainBrowser?.texture != null }) {
            "The page is gone after F12 switched how its frames reach the game"
        }

        context.client { client ->
            ThemeManager.basicMode = true
            client.gui.setScreen(TitleScreen())
        }
        context.waitFor { it.gui.screen() is TitleScreen }
    }

    private fun ClientGameTestContext.client(block: (Minecraft) -> Unit) = runOnClient<RuntimeException> { block(it) }

}
