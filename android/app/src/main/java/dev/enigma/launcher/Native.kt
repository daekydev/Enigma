package dev.enigma.launcher

import android.content.Context
import android.view.Surface
import java.io.File

/**
 * JNI surface of the Rust runtime. Every call ends up in libenigma.so.
 * Load errors are kept in [loadError] instead of thrown, so the app can show
 * the reason on screen.
 */
object Native {
    @Volatile
    var loadError: String? = null
        private set

    val available: Boolean get() = loadError == null

    private var loaded = false

    fun load(context: Context) {
        if (loaded) return
        loaded = true
        try {
            System.loadLibrary("enigma")
            return
        } catch (first: Throwable) {
            val file = File(context.applicationInfo.nativeLibraryDir, "libenigma.so")
            try {
                System.load(file.absolutePath)
                return
            } catch (second: Throwable) {
                loadError = "libenigma.so yüklenemedi.\n" +
                    "paket yolu: ${first.message}\n" +
                    "dosya ${file.absolutePath}: ${second.message}"
            }
        }
    }

    external fun nativeInit(filesDir: String, nativeLibDir: String)
    external fun nativeSetRenderer(renderer: String)
    external fun nativeSetSurface(surface: Surface): Boolean
    external fun nativeClearSurface()
    external fun nativeSurfaceResized(width: Int, height: Int)
    external fun nativeTouch(action: Int, ids: IntArray, xs: FloatArray, ys: FloatArray)
    external fun nativeKey(key: Int, down: Boolean)
    external fun nativeText(codePoint: Int)
    external fun nativeScroll(dx: Float, dy: Float)
    external fun nativeSetControls(scale: Float, opacity: Float)
    external fun nativeSetControlsVisible(visible: Boolean)
    external fun nativeStatus(): String
    external fun nativeStartGame(configJson: String, jreHome: String): Boolean
    external fun nativeStartNativeGame(configJson: String): Boolean
    external fun nativeInstallGame(configJson: String): Boolean
    external fun nativeStopGame()
}
