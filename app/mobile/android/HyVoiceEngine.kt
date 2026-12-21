package dev.hy.dictionary

import android.annotation.SuppressLint
import android.content.Context
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import android.speech.tts.TextToSpeech
import android.util.Log
import com.k2fsa.sherpa.onnx.FeatureConfig
import com.k2fsa.sherpa.onnx.OfflineModelConfig
import com.k2fsa.sherpa.onnx.OfflineRecognizer
import com.k2fsa.sherpa.onnx.OfflineRecognizerConfig
import com.k2fsa.sherpa.onnx.OfflineSenseVoiceModelConfig
import com.k2fsa.sherpa.onnx.OfflineTransducerModelConfig
import com.k2fsa.sherpa.onnx.SileroVadModelConfig
import com.k2fsa.sherpa.onnx.Vad
import com.k2fsa.sherpa.onnx.VadModelConfig
import java.io.File
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.min

data class VoiceEngineConfig(
    val direction: String,
    val asrLang: String,
    val modelKind: String, // "giga-am-v2-ru" | "sense-voice-zh"
    val vadModelPath: String,
    val encoderPath: String = "",
    val decoderPath: String = "",
    val joinerPath: String = "",
    val modelPath: String = "",
    val tokensPath: String = "",
    val minSilenceDuration: Float = 0.65f,
    val minSpeechDuration: Float = 0.18f,
    val maxSpeechDuration: Float = 15.0f,
    val threshold: Float = 0.35f,
    val numThreads: Int = 2,
    val enablePreview: Boolean = true,
) {
    fun recognizerCacheKey(): String =
        "$asrLang|$modelKind|$encoderPath|$decoderPath|$joinerPath|$modelPath|$tokensPath|$numThreads"

    fun vadCacheKey(): String =
        "$vadModelPath|$threshold|$minSilenceDuration|$minSpeechDuration|$maxSpeechDuration"
}

data class VoiceSegmentResult(
    val utteranceId: Long,
    val direction: String,
    val asrLang: String,
    val text: String,
    val durationMs: Long,
)

data class VoiceEvent(
    val type: String, // "state" | "vad" | "stage" | "partial" | "segment" | "diagnostic" | "error"
    val direction: String,
    val asrLang: String,
    val state: String? = null,
    val stage: String? = null,
    val code: String? = null,
    val speaking: Boolean? = null,
    val level: Float? = null,
    val peak: Float? = null,
    val elapsedMs: Long? = null,
    val audioSource: String? = null,
    val sampleRate: Int? = null,
    val text: String? = null,
    val utteranceId: Long? = null,
    val durationMs: Long? = null,
    val message: String? = null,
)

data class TtsSpeakOutcome(
    val ok: Boolean,
    val unavailable: Boolean = false,
    val message: String? = null,
)

private data class OpenedRecorder(
    val recorder: AudioRecord,
    val sourceId: Int,
    val sourceName: String,
    val sampleRate: Int,
    val readChunkSamples: Int,
)

/**
 * On-device Android offline voice engine powered by Sherpa-ONNX (Silero VAD + GigaAM v2 RU /
 * SenseVoice ZH int8) and Android native TextToSpeech.
 *
 * Real-device reliability & memory discipline:
 * - Prefers AudioSource.MIC (avoids Xiaomi/Qualcomm VOICE_RECOGNITION silent routing bugs),
 *   falls back across MIC / VOICE_RECOGNITION / DEFAULT and 16 kHz / 48 kHz / 44.1 kHz with
 *   automatic resampling to 16 kHz mono, and auto-switches audio source once if PCM stays
 *   strictly zero for > 2.2 s.
 * - Buffers undecoded audio (up to 15 s) so tapping Stop always flushes and decodes speech even
 *   if trailing silence hasn't completed or quiet voice didn't cross VAD threshold.
 * - Emits throttled (~14 Hz) RMS/peak level + elapsedMs + stage events and visible diagnostics.
 * - Holds at most ONE OfflineRecognizer in RAM at a time to prevent OOM alongside Argos CT2.
 */
object HyVoiceEngine {
    private const val TAG = "HyVoiceEngine"
    private const val SAMPLE_RATE = VoiceAudioUtils.TARGET_SAMPLE_RATE
    private const val VAD_WINDOW_SIZE = 512 // 32 ms at 16 kHz (required by Silero VAD)
    private const val PREVIEW_MIN_SAMPLES = SAMPLE_RATE * 2 // 2.0 s before first preview
    private const val PREVIEW_INTERVAL_MS = 1800L
    private const val PREVIEW_MAX_SAMPLES = SAMPLE_RATE * 12 // cap preview decode at 12 s
    private const val STOP_FLUSH_MAX_SAMPLES = SAMPLE_RATE * 15 // cap Stop-flush decode at 15 s
    private const val STOP_FLUSH_MIN_SAMPLES = SAMPLE_RATE / 3 // >= 333 ms
    private const val VAD_EVENT_INTERVAL_MS = 70L // ~14 Hz smooth live level meter
    private const val ZERO_PCM_SWITCH_MS = 2200L
    private const val ZERO_PCM_WARN_MS = 3200L
    private const val ZERO_PCM_PEAK_EPS = 1e-4f

