package net.ccbluex.liquidbounce.wry.backend

import java.io.File
import org.lwjgl.system.Platform
import org.lwjgl.system.linux.DynamicLinkLoader

internal object WebKitGtk {

    /**
     * What the player has to install first, or null if nothing.
     */
    val missingDependency: String? by lazy {
        if (Platform.get() == Platform.LINUX && !isLoadable("libwebkit2gtk-4.1.so.0")) {
            "WebKitGTK, install it with: ${installCommand()}"
        } else {
            null
        }
    }

    /**
     * The command that installs WebKitGTK on the player's distribution.
     */
    private fun installCommand(): String {
        val release = runCatching { File("/etc/os-release").readLines() }.getOrDefault(emptyList())
            .associate { it.substringBefore('=') to it.substringAfter('=').trim('"') }
        val ids = (listOf(release["ID"]) + release["ID_LIKE"].orEmpty().split(' ')).filterNotNull()
        return when {
            ids.any { it in setOf("arch", "endeavouros", "manjaro") } -> "sudo pacman -S webkit2gtk-4.1"
            ids.any { it in setOf("debian", "ubuntu", "linuxmint") } -> "sudo apt install libwebkit2gtk-4.1-0"
            ids.any { it in setOf("fedora", "rhel") } -> "sudo dnf install webkit2gtk4.1"
            ids.any { it.startsWith("opensuse") || it == "suse" } -> "sudo zypper install libwebkit2gtk-4_1-0"
            else -> "your package manager (the package is often called webkit2gtk-4.1)"
        }
    }

    private fun isLoadable(library: String): Boolean {
        val handle = DynamicLinkLoader.dlopen(library, DynamicLinkLoader.RTLD_LAZY or DynamicLinkLoader.RTLD_LOCAL)
        if (handle == 0L) {
            return false
        }
        DynamicLinkLoader.dlclose(handle)
        return true
    }

}
