package net.ccbluex.liquidbounce.wry.backend

import net.ccbluex.liquidbounce.config.ConfigSystem
import net.ccbluex.liquidbounce.event.EventListener
import net.ccbluex.liquidbounce.integration.backend.BrowserBackend
import net.ccbluex.liquidbounce.integration.backend.browser.BrowserSettings
import net.ccbluex.liquidbounce.integration.backend.browser.BrowserViewport
import net.ccbluex.liquidbounce.integration.backend.input.InputAcceptor
import net.ccbluex.liquidbounce.integration.task.TaskManager
import net.ccbluex.liquidbounce.utils.client.error.ErrorHandler
import net.ccbluex.liquidbounce.utils.client.mc
import net.ccbluex.liquidbounce.utils.kotlin.sortedInsert
import net.ccbluex.liquidbounce.utils.render.refreshRate
import net.ccbluex.liquidbounce.wry.browser.PointerGrab
import net.ccbluex.liquidbounce.wry.browser.WryBrowser
import net.ccbluex.liquidbounce.wry.frame.FrameImporter
import net.ccbluex.liquidbounce.wry.frame.GpuFrames
import net.ccbluex.liquidbounce.wry.natives.WryNative
import org.apache.logging.log4j.LogManager

/**
 * Shows the client's pages in the web view of the system: WebView2 on Windows, WKWebView on macOS and WebKitGTK on
 * Linux, through Wry.
 *
 * The web views draw off-screen in the native library, which hands their frames to [update] on the render thread.
 */
internal class WryBrowserBackend : BrowserBackend, EventListener {

    private val folder = ConfigSystem.rootFolder.resolve("wry")
    private val logger = LogManager.getLogger("LiquidBounce/Wry")

    override var isInitialized = false
        private set
    override val browsers = mutableListOf<WryBrowser>()
    override val supportsIncognito = true

    internal val pointerGrab = PointerGrab { browsers }

    internal var gpuImporter: FrameImporter? = null
        private set

    override fun makeDependenciesAvailable(taskManager: TaskManager, whenAvailable: () -> Unit) {
        WebKitGtk.missingDependency?.let {
            ErrorHandler.fatal(
                error = IllegalStateException("Wry needs $it"),
                quickFix = WryQuickFixes.WEBKITGTK_MISSING,
                needToReport = false
            )
        }
        runCatching {
            WryNative.load(folder.resolve("natives"))
        }.onFailure {
            ErrorHandler.fatal(
                error = it,
                quickFix = WryQuickFixes.LIBRARY_NOT_LOADED,
                additionalMessage = "Loading Wry"
            )
        }
        whenAvailable()
    }

    override fun start() {
        if (isInitialized) {
            return
        }

        val importer = if (GpuFrames.isWanted) FrameImporter.create() else null
        gpuImporter = importer
        runCatching {
            if (!WryNative.isStarted()) {
                WryNative.start(
                    folder.resolve("data").absolutePath,
                    importer != null,
                    importer?.renderNode,
                    importer?.formats ?: LongArray(0),
                    refreshRate.toInt()
                )
            } else if (importer == null && !WryNative.useMemoryFrames()) {
                logger.error("Pages can't be shown, restart the game")
            }
        }.onFailure {
            // The client's startup task would drop it silently
            ErrorHandler.fatal(error = it, quickFix = WryQuickFixes.of(it), additionalMessage = "Starting Wry")
        }
        isInitialized = true
        pollEvents()
        logger.info(
            if (importer != null) {
                "Pages stay on the GPU (${importer.javaClass.simpleName})"
            } else {
                "Pages reach the game through memory"
            }
        )
    }

    override fun stop() {
        val wasInitialized = isInitialized
        release()
        if (wasInitialized) {
            WryNative.stop()
        }
    }

    override fun release() {
        browsers.toList().forEach(WryBrowser::close)
        isInitialized = false
        gpuImporter?.close()
        gpuImporter = null
    }

    override fun update() {
        if (!isInitialized) {
            return
        }

        try {
            WryNative.update()
            pollEvents()
            for (browser in browsers) {
                browser.updateFrame()
            }
            gpuImporter?.collect(browsers.mapNotNullTo(HashSet()) { it.shownBuffer })
        } catch (e: Exception) {
            logger.error("Failed to update the browsers", e)
        }
    }

    internal fun useMemoryFrames(): Boolean {
        val importer = gpuImporter ?: return true
        if (!WryNative.useMemoryFrames()) {
            return false
        }

        gpuImporter = null
        browsers.forEach(WryBrowser::dropGpuFrame)
        importer.close()
        logger.warn("Pages reach the game through memory from now on")
        return true
    }

    private fun pollEvents() {
        val events = WryNative.pollEvents() ?: return
        for (event in events) {
            when (event.kind) {
                WryNative.EVENT_LOG -> when (event.code) {
                    0 -> logger.debug(event.text)
                    1 -> logger.info(event.text)
                    2 -> logger.warn(event.text)
                    else -> logger.error(event.text)
                }
                WryNative.EVENT_BUFFER_GONE -> gpuImporter?.forget(event.value)
                else -> browsers.firstOrNull { it.id == event.browser }?.onEvent(event)
            }
        }
    }

    override fun createBrowser(
        url: String,
        position: BrowserViewport,
        settings: BrowserSettings,
        priority: Short,
        incognito: Boolean,
        inputAcceptor: InputAcceptor?
    ) = WryBrowser(this, url, position, settings, priority, incognito, inputAcceptor)
        .apply { browsers.sortedInsert(this, WryBrowser::priority) }

    fun dropFiles(paths: List<String>, windowX: Float, windowY: Float) {
        val x = windowX.toDouble() * mc.window.width / mc.window.screenWidth
        val y = windowY.toDouble() * mc.window.height / mc.window.screenHeight
        browsers.firstOrNull { it.acceptsInputAt(x, y) }?.dropFiles(paths, x, y)
    }

    internal fun removeBrowser(browser: WryBrowser) {
        pointerGrab.forget(browser)
        browsers.remove(browser)
    }

}
