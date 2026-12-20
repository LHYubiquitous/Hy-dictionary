package dev.hy.dictionary

import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs
import kotlin.math.min
import kotlin.math.sqrt

/**
 * Pure-Kotlin audio & transcript helpers for Android offline voice translation.
 * Kept free of Android framework dependencies so JVM Gradle unit tests verify them directly.
 */
object VoiceAudioUtils {
    const val TARGET_SAMPLE_RATE = 16_000
    const val MAX_WAV_BYTES = 32 * 1024 * 1024
    private val SENSEVOICE_TAG_REGEX = Regex("<\\|[^|>]+\\|>")
    private val MULTI_SPACE_REGEX = Regex("\\s+")

    data class DecodedWav(
        val sampleRate: Int,
        val channels: Int,
        val samples16kMono: FloatArray,
        val durationMs: Long,
    )

    /**
     * Converts 16-bit little-endian signed PCM samples to normalized float32 in [-1.0, 1.0].
     */
    fun pcm16ToFloat(pcm: ShortArray, count: Int = pcm.size): FloatArray {
        val n = min(count, pcm.size).coerceAtLeast(0)
        val out = FloatArray(n)
        for (i in 0 until n) {
            out[i] = (pcm[i].toInt() / 32768.0f).coerceIn(-1.0f, 1.0f)
        }
        return out
    }

    /**
     * Returns the peak absolute amplitude in [0.0, 1.0] for the given float PCM buffer.
     */
    fun computePeak(samples: FloatArray, count: Int = samples.size): Float {
        val n = min(count, samples.size)
        if (n <= 0) return 0f
        var peak = 0f
        for (i in 0 until n) {
            val a = abs(samples[i])
            if (a > peak) peak = a
        }
        return peak.coerceIn(0f, 1f)
    }

    /**
     * Computes a responsive normalized [0.0, 1.0] speech loudness meter value from float PCM.
     * Uses a gentle square-root curve so quieter real-device phone microphone speech (~0.01..0.08 RMS)
     * clearly animates the level meter while loud speech stays smoothly bounded at 1.0.
     */
    fun computeRmsLevel(samples: FloatArray, count: Int = samples.size): Float {
        val n = min(count, samples.size)
        if (n <= 0) return 0f
        var sumSq = 0.0
        for (i in 0 until n) {
            val v = samples[i].toDouble()
            sumSq += v * v
        }
        val rms = sqrt(sumSq / n.toDouble())
        if (rms < 1e-4) return 0f
        // Map RMS ~0.005 -> ~0.16, ~0.03 -> ~0.39, ~0.10 -> ~0.71, >=0.20 -> 1.0
        return sqrt((rms * 5.0).coerceIn(0.0, 1.0)).toFloat()
    }

    /**
     * Returns true when a captured buffer has enough acoustic energy above the silence floor to
     * attempt a fallback OfflineRecognizer decode on Stop (even if Silero VAD did not segment it).
     */
    fun hasUsableSpeechSignal(samples: FloatArray): Boolean {
        if (samples.isEmpty()) return false
        var peak = 0f
        var sumSq = 0.0
        for (s in samples) {
            val a = abs(s)
            if (a > peak) peak = a
            sumSq += s.toDouble() * s.toDouble()
        }
        val rms = sqrt(sumSq / samples.size.toDouble()).toFloat()
        return peak >= 0.008f || rms >= 0.002f
    }

