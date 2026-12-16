package net.ccbluex.liquidbounce.wry.browser

import net.ccbluex.liquidbounce.integration.screen.ScreenManager

internal class PointerGrab(private val browsers: () -> List<WryBrowser>) {

    private var holder: WryBrowser? = null

    fun press(browser: WryBrowser, x: Double, y: Double): Boolean {
        val owner = holder ?: browsers().filter { it.inputListener?.acceptsInputAt(x, y) == true }
            .minByOrNull { it === ScreenManager.mainBrowser }
            ?.also { holder = it }
        return owner === browser
    }

    fun release(browser: WryBrowser): Boolean {
        val owner = holder ?: return true
        if (owner === browser) {
            holder = null
        }
        return owner === browser
    }

    fun allowsMove(browser: WryBrowser) = holder.let { it == null || it === browser }

    fun forget(browser: WryBrowser) {
        if (holder === browser) {
            holder = null
        }
    }

}
