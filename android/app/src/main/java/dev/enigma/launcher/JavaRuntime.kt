package dev.enigma.launcher

import android.content.Context
import java.io.BufferedInputStream
import java.io.File
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.zip.ZipInputStream

/**
 * Installs an Android Java runtime (a JRE zip) into `<files dir>/jre`.
 * The runtime is a separate download: it is not part of the APK.
 */
object JavaRuntime {

    fun jreDir(context: Context): File = File(context.filesDir, "jre")

    fun installed(context: Context): Boolean = libjvm(context) != null

    /** Finds `libjvm.so` anywhere under the jre folder. */
    fun libjvm(context: Context): File? = find(jreDir(context))

    private fun find(root: File): File? {
        if (!root.isDirectory) return null
        val queue = ArrayDeque<File>()
        queue.add(root)
        while (queue.isNotEmpty()) {
            val dir = queue.removeFirst()
            for (child in dir.listFiles() ?: continue) {
                if (child.isDirectory) queue.add(child) else if (child.name == "libjvm.so") return child
            }
        }
        return null
    }

    /**
     * Unpacks a JRE zip and returns `libjvm.so`, or null when the zip holds no
     * Java runtime. A single wrapper folder inside the zip is removed.
     */
    fun installZip(context: Context, input: InputStream, onProgress: (String) -> Unit): File? {
        val temp = File(context.filesDir, "jre_tmp")
        temp.deleteRecursively()
        temp.mkdirs()
        val rootPrefix = temp.canonicalPath + File.separator
        var files = 0

        ZipInputStream(BufferedInputStream(input, 64 * 1024)).use { zip ->
            var entry = zip.nextEntry
            while (entry != null) {
                val out = File(temp, entry.name)
                if (!out.canonicalPath.startsWith(rootPrefix)) {
                    entry = zip.nextEntry
                    continue
                }
                if (entry.isDirectory) {
                    out.mkdirs()
                } else {
                    out.parentFile?.mkdirs()
                    out.outputStream().use { zip.copyTo(it, 64 * 1024) }
                    if (entry.name.endsWith(".so") || entry.name.contains("/bin/")) {
                        out.setExecutable(true, false)
                    }
                    files++
                    if (files % 200 == 0) onProgress("$files dosya acildi")
                }
                zip.closeEntry()
                entry = zip.nextEntry
            }
        }

        // Archives often wrap everything in one folder. Pick the shallowest
        // folder that contains the JVM.
        val candidates = buildList {
            add(temp)
            temp.listFiles()?.filter { it.isDirectory }?.let { addAll(it) }
        }
        val home = candidates.firstOrNull { find(it) != null }
        if (home == null) {
            temp.deleteRecursively()
            return null
        }

        onProgress("Java yerlestiriliyor")
        val target = jreDir(context)
        target.deleteRecursively()
        val placed = if (home == temp) {
            temp.renameTo(target)
        } else {
            home.renameTo(target)
        }
        if (!placed) {
            // Rename can fail when folders are nested; copy instead.
            home.copyRecursively(target, overwrite = true)
        }
        temp.deleteRecursively()
        return libjvm(context)
    }

    /** Downloads a JRE zip from [url] and installs it. */
    fun installFromUrl(context: Context, url: String, onProgress: (String) -> Unit): File? {
        onProgress("Indiriliyor")
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.instanceFollowRedirects = true
        connection.connectTimeout = 20000
        connection.readTimeout = 30000
        connection.connect()
        if (connection.responseCode !in 200..299) {
            throw IllegalStateException("HTTP ${connection.responseCode}")
        }
        val total = connection.contentLengthLong
        val zip = File(context.filesDir, "jre-download.zip")
        connection.inputStream.use { source ->
            zip.outputStream().use { sink ->
                val buffer = ByteArray(64 * 1024)
                var read = 0L
                while (true) {
                    val n = source.read(buffer)
                    if (n < 0) break
                    sink.write(buffer, 0, n)
                    read += n
                    if (total > 0) onProgress("Indiriliyor: ${read * 100 / total}%")
                }
            }
        }
        connection.disconnect()
        val result = zip.inputStream().use { installZip(context, it, onProgress) }
        zip.delete()
        return result
    }
}
