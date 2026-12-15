package net.ccbluex.liquidbounce.wry.frame

import net.ccbluex.liquidbounce.wry.natives.WryNative

internal sealed interface Frame {

    val width: Int
    val height: Int

    class Pixels(
        override val width: Int,
        override val height: Int,
        val stride: Int,
        val bgra: Boolean,
        val address: Long,
        val length: Int
    ) : Frame

    sealed interface Buffer : Frame {
        val id: Long
    }

    class DmaBuf(
        override val id: Long,
        override val width: Int,
        override val height: Int,
        val fourcc: Int,
        val modifier: Long,
        val fds: IntArray,
        val offsets: IntArray,
        val strides: IntArray
    ) : Buffer

    class SharedTexture(override val id: Long, override val width: Int, override val height: Int) : Buffer

    class IoSurface(override val id: Long, override val width: Int, override val height: Int) : Buffer

    companion object {

        private val values = LongArray(32)

        fun take(browser: Long): Frame? {
            val kind = WryNative.takeFrame(browser, values)
            val width = values[0].toInt()
            val height = values[1].toInt()
            return when (kind) {
                WryNative.FRAME_PIXELS -> Pixels(
                    width,
                    height,
                    stride = values[2].toInt(),
                    bgra = values[3] and 1L != 0L,
                    address = values[4],
                    length = values[5].toInt()
                )
                WryNative.FRAME_DMA_BUF -> {
                    val planes = values[9].toInt()
                    DmaBuf(
                        id = values[6],
                        width,
                        height,
                        fourcc = values[7].toInt(),
                        modifier = values[8],
                        fds = IntArray(planes) { values[10 + it * 3].toInt() },
                        offsets = IntArray(planes) { values[11 + it * 3].toInt() },
                        strides = IntArray(planes) { values[12 + it * 3].toInt() }
                    )
                }
                WryNative.FRAME_SHARED_TEXTURE -> SharedTexture(values[4], width, height)
                WryNative.FRAME_IO_SURFACE -> IoSurface(values[4], width, height)
                else -> null
            }
        }

    }

}
