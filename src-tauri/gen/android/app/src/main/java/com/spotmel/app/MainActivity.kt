package com.spotmel.app

import android.content.Intent
import android.os.Bundle
import androidx.activity.enableEdgeToEdge

class MainActivity : TauriActivity() {
  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge()
    super.onCreate(savedInstanceState)
    SpotMelAudioBridge.initialize(applicationContext)
    handleSpotifyIntent(intent)
  }

  override fun onNewIntent(intent: Intent) {
    super.onNewIntent(intent)
    setIntent(intent)
    handleSpotifyIntent(intent)
  }

  private fun handleSpotifyIntent(intent: Intent?) {
    val uri = intent?.data ?: return
    if (uri.scheme == "spotmel" && uri.host == "callback") {
      val code = uri.getQueryParameter("code") ?: return
      try {
        SpotMelAudioBridge.nativeOnOAuthCode(code)
      } catch (_: Throwable) {
        // Ignorar si la WebView aún está cargando
      }
    }
  }
}
