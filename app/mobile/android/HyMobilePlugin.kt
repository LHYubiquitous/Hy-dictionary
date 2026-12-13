package dev.hy.dictionary

import android.app.Activity
import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.OpenableColumns
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import android.view.WindowManager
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
}
