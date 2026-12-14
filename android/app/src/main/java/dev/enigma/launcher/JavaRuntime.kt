package dev.enigma.launcher

import android.content.Context
import android.os.Build
import org.tukaani.xz.XZInputStream
import java.io.BufferedInputStream
import java.io.File
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.zip.ZipInputStream

/**
 * Java runtime handling. The launcher downloads a ready-made Android OpenJDK
 * for the phone's own CPU, so the player never has to find a matching build by
 * hand. Every runtime lands in `<files dir>/jre` and holds a `libjvm.so`.
 */
object JavaRuntime {

    /**
     * One Java version a player can pick. [tag] is the GitHub release that holds
     * the files, e.g. `jre17-android-arm64.tar.xz` under tag `download_jre17`.
     */
    data class Version(
        val java: Int,
        val label: String,
        val note: String,
        val tag: String,
        val abis: List<String>
    )

    private const val BASE =
        "https://github.com/AngelAuraMC/angelauramc-openjdk-build/releases/download"

    val versions = listOf(
        Version(8, "Java 8", "1.16.5 ve altı", "download_jre8", listOf("arm", "arm64", "x86", "x86_64")),
        Version(17, "Java 17", "1.17 – 1.20.4", "download_jre17", listOf("arm", "arm64", "x86", "x86_64")),
        Version(21, "Java 21", "1.20.5 – 1.21.11", "download_jre21", listOf("arm", "arm64", "x86", "x86_64")),
        Version(25, "Java 25", "26.1 ve üstü", "download_jre25", listOf("arm", "arm64")),
    )

    fun versionFor(java: Int): Version? = versions.firstOrNull { it.java == java }

    /** Java version a Minecraft version needs. Used as the suggested default. */
    fun suggest(minecraftVersion: String): Version {
        // Parse the leading numeric parts, so "26.1-snapshot-1" and "1.21.4"
        // both resolve to their major/minor/patch numbers.
        val nums = Regex("\\d+").findAll(minecraftVersion).mapNotNull { it.value.toIntOrNull() }.toList()
        val major = nums.getOrElse(0) { 1 }
        val minor = nums.getOrElse(1) { 0 }
        val patch = nums.getOrElse(2) { 0 }
        val java = when {
            major >= 26 -> 25
            major == 1 && (minor > 20 || (minor == 20 && patch >= 5)) -> 21
            major == 1 && minor >= 18 -> 17
            major == 1 && minor == 17 -> 16  // offered as 17 below when 16 is missing
            major == 1 && minor >= 17 -> 17
            else -> 8
        }
        // Java 16 is not offered by the launcher; fall back to 17, which runs 1.17 fine.
        val chosen = if (java == 16) 17 else java
        return versionFor(chosen) ?: versionFor(21)!!
    }

    /** CPU name used in the file names: arm, arm64, x86 or x86_64. */
    fun deviceAbi(): String {
        val abis = Build.SUPPORTED_ABIS.toList()
        return when {
            abis.any { it == "arm64-v8a" } -> "arm64"
            abis.any { it == "armeabi-v7a" } -> "arm"
            abis.any { it == "x86_64" } -> "x86_64"
            abis.any { it == "x86" } -> "x86"
            else -> "arm64"
        }
    }

    fun url(version: Version, abi: String = deviceAbi()): String =
        "$BASE/${version.tag}/jre${version.java}-android-$abi.tar.xz"

    /** False when this Java version has no build for the phone's CPU. */
    fun available(version: Version): Boolean = deviceAbi() in version.abis

    // ----------------------------------------------------------------- state

    fun jreDir(context: Context): File = File(context.filesDir, "jre")

    fun installed(context: Context): Boolean = libjvm(context) != null

    /** Java version of the runtime on disk, or null when nothing is installed. */
    fun installedJava(context: Context): Int? {
        if (!installed(context)) return null
        val text = runCatching { versionFile(context).readText().trim() }.getOrNull()
        return text?.toIntOrNull()
    }

    private fun versionFile(context: Context): File = File(jreDir(context), "enigma-java")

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

    // --------------------------------------------------------------- install

    /** Downloads [version] and installs it. Returns `libjvm.so` or null. */
    fun download(context: Context, version: Version, onProgress: (String) -> Unit): File? {
        if (!available(version)) {
            throw IllegalStateException(
                "${version.label} için ${deviceAbi()} sürümü yok. Başka bir sürüm seç."
            )
        }
        onProgress("${version.label} indiriliyor")
        val archive = File(context.filesDir, "jre-download.tar.xz")
        downloadFile(url(version), archive) { fraction ->
            onProgress("İndiriliyor: %${(fraction * 100).toInt()}")
        }
        return try {
            val home = installArchive(context, archive, version.java, onProgress)
            home
        } finally {
            archive.delete()
        }
    }

