package net.ccbluex.liquidbounce.wry.natives;

import org.jspecify.annotations.NullMarked;

/**
 * Something that happened in the native library, see `EventKind` there.
 */
@NullMarked
public final class WryEvent {

    public final long browser;
    public final int kind;
    public final int code;
    public final long value;
    public final String text;
    public final String detail;

    public WryEvent(long browser, int kind, int code, long value, String text, String detail) {
        this.browser = browser;
        this.kind = kind;
        this.code = code;
        this.value = value;
        this.text = text;
        this.detail = detail;
    }

}
