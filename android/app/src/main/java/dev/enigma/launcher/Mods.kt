package dev.enigma.launcher

import android.content.Context
import java.io.File
import java.io.InputStream

/**
 * Mods live in `<game dir>/mods`. A mod is enabled when its name ends with
 * `.jar` and disabled when it ends with `.jar.disabled`, so the game only sees
 * the files the player wants.
 */
object Mods {

    fun dir(context: Context): File = File(context.filesDir, "game/mods")

    fun list(context: Context): List<File> {
        val files = dir(context).listFiles() ?: return emptyList()
        return files
            .filter { it.isFile && (it.name.endsWith(".jar") || it.name.endsWith(".jar.disabled")) }
            .sortedBy { it.name.lowercase() }
    }

    fun enabledCount(context: Context): Int =
        list(context).count { it.name.endsWith(".jar") }

    /** Copies a picked `.jar` into the mods folder. Returns the new file. */
    fun install(context: Context, name: String, input: InputStream): File {
        val folder = dir(context)
        folder.mkdirs()
        val safeName = name.substringAfterLast('/').ifBlank { "mod.jar" }
        var target = File(folder, safeName)
        if (target.exists()) {
            target = File(folder, "${safeName.removeSuffix(".jar")}-${System.currentTimeMillis()}.jar")
        }
        input.use { source -> target.outputStream().use { source.copyTo(it, 64 * 1024) } }
        return target
    }

    /** Renames the file, so the mod is loaded or skipped on the next start. */
    fun setEnabled(file: File, enabled: Boolean): Boolean {
        val target = if (enabled) {
            File(file.parentFile, file.name.removeSuffix(".disabled"))
        } else {
            File(file.parentFile, file.name.removeSuffix(".disabled") + ".disabled")
        }
        return file.renameTo(target)
    }

    fun delete(file: File): Boolean = file.delete()
}
