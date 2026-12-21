package dev.hy.dictionary

import android.Manifest
import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.OpenableColumns
import android.provider.Settings
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.WindowManager
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSArray
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.lang.ref.WeakReference
import java.security.KeyStore
import java.util.concurrent.ConcurrentLinkedQueue
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

@InvokeArg
class SecretArgs {
    var service: String = ""
    var account: String = ""
    var secret: String? = null
}

@InvokeArg
class DisplayNameArgs {
    var uri: String = ""
}

@InvokeArg
class ShareExportArgs {
    var filename: String = ""
    var content: String = ""
    var mime: String = "text/plain"
}

@InvokeArg
class Ct2TranslateArgs {
    var modelDir: String = ""
    var spmPath: String = ""
    var targetPrefix: String = ""
    var sentences: Array<String> = emptyArray()
}

@InvokeArg
class KeepScreenOnArgs {
    var enabled: Boolean = false
}

@InvokeArg
class VoiceStartArgs {
    var direction: String = "ru-zh"
    var asrLang: String = "ru"
    var modelKind: String = "giga-am-v2-ru"
    var vadModelPath: String = ""
    var encoderPath: String = ""
    var decoderPath: String = ""
    var joinerPath: String = ""
    var modelPath: String = ""
    var tokensPath: String = ""
    var minSilenceDuration: Float = 0.65f
    var minSpeechDuration: Float = 0.18f
    var maxSpeechDuration: Float = 15.0f
    var threshold: Float = 0.35f
    var numThreads: Int = 2
    var enablePreview: Boolean = true
}

@InvokeArg
class VoiceInjectWavArgs {
    var wavPath: String = ""
    var direction: String = "ru-zh"
    var asrLang: String = "ru"
    var modelKind: String = "giga-am-v2-ru"
    var vadModelPath: String = ""
    var encoderPath: String = ""
    var decoderPath: String = ""
    var joinerPath: String = ""
    var modelPath: String = ""
    var tokensPath: String = ""
    var minSilenceDuration: Float = 0.65f
    var minSpeechDuration: Float = 0.18f
    var maxSpeechDuration: Float = 15.0f
    var threshold: Float = 0.35f
    var numThreads: Int = 2
}

/**
 * Bounded process-wide queue bridging Kotlin HyVoiceEngine events to Rust `app.emit("hy-voice-event")`.
 * Avoids Tauri 2 Android `Plugin.trigger()` dropping events when JS uses `window.__TAURI__.event.listen`.
 */
object VoiceEventQueue {
    private const val MAX_EVENTS = 256
    private val queue = ConcurrentLinkedQueue<JSObject>()
    private val size = AtomicInteger(0)

    fun clear() {
        queue.clear()
        size.set(0)
    }

    fun push(obj: JSObject) {
        val type = obj.optString("type", "")
        // Never allow high-frequency telemetry frames to crowd out segment/error/state events.
        if (size.get() >= MAX_EVENTS) {
            if (type == "vad") return
            if (queue.poll() != null) {
                size.decrementAndGet()
            }
        }
        queue.add(obj)
        size.incrementAndGet()
    }

    fun drain(maxItems: Int = 96): List<JSObject> {
        val out = ArrayList<JSObject>()
        while (out.size < maxItems) {
            val item = queue.poll() ?: break
            size.decrementAndGet()
            out.add(item)
        }
        return out
    }
}

@InvokeArg
class VoiceSpeakArgs {
    var text: String = ""
    var lang: String = "zh"
}

/**
 * Coordinates runtime RECORD_AUDIO permission prompts across MainActivity callbacks.
 */
object VoicePermissionStore {
    const val REQ_RECORD_AUDIO = 42107
    private val pendingCallback = AtomicReference<((Boolean, Boolean) -> Unit)?>(null)

    fun isGranted(context: Context): Boolean =
        ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
            PackageManager.PERMISSION_GRANTED

    fun shouldShowRationale(activity: Activity): Boolean =
        ActivityCompat.shouldShowRequestPermissionRationale(activity, Manifest.permission.RECORD_AUDIO)

    fun request(activity: Activity, callback: (Boolean, Boolean) -> Unit) {
        if (isGranted(activity)) {
            callback(true, false)
            return
        }
        pendingCallback.getAndSet(callback)?.invoke(false, shouldShowRationale(activity))
        activity.runOnUiThread {
            ActivityCompat.requestPermissions(
                activity,
                arrayOf(Manifest.permission.RECORD_AUDIO),
                REQ_RECORD_AUDIO,
            )
        }
    }

