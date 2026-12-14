package dev.enigma.launcher

/**
 * Progress of a background task. The download threads write it, and
 * [WorkService] turns it into a notification, so the player can watch the
 * progress after leaving the app.
 */
object Work {

    @Volatile
    var active = false
        private set

    @Volatile
    var title = ""
        private set

    @Volatile
    var message = ""
        private set

    /** 0-100, or -1 when the size is not known yet. */
    @Volatile
    var percent = -1
        private set

    fun start(title: String) {
        this.title = title
        message = "Başlıyor"
        percent = -1
        active = true
    }

    fun update(message: String, percent: Int) {
        if (!active) return
        this.message = message
        this.percent = percent.coerceIn(-1, 100)
    }

    fun finish(message: String) {
        this.message = message
        active = false
    }
}