    private val nativeLoaded: Boolean = try {
        System.loadLibrary("sherpa-onnx-jni")
        Class.forName("com.k2fsa.sherpa.onnx.OfflineRecognizer")
        true
    } catch (t: Throwable) {
        Log.w(TAG, "Sherpa-ONNX native runtime unavailable: ${t.message}")
        false
    }

    private val engineLock = Any()
    private val workerExecutor = Executors.newSingleThreadExecutor { r ->
        Thread(r, "hy-voice-worker").apply { isDaemon = true }
    }
    private val utteranceCounter = AtomicLong(1L)

    @Volatile
    private var listening = AtomicBoolean(false)

    @Volatile
    private var activeDirection: String = "ru-zh"

    @Volatile
    private var activeAsrLang: String? = null

    private var activeRecognizer: OfflineRecognizer? = null
    private var activeRecognizerKey: String? = null
    private var activeVad: Vad? = null
    private var activeVadKey: String? = null

    @Volatile
    private var captureThread: Thread? = null

    @Volatile
    private var processingThread: Thread? = null

    // Lazy Android native TextToSpeech
    private val ttsLock = Any()
    private var tts: TextToSpeech? = null
    private var ttsReady = false

    fun isAvailable(): Boolean = nativeLoaded

    fun isListening(): Boolean = listening.get()

    fun activeLoadedLang(): String? = synchronized(engineLock) { activeAsrLang }

    fun currentDirection(): String = activeDirection

    private fun ensureVadLocked(cfg: VoiceEngineConfig): Vad {
        val key = cfg.vadCacheKey()
        val existing = activeVad
        if (existing != null && activeVadKey == key) {
            existing.reset()
            return existing
        }
        releaseVadLocked()
        val vadFile = File(cfg.vadModelPath)
        if (!vadFile.isFile || vadFile.length() <= 0L) {
            throw IllegalStateException("Silero VAD model file is missing: ${cfg.vadModelPath}")
        }
        val silero = SileroVadModelConfig(
            model = vadFile.absolutePath,
            threshold = cfg.threshold.coerceIn(0.1f, 0.95f),
            minSilenceDuration = cfg.minSilenceDuration.coerceIn(0.25f, 2.0f),
            minSpeechDuration = cfg.minSpeechDuration.coerceIn(0.08f, 1.5f),
            windowSize = VAD_WINDOW_SIZE,
            maxSpeechDuration = cfg.maxSpeechDuration.coerceIn(5.0f, 30.0f),
        )
        val vadConfig = VadModelConfig(
            sileroVadModelConfig = silero,
            sampleRate = SAMPLE_RATE,
            numThreads = 1,
            provider = "cpu",
            debug = false,
        )
        val created = Vad(assetManager = null, config = vadConfig)
        activeVad = created
        activeVadKey = key
        Log.i(TAG, "Loaded Silero VAD from ${vadFile.name} (threshold=${silero.threshold})")
        return created
    }

    private fun ensureRecognizerLocked(cfg: VoiceEngineConfig): OfflineRecognizer {
        val key = cfg.recognizerCacheKey()
        val existing = activeRecognizer
        if (existing != null && activeRecognizerKey == key) {
            return existing
        }
        // Strictly unload the previous recognizer BEFORE allocating the new one to avoid OOM.
        if (existing != null) {
            Log.i(TAG, "Unloading previous ASR recognizer ($activeAsrLang) before loading ${cfg.asrLang}")
            releaseRecognizerLocked()
        }

        val threads = cfg.numThreads.coerceIn(1, 4)
        val recognizerConfig = when (cfg.modelKind) {
            "giga-am-v2-ru" -> {
                validateModelFile(cfg.encoderPath, "Russian ASR encoder")
                validateModelFile(cfg.decoderPath, "Russian ASR decoder")
                validateModelFile(cfg.joinerPath, "Russian ASR joiner")
                validateModelFile(cfg.tokensPath, "Russian ASR tokens")
                OfflineRecognizerConfig(
                    featConfig = FeatureConfig(sampleRate = SAMPLE_RATE, featureDim = 64),
                    modelConfig = OfflineModelConfig(
                        transducer = OfflineTransducerModelConfig(
                            encoder = cfg.encoderPath,
                            decoder = cfg.decoderPath,
                            joiner = cfg.joinerPath,
                        ),
                        tokens = cfg.tokensPath,
                        numThreads = threads,
                        debug = false,
                        provider = "cpu",
                        modelType = "nemo_transducer",
                    ),
                    decodingMethod = "greedy_search",
                )
            }
            "sense-voice-zh" -> {
                validateModelFile(cfg.modelPath, "Chinese SenseVoice model")
                validateModelFile(cfg.tokensPath, "Chinese SenseVoice tokens")
                OfflineRecognizerConfig(
                    featConfig = FeatureConfig(sampleRate = SAMPLE_RATE, featureDim = 80),
                    modelConfig = OfflineModelConfig(
                        senseVoice = OfflineSenseVoiceModelConfig(
                            model = cfg.modelPath,
                            language = "zh",
                            useInverseTextNormalization = true,
                        ),
                        tokens = cfg.tokensPath,
                        numThreads = threads,
                        debug = false,
                        provider = "cpu",
                    ),
                    decodingMethod = "greedy_search",
                )
            }
            else -> throw IllegalArgumentException("Unsupported ASR model kind: ${cfg.modelKind}")
        }

        val created = OfflineRecognizer(assetManager = null, config = recognizerConfig)
        activeRecognizer = created
        activeRecognizerKey = key
        activeAsrLang = cfg.asrLang
        Log.i(TAG, "Loaded OfflineRecognizer (${cfg.modelKind}, lang=${cfg.asrLang}, threads=$threads)")
        return created
    }

