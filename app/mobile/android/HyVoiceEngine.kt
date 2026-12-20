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
    val minSpeechDuration: Float = 0.25f,
    val maxSpeechDuration: Float = 15.0f,
    val threshold: Float = 0.5f,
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
    val type: String, // "state" | "vad" | "partial" | "segment" | "error"
    val direction: String,
    val asrLang: String,
    val state: String? = null,
    val speaking: Boolean? = null,
    val level: Float? = null,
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

/**
 * On-device Android offline voice engine powered by Sherpa-ONNX (Silero VAD + GigaAM v2 RU /
 * SenseVoice ZH int8) and Android native TextToSpeech.
 *
 * Memory discipline (anti-OOM alongside Argos CTranslate2):
 * - Holds at most ONE OfflineRecognizer in RAM at a time; switching RU <-> ZH immediately releases
 *   the previous recognizer before loading the new one.
 * - Exposes releaseResources() to free recognizer and VAD when leaving the Voice workspace.
 */
object HyVoiceEngine {
    private const val TAG = "HyVoiceEngine"
    private const val SAMPLE_RATE = VoiceAudioUtils.TARGET_SAMPLE_RATE
    private const val VAD_WINDOW_SIZE = 512 // 32 ms at 16 kHz (required by Silero VAD)
    private const val PREVIEW_MIN_SAMPLES = SAMPLE_RATE * 2 // 2.0 s before first preview
    private const val PREVIEW_INTERVAL_MS = 1800L
    private const val PREVIEW_MAX_SAMPLES = SAMPLE_RATE * 12 // cap preview decode at 12 s
    private const val VAD_EVENT_INTERVAL_MS = 120L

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

    @Volatile
    private var currentEventListener: ((VoiceEvent) -> Unit)? = null

    @Volatile
    private var onListeningStoppedCallback: (() -> Unit)? = null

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
            minSpeechDuration = cfg.minSpeechDuration.coerceIn(0.1f, 1.5f),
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
        Log.i(TAG, "Loaded Silero VAD from ${vadFile.name}")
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
     * Starts continuous 16 kHz mono AudioRecord capture -> Silero VAD -> OfflineRecognizer loop.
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

        val minBuf = AudioRecord.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_IN_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        if (minBuf == AudioRecord.ERROR || minBuf == AudioRecord.ERROR_BAD_VALUE) {
            throw IllegalStateException("AudioRecord 16 kHz mono PCM16 is not supported on this device.")
        }
        val bufferSize = maxOf(minBuf * 2, VAD_WINDOW_SIZE * 2 * 8)

        fun createRecorder(source: Int): AudioRecord? {
            return try {
                val rec = AudioRecord(
                    source,
                    SAMPLE_RATE,
                    AudioFormat.CHANNEL_IN_MONO,
                    AudioFormat.ENCODING_PCM_16BIT,
                    bufferSize,
                )
                if (rec.state == AudioRecord.STATE_INITIALIZED) rec else {
                    rec.release()
                    null
                }
            } catch (_: Throwable) {
                null
            }
        }

        val recorder = createRecorder(MediaRecorder.AudioSource.VOICE_RECOGNITION)
            ?: createRecorder(MediaRecorder.AudioSource.MIC)
            ?: throw IllegalStateException("Failed to initialize microphone AudioRecord.")

        activeDirection = config.direction
        currentEventListener = listener
        onListeningStoppedCallback = onStopped
        listening.set(true)

        val audioQueue = LinkedBlockingQueue<FloatArray>(96)
        val captureDone = AtomicBoolean(false)

