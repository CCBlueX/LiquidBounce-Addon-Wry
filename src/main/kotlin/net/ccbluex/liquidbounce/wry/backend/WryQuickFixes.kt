package net.ccbluex.liquidbounce.wry.backend

import net.ccbluex.liquidbounce.utils.client.error.Instructions
import net.ccbluex.liquidbounce.utils.client.error.QuickFix

internal object WryQuickFixes {

    private const val OTHER_BROWSER = "If that fails, hold Shift while LiquidBounce starts and choose another browser"

    val WEBKITGTK_MISSING = QuickFix(
        description = "WebKitGTK is not installed",
        whatToDo = Instructions(true) { _ ->
            arrayOf(
                "Install it with: ${WebKitGtk.installCommand()}",
                "Start LiquidBounce again",
                OTHER_BROWSER
            )
        }
    )

    val LIBRARY_NOT_LOADED = QuickFix(
        description = "The library of Wry could not be loaded on this system",
        whatToDo = Instructions(false) { _ ->
            arrayOf("Hold Shift while LiquidBounce starts and choose another browser")
        }
    )

    private val WEBVIEW2_MISSING = QuickFix(
        description = "The WebView2 runtime is not installed",
        testError = { "WebView2 runtime" in it.message.orEmpty() },
        whatToDo = Instructions(true) { _ ->
            arrayOf(
                "Download the Evergreen Bootstrapper from https://go.microsoft.com/fwlink/p/?LinkId=2124703",
                "Run it and start LiquidBounce again",
                OTHER_BROWSER
            )
        }
    )

    private val NOT_ON_FIRST_THREAD = QuickFix(
        description = "The game does not run on the first thread of its process",
        testError = { "-XstartOnFirstThread" in it.message.orEmpty() },
        whatToDo = Instructions(true) { _ ->
            arrayOf(
                "Add -XstartOnFirstThread to the JVM arguments of your launcher",
                "Start LiquidBounce again",
                OTHER_BROWSER
            )
        }
    )

    fun of(error: Throwable) = listOf(WEBVIEW2_MISSING, NOT_ON_FIRST_THREAD).firstOrNull { it.testError(error) }

}