    /**
     * Parses a standard RIFF/WAVE PCM16 (or IEEE float32) file into 16 kHz mono float samples.
     * Supports arbitrary RIFF chunks (LIST, JUNK, fact, etc.), stereo downmixing, and linear
     * resampling to 16 kHz. Rejects corrupt, truncated, unsupported, or oversized WAV inputs.
     */
    fun parseWavTo16kMono(bytes: ByteArray): DecodedWav {
        if (bytes.size < 44) {
            throw IllegalArgumentException("WAV file is too short (${bytes.size} bytes).")
        }
        if (bytes.size > MAX_WAV_BYTES) {
            throw IllegalArgumentException("WAV file exceeds 32 MB limit (${bytes.size} bytes).")
        }
        if (bytes[0] != 'R'.code.toByte() || bytes[1] != 'I'.code.toByte() ||
            bytes[2] != 'F'.code.toByte() || bytes[3] != 'F'.code.toByte() ||
            bytes[8] != 'W'.code.toByte() || bytes[9] != 'A'.code.toByte() ||
            bytes[10] != 'V'.code.toByte() || bytes[11] != 'E'.code.toByte()
        ) {
            throw IllegalArgumentException("Invalid WAV header: expected RIFF/WAVE.")
        }

        val bb = ByteBuffer.wrap(bytes).order(ByteOrder.LITTLE_ENDIAN)
        var audioFormat = -1
        var channels = 0
        var sampleRate = 0
        var bitsPerSample = 0
        var dataOffset = -1
        var dataSize = 0

        var pos = 12
        while (pos + 8 <= bytes.size) {
            val chunkId = String(bytes, pos, 4, Charsets.US_ASCII)
            val chunkSize = bb.getInt(pos + 4).toLong() and 0xFFFF_FFFFL
            val chunkStart = pos + 8
            if (chunkStart > bytes.size) break
            val available = (bytes.size - chunkStart).toLong()
            val clampedSize = min(chunkSize, available).toInt()

            when (chunkId) {
                "fmt " -> {
                    if (clampedSize < 16) {
                        throw IllegalArgumentException("Malformed WAV fmt chunk.")
                    }
                    audioFormat = bb.getShort(chunkStart).toInt() and 0xFFFF
                    channels = bb.getShort(chunkStart + 2).toInt() and 0xFFFF
                    sampleRate = bb.getInt(chunkStart + 4)
                    bitsPerSample = bb.getShort(chunkStart + 14).toInt() and 0xFFFF
                }
                "data" -> {
                    dataOffset = chunkStart
                    dataSize = clampedSize
                    break
                }
            }
            val paddedSize = chunkSize + (chunkSize and 1L)
            val next = chunkStart.toLong() + paddedSize
            if (next <= pos || next > bytes.size.toLong()) break
            pos = next.toInt()
        }

        if (audioFormat != 1 && audioFormat != 3) {
            throw IllegalArgumentException("Unsupported WAV audio format ($audioFormat); expected PCM16 (1) or float32 (3).")
        }
        if (channels !in 1..2) {
            throw IllegalArgumentException("Unsupported WAV channel count ($channels); expected mono or stereo.")
        }
        if (sampleRate < 8_000 || sampleRate > 96_000) {
            throw IllegalArgumentException("Unsupported WAV sample rate ($sampleRate Hz).")
        }
        if (audioFormat == 1 && bitsPerSample != 16) {
            throw IllegalArgumentException("Unsupported PCM bit depth ($bitsPerSample); expected 16-bit PCM.")
        }
        if (audioFormat == 3 && bitsPerSample != 32) {
            throw IllegalArgumentException("Unsupported float WAV bit depth ($bitsPerSample); expected 32-bit float.")
        }
        if (dataOffset < 0 || dataSize <= 0) {
            throw IllegalArgumentException("WAV file contains no audio data chunk.")
        }

        val bytesPerSample = bitsPerSample / 8
        val frameSize = channels * bytesPerSample
        val frameCount = dataSize / frameSize
        if (frameCount <= 0) {
            throw IllegalArgumentException("WAV audio data chunk has zero frames.")
        }

        val mono = FloatArray(frameCount)
        var cursor = dataOffset
        for (i in 0 until frameCount) {
            var acc = 0f
            for (ch in 0 until channels) {
                val sample = if (audioFormat == 1) {
                    (bb.getShort(cursor).toInt() / 32768.0f).coerceIn(-1.0f, 1.0f)
                } else {
                    bb.getFloat(cursor).coerceIn(-1.0f, 1.0f)
                }
                acc += sample
                cursor += bytesPerSample
            }
            mono[i] = acc / channels.toFloat()
        }

        val resampled = if (sampleRate == TARGET_SAMPLE_RATE) {
            mono
        } else {
            resampleLinear(mono, sampleRate, TARGET_SAMPLE_RATE)
        }
        val durationMs = ((resampled.size.toLong() * 1000L) / TARGET_SAMPLE_RATE.toLong())
        return DecodedWav(
            sampleRate = sampleRate,
            channels = channels,
            samples16kMono = resampled,
            durationMs = durationMs,
        )
    }