    fun onResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
        activity: Activity,
    ) {
        if (requestCode != REQ_RECORD_AUDIO) return
        val cb = pendingCallback.getAndSet(null) ?: return
        val granted = permissions.indices.any { i ->
            permissions[i] == Manifest.permission.RECORD_AUDIO &&
                i < grantResults.size &&
                grantResults[i] == PackageManager.PERMISSION_GRANTED
        }
        cb(granted, !granted && shouldShowRationale(activity))
    }
}

/**
 * Process-wide keep-awake state shared across MainActivity recreations.
 */
object KeepScreenOnStore {
    private val refs = AtomicInteger(0)
    private val currentActivityRef = AtomicReference<WeakReference<Activity>?>(null)

    fun attach(activity: Activity) {
        currentActivityRef.set(WeakReference(activity))
        if (refs.get() > 0) {
            apply(activity)
        }
    }

    fun detach(activity: Activity) {
        val current = currentActivityRef.get() ?: return
        if (current.get() === activity) {
            currentActivityRef.compareAndSet(current, null)
        }
    }

    fun current(fallback: Activity): Activity {
        val tracked = currentActivityRef.get()?.get()
        return if (tracked != null && !tracked.isFinishing && !tracked.isDestroyed) {
            tracked
        } else {
            fallback
        }
    }

    fun update(enabled: Boolean, fallbackActivity: Activity): Int {
        val count = if (enabled) {
            refs.incrementAndGet()
        } else {
            refs.updateAndGet { current -> if (current > 0) current - 1 else 0 }
        }
        val target = current(fallbackActivity)
        if (!target.isFinishing && !target.isDestroyed) {
            target.runOnUiThread { apply(target) }
        }
        return count
    }

    private fun apply(activity: Activity) {
        if (activity.isFinishing || activity.isDestroyed) return
        val window = activity.window ?: return
        if (refs.get() > 0) {
            window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        } else {
            window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        }
    }
}

/**
 * Shared in-process handoff for Android ACTION_PROCESS_TEXT, ACTION_SEND, and hydict:// intents.
 */
object PendingLookupStore {
    private val pending = AtomicReference<String?>(null)
    @Volatile
    private var activePlugin: HyMobilePlugin? = null

    fun attach(plugin: HyMobilePlugin) {
        activePlugin = plugin
    }

    fun push(raw: String?) {
        val cleaned = raw?.trim().orEmpty()
        if (cleaned.isEmpty()) return
        pending.set(cleaned)
        activePlugin?.notifyQuickLookup(cleaned)
    }

    fun take(): String? = pending.getAndSet(null)
}

/**
 * Native Android Tauri plugin providing:
 * 1. Hardware-backed AndroidKeyStore AES-256-GCM credential encryption (zero third-party Gradle deps)
 * 2. Quick-lookup handoff from ACTION_PROCESS_TEXT / ACTION_SEND / hydict:// deep links
 * 3. SAF ContentResolver display-name lookup for opaque content:// URIs (e.g. MIUI File Manager)
 * 4. Native FileProvider share sheet for exporting bilingual .md / .html files
 */
