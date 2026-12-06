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
      val err = uri.getQueryParameter("error")
      if (!err.isNullOrBlank()) {
        runCatching { SpotMelAudioBridge.nativeOnOAuthError(err) }
        return
      }
      val code = uri.getQueryParameter("code") ?: return
      runCatching { SpotMelAudioBridge.nativeOnOAuthCode(code) }
    }
  }
}
