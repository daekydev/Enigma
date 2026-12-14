package dev.enigma.launcher

import android.app.Application
import android.os.Build
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import java.util.Date

/**
 * Loads the native runtime and records why the previous run died.
 * The file is shown on the next launch, so a crash is visible without a PC.
 */
class EnigmaApp : Application() {

    override fun onCreate() {
        super.onCreate()
        val previous = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
            runCatching { save(thread, throwable) }
            previous?.uncaughtException(thread, throwable)
        }
        Native.load(this)
        if (!Native.available) {
            runCatching {
                File(filesDir, "crash.txt").writeText("native load failed\n${Native.loadError}")
            }
        }
    }

    private fun save(thread: Thread, throwable: Throwable) {
        val trace = StringWriter()
        throwable.printStackTrace(PrintWriter(trace))
        val text = buildString {
            append("Enigma kapandi\n")
            append("tarih: ${Date()}\n")
            append("thread: ${thread.name}\n")
            append("cihaz: ${Build.MANUFACTURER} ${Build.MODEL}\n")
            append("android: ${Build.VERSION.RELEASE} (SDK ${Build.VERSION.SDK_INT})\n")
            append("abi: ${Build.SUPPORTED_ABIS.joinToString()}\n\n")
            append(trace.toString())
        }
        File(filesDir, "crash.txt").writeText(text)
        android.util.Log.e("Enigma", text)
    }
}
