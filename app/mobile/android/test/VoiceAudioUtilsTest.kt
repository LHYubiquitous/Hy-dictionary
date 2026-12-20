package dev.hy.dictionary

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.abs

class VoiceAudioUtilsTest {
    private fun buildPcm16Wav(sampleRate: Int, channels: Int, samples: ShortArray): ByteArray {
        val dataSize = samples.size * 2
        val baos = ByteArrayOutputStream(44 + dataSize)
        val header = ByteBuffer.allocate(44).order(ByteOrder.LITTLE_ENDIAN)
        header.put("RIFF".toByteArray(Charsets.US_ASCII))
        header.putInt(36 + dataSize)
        header.put("WAVE".toByteArray(Charsets.US_ASCII))
        header.put("fmt ".toByteArray(Charsets.US_ASCII))
        header.putInt(16)
        header.putShort(1) // PCM
        header.putShort(channels.toShort())
        header.putInt(sampleRate)
        header.putInt(sampleRate * channels * 2)
        header.putShort((channels * 2).toShort())
        header.putShort(16)
        header.put("data".toByteArray(Charsets.US_ASCII))
        header.putInt(dataSize)
        baos.write(header.array())
        val pcmBuf = ByteBuffer.allocate(dataSize).order(ByteOrder.LITTLE_ENDIAN)
        for (s in samples) pcmBuf.putShort(s)
        baos.write(pcmBuf.array())
        return baos.toByteArray()
    }

    @Test
    fun parses16kMonoWavExactly() {
        val pcm = shortArrayOf(0, 16384, -16384, 32767, -32768)
        val wav = buildPcm16Wav(16_000, 1, pcm)
        val decoded = VoiceAudioUtils.parseWavTo16kMono(wav)
        assertEquals(16_000, decoded.sampleRate)
        assertEquals(1, decoded.channels)
        assertEquals(5, decoded.samples16kMono.size)
        assertEquals(0f, decoded.samples16kMono[0], 1e-5f)
        assertEquals(0.5f, decoded.samples16kMono[1], 1e-4f)
        assertEquals(-0.5f, decoded.samples16kMono[2], 1e-4f)
        assertTrue(VoiceAudioUtils.hasSignal(decoded.samples16kMono))
    }

    @Test
    fun downmixesStereoAndResamples48kTo16k() {
        // 480 frames at 48 kHz = 10 ms -> 160 frames at 16 kHz
        val stereo = ShortArray(480 * 2) { idx ->
            if (idx % 2 == 0) 16384 else 0 // L=0.5, R=0.0 -> mono=0.25
        }
        val wav = buildPcm16Wav(48_000, 2, stereo)
        val decoded = VoiceAudioUtils.parseWavTo16kMono(wav)
        assertEquals(48_000, decoded.sampleRate)
        assertEquals(2, decoded.channels)
        assertEquals(160, decoded.samples16kMono.size)
        assertEquals(10L, decoded.durationMs)
        for (sample in decoded.samples16kMono) {
            assertTrue("Expected ~0.25, got $sample", abs(sample - 0.25f) < 0.01f)
        }
    }

    @Test
    fun rejectsMalformedOrTruncatedWav() {
        for (bad in listOf(ByteArray(10), "NOT_A_WAV_HEADER_012345678901234567890123456".toByteArray())) {
            try {
                VoiceAudioUtils.parseWavTo16kMono(bad)
                fail("Expected IllegalArgumentException for malformed WAV")
            } catch (_: IllegalArgumentException) {
                // expected
            }
        }
    }

    @Test
    fun cleansSenseVoiceControlTagsAndSpacing() {
        val rawZh = "<|zh|><|NEUTRAL|><|Speech|><|withitn|> 你好 ， 世界 ！ "
        assertEquals("你好，世界！", VoiceAudioUtils.cleanTranscriptText(rawZh, "zh"))

        val rawRu = "  Привет,   мир!  "
        assertEquals("Привет, мир!", VoiceAudioUtils.cleanTranscriptText(rawRu, "ru"))
    }

    @Test
    fun normalizesDirectionsAndSilencePadding() {
        assertEquals("ru-zh", VoiceAudioUtils.normalizeDirection("ru-zh"))
        assertEquals("zh-ru", VoiceAudioUtils.normalizeDirection("ZH-RU"))
        assertEquals("ru", VoiceAudioUtils.sourceLangForDirection("ru-zh"))
        assertEquals("zh", VoiceAudioUtils.targetLangForDirection("ru-zh"))
        assertEquals("zh", VoiceAudioUtils.sourceLangForDirection("zh-ru"))
        assertEquals("ru", VoiceAudioUtils.targetLangForDirection("zh-ru"))

        val padded = VoiceAudioUtils.padTrailingSilence(floatArrayOf(0.5f, -0.5f), 500)
        assertEquals(2 + 8000, padded.size)
        assertEquals(0.5f, padded[0], 1e-6f)
        assertEquals(0f, padded[padded.lastIndex], 1e-6f)
        val both = VoiceAudioUtils.padSilence(floatArrayOf(0.5f), leadingMs = 100, trailingMs = 100)
        assertEquals(1600 + 1 + 1600, both.size)
        assertEquals(0f, both[0], 1e-6f)
        assertEquals(0.5f, both[1600], 1e-6f)
        assertFalse(VoiceAudioUtils.hasSignal(FloatArray(100)))
    }

    @Test
    fun measuresPeakRmsAndUsableSpeechFloor() {
        val silence = FloatArray(512)
        assertEquals(0f, VoiceAudioUtils.computePeak(silence), 1e-6f)
        assertEquals(0f, VoiceAudioUtils.computeRmsLevel(silence), 1e-6f)
        assertFalse(VoiceAudioUtils.hasUsableSpeechSignal(silence))

        // Quiet handheld phone speech (~0.02 amplitude) must animate meter and pass Stop-flush floor
        val quietSpeech = FloatArray(512) { idx -> if (idx % 2 == 0) 0.02f else -0.02f }
        assertEquals(0.02f, VoiceAudioUtils.computePeak(quietSpeech), 1e-5f)
        assertTrue("Quiet speech should move level meter", VoiceAudioUtils.computeRmsLevel(quietSpeech) > 0.25f)
        assertTrue("Quiet speech should pass Stop-flush floor", VoiceAudioUtils.hasUsableSpeechSignal(quietSpeech))
    }
}