    private fun validateModelFile(path: String, label: String) {
        val f = File(path)
        if (path.isBlank() || !f.isFile || f.length() <= 0L) {
            throw IllegalStateException("$label file is missing: $path")
        }
    }

    private fun decodeSamplesLocked(recognizer: OfflineRecognizer, samples: FloatArray, lang: String): String {
        if (samples.isEmpty() || !VoiceAudioUtils.hasSignal(samples)) return ""
        val stream = recognizer.createStream()
        return try {
            stream.acceptWaveform(samples, SAMPLE_RATE)
            recognizer.decode(stream)
            val result = recognizer.getResult(stream)
            VoiceAudioUtils.cleanTranscriptText(result.text, lang)
        } finally {
            stream.release()
        }
    }

    private fun releaseRecognizerLocked() {
        try {
            activeRecognizer?.release()
        } catch (t: Throwable) {
            Log.w(TAG, "Recognizer release warning: ${t.message}")
        } finally {
            activeRecognizer = null
            activeRecognizerKey = null
            activeAsrLang = null
        }
    }

    private fun releaseVadLocked() {
        try {
            activeVad?.release()
        } catch (t: Throwable) {
            Log.w(TAG, "VAD release warning: ${t.message}")
        } finally {
            activeVad = null
            activeVadKey = null
        }
    }

    @SuppressLint("MissingPermission")
    private fun openBestRecorder(preferredOrder: List<Pair<Int, String>>): OpenedRecorder? {
        val sampleRates = intArrayOf(SAMPLE_RATE, 48_000, 44_100)
        for ((srcId, srcName) in preferredOrder) {
            for (rate in sampleRates) {
                val minBuf = AudioRecord.getMinBufferSize(
                    rate,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                )
                if (minBuf == AudioRecord.ERROR || minBuf == AudioRecord.ERROR_BAD_VALUE) {
                    continue
                }
                val chunkSamples = ((rate.toLong() * VAD_WINDOW_SIZE.toLong()) / SAMPLE_RATE.toLong())
                    .toInt()
                    .coerceAtLeast(VAD_WINDOW_SIZE)
                val bufferBytes = maxOf(minBuf * 2, chunkSamples * 2 * 8)
                try {
                    val rec = AudioRecord(
                        srcId,
                        rate,
                        AudioFormat.CHANNEL_IN_MONO,
                        AudioFormat.ENCODING_PCM_16BIT,
                        bufferBytes,
                    )
                    if (rec.state == AudioRecord.STATE_INITIALIZED) {
                        Log.i(TAG, "Opened AudioRecord source=$srcName rate=${rate}Hz buf=${bufferBytes}B")
                        return OpenedRecorder(
                            recorder = rec,
                            sourceId = srcId,
                            sourceName = srcName,
                            sampleRate = rate,
                            readChunkSamples = chunkSamples,
                        )
                    } else {
                        rec.release()
                    }
                } catch (t: Throwable) {
                    Log.w(TAG, "AudioRecord init failed for source=$srcName rate=$rate: ${t.message}")
                }
            }
        }
        return null
    }

    /**
     * Releases loaded Sherpa-ONNX models immediately (called on workspace exit or model removal).
     */
    fun releaseResources() {
        stopListening()
        synchronized(engineLock) {
            releaseRecognizerLocked()
            releaseVadLocked()
        }
    }