        val proc = Thread({
            val previewBuffer = ArrayList<Float>(PREVIEW_MAX_SAMPLES)
            var currentUtteranceId = utteranceCounter.getAndIncrement()
            var lastVadEmitMs = 0L
            var lastPreviewMs = 0L
            var wasSpeaking = false

            fun emit(ev: VoiceEvent) {
                try {
                    listener(ev)
                } catch (t: Throwable) {
                    Log.w(TAG, "Voice event callback failed: ${t.message}")
                }
            }

            fun drainVadSegments(vad: Vad, recognizer: OfflineRecognizer) {
                while (!vad.empty()) {
                    val seg = vad.front()
                    vad.pop()
                    val samples = seg.samples
                    previewBuffer.clear()
                    val durationMs = (samples.size.toLong() * 1000L) / SAMPLE_RATE.toLong()
                    val text = synchronized(engineLock) {
                        decodeSamplesLocked(recognizer, samples, config.asrLang)
                    }
                    if (text.isNotEmpty()) {
                        emit(
                            VoiceEvent(
                                type = "segment",
                                direction = config.direction,
                                asrLang = config.asrLang,
                                text = text,
                                utteranceId = currentUtteranceId,
                                durationMs = durationMs,
                            ),
                        )
                        currentUtteranceId = utteranceCounter.getAndIncrement()
                    }
                }
            }

            emit(
                VoiceEvent(
                    type = "state",
                    direction = config.direction,
                    asrLang = config.asrLang,
                    state = "listening",
                ),
            )

            try {
                while (listening.get() || !captureDone.get() || audioQueue.isNotEmpty()) {
                    val chunk = audioQueue.poll(60, TimeUnit.MILLISECONDS) ?: continue
                    val rms = VoiceAudioUtils.computeRmsLevel(chunk)
                    val now = System.currentTimeMillis()
                    var speakingNow = false

                    synchronized(engineLock) {
                        val vad = activeVad ?: return@synchronized
                        val recognizer = activeRecognizer ?: return@synchronized
                        vad.acceptWaveform(chunk)
                        speakingNow = vad.isSpeechDetected()

                        if (speakingNow) {
                            if (previewBuffer.size + chunk.size <= PREVIEW_MAX_SAMPLES) {
                                for (s in chunk) previewBuffer.add(s)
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
                                    level = rms,
                                ),
                            )
                        }
                        wasSpeaking = speakingNow

                        // Optional periodic preview during long continuous utterances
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
                                    ),
                                )
                            }
                        }

                        drainVadSegments(vad, recognizer)
                    }
                }

                // Flush trailing speech when stopping
                synchronized(engineLock) {
                    val vad = activeVad
                    val recognizer = activeRecognizer
                    if (vad != null && recognizer != null) {
                        vad.flush()
                        drainVadSegments(vad, recognizer)
                        vad.reset()
                    }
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
                    ),
                )
                try {
                    onStopped()
                } catch (_: Throwable) {
                }
            }
        }, "hy-voice-vad-asr").apply { isDaemon = true }

        val cap = Thread({
            val shortBuf = ShortArray(VAD_WINDOW_SIZE)
            try {
                recorder.startRecording()
                while (listening.get()) {
                    val read = recorder.read(shortBuf, 0, shortBuf.size)
                    if (read > 0) {
                        val floats = VoiceAudioUtils.pcm16ToFloat(shortBuf, read)
                        if (!audioQueue.offer(floats)) {
                            // Drop oldest frame if ASR falls behind to keep latency bounded
                            audioQueue.poll()
                            audioQueue.offer(floats)
                        }
                    } else if (read < 0) {
                        Log.w(TAG, "AudioRecord.read returned $read")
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
                try {
                    recorder.stop()
                } catch (_: Throwable) {
                }
                try {
                    recorder.release()
                } catch (_: Throwable) {
                }
            }
        }, "hy-voice-mic-capture").apply { isDaemon = true }

        processingThread = proc
        captureThread = cap
        proc.start()
        cap.start()
    }

    /**
     * Stops active microphone capture cleanly and flushes any trailing speech segment.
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
            proc?.join(3000)
        } catch (_: InterruptedException) {
        }
    }

    /**
     * Debug/test-only WAV audio injection path.
     * Streams a WAV file in 512-sample (32 ms) frames through the EXACT same Silero VAD ->
     * OfflineRecognizer pipeline as live AudioRecord capture, emitting matching VoiceEvents.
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
                ),
            )

            fun drainVad() {
                while (!vad.empty()) {
                    val seg = vad.front()
                    vad.pop()
                    val samples = seg.samples
                    val durationMs = (samples.size.toLong() * 1000L) / SAMPLE_RATE.toLong()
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
            while (offset < padded.size) {
                val len = min(VAD_WINDOW_SIZE, padded.size - offset)
                val frame = FloatArray(VAD_WINDOW_SIZE)
                System.arraycopy(padded, offset, frame, 0, len)
                vad.acceptWaveform(frame)
                drainVad()
                offset += len
            }
            vad.flush()
            drainVad()
            vad.reset()

            // Fallback: if very short test clip did not cross Silero VAD minSpeechDuration,
            // decode the full decoded clip directly so caller still sees deterministic diagnostic info.
            if (segments.isEmpty() && VoiceAudioUtils.hasSignal(decoded.samples16kMono)) {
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

            listener?.invoke(
                VoiceEvent(
                    type = "state",
                    direction = config.direction,
                    asrLang = config.asrLang,
                    state = "idle",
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
            "ru", "ru-ru", "ru_ru" -> Locale("ru", "RU")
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
