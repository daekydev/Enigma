package dev.enigma.launcher

import android.view.Surface

/**
 * JNI surface of the Rust runtime. Every call ends up in libenigma.so.
 */
object Native {
    init {
        System.loadLibrary("enigma")
    }

    external fun nativeInit(filesDir: String, nativeLibDir: String)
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
    external fun nativeStopGame()
}
