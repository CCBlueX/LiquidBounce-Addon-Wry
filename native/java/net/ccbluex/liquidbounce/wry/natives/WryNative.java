package net.ccbluex.liquidbounce.wry.natives;

import org.jspecify.annotations.NullMarked;
import org.jspecify.annotations.Nullable;

import java.io.File;
import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.HexFormat;
import java.util.Locale;

/**
 * The native library, which runs Wry's web view on its own threads.
 *
 * Every call comes from the render thread.
 */
@NullMarked
public final class WryNative {

    public static final int EVENT_LOG = 0;
    public static final int EVENT_LOADING = 1;
    public static final int EVENT_LOADED = 2;
    public static final int EVENT_FAILED = 3;
    public static final int EVENT_URL = 4;
    public static final int EVENT_CONSOLE = 5;
    public static final int EVENT_CURSOR = 6;
    public static final int EVENT_BUFFER_GONE = 7;

    public static final int FRAME_NONE = 0;
    public static final int FRAME_PIXELS = 1;
    public static final int FRAME_DMA_BUF = 2;
    public static final int FRAME_SHARED_TEXTURE = 3;
    public static final int FRAME_IO_SURFACE = 4;

    private static final String LIBRARY_NAME = System.mapLibraryName("liquidbounce_wry");
    private static final @Nullable String RESOURCE = resource();

    private static boolean isLoaded;
    private static long lastBrowserId;

    private WryNative() {
    }

    /**
     * The library in the jar, named after the platform, or null if there is none for this system.
     */
    private static @Nullable String resource() {
        String os = System.getProperty("os.name").toLowerCase(Locale.ROOT);
        String system;
        if (os.contains("win")) {
            system = "windows";
        } else if (os.contains("mac")) {
            system = "macos";
        } else if (os.contains("linux")) {
            system = "linux";
        } else {
            return null;
        }
        String arch = switch (System.getProperty("os.arch").toLowerCase(Locale.ROOT)) {
            case "amd64", "x86_64" -> "x64";
            case "aarch64", "arm64" -> "arm64";
            default -> null;
        };
        return arch == null ? null : "/natives/" + system + "-" + arch + "/" + LIBRARY_NAME;
    }

    /**
     * Whether the add-on has a library for this system at all.
     */
    public static boolean isSupported() {
        return RESOURCE != null && WryNative.class.getResource(RESOURCE) != null;
    }

    /**
     * Extracts the library into {@code folder}, under a name of its own content so an update never meets a loaded
     * copy.
     */
    public static synchronized void load(File folder) throws IOException {
        if (isLoaded) {
            return;
        }
        if (!isSupported()) {
            throw new IllegalStateException("Wry has no library for " + System.getProperty("os.name") + " on "
                + System.getProperty("os.arch"));
        }

        byte[] bytes;
        try (var stream = WryNative.class.getResourceAsStream(RESOURCE)) {
            bytes = stream.readAllBytes();
        }
        String hash;
        try {
            hash = HexFormat.of().formatHex(MessageDigest.getInstance("SHA-256").digest(bytes));
        } catch (NoSuchAlgorithmException e) {
            throw new IllegalStateException(e);
        }
        File file = new File(new File(folder, hash.substring(0, 16)), LIBRARY_NAME);
        if (!file.isFile() || file.length() != bytes.length) {
            file.getParentFile().mkdirs();
            File temporary = new File(file.getParentFile(), LIBRARY_NAME + ".tmp");
            Files.write(temporary.toPath(), bytes);
            Files.move(temporary.toPath(), file.toPath(), StandardCopyOption.REPLACE_EXISTING);
        }
        System.load(file.getAbsolutePath());
        isLoaded = true;
    }

    public static long nextBrowserId() {
        return ++lastBrowserId;
    }

    public static native boolean isStarted();

    /**
     * @param formats pairs of DRM fourcc and modifier the game can import as dmabufs, empty for any
     */
    public static native void start(String dataDir, boolean gpuFrames, @Nullable String renderNode, long[] formats,
        int refreshRate);

    public static native void stop();

    public static native void update();

    public static native boolean useMemoryFrames();

    public static native void createBrowser(long id, String url, int width, int height, double zoom,
        boolean incognito, int fps);

    public static native void closeBrowser(long id);

    public static native void navigate(long id, String url);

    public static native void reload(long id, boolean ignoreCache);

    public static native void goBack(long id);

    public static native void goForward(long id);

    public static native void resize(long id, int width, int height, double zoom);

    public static native void setFps(long id, int fps);

    public static native void mouseMove(long id, double x, double y);

    /**
     * @param button 0 left, 1 middle, 2 right
     */
    public static native void mouseButton(long id, double x, double y, int button, boolean pressed);

    /**
     * @param steps positive scrolls up
     */
    public static native void mouseScroll(long id, double x, double y, double steps);

    public static native void focus(long id);

    /**
     * A key as SDL reports it: its keycode, scancode and modifiers.
     */
    public static native void key(long id, boolean pressed, int keycode, int scancode, int modifiers);

    public static native void text(long id, String text);

    public static native void dropFiles(long id, double x, double y, String[] paths);

    public static native WryEvent @Nullable [] pollEvents();

    /**
     * Writes the newest frame of a browser into {@code out}, see the native library for the layout.
     *
     * @return one of the {@code FRAME_} kinds
     */
    public static native int takeFrame(long id, long[] out);

    /**
     * macOS: binds an IOSurface to the rectangle texture bound on the game's OpenGL context.
     *
     * @return the CGL error, 0 for none
     */
    public static native int bindIoSurface(long surface, int width, int height);

}
