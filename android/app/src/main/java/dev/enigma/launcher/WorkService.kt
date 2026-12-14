package dev.enigma.launcher

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Intent
import android.os.IBinder
import org.json.JSONObject

/**
 * Keeps the process alive while a download or the game preparation runs, and
 * shows its progress in a notification. The player can send the launcher to the
 * background and follow the work from the notification shade.
 */
class WorkService : Service() {

    private companion object {
        const val CHANNEL = "enigma_work"
        const val ID = 1001
        const val TICK_MS = 600L
    }

    private var worker: Thread? = null

    private data class State(val title: String, val message: String, val percent: Int)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        channel()
        startForeground(ID, notification("Hazırlanıyor", "Başlıyor", -1))
        if (worker == null) {
            worker = Thread({ follow() }, "enigma-work").apply { start() }
        }
        return START_NOT_STICKY
    }

    /** Reads the current state and refreshes the notification. */
    private fun follow() {
        var idle = 0
        while (!Thread.currentThread().isInterrupted) {
            val state = snapshot()
            if (state == null) {
                idle++
                if (idle > 4) {
                    break
                }
            } else {
                idle = 0
                runCatching {
                    manager().notify(ID, notification(state.title, state.message, state.percent))
                }
            }
            try {
                Thread.sleep(TICK_MS)
            } catch (interrupted: InterruptedException) {
                break
            }
        }
        worker = null
        runCatching { stopForeground(true) }
        stopSelf()
    }

    /**
     * The task the notification should show: the Kotlin download state first,
     * then the native game preparation. Null when nothing is running.
     */
    private fun snapshot(): State? {
        if (Work.active) {
            return State(Work.title, Work.message, Work.percent)
        }
        if (!Native.available) return null
        val json = runCatching { JSONObject(Native.nativeStatus()) }.getOrNull() ?: return null
        if (!json.optBoolean("running")) return null
        val message = json.optString("message").ifBlank { "Hazırlanıyor" }
        val percent = (json.optDouble("progress", 0.0) * 100).toInt()
        return State("Oyun hazırlanıyor", message, percent)
    }

    private fun notification(title: String, message: String, percent: Int): Notification {
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
        return Notification.Builder(this, CHANNEL)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle("Enigma · $title")
            .setContentText(message)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setProgress(100, percent.coerceIn(0, 100), percent < 0)
            .build()
    }

    private fun manager(): NotificationManager =
        getSystemService(NOTIFICATION_SERVICE) as NotificationManager

    private fun channel() {
        val manager = manager()
        if (manager.getNotificationChannel(CHANNEL) != null) return
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "İndirmeler", NotificationManager.IMPORTANCE_LOW)
                .apply {
                    description = "Sürüm, Java ve dosya indirmeleri"
                    setShowBadge(false)
                }
        )
    }

    override fun onDestroy() {
        worker?.interrupt()
        super.onDestroy()
    }
}
