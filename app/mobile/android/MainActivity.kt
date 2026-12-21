package dev.hy.dictionary

import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import android.os.Bundle
import android.view.View
import androidx.activity.enableEdgeToEdge
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat

class MainActivity : TauriActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        KeepScreenOnStore.attach(this)
        applySystemBarInsets()
        handleIncomingIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        KeepScreenOnStore.attach(this)
    }

    override fun onStop() {
        if (HyVoiceEngine.isListening()) {
            HyVoiceEngine.stopListening()
        }
        super.onStop()
    }

    override fun onDestroy() {
        if (isFinishing) {
            HyVoiceEngine.shutdown()
        } else if (HyVoiceEngine.isListening()) {
            HyVoiceEngine.stopListening()
        }
        KeepScreenOnStore.detach(this)
        super.onDestroy()
    }

    override fun onRequestPermissionsResult(
        requestCode: Int,
        permissions: Array<out String>,
        grantResults: IntArray,
    ) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        VoicePermissionStore.onResult(requestCode, permissions, grantResults, this)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
    }

    /**
     * Android WebView often reports 0px for CSS env(safe-area-inset-*) under Android 15 / HyperOS
     * edge-to-edge mode. Apply system bars, display cutout, and IME insets natively on the root
     * content view so the status bar, camera cutout, gesture bar, and keyboard never overlap UI.
     */
    private fun applySystemBarInsets() {
        val isNight = (resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
            Configuration.UI_MODE_NIGHT_YES
        val insetsController = WindowCompat.getInsetsController(window, window.decorView)
        insetsController.isAppearanceLightStatusBars = !isNight
        insetsController.isAppearanceLightNavigationBars = !isNight

        val contentView = findViewById<View>(android.R.id.content) ?: return
        ViewCompat.setOnApplyWindowInsetsListener(contentView) { view, windowInsets ->
            val insets = windowInsets.getInsets(
                WindowInsetsCompat.Type.systemBars() or
                    WindowInsetsCompat.Type.displayCutout() or
                    WindowInsetsCompat.Type.ime()
            )
            view.setPadding(insets.left, insets.top, insets.right, insets.bottom)
            WindowInsetsCompat.CONSUMED
        }
        ViewCompat.requestApplyInsets(contentView)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_PROCESS_TEXT -> {
                val text = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
                PendingLookupStore.push(text)
            }
            Intent.ACTION_SEND -> {
                if (intent.type?.startsWith("text/plain", ignoreCase = true) == true) {
                    val text = intent.getStringExtra(Intent.EXTRA_TEXT)
                    PendingLookupStore.push(text)
                }
            }
            Intent.ACTION_VIEW -> {
                val data: Uri = intent.data ?: return
                if (data.scheme.equals("hydict", ignoreCase = true)) {
                    val q = data.getQueryParameter("q")
                        ?: data.getQueryParameter("query")
                        ?: data.getQueryParameter("text")
                        ?: data.lastPathSegment?.takeIf {
                            data.host.equals("lookup", ignoreCase = true)
                        }
                    PendingLookupStore.push(q)
                }
            }
        }
    }
}
