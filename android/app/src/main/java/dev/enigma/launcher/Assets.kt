package dev.enigma.launcher

import android.content.Context
import android.content.pm.PackageManager
import java.io.File

/**
 * Copies bundled folders (Java runtime, LWJGL natives) out of the APK assets
 * into the app files directory on first launch.
 */
object Assets {

    fun runtimeInstalled(context: Context): Boolean = JavaRuntime.installed(context)

    fun hasBundledRuntime(context: Context): Boolean =
        !context.assets.list("jre").isNullOrEmpty()

    fun hasBundledNatives(context: Context): Boolean =
        !context.assets.list("natives").isNullOrEmpty()

    /** Fingerprint of the currently installed APK, used to detect upgrades. */
    fun apkStamp(context: Context): String {
        val lastUpdate = try {
            context.packageManager.getPackageInfo(context.packageName, 0).lastUpdateTime
        } catch (t: Throwable) {
            0L
        }
        val bundledNames = try {
            (context.assets.list("natives") ?: emptyArray()).sorted() +
                (context.assets.list("jre") ?: emptyArray()).sorted()
        } catch (t: Throwable) {
            emptyList()
        }
        return "$lastUpdate#" + bundledNames.joinToString(",")
    }

    /** Copies `assets/<assetDir>` into `target` when the target is empty. */
    fun install(context: Context, assetDir: String, target: File, force: Boolean = false) {
        val bundled = context.assets.list(assetDir) ?: emptyArray()
        val stamp = apkStamp(context)
        val marker = File(target, ".enigma-stamp")
        val storedStamp = if (marker.isFile) runCatching { marker.readText().trim() }.getOrDefault("") else ""
        // An upgraded APK may leave an older copy of the folder in place. Refresh
        // the whole folder when the APK changed, when a bundled file is missing,
        // or when the caller forced it, so no stale files survive an update.
        val missing = bundled.any { !File(target, it).exists() }
        val stale = !force && target.isDirectory && target.list()?.isNotEmpty() == true &&
            (missing || storedStamp != stamp)
        if (target.isDirectory && !force && !stale && target.list()?.isNotEmpty() == true) {
            return
        }
        if (stale || force) {
            target.deleteRecursively()
        }
        target.mkdirs()
        copyTree(context, assetDir, target)
        runCatching { marker.writeText(stamp) }
    }

    private fun copyTree(context: Context, assetPath: String, target: File) {
        val children = context.assets.list(assetPath) ?: return
        if (children.isEmpty()) {
            // A single file.
            runCatching {
                target.parentFile?.mkdirs()
                context.assets.open(assetPath).use { input ->
                    target.outputStream().use { output -> input.copyTo(output, 64 * 1024) }
                }
            }
            return
        }
        target.mkdirs()
        for (child in children) {
            copyTree(context, "$assetPath/$child", File(target, child))
        }
    }
}
