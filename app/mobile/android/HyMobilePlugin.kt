package dev.hy.dictionary

import android.app.Activity
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.security.KeyStore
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
 */
@TauriPlugin
class HyMobilePlugin(private val activity: Activity) : Plugin(activity) {
    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "dev.hy.dictionary.secrets.aes256"
        private const val PREFS_NAME = "hy_dictionary_keystore_secrets"
        private const val CIPHER_TRANSFORM = "AES/GCM/NoPadding"
        private const val GCM_TAG_BITS = 128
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
}
