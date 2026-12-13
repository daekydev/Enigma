package dev.enigma.launcher

import android.content.Context
import java.io.File

/**
 * Copies bundled folders (Java runtime, LWJGL natives) out of the APK assets
 * into the app files directory on first launch.
 */
object Assets {

    fun runtimeInstalled(context: Context): Boolean =
        File(context.filesDir, "jre/lib/server/libjvm.so").isFile ||
            File(context.filesDir, "jre/lib/aarch64/server/libjvm.so").isFile ||
            File(context.filesDir, "jre/lib/arm/server/libjvm.so").isFile

    fun hasBundledRuntime(context: Context): Boolean =
        !context.assets.list("jre").isNullOrEmpty()

    fun hasBundledNatives(context: Context): Boolean =
        !context.assets.list("natives").isNullOrEmpty()

    /** Copies `assets/<assetDir>` into `target` when the target is empty. */
    fun install(context: Context, assetDir: String, target: File, force: Boolean = false) {
        if (target.isDirectory && !force && target.list()?.isNotEmpty() == true) {
            return
        }
        target.mkdirs()
        copyTree(context, assetDir, target)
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