    /** Installs a `.tar.xz` or `.zip` runtime the player picked by hand. */
    fun installFile(context: Context, file: File, onProgress: (String) -> Unit): File? =
        installArchive(context, file, null, onProgress)

    private fun installArchive(
        context: Context,
        archive: File,
        java: Int?,
        onProgress: (String) -> Unit
    ): File? {
        onProgress("Arşiv açılıyor")
        val temp = File(context.filesDir, "jre_tmp")
        temp.deleteRecursively()
        temp.mkdirs()
        val name = archive.name.lowercase()
        try {
            if (name.endsWith(".zip")) {
                installZipInto(context, archive.inputStream(), temp, onProgress)
            } else {
                XZInputStream(BufferedInputStream(archive.inputStream(), 64 * 1024)).use { xz ->
                    extractTar(xz, temp, onProgress)
                }
            }
        } catch (error: Throwable) {
            temp.deleteRecursively()
            throw IllegalStateException("arşiv açılamadı: ${error.message}", error)
        }
        // Archives often wrap everything in one folder. Pick the shallowest
        // folder that holds the JVM.
        val home = listOf(temp) + (temp.listFiles()?.filter { it.isDirectory } ?: emptyList())
        val picked = home.firstOrNull { find(it) != null }
        if (picked == null) {
            temp.deleteRecursively()
            return null
        }
        onProgress("Java yerleştiriliyor")
        val target = jreDir(context)
        target.deleteRecursively()
        target.parentFile?.mkdirs()
        if (picked != temp && picked.renameTo(target)) {
            temp.deleteRecursively()
        } else {
            temp.copyRecursively(target, overwrite = true)
            temp.deleteRecursively()
        }
        val lib = libjvm(context)
        if (lib != null && java != null) {
            runCatching { versionFile(context).writeText(java.toString()) }
        }
        // Java 25's JRE needs libc++_shared.so; copy it from the app's own
        // native library folder so the runtime is self-contained.
        runCatching {
            val cpp = File(context.applicationInfo.nativeLibraryDir, "libc++_shared.so")
            if (cpp.isFile) {
                val dst = File(jreDir(context), "lib/libc++_shared.so")
                dst.parentFile?.mkdirs()
                cpp.copyTo(dst, overwrite = true)
            }
        }
        return lib
    }

    /** Downloads a runtime from [url]; accepts `.tar.xz` and `.zip`. */
    fun installFromUrl(context: Context, url: String, onProgress: (String) -> Unit): File? {
        onProgress("İndiriliyor")
        val tail = url.substringAfterLast('/').substringBefore('?').lowercase()
        val archive = File(context.filesDir, if (tail.endsWith(".zip")) "jre-download.zip" else "jre-download.tar.xz")
        downloadFile(url, archive) { fraction ->
            onProgress("İndiriliyor: %${(fraction * 100).toInt()}")
        }
        return try {
            installArchive(context, archive, null, onProgress)
        } finally {
            archive.delete()
        }
    }

    private fun downloadFile(url: String, target: File, onProgress: (Float) -> Unit) {
        val connection = URL(url).openConnection() as HttpURLConnection
        connection.instanceFollowRedirects = true
        connection.connectTimeout = 20000
        connection.readTimeout = 30000
        connection.setRequestProperty("User-Agent", "Enigma-Launcher")
        connection.connect()
        if (connection.responseCode !in 200..299) {
            throw IllegalStateException("adres hatası: HTTP ${connection.responseCode}")
        }
        val total = connection.contentLengthLong
        connection.inputStream.use { source ->
            target.outputStream().use { sink ->
                val buffer = ByteArray(64 * 1024)
                var read = 0L
                while (true) {
                    val count = source.read(buffer)
                    if (count < 0) break
                    sink.write(buffer, 0, count)
                    read += count
                    if (total > 0) onProgress(read.toFloat() / total)
                }
            }
        }
        connection.disconnect()
    }

    // ----------------------------------------------------------- zip unpack

