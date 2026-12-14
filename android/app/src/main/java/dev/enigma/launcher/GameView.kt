package dev.enigma.launcher

import android.annotation.SuppressLint
import android.content.Context
import android.view.MotionEvent
import android.view.SurfaceHolder
import android.view.SurfaceView

/**
 * Hosts the game surface. Native code owns the EGL context and draws the
 * touch controls; this view only forwards lifecycle and pointer events.
 */
@SuppressLint("ViewConstructor")
class GameView(context: Context) : SurfaceView(context), SurfaceHolder.Callback {

    init {
        holder.addCallback(this)
        isFocusable = true
        isFocusableInTouchMode = true
        keepScreenOn = true
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        if (!Native.available) return
        if (!Native.nativeSetSurface(holder.surface)) {
            android.util.Log.e("Enigma", "EGL surface could not be created")
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        if (Native.available) Native.nativeSurfaceResized(width, height)
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        if (Native.available) Native.nativeClearSurface()
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val count = event.pointerCount
        val ids = IntArray(count) { event.getPointerId(it) }
        val xs = FloatArray(count) { event.getX(it) }
        val ys = FloatArray(count) { event.getY(it) }
        if (Native.available) Native.nativeTouch(event.actionMasked, ids, xs, ys)
        return true
    }
}