    /**
     * Starts continuous AudioRecord capture -> Silero VAD -> OfflineRecognizer loop.
     */
    @SuppressLint("MissingPermission")
    fun startListening(
        config: VoiceEngineConfig,
        listener: (VoiceEvent) -> Unit,
        onStopped: () -> Unit,
    ) {
        if (!nativeLoaded) {
            throw IllegalStateException("Sherpa-ONNX native runtime (libsherpa-onnx-jni.so) is not bundled in this APK.")
        }
        if (listening.get()) {
            stopListening()
        }

        // Pre-validate and lazily load VAD + Recognizer synchronously on worker before starting mic
        val loadError = arrayOfNulls<Throwable>(1)
        val latch = CountDownLatch(1)
        workerExecutor.execute {
            try {
                synchronized(engineLock) {
                    ensureVadLocked(config)
                    ensureRecognizerLocked(config)
                }
            } catch (t: Throwable) {
                loadError[0] = t
            } finally {
                latch.countDown()
            }
        }
        latch.await(45, TimeUnit.SECONDS)
        loadError[0]?.let { throw it }

        // Prefer MIC first (avoids silent/zero-gain VOICE_RECOGNITION routing on Xiaomi/Qualcomm ROMs)
        val initialOpened = openBestRecorder(
            listOf(
                MediaRecorder.AudioSource.MIC to "MIC",
                MediaRecorder.AudioSource.VOICE_RECOGNITION to "VOICE_RECOGNITION",
                MediaRecorder.AudioSource.DEFAULT to "DEFAULT",
            ),
        ) ?: throw IllegalStateException("Failed to initialize microphone AudioRecord (tried MIC, VOICE_RECOGNITION, DEFAULT at 16/48/44.1 kHz).")

        activeDirection = config.direction
        listening.set(true)

        val audioQueue = LinkedBlockingQueue<FloatArray>(128)
        val captureDone = AtomicBoolean(false)
        val sessionStartMs = System.currentTimeMillis()

        val proc = Thread({
            val previewBuffer = ArrayList<Float>(PREVIEW_MAX_SAMPLES)
            val pendingRawRing = ArrayList<Float>(STOP_FLUSH_MAX_SAMPLES)
            val frameAccum = FloatArray(VAD_WINDOW_SIZE)
            var frameAccumLen = 0

            var currentUtteranceId = utteranceCounter.getAndIncrement()
            var lastVadEmitMs = 0L
            var lastPreviewMs = 0L
            var wasSpeaking = false
            var sessionProducedSegment = false
            var sessionMaxPeak = 0f

            fun emit(ev: VoiceEvent) {
                try {
                    listener(ev)
                } catch (t: Throwable) {
                    Log.w(TAG, "Voice event callback failed: ${t.message}")
                }
            }

            fun appendPendingRaw(samples: FloatArray) {
                val overflow = (pendingRawRing.size + samples.size) - STOP_FLUSH_MAX_SAMPLES
                if (overflow > 0) {
                    val drop = min(overflow, pendingRawRing.size)
                    pendingRawRing.subList(0, drop).clear()
                }
                for (s in samples) {
                    pendingRawRing.add(s)
                }
            }

            fun emitDecodedSegment(samples: FloatArray, recognizer: OfflineRecognizer) {
                if (samples.isEmpty() || !VoiceAudioUtils.hasSignal(samples)) return
                val durationMs = (samples.size.toLong() * 1000L) / SAMPLE_RATE.toLong()
                emit(
                    VoiceEvent(
                        type = "stage",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        stage = "recognizing",
                        elapsedMs = System.currentTimeMillis() - sessionStartMs,
                    ),
                )
                val text = synchronized(engineLock) {
                    decodeSamplesLocked(recognizer, samples, config.asrLang)
                }
                if (text.isNotEmpty()) {
                    sessionProducedSegment = true
                    emit(
                        VoiceEvent(
                            type = "segment",
                            direction = config.direction,
                            asrLang = config.asrLang,
                            text = text,
                            utteranceId = currentUtteranceId,
                            durationMs = durationMs,
                            elapsedMs = System.currentTimeMillis() - sessionStartMs,
                        ),
                    )
                    currentUtteranceId = utteranceCounter.getAndIncrement()
                }
            }

            fun drainVadSegments(vad: Vad, recognizer: OfflineRecognizer): Boolean {
                var produced = false
                while (!vad.empty()) {
                    val seg = vad.front()
                    vad.pop()
                    val samples = seg.samples
                    previewBuffer.clear()
                    pendingRawRing.clear()
                    val before = sessionProducedSegment
                    emitDecodedSegment(samples, recognizer)
                    if (sessionProducedSegment || !before) {
                        produced = true
                    }
                }
                return produced
            }

            fun processFrame512(frame: FloatArray) {
                val rmsLevel = VoiceAudioUtils.computeRmsLevel(frame)
                val peak = VoiceAudioUtils.computePeak(frame)
                if (peak > sessionMaxPeak) sessionMaxPeak = peak
                appendPendingRaw(frame)

                val now = System.currentTimeMillis()
                val elapsed = now - sessionStartMs
                var speakingNow = false

                synchronized(engineLock) {
                    val vad = activeVad ?: return@synchronized
                    val recognizer = activeRecognizer ?: return@synchronized
                    vad.acceptWaveform(frame)
                    speakingNow = vad.isSpeechDetected()

                    if (speakingNow) {
                        if (previewBuffer.size + frame.size <= PREVIEW_MAX_SAMPLES) {
                            for (s in frame) previewBuffer.add(s)
                        }
                    } else if (wasSpeaking && vad.empty()) {
                        previewBuffer.clear()
                    }

                    if (now - lastVadEmitMs >= VAD_EVENT_INTERVAL_MS || speakingNow != wasSpeaking) {
                        lastVadEmitMs = now
                        emit(
                            VoiceEvent(
                                type = "vad",
                                direction = config.direction,
                                asrLang = config.asrLang,
                                speaking = speakingNow,
                                level = rmsLevel,
                                peak = peak,
                                elapsedMs = elapsed,
                            ),
                        )
                    }
                    wasSpeaking = speakingNow

                    // Periodic preview during long continuous utterances
                    if (config.enablePreview &&
                        speakingNow &&
                        previewBuffer.size >= PREVIEW_MIN_SAMPLES &&
                        now - lastPreviewMs >= PREVIEW_INTERVAL_MS &&
                        vad.empty()
                    ) {
                        lastPreviewMs = now
                        val snapshot = FloatArray(previewBuffer.size) { previewBuffer[it] }
                        val partial = decodeSamplesLocked(recognizer, snapshot, config.asrLang)
                        if (partial.isNotEmpty()) {
                            emit(
                                VoiceEvent(
                                    type = "partial",
                                    direction = config.direction,
                                    asrLang = config.asrLang,
                                    text = partial,
                                    utteranceId = currentUtteranceId,
                                    elapsedMs = elapsed,
                                ),
                            )
                        }
                    }

                    drainVadSegments(vad, recognizer)
                }
            }

            emit(
                VoiceEvent(
                    type = "state",
                    direction = config.direction,
                    asrLang = config.asrLang,
                    state = "listening",
                    audioSource = initialOpened.sourceName,
                    sampleRate = initialOpened.sampleRate,
                    elapsedMs = 0L,
                ),
            )

            try {
                while (listening.get() || !captureDone.get() || audioQueue.isNotEmpty()) {
                    val chunk = audioQueue.poll(50, TimeUnit.MILLISECONDS) ?: continue
                    var idx = 0
                    while (idx < chunk.size) {
                        val take = min(VAD_WINDOW_SIZE - frameAccumLen, chunk.size - idx)
                        System.arraycopy(chunk, idx, frameAccum, frameAccumLen, take)
                        frameAccumLen += take
                        idx += take
                        if (frameAccumLen == VAD_WINDOW_SIZE) {
                            processFrame512(frameAccum.copyOf())
                            frameAccumLen = 0
                        }
                    }
                }

                // Flush partial tail frame + Silero VAD + Stop-button fallback decode
                if (frameAccumLen > 0) {
                    val tail = FloatArray(VAD_WINDOW_SIZE)
                    System.arraycopy(frameAccum, 0, tail, 0, frameAccumLen)
                    processFrame512(tail)
                    frameAccumLen = 0
                }

                synchronized(engineLock) {
                    val vad = activeVad
                    val recognizer = activeRecognizer
                    if (vad != null && recognizer != null) {
                        vad.flush()
                        val flushedAny = drainVadSegments(vad, recognizer)
                        vad.reset()

                        // Guarantee Stop never silently swallows a quiet or brief utterance
                        if (!flushedAny && pendingRawRing.size >= STOP_FLUSH_MIN_SAMPLES) {
                            val rawArr = FloatArray(pendingRawRing.size) { pendingRawRing[it] }
                            if (VoiceAudioUtils.hasUsableSpeechSignal(rawArr)) {
                                Log.i(TAG, "Stop-flush fallback decoding ${rawArr.size} samples (peak=${VoiceAudioUtils.computePeak(rawArr)})")
                                emitDecodedSegment(rawArr, recognizer)
                            }
                        }
                    }
                }

                if (!sessionProducedSegment) {
                    val (code, msg) = if (sessionMaxPeak < ZERO_PCM_PEAK_EPS) {
                        "zero_pcm" to "麦克风未收到声音，请检查系统录音权限/静音开关或是否有其他应用占用麦克风"
                    } else {
                        "no_speech" to "未检测到有效人声，请靠近麦克风重试"
                    }
                    emit(
                        VoiceEvent(
                            type = "diagnostic",
                            direction = config.direction,
                            asrLang = config.asrLang,
                            code = code,
                            message = msg,
                            peak = sessionMaxPeak,
                            elapsedMs = System.currentTimeMillis() - sessionStartMs,
                        ),
                    )
                }
            } catch (t: Throwable) {
                Log.e(TAG, "Voice processing loop failed", t)
                emit(
                    VoiceEvent(
                        type = "error",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        message = t.message ?: t.javaClass.simpleName,
                    ),
                )
            } finally {
                listening.set(false)
                emit(
                    VoiceEvent(
                        type = "state",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        state = "idle",
                        elapsedMs = System.currentTimeMillis() - sessionStartMs,
                    ),
                )
                try {
                    onStopped()
                } catch (_: Throwable) {
                }
            }
        }, "hy-voice-vad-asr").apply { isDaemon = true }

        val cap = Thread({
            var currentRec = initialOpened
            var shortBuf = ShortArray(currentRec.readChunkSamples)
            var zeroStartMs = System.currentTimeMillis()
            var switchedSourceOnce = false
            var zeroWarnEmitted = false

            fun closeRecorder(opened: OpenedRecorder) {
                try {
                    opened.recorder.stop()
                } catch (_: Throwable) {
                }
                try {
                    opened.recorder.release()
                } catch (_: Throwable) {
                }
            }

            try {
                currentRec.recorder.startRecording()
                if (currentRec.recorder.recordingState != AudioRecord.RECORDSTATE_RECORDING) {
                    throw IllegalStateException("AudioRecord failed to enter RECORDSTATE_RECORDING (source=${currentRec.sourceName}).")
                }

                while (listening.get()) {
                    val read = currentRec.recorder.read(shortBuf, 0, shortBuf.size)
                    if (read > 0) {
                        val rawFloats = VoiceAudioUtils.pcm16ToFloat(shortBuf, read)
                        val floats16k = if (currentRec.sampleRate == SAMPLE_RATE) {
                            rawFloats
                        } else {
                            VoiceAudioUtils.resampleLinear(rawFloats, currentRec.sampleRate, SAMPLE_RATE)
                        }
                        val peak = VoiceAudioUtils.computePeak(floats16k)
                        val now = System.currentTimeMillis()

                        if (peak >= ZERO_PCM_PEAK_EPS) {
                            zeroStartMs = now
                            zeroWarnEmitted = false
                        } else {
                            val zeroDuration = now - zeroStartMs
                            if (!switchedSourceOnce && zeroDuration >= ZERO_PCM_SWITCH_MS) {
                                switchedSourceOnce = true
                                val altOrder = if (currentRec.sourceId == MediaRecorder.AudioSource.MIC) {
                                    listOf(
                                        MediaRecorder.AudioSource.VOICE_RECOGNITION to "VOICE_RECOGNITION",
                                        MediaRecorder.AudioSource.DEFAULT to "DEFAULT",
                                    )
                                } else {
                                    listOf(
                                        MediaRecorder.AudioSource.MIC to "MIC",
                                        MediaRecorder.AudioSource.DEFAULT to "DEFAULT",
                                    )
                                }
                                Log.w(TAG, "Captured ${zeroDuration}ms of silent/zero PCM on ${currentRec.sourceName}; attempting fallback source switch")
                                closeRecorder(currentRec)
                                val nextRec = openBestRecorder(altOrder)
                                if (nextRec != null) {
                                    currentRec = nextRec
                                    shortBuf = ShortArray(currentRec.readChunkSamples)
                                    currentRec.recorder.startRecording()
                                    zeroStartMs = System.currentTimeMillis()
                                    listener(
                                        VoiceEvent(
                                            type = "diagnostic",
                                            direction = config.direction,
                                            asrLang = config.asrLang,
                                            code = "source_switched",
                                            audioSource = currentRec.sourceName,
                                            sampleRate = currentRec.sampleRate,
                                            message = "已自动切换麦克风通道 (${currentRec.sourceName} · ${currentRec.sampleRate / 1000}kHz)",
                                            elapsedMs = now - sessionStartMs,
                                        ),
                                    )
                                    continue
                                } else {
                                    listener(
                                        VoiceEvent(
                                            type = "error",
                                            direction = config.direction,
                                            asrLang = config.asrLang,
                                            message = "麦克风通道切换失败，请检查系统录音权限",
                                        ),
                                    )
                                    break
                                }
                            } else if (!zeroWarnEmitted && zeroDuration >= ZERO_PCM_WARN_MS) {
                                zeroWarnEmitted = true
                                listener(
                                    VoiceEvent(
                                        type = "diagnostic",
                                        direction = config.direction,
                                        asrLang = config.asrLang,
                                        code = "zero_pcm",
                                        audioSource = currentRec.sourceName,
                                        sampleRate = currentRec.sampleRate,
                                        message = "麦克风未收到声音，请检查系统录音权限/静音开关或是否有其他应用占用麦克风",
                                        elapsedMs = now - sessionStartMs,
                                    ),
                                )
                            }
                        }

                        if (!audioQueue.offer(floats16k)) {
                            audioQueue.poll()
                            audioQueue.offer(floats16k)
                        }
                    } else if (read < 0) {
                        Log.w(TAG, "AudioRecord.read returned error code $read")
                        listener(
                            VoiceEvent(
                                type = "error",
                                direction = config.direction,
                                asrLang = config.asrLang,
                                message = "AudioRecord 读取失败 (code=$read)，请检查录音权限或关闭占用麦克风的应用",
                            ),
                        )
                        break
                    }
                }
            } catch (t: Throwable) {
                Log.e(TAG, "AudioRecord capture failed", t)
                listener(
                    VoiceEvent(
                        type = "error",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        message = "Microphone capture failed: ${t.message ?: t.javaClass.simpleName}",
                    ),
                )
            } finally {
                captureDone.set(true)
                closeRecorder(currentRec)
            }
        }, "hy-voice-mic-capture").apply { isDaemon = true }

        processingThread = proc
        captureThread = cap
        proc.start()
        cap.start()
    }

