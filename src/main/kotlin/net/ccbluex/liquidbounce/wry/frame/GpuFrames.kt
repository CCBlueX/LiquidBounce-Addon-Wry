package net.ccbluex.liquidbounce.wry.frame

import com.mojang.blaze3d.platform.InputConstants
import com.mojang.blaze3d.systems.RenderSystem
import net.ccbluex.liquidbounce.config.types.list.Tagged
import net.ccbluex.liquidbounce.event.EventListener
import net.ccbluex.liquidbounce.event.events.KeyboardKeyEvent
import net.ccbluex.liquidbounce.event.events.WindowTitleEvent
import net.ccbluex.liquidbounce.event.handler
import net.ccbluex.liquidbounce.integration.backend.BrowserBackendManager
import net.ccbluex.liquidbounce.integration.backend.browser.GlobalBrowserSettings
import net.ccbluex.liquidbounce.utils.client.env
import net.ccbluex.liquidbounce.utils.client.inGame
import net.ccbluex.liquidbounce.utils.client.mc
import net.ccbluex.liquidbounce.wry.backend.WryBrowserBackend
import org.apache.logging.log4j.LogManager
import org.lwjgl.system.Platform

internal object GpuFrames : EventListener {

    private val logger = LogManager.getLogger("LiquidBounce/Wry")

    private val mode = GlobalBrowserSettings.enumChoice("GpuFrames", Mode.AUTO)

    private val isDisabled = env("LB_BROWSER_DISABLE_ACCELERATION",
        "net.ccbluex.liquidbounce.browser.disableAcceleration")?.toBoolean() ?: false

    private val backend: WryBrowserBackend?
        get() = (BrowserBackendManager.backend as? WryBrowserBackend)?.takeIf { it.isInitialized }

    val isWanted: Boolean
        get() = !isDisabled && when (mode.get()) {
            Mode.AUTO -> isReliable()
            Mode.ON -> true
            Mode.OFF -> false
        }

    private fun isReliable(): Boolean {
        val vendor = RenderSystem.getDevice().deviceInfo.vendorName()
        val unreliable = when (Platform.get()) {
            Platform.WINDOWS -> "Intel"
            Platform.LINUX -> "NVIDIA"
            else -> return true
        }
        if (!vendor.contains(unreliable, ignoreCase = true)) {
            return true
        }
        logger.info("Pages are copied through memory on $vendor, GpuFrames set to On keeps them on the GPU")
        return false
    }

    fun fail() {
        if (backend?.useMemoryFrames() == false && mode.get() != Mode.OFF) {
            mode.set(Mode.OFF)
            logger.error("Pages can't be shown until the game starts again, GpuFrames is Off from now on")
        }
    }

    @Suppress("unused")
    private val keyHandler = handler<KeyboardKeyEvent> { event ->
        val backend = backend ?: return@handler
        if (!event.isPressed || event.scanCode != InputConstants.KEY_F12 || inGame) {
            return@handler
        }

        if (backend.gpuImporter == null) {
            mode.set(Mode.ON)
            logger.info("Pages stay on the GPU from the next start on")
        } else {
            mode.set(Mode.OFF)
            if (!backend.useMemoryFrames()) {
                logger.info("Pages are copied through memory from the next start on")
            }
        }
        mc.updateTitle()
    }

    @Suppress("unused")
    private val titleHandler = handler<WindowTitleEvent> { event ->
        if (backend?.gpuImporter == null) {
            return@handler
        }

        event.title.append(" | GPU Frames are ON")
        if (!inGame) {
            event.title.append(" [Hotkey: F12]")
        }
    }

    enum class Mode(override val tag: String) : Tagged {
        AUTO("Auto"),
        ON("On"),
        OFF("Off")
    }

}
