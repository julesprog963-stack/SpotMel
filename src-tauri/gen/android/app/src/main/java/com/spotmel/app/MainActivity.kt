package com.spotmel.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Build
import android.os.Bundle
import android.webkit.WebView
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat

class MainActivity : TauriActivity() {
  private var activeWebView: WebView? = null

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT)
    )
    super.onCreate(savedInstanceState)
    SpotMelAudioBridge.initialize(applicationContext)
    requestNotificationPermissionIfNeeded()
    handleSpotifyIntent(intent)
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    activeWebView = webView
    webView.setBackgroundColor(Color.parseColor("#08090C"))
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
      runCatching {
        webView.setRendererPriorityPolicy(WebView.RENDERER_PRIORITY_IMPORTANT, false)
      }
    }
  }

  override fun onResume() {
    super.onResume()
    activeWebView?.let { wv ->
      wv.onResume()
      wv.resumeTimers()
      wv.post {
        wv.requestLayout()
        wv.invalidate()
        wv.evaluateJavascript("window.dispatchEvent(new Event('spotmel-resume'))", null)
      }
    }
  }

  private fun requestNotificationPermissionIfNeeded() {
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      val granted = ContextCompat.checkSelfPermission(
        this,
        Manifest.permission.POST_NOTIFICATIONS
      ) == PackageManager.PERMISSION_GRANTED
      if (!granted) {
        ActivityCompat.requestPermissions(
          this,
          arrayOf(Manifest.permission.POST_NOTIFICATIONS),
          1001
        )
      }
    }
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