@TauriPlugin
class HyMobilePlugin(private val activity: Activity) : Plugin(activity) {
    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "dev.hy.dictionary.secrets.aes256"
        private const val PREFS_NAME = "hy_dictionary_keystore_secrets"
        private const val CIPHER_TRANSFORM = "AES/GCM/NoPadding"
        private const val GCM_TAG_BITS = 128
        private const val MAX_CACHED_EXPORTS = 10
        private val ct2Executor = Executors.newSingleThreadExecutor { r ->
            Thread(r, "hy-ct2-worker").apply { isDaemon = true }
        }
        private val voiceBridgeExecutor = Executors.newSingleThreadExecutor { r ->
            Thread(r, "hy-voice-bridge").apply { isDaemon = true }
        }
    }

    init {
        PendingLookupStore.attach(this)
    }

    fun notifyQuickLookup(query: String) {
        val data = JSObject()
        data.put("query", query)
        trigger("hy-quick-lookup", data)
    }

    private fun prefs() =
        activity.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private fun prefKey(service: String, account: String): String = "$service/$account"

    private fun getOrCreateKey(): SecretKey {
        val ks = KeyStore.getInstance(KEYSTORE_PROVIDER)
        ks.load(null)
        val existing = ks.getKey(KEY_ALIAS, null) as? SecretKey
        if (existing != null) return existing

        val keyGen = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        keyGen.init(spec)
        return keyGen.generateKey()
    }

    @Command
    fun saveSecret(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SecretArgs::class.java)
            val plaintext = args.secret?.trim().orEmpty()
            if (args.service.isBlank() || args.account.isBlank() || plaintext.isEmpty()) {
                invoke.reject("Invalid secret parameters")
                return
            }
            val cipher = Cipher.getInstance(CIPHER_TRANSFORM)
            cipher.init(Cipher.ENCRYPT_MODE, getOrCreateKey())
            val iv = cipher.iv
            val encrypted = cipher.doFinal(plaintext.toByteArray(Charsets.UTF_8))
            val encoded = Base64.encodeToString(iv, Base64.NO_WRAP) +
                ":" +
                Base64.encodeToString(encrypted, Base64.NO_WRAP)
            prefs().edit().putString(prefKey(args.service, args.account), encoded).apply()

            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        } catch (e: Exception) {
            invoke.reject("Android Keystore save failed: ${e.message}")
        }
    }

    @Command
    fun readSecret(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SecretArgs::class.java)
            val stored = prefs().getString(prefKey(args.service, args.account), null)
            val res = JSObject()
            if (stored.isNullOrBlank() || !stored.contains(":")) {
                res.put("value", null as String?)
                invoke.resolve(res)
                return
            }
            val parts = stored.split(":", limit = 2)
            val iv = Base64.decode(parts[0], Base64.NO_WRAP)
            val ciphertext = Base64.decode(parts[1], Base64.NO_WRAP)
            val cipher = Cipher.getInstance(CIPHER_TRANSFORM)
            cipher.init(Cipher.DECRYPT_MODE, getOrCreateKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
            val decrypted = String(cipher.doFinal(ciphertext), Charsets.UTF_8).trim()
            res.put("value", if (decrypted.isEmpty()) null else decrypted)
            invoke.resolve(res)
        } catch (_: Exception) {
            // Corrupt or invalidated key material returns null cleanly instead of crashing.
            val res = JSObject()
            res.put("value", null as String?)
            invoke.resolve(res)
        }
    }

    @Command
    fun clearSecret(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SecretArgs::class.java)
            prefs().edit().remove(prefKey(args.service, args.account)).apply()
            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        } catch (e: Exception) {
            invoke.reject("Android Keystore clear failed: ${e.message}")
        }
    }

    @Command
    fun takePendingLookup(invoke: Invoke) {
        val res = JSObject()
        res.put("query", PendingLookupStore.take())
        invoke.resolve(res)
    }

    /**
     * Resolves OpenableColumns.DISPLAY_NAME for an Android SAF content:// URI.
     * Essential on MIUI/HyperOS where DownloadsProvider / MediaStore return opaque numeric URIs.
     */
    @Command
    fun resolveDisplayName(invoke: Invoke) {
        val res = JSObject()
        try {
            val args = invoke.parseArgs(DisplayNameArgs::class.java)
            val rawUri = args.uri.trim()
            if (!rawUri.startsWith("content://")) {
                res.put("name", null as String?)
                invoke.resolve(res)
                return
            }
            var displayName: String? = null
            activity.contentResolver.query(
                Uri.parse(rawUri),
                arrayOf(OpenableColumns.DISPLAY_NAME),
                null,
                null,
                null
            )?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val idx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (idx >= 0) {
                        displayName = cursor.getString(idx)?.trim()
                    }
                }
            }
            res.put("name", if (displayName.isNullOrEmpty()) null else displayName)
            invoke.resolve(res)
        } catch (_: Exception) {
            res.put("name", null as String?)
            invoke.resolve(res)
        }
    }

    /**
     * Writes an exported bilingual .md / .html file into app cache and opens the native Android
     * Share Sheet via FileProvider (Android WebView does not support navigator.share({ files })).
     */
    @Command
    fun shareExportFile(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(ShareExportArgs::class.java)
            val safeName = args.filename
                .replace(Regex("[/\\\\:*?\"<>|]"), "_")
                .trim()
                .trim('.')
                .ifEmpty { "document.bilingual.md" }
            val exportsDir = File(activity.cacheDir, "exports")
            exportsDir.mkdirs()

            // Prune older cached exports to keep cache bounded
            val existing = exportsDir.listFiles()?.sortedByDescending { it.lastModified() }.orEmpty()
            if (existing.size >= MAX_CACHED_EXPORTS) {
                existing.drop(MAX_CACHED_EXPORTS - 1).forEach { it.delete() }
            }

            val outFile = File(exportsDir, safeName)
            outFile.writeText(args.content, Charsets.UTF_8)

            val authority = "${activity.packageName}.fileprovider"
            val contentUri = FileProvider.getUriForFile(activity, authority, outFile)
            val mimeType = args.mime.substringBefore(';').trim().ifEmpty { "text/plain" }

            val sendIntent = Intent(Intent.ACTION_SEND).apply {
                type = mimeType
                putExtra(Intent.EXTRA_STREAM, contentUri)
                putExtra(Intent.EXTRA_SUBJECT, safeName)
                clipData = ClipData.newRawUri(safeName, contentUri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(sendIntent, safeName)
            val target = KeepScreenOnStore.current(activity)
            target.runOnUiThread {
                if (target.isFinishing || target.isDestroyed) {
                    chooser.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    activity.applicationContext.startActivity(chooser)
                } else {
                    target.startActivity(chooser)
                }
            }

            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        } catch (e: Exception) {
            invoke.reject("Android file share failed: ${e.message}")
        }
    }

    @Command
    fun ct2Status(invoke: Invoke) {
        val res = JSObject()
        res.put("available", HyCt2Engine.isAvailable())
        invoke.resolve(res)
    }

    @Command
    fun ct2TranslateBatch(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(Ct2TranslateArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid CTranslate2 arguments: ${e.message}")
            return
        }
        val modelDir = args.modelDir.trim()
        val spmPath = args.spmPath.trim()
        val targetPrefix = args.targetPrefix
        val sentences = args.sentences.toList()
        if (modelDir.isEmpty() || spmPath.isEmpty()) {
            invoke.reject("Missing modelDir or spmPath")
            return
        }
        ct2Executor.execute {
            try {
                val translated = HyCt2Engine.translateBatch(modelDir, spmPath, targetPrefix, sentences)
                val arr = JSArray()
                translated.forEach { arr.put(it) }
                val res = JSObject()
                res.put("translations", arr)
                invoke.resolve(res)
            } catch (e: Throwable) {
                invoke.reject("Offline CTranslate2 failed: ${e.message ?: e.javaClass.simpleName}")
            }
        }
    }

    @Command
    fun ct2ClearCache(invoke: Invoke) {
        ct2Executor.execute {
            HyCt2Engine.clearCache()
            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        }
    }

    /**
     * Reference-counted screen keep-awake toggled during active offline model or dictionary pack
     * downloads so Xiaomi HyperOS / Android screen-off power management does not freeze sockets.
     */
    @Command
    fun setKeepScreenOn(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(KeepScreenOnArgs::class.java)
            val count = KeepScreenOnStore.update(args.enabled, activity)
            val res = JSObject()
            res.put("ok", true)
            res.put("activeCount", count)
            invoke.resolve(res)
        } catch (e: Exception) {
            invoke.reject("Failed to update keep-screen-on state: ${e.message}")
        }
    }

    private fun isDebuggableBuild(): Boolean =
        (activity.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE) != 0

    private fun emitVoiceEvent(ev: VoiceEvent) {
        val obj = JSObject()
        obj.put("type", ev.type)
        obj.put("direction", ev.direction)
        obj.put("asrLang", ev.asrLang)
        ev.state?.let { obj.put("state", it) }
        ev.stage?.let { obj.put("stage", it) }
        ev.code?.let { obj.put("code", it) }
        ev.speaking?.let { obj.put("speaking", it) }
        ev.level?.let { obj.put("level", it.toDouble()) }
        ev.peak?.let { obj.put("peak", it.toDouble()) }
        ev.elapsedMs?.let { obj.put("elapsedMs", it) }
        ev.audioSource?.let { obj.put("audioSource", it) }
        ev.sampleRate?.let { obj.put("sampleRate", it) }
        ev.text?.let { obj.put("text", it) }
        ev.utteranceId?.let { obj.put("utteranceId", it) }
        ev.durationMs?.let { obj.put("durationMs", it) }
        ev.message?.let { obj.put("message", it) }
        VoiceEventQueue.push(obj)
        trigger("hy-voice-event", obj)
    }

    @Command
    fun voiceDrainEvents(invoke: Invoke) {
        val drained = VoiceEventQueue.drain(96)
        val arr = JSArray()
        for (item in drained) {
            arr.put(item)
        }
        val res = JSObject()
        res.put("events", arr)
        res.put("listening", HyVoiceEngine.isListening())
        invoke.resolve(res)
    }

    @Command
    fun voiceStatus(invoke: Invoke) {
        val target = KeepScreenOnStore.current(activity)
        val res = JSObject()
        res.put("sherpaAvailable", HyVoiceEngine.isAvailable())
        res.put("listening", HyVoiceEngine.isListening())
        res.put("activeModelLang", HyVoiceEngine.activeLoadedLang())
        res.put("direction", HyVoiceEngine.currentDirection())
        res.put("micPermissionGranted", VoicePermissionStore.isGranted(target))
        res.put("debugWavInjectionAllowed", isDebuggableBuild())
        invoke.resolve(res)
    }

    @Command
    fun voicePermissionStatus(invoke: Invoke) {
        val target = KeepScreenOnStore.current(activity)
        val res = JSObject()
        res.put("granted", VoicePermissionStore.isGranted(target))
        res.put("shouldShowRationale", VoicePermissionStore.shouldShowRationale(target))
        invoke.resolve(res)
    }

    @Command
    fun requestVoicePermission(invoke: Invoke) {
        val target = KeepScreenOnStore.current(activity)
        VoicePermissionStore.request(target) { granted, shouldShowRationale ->
            val res = JSObject()
            res.put("granted", granted)
            res.put("shouldShowRationale", shouldShowRationale)
            invoke.resolve(res)
        }
    }

    @Command
    fun openAppSettings(invoke: Invoke) {
        try {
            val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
                data = Uri.fromParts("package", activity.packageName, null)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            val target = KeepScreenOnStore.current(activity)
            target.runOnUiThread {
                if (target.isFinishing || target.isDestroyed) {
                    activity.applicationContext.startActivity(intent)
                } else {
                    target.startActivity(intent)
                }
            }
            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        } catch (e: Exception) {
            invoke.reject("Failed to open app settings: ${e.message}")
        }
    }

    @Command
    fun voiceStartListening(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(VoiceStartArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid voice start arguments: ${e.message}")
            return
        }
        val target = KeepScreenOnStore.current(activity)
        if (!VoicePermissionStore.isGranted(target)) {
            invoke.reject("Microphone permission (RECORD_AUDIO) is not granted.")
            return
        }
        val cfg = VoiceEngineConfig(
            direction = VoiceAudioUtils.normalizeDirection(args.direction),
            asrLang = args.asrLang.trim().lowercase(),
            modelKind = args.modelKind.trim(),
            vadModelPath = args.vadModelPath.trim(),
            encoderPath = args.encoderPath.trim(),
            decoderPath = args.decoderPath.trim(),
            joinerPath = args.joinerPath.trim(),
            modelPath = args.modelPath.trim(),
            tokensPath = args.tokensPath.trim(),
            minSilenceDuration = args.minSilenceDuration,
            minSpeechDuration = args.minSpeechDuration,
            maxSpeechDuration = args.maxSpeechDuration,
            threshold = args.threshold,
            numThreads = args.numThreads,
            enablePreview = args.enablePreview,
        )
        voiceBridgeExecutor.execute {
            var keepAwakeAcquired = false
            try {
                VoiceEventQueue.clear()
                KeepScreenOnStore.update(true, activity)
                keepAwakeAcquired = true
                HyVoiceEngine.startListening(
                    config = cfg,
                    listener = { ev -> emitVoiceEvent(ev) },
                    onStopped = {
                        KeepScreenOnStore.update(false, activity)
                    },
                )
                val res = JSObject()
                res.put("ok", true)
                res.put("listening", true)
                res.put("direction", cfg.direction)
                res.put("activeModelLang", HyVoiceEngine.activeLoadedLang())
                invoke.resolve(res)
            } catch (t: Throwable) {
                if (keepAwakeAcquired) {
                    KeepScreenOnStore.update(false, activity)
                }
                invoke.reject("Failed to start offline voice capture: ${t.message ?: t.javaClass.simpleName}")
            }
        }
    }

    @Command
    fun voiceStopListening(invoke: Invoke) {
        voiceBridgeExecutor.execute {
            try {
                HyVoiceEngine.stopListening()
                val res = JSObject()
                res.put("ok", true)
                res.put("listening", false)
                invoke.resolve(res)
            } catch (t: Throwable) {
                invoke.reject("Failed to stop voice capture: ${t.message ?: t.javaClass.simpleName}")
            }
        }
    }

    @Command
    fun voiceReleaseResources(invoke: Invoke) {
        voiceBridgeExecutor.execute {
            try {
                HyVoiceEngine.releaseResources()
                val res = JSObject()
                res.put("ok", true)
                invoke.resolve(res)
            } catch (t: Throwable) {
                invoke.reject("Failed to release voice resources: ${t.message ?: t.javaClass.simpleName}")
            }
        }
    }

    /**
     * Debug/test-only WAV audio injection through the full Silero VAD -> Sherpa-ONNX pipeline.
     * Strictly disabled in non-debuggable release APKs.
     */
    @Command
    fun voiceInjectWav(invoke: Invoke) {
        if (!isDebuggableBuild()) {
            invoke.reject("WAV injection is disabled in release builds.")
            return
        }
        val args = try {
            invoke.parseArgs(VoiceInjectWavArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid WAV injection arguments: ${e.message}")
            return
        }
        val wavPath = args.wavPath.trim()
        if (wavPath.isEmpty()) {
            invoke.reject("Missing wavPath.")
            return
        }
        val cfg = VoiceEngineConfig(
            direction = VoiceAudioUtils.normalizeDirection(args.direction),
            asrLang = args.asrLang.trim().lowercase(),
            modelKind = args.modelKind.trim(),
            vadModelPath = args.vadModelPath.trim(),
            encoderPath = args.encoderPath.trim(),
            decoderPath = args.decoderPath.trim(),
            joinerPath = args.joinerPath.trim(),
            modelPath = args.modelPath.trim(),
            tokensPath = args.tokensPath.trim(),
            minSilenceDuration = args.minSilenceDuration,
            minSpeechDuration = args.minSpeechDuration,
            maxSpeechDuration = args.maxSpeechDuration,
            threshold = args.threshold,
            numThreads = args.numThreads,
            enablePreview = false,
        )
        voiceBridgeExecutor.execute {
            try {
                VoiceEventQueue.clear()
                val segments = HyVoiceEngine.injectWavForTesting(
                    wavPath = wavPath,
                    config = cfg,
                    listener = { ev -> emitVoiceEvent(ev) },
                )
                val arr = JSArray()
                for (seg in segments) {
                    val item = JSObject()
                    item.put("utteranceId", seg.utteranceId)
                    item.put("direction", seg.direction)
                    item.put("asrLang", seg.asrLang)
                    item.put("text", seg.text)
                    item.put("durationMs", seg.durationMs)
                    arr.put(item)
                }
                val res = JSObject()
                res.put("ok", true)
                res.put("direction", cfg.direction)
                res.put("asrLang", cfg.asrLang)
                res.put("activeModelLang", HyVoiceEngine.activeLoadedLang())
                res.put("segments", arr)
                invoke.resolve(res)
            } catch (t: Throwable) {
                invoke.reject("WAV injection failed: ${t.message ?: t.javaClass.simpleName}")
            }
        }
    }

    @Command
    fun voiceSpeakText(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(VoiceSpeakArgs::class.java)
        } catch (e: Exception) {
            invoke.reject("Invalid TTS arguments: ${e.message}")
            return
        }
        voiceBridgeExecutor.execute {
            val outcome = HyVoiceEngine.speakText(activity.applicationContext, args.text, args.lang)
            val res = JSObject()
            res.put("ok", outcome.ok)
            res.put("unavailable", outcome.unavailable)
            outcome.message?.let { res.put("message", it) }
            invoke.resolve(res)
        }
    }

    @Command
    fun voiceStopSpeaking(invoke: Invoke) {
        voiceBridgeExecutor.execute {
            HyVoiceEngine.stopSpeaking()
            val res = JSObject()
            res.put("ok", true)
            invoke.resolve(res)
        }
    }
}
