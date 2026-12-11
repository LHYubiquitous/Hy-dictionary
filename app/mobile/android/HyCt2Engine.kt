package dev.hy.dictionary

/**
 * JNI wrapper around libhy_ct2.so (CTranslate2 + SentencePiece compiled for Android arm64-v8a).
 * Gracefully degrades to unavailable when the native library is absent (e.g. local debug builds
 * without running scripts/build_android_ct2.sh).
 */
object HyCt2Engine {
    private val loaded: Boolean = try {
        try {
            System.loadLibrary("c++_shared")
        } catch (_: Throwable) {
        }
        System.loadLibrary("hy_ct2")
        nativeIsAvailable()
    } catch (_: UnsatisfiedLinkError) {
        false
    } catch (_: Throwable) {
        false
    }

    fun isAvailable(): Boolean = loaded

    fun translateBatch(
        modelDir: String,
        spmPath: String,
        targetPrefix: String,
        sentences: List<String>
    ): List<String> {
        if (!loaded) {
            throw IllegalStateException("Native CTranslate2 library (libhy_ct2.so) is not bundled in this APK.")
        }
        val inputBytes = Array(sentences.size) { idx ->
            sentences[idx].toByteArray(Charsets.UTF_8)
        }
        val outputBytes = nativeTranslateBatch(
            modelDir.toByteArray(Charsets.UTF_8),
            spmPath.toByteArray(Charsets.UTF_8),
            targetPrefix.toByteArray(Charsets.UTF_8),
            inputBytes
        )
        return outputBytes.map { bytes ->
            if (bytes == null) "" else String(bytes, Charsets.UTF_8)
        }
    }

    fun clearCache() {
        if (loaded) {
            try {
                nativeClearCache()
            } catch (_: Throwable) {
            }
        }
    }

    private external fun nativeIsAvailable(): Boolean

    private external fun nativeClearCache()

    private external fun nativeTranslateBatch(
        modelDirUtf8: ByteArray,
        spmPathUtf8: ByteArray,
        targetPrefixUtf8: ByteArray,
        sentencesUtf8: Array<ByteArray>
    ): Array<ByteArray?>
}