    /**
     * Stops active microphone capture cleanly and waits for final VAD / Stop-flush decode.
     */
    fun stopListening() {
        listening.set(false)
        val cap = captureThread
        val proc = processingThread
        captureThread = null
        processingThread = null
        try {
            cap?.join(1500)
        } catch (_: InterruptedException) {
        }
        try {
            proc?.join(6000)
        } catch (_: InterruptedException) {
        }
    }

    /**
     * Debug/test-only WAV audio injection path.
     * Streams a WAV file in 512-sample (32 ms) frames through the EXACT same Silero VAD ->
     * OfflineRecognizer + Stop-flush + VoiceEvent pipeline as live AudioRecord capture.
     */
    fun injectWavForTesting(
        wavPath: String,
        config: VoiceEngineConfig,
        listener: ((VoiceEvent) -> Unit)? = null,
    ): List<VoiceSegmentResult> {
        if (!nativeLoaded) {
            throw IllegalStateException("Sherpa-ONNX native runtime (libsherpa-onnx-jni.so) is not bundled in this APK.")
        }
        if (listening.get()) {
            stopListening()
        }
        val wavFile = File(wavPath)
        if (!wavFile.isFile || !wavFile.canRead()) {
            throw IllegalArgumentException("WAV test file not found or unreadable: $wavPath")
        }
        val bytes = wavFile.readBytes()
        val decoded = VoiceAudioUtils.parseWavTo16kMono(bytes)
        val padded = VoiceAudioUtils.padSilence(decoded.samples16kMono, leadingMs = 200, trailingMs = 900)

        val segments = ArrayList<VoiceSegmentResult>()
        activeDirection = config.direction

        synchronized(engineLock) {
            val vad = ensureVadLocked(config)
            val recognizer = ensureRecognizerLocked(config)
            vad.reset()

            listener?.invoke(
                VoiceEvent(
                    type = "state",
                    direction = config.direction,
                    asrLang = config.asrLang,
                    state = "listening",
                    audioSource = "WAV_INJECT",
                    sampleRate = SAMPLE_RATE,
                    elapsedMs = 0L,
                ),
            )

            fun drainVad() {
                while (!vad.empty()) {
                    val seg = vad.front()
                    vad.pop()
                    val samples = seg.samples
                    val durationMs = (samples.size.toLong() * 1000L) / SAMPLE_RATE.toLong()
                    listener?.invoke(
                        VoiceEvent(
                            type = "stage",
                            direction = config.direction,
                            asrLang = config.asrLang,
                            stage = "recognizing",
                        ),
                    )
                    val text = decodeSamplesLocked(recognizer, samples, config.asrLang)
                    if (text.isNotEmpty()) {
                        val id = utteranceCounter.getAndIncrement()
                        val item = VoiceSegmentResult(
                            utteranceId = id,
                            direction = config.direction,
                            asrLang = config.asrLang,
                            text = text,
                            durationMs = durationMs,
                        )
                        segments.add(item)
                        listener?.invoke(
                            VoiceEvent(
                                type = "segment",
                                direction = config.direction,
                                asrLang = config.asrLang,
                                text = text,
                                utteranceId = id,
                                durationMs = durationMs,
                            ),
                        )
                    }
                }
            }

            var offset = 0
            var frameIndex = 0
            while (offset < padded.size) {
                val len = min(VAD_WINDOW_SIZE, padded.size - offset)
                val frame = FloatArray(VAD_WINDOW_SIZE)
                System.arraycopy(padded, offset, frame, 0, len)
                vad.acceptWaveform(frame)
                if (frameIndex % 3 == 0) {
                    listener?.invoke(
                        VoiceEvent(
                            type = "vad",
                            direction = config.direction,
                            asrLang = config.asrLang,
                            speaking = vad.isSpeechDetected(),
                            level = VoiceAudioUtils.computeRmsLevel(frame),
                            peak = VoiceAudioUtils.computePeak(frame),
                            elapsedMs = (offset.toLong() * 1000L) / SAMPLE_RATE.toLong(),
                        ),
                    )
                }
                drainVad()
                offset += len
                frameIndex += 1
            }
            vad.flush()
            drainVad()
            vad.reset()

            // Stop-flush fallback for quiet or brief clips
            if (segments.isEmpty() && VoiceAudioUtils.hasUsableSpeechSignal(decoded.samples16kMono)) {
                listener?.invoke(
                    VoiceEvent(
                        type = "stage",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        stage = "recognizing",
                    ),
                )
                val text = decodeSamplesLocked(recognizer, decoded.samples16kMono, config.asrLang)
                if (text.isNotEmpty()) {
                    val id = utteranceCounter.getAndIncrement()
                    val item = VoiceSegmentResult(
                        utteranceId = id,
                        direction = config.direction,
                        asrLang = config.asrLang,
                        text = text,
                        durationMs = decoded.durationMs,
                    )
                    segments.add(item)
                    listener?.invoke(
                        VoiceEvent(
                            type = "segment",
                            direction = config.direction,
                            asrLang = config.asrLang,
                            text = text,
                            utteranceId = id,
                            durationMs = decoded.durationMs,
                        ),
                    )
                }
            }

            if (segments.isEmpty()) {
                val peak = VoiceAudioUtils.computePeak(decoded.samples16kMono)
                val (code, msg) = if (peak < ZERO_PCM_PEAK_EPS) {
                    "zero_pcm" to "麦克风未收到声音，请检查系统录音权限/静音开关"
                } else {
                    "no_speech" to "未检测到有效人声，请靠近麦克风重试"
                }
                listener?.invoke(
                    VoiceEvent(
                        type = "diagnostic",
                        direction = config.direction,
                        asrLang = config.asrLang,
                        code = code,
                        message = msg,
                        peak = peak,
                    ),
                )
            }

            listener?.invoke(
                VoiceEvent(
                    type = "state",
                    direction = config.direction,
                    asrLang = config.asrLang,
                    state = "idle",
                    elapsedMs = decoded.durationMs,
                ),
            )
        }
        return segments
    }

