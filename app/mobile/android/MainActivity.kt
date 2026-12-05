package dev.hy.dictionary

import android.content.Intent
import android.net.Uri
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)
        handleIncomingIntent(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIncomingIntent(intent)
    }

    private fun handleIncomingIntent(intent: Intent?) {
        if (intent == null) return
        when (intent.action) {
            Intent.ACTION_PROCESS_TEXT -> {
                val text = intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
                PendingLookupStore.push(text)
            }
            Intent.ACTION_SEND -> {
                if (intent.type == "text/plain") {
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