    private fun installZipInto(
        context: Context,
        input: InputStream,
        temp: File,
        onProgress: (String) -> Unit
    ) {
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
                    if (files % 200 == 0) onProgress("Açılıyor: $files dosya")
                }
                zip.closeEntry()
                entry = zip.nextEntry
            }
        }
    }

    // ----------------------------------------------------------- tar unpack

    /**
     * Reads an uncompressed tar stream into [target]. Handles the entries a
     * JRE archive holds: folders, files, GNU long names and symlinks.
     */
    private fun extractTar(input: InputStream, target: File, onProgress: (String) -> Unit): Int {
        val rootPrefix = target.canonicalPath + File.separator
        val header = ByteArray(512)
        val links = mutableListOf<Pair<File, String>>()
        var longName: String? = null
        var files = 0

        while (true) {
            if (!readFully(input, header)) break
            if (header.all { it.toInt() == 0 }) break

            var name = readText(header, 0, 100)
            val prefix = if (readText(header, 257, 5) == "ustar") readText(header, 345, 155) else ""
            if (prefix.isNotEmpty()) name = "$prefix/$name"
            val size = readOctal(header, 124, 12)
            val mode = readOctal(header, 100, 8)
            val type = (header[156].toInt() and 0xFF).toChar()
            val link = readText(header, 157, 100)
            val padding = (512 - (size % 512)) % 512

            if (type == 'L') {
                longName = readTextBytes(input, size)
                skipFully(input, padding)
                continue
            }
            if (type == 'x' || type == 'g') {
                skipFully(input, size + padding)
                continue
            }
            longName?.let {
                name = it
                longName = null
            }

            val relative = name.removePrefix("./").trimEnd('/')
            if (relative.isEmpty() || relative.startsWith("/") || relative.contains("..")) {
                skipFully(input, size + padding)
                continue
            }
            val out = File(target, relative)
            if (!out.canonicalPath.startsWith(rootPrefix)) {
                skipFully(input, size + padding)
                continue
            }
            when (type) {
                '5' -> {
                    out.mkdirs()
                    skipFully(input, size + padding)
                }
                '2' -> {
                    links.add(out to link)
                    skipFully(input, size + padding)
                }
                '0', '\u0000', '7' -> {
                    out.parentFile?.mkdirs()
                    out.outputStream().use { sink -> copyExactly(input, sink, size) }
                    skipFully(input, padding)
                    if ((mode and 0b001001001L) != 0L) out.setExecutable(true, false)
                    files++
                    if (files % 500 == 0) onProgress("Açılıyor: $files dosya")
                }
                else -> skipFully(input, size + padding)
            }
        }

        // A few archives use symlinks for shared libraries. Copy the target
        // file instead, because Android app folders may refuse a real link.
        for ((link, name) in links) {
            val source = if (name.startsWith("/")) File(name) else File(link.parentFile, name)
            if (!source.isFile) continue
            runCatching {
                link.parentFile?.mkdirs()
                source.copyTo(link, overwrite = true)
                if (source.canExecute()) link.setExecutable(true, false)
            }
        }
        return files
    }

    private fun readFully(input: InputStream, buffer: ByteArray): Boolean {
        var offset = 0
        while (offset < buffer.size) {
            val count = input.read(buffer, offset, buffer.size - offset)
            if (count < 0) return offset == 0
            offset += count
        }
        return true
    }

    private fun skipFully(input: InputStream, count: Long) {
        var left = count
        val scratch = ByteArray(8 * 1024)
        while (left > 0) {
            val read = input.read(scratch, 0, minOf(left, scratch.size.toLong()).toInt())
            if (read < 0) return
            left -= read
        }
    }

    private fun copyExactly(input: InputStream, sink: java.io.OutputStream, count: Long) {
        var left = count
        val buffer = ByteArray(64 * 1024)
        while (left > 0) {
            val read = input.read(buffer, 0, minOf(left, buffer.size.toLong()).toInt())
            if (read < 0) return
            sink.write(buffer, 0, read)
            left -= read
        }
    }

    private fun readTextBytes(input: InputStream, count: Long): String {
        val bytes = ByteArray(count.toInt())
        var offset = 0
        while (offset < bytes.size) {
            val read = input.read(bytes, offset, bytes.size - offset)
            if (read < 0) break
            offset += read
        }
        return String(bytes, 0, offset, Charsets.UTF_8)
    }

    private fun readText(header: ByteArray, offset: Int, length: Int): String {
        var end = offset
        while (end < offset + length && header[end].toInt() != 0) end++
        return String(header, offset, end - offset, Charsets.UTF_8)
    }

    /** Reads an octal number, or a base-256 number as GNU tar writes it. */
    private fun readOctal(header: ByteArray, offset: Int, length: Int): Long {
        if ((header[offset].toInt() and 0xFF) == 0x80) {
            var value = 0L
            for (index in offset + 1 until offset + length) {
                value = (value shl 8) or (header[index].toLong() and 0xFF)
            }
            return value
        }
        var value = 0L
        for (index in offset until offset + length) {
            val code = header[index].toInt() and 0xFF
            if (code == 0 || code == ' '.code) continue
            val digit = code - '0'.code
            if (digit < 0 || digit > 7) continue
            value = value * 8 + digit
        }
        return value
    }
}