    /**
     * Linearly resamples mono float PCM between sample rates.
     */
    fun resampleLinear(input: FloatArray, srcRate: Int, dstRate: Int): FloatArray {
        if (input.isEmpty() || srcRate <= 0 || dstRate <= 0) return FloatArray(0)
        if (srcRate == dstRate) return input.copyOf()
        val outLen = ((input.size.toLong() * dstRate.toLong()) / srcRate.toLong()).toInt().coerceAtLeast(1)
        val out = FloatArray(outLen)
        val ratio = srcRate.toDouble() / dstRate.toDouble()
        for (i in 0 until outLen) {
            val srcPos = i * ratio
            val idx0 = srcPos.toInt().coerceIn(0, input.lastIndex)
            val idx1 = min(idx0 + 1, input.lastIndex)
            val frac = (srcPos - idx0).toFloat()
            out[i] = input[idx0] * (1f - frac) + input[idx1] * frac
        }
        return out
    }

    /**
     * Cleans raw Sherpa-ONNX transcript output: strips any residual SenseVoice control tokens
     * (`<|zh|>`, `<|NEUTRAL|>`, `<|Speech|>`, `<|withitn|>`), collapses whitespace, and trims.
     */
    fun cleanTranscriptText(raw: String, lang: String): String {
        val stripped = SENSEVOICE_TAG_REGEX.replace(raw, " ")
        val collapsed = MULTI_SPACE_REGEX.replace(stripped, " ").trim()
        if (collapsed.isEmpty()) return ""
        // For Chinese output, avoid extraneous spaces inserted between adjacent CJK characters.
        return if (lang.equals("zh", ignoreCase = true)) {
            collapsed.replace(Regex("(?<=[\\p{IsHan}\\p{IsPunctuation}])\\s+(?=[\\p{IsHan}\\p{IsPunctuation}])"), "")
        } else {
            collapsed
        }
    }

    /**
     * Normalizes voice translation direction into `"ru-zh"` or `"zh-ru"`.
     */
    fun normalizeDirection(raw: String?): String {
        return when (raw?.trim()?.lowercase()) {
            "zh-ru", "zh_ru", "zh->ru" -> "zh-ru"
            else -> "ru-zh"
        }
    }

    fun sourceLangForDirection(direction: String): String =
        if (normalizeDirection(direction) == "zh-ru") "zh" else "ru"

    fun targetLangForDirection(direction: String): String =
        if (normalizeDirection(direction) == "zh-ru") "ru" else "zh"

    /**
     * Pads leading and trailing silence so Silero VAD reliably opens and closes speech segments
     * on clipped WAV test samples that begin immediately at sample 0.
     */
    fun padSilence(samples: FloatArray, leadingMs: Int = 0, trailingMs: Int = 900): FloatArray {
        val lead = ((TARGET_SAMPLE_RATE.toLong() * leadingMs.coerceAtLeast(0)) / 1000L).toInt()
        val trail = ((TARGET_SAMPLE_RATE.toLong() * trailingMs.coerceAtLeast(0)) / 1000L).toInt()
        if (lead == 0 && trail == 0) return samples
        val out = FloatArray(lead + samples.size + trail)
        System.arraycopy(samples, 0, out, lead, samples.size)
        return out
    }

    fun padTrailingSilence(samples: FloatArray, silenceMs: Int = 900): FloatArray =
        padSilence(samples, leadingMs = 0, trailingMs = silenceMs)

    /**
     * Returns true when a float buffer contains non-trivial energy (guards against pure-zero noise).
     */
    fun hasSignal(samples: FloatArray, minPeak: Float = 1e-4f): Boolean {
        for (s in samples) {
            if (abs(s) >= minPeak) return true
        }
        return false
    }
}