    /**
     * Speaks text using Android's built-in TextToSpeech engine (zero extra model size).
     * Gracefully reports unavailable when the requested language voice is missing on-device.
     */
    fun speakText(context: Context, text: String, lang: String): TtsSpeakOutcome {
        val cleaned = text.trim()
        if (cleaned.isEmpty()) {
            return TtsSpeakOutcome(ok = false, message = "Nothing to read aloud.")
        }
        val engine = ensureTts(context.applicationContext)
            ?: return TtsSpeakOutcome(
                ok = false,
                unavailable = true,
                message = "Android system TextToSpeech engine is unavailable on this device.",
            )

        val locale = when (lang.trim().lowercase()) {
            "zh", "zh-cn", "zh_cn" -> Locale.SIMPLIFIED_CHINESE
            "ru", "ru-ru", "ru_ru" -> Locale.forLanguageTag("ru-RU")
            "en", "en-us", "en_us" -> Locale.US
            else -> Locale.forLanguageTag(lang.trim())
        }

        synchronized(ttsLock) {
            val avail = try {
                engine.isLanguageAvailable(locale)
            } catch (_: Throwable) {
                TextToSpeech.LANG_NOT_SUPPORTED
            }
            if (avail == TextToSpeech.LANG_MISSING_DATA || avail == TextToSpeech.LANG_NOT_SUPPORTED) {
                val langLabel = if (locale.language == "ru") "Russian" else if (locale.language == "zh") "Chinese" else lang
                return TtsSpeakOutcome(
                    ok = false,
                    unavailable = true,
                    message = "System TTS voice for $langLabel is not installed on this device.",
                )
            }
            engine.language = locale
            val status = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.LOLLIPOP) {
                engine.speak(cleaned, TextToSpeech.QUEUE_FLUSH, null, "hy-voice-${System.currentTimeMillis()}")
            } else {
                @Suppress("DEPRECATION")
                engine.speak(cleaned, TextToSpeech.QUEUE_FLUSH, null)
            }
            return if (status == TextToSpeech.SUCCESS) {
                TtsSpeakOutcome(ok = true)
            } else {
                TtsSpeakOutcome(ok = false, unavailable = true, message = "System TTS could not start playback.")
            }
        }
    }

    fun stopSpeaking() {
        synchronized(ttsLock) {
            try {
                tts?.stop()
            } catch (_: Throwable) {
            }
        }
    }

    private fun ensureTts(appContext: Context): TextToSpeech? {
        synchronized(ttsLock) {
            if (tts != null && ttsReady) return tts
        }
        val latch = CountDownLatch(1)
        var initializedStatus = TextToSpeech.ERROR
        val created = try {
            TextToSpeech(appContext) { status ->
                initializedStatus = status
                latch.countDown()
            }
        } catch (t: Throwable) {
            Log.w(TAG, "TextToSpeech creation failed: ${t.message}")
            return null
        }
        latch.await(3, TimeUnit.SECONDS)
        synchronized(ttsLock) {
            if (initializedStatus == TextToSpeech.SUCCESS) {
                tts?.shutdown()
                tts = created
                ttsReady = true
                return created
            } else {
                try {
                    created.shutdown()
                } catch (_: Throwable) {
                }
                return null
            }
        }
    }

    fun shutdown() {
        releaseResources()
        synchronized(ttsLock) {
            try {
                tts?.stop()
                tts?.shutdown()
            } catch (_: Throwable) {
            } finally {
                tts = null
                ttsReady = false
            }
        }
    }
}
