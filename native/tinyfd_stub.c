/* Bionic-compatible stub for LWJGL's liblwjgl_tinyfd.so.

   The Anmican Android LWJGL bundle omits the tinyfd native and the official
   LWJGL jar ships a glibc-linked .so that cannot load on Android (bionic).
   Minecraft only probes this library during startup (it never opens a file
   dialog on Android), so a no-op implementation of every native entry point
   is enough to let the probe succeed. */

#include <jni.h>
#include <stdint.h>

static const char TINYFD_VERSION[] = "3.10.0";

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1getGlobalChar(JNIEnv *env, jclass cls, jlong aCharVariableName) {
    (void)env; (void)cls; (void)aCharVariableName;
    return (jlong)(uintptr_t)TINYFD_VERSION;
}

JNIEXPORT jint JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1getGlobalInt(JNIEnv *env, jclass cls, jlong aIntVariableName) {
    (void)env; (void)cls; (void)aIntVariableName;
    return 0;
}

JNIEXPORT jint JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1setGlobalInt(JNIEnv *env, jclass cls, jlong aIntVariableName, jint aValue) {
    (void)env; (void)cls; (void)aIntVariableName; (void)aValue;
    return 0;
}

JNIEXPORT void JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_tinyfd_1beep(JNIEnv *env, jclass cls) {
    (void)env; (void)cls;
}

JNIEXPORT jint JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1notifyPopup(JNIEnv *env, jclass cls, jlong aTitle, jlong aMessage, jlong aIconType) {
    (void)env; (void)cls; (void)aTitle; (void)aMessage; (void)aIconType;
    return 1;
}

JNIEXPORT jint JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1messageBox(JNIEnv *env, jclass cls, jlong aTitle, jlong aMessage, jlong aDialogType, jlong aIconType, jint aDefaultButton) {
    (void)env; (void)cls; (void)aTitle; (void)aMessage; (void)aDialogType; (void)aIconType;
    return aDefaultButton != 0 ? aDefaultButton : 1;
}

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1inputBox(JNIEnv *env, jclass cls, jlong aTitle, jlong aMessage, jlong aDefaultInput) {
    (void)env; (void)cls; (void)aTitle; (void)aMessage; (void)aDefaultInput;
    return 0;
}

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1saveFileDialog(JNIEnv *env, jclass cls, jlong aTitle, jlong aDefaultPathAndOrFile, jint aNumOfFilterPatterns, jlong aFilterPatterns, jlong aSingleFilterDescription) {
    (void)env; (void)cls; (void)aTitle; (void)aDefaultPathAndOrFile; (void)aNumOfFilterPatterns; (void)aFilterPatterns; (void)aSingleFilterDescription;
    return 0;
}

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1openFileDialog(JNIEnv *env, jclass cls, jlong aTitle, jlong aDefaultPathAndOrFile, jint aNumOfFilterPatterns, jlong aFilterPatterns, jlong aSingleFilterDescription, jint aAllowMultipleSelects) {
    (void)env; (void)cls; (void)aTitle; (void)aDefaultPathAndOrFile; (void)aNumOfFilterPatterns; (void)aFilterPatterns; (void)aSingleFilterDescription; (void)aAllowMultipleSelects;
    return 0;
}

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1selectFolderDialog(JNIEnv *env, jclass cls, jlong aTitle, jlong aDefaultPath) {
    (void)env; (void)cls; (void)aTitle; (void)aDefaultPath;
    return 0;
}

JNIEXPORT jlong JNICALL
Java_org_lwjgl_util_tinyfd_TinyFileDialogs_ntinyfd_1colorChooser(JNIEnv *env, jclass cls, jlong aTitle, jlong aDefaultHexRGB, jlong aDefaultRGB, jlong aoResultRGB) {
    (void)env; (void)cls; (void)aTitle; (void)aDefaultHexRGB; (void)aDefaultRGB; (void)aoResultRGB;
    return 0;
}
