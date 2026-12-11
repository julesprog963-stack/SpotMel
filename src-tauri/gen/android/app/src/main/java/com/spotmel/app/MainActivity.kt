package com.spotmel.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Color
import android.net.http.SslError
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.os.SystemClock
import android.util.Log
import android.view.KeyEvent
import android.view.ViewGroup
import android.webkit.ClientCertRequest
import android.webkit.HttpAuthHandler
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.webkit.WebViewCompat

class MainActivity : TauriActivity() {
  private var activeWebView: WebView? = null
  private val watchdogHandler = Handler(Looper.getMainLooper())
  private var heartbeatRunnable: Runnable? = null
  private var heartbeatTimeoutRunnable: Runnable? = null
  private var isActivityStarted: Boolean = false
  private var pendingRendererRecovery: Boolean = false

  companion object {
    private const val TAG = "SpotMelMainActivity"
    @Volatile
    private var lastRecoveryElapsedMs: Long = 0L
  }

  private var stoppedSinceElapsedMs: Long = 0L

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT)
    )
    super.onCreate(savedInstanceState)
    SpotMelAudioBridge.initialize(applicationContext)
    SpotMelAudioBridge.setForeground(true)
    requestNotificationPermissionIfNeeded()
    handleSpotifyIntent(intent)
  }

  override fun onStart() {
    super.onStart()
    isActivityStarted = true
    SpotMelAudioBridge.setForeground(true)
    if (pendingRendererRecovery) {
      pendingRendererRecovery = false
      scheduleActivityRecovery("pending-renderer-gone")
      return
    }
    activeWebView?.let { installRendererRecoveryClient(it) }
  }

  override fun onStop() {
    isActivityStarted = false
    stoppedSinceElapsedMs = SystemClock.elapsedRealtime()
    SpotMelAudioBridge.setForeground(false)
    cancelHeartbeat()
    super.onStop()
  }

  override fun onDestroy() {
    isActivityStarted = false
    cancelHeartbeat()
    activeWebView = null
    super.onDestroy()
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
    // wry assigns RustWebViewClient AFTER setWebView()/onWebViewCreate returns,
    // so post() ensures we wrap the final RustWebViewClient instead of being overwritten.
    webView.post {
      if (!isFinishing && !isDestroyed) {
        installRendererRecoveryClient(webView)
      }
    }
  }

  private fun installRendererRecoveryClient(webView: WebView) {
    runCatching {
      val base = WebViewCompat.getWebViewClient(webView)
      if (base is SpotMelResilientWebViewClient) return
      webView.webViewClient = SpotMelResilientWebViewClient(base)
      Log.i(TAG, "Installed SpotMelResilientWebViewClient wrapping ${base::class.java.simpleName}")
    }.onFailure { err ->
      Log.w(TAG, "Could not wrap WebViewClient: ${err.message}")
    }
  }

  private inner class SpotMelResilientWebViewClient(
    private val delegate: WebViewClient
  ) : WebViewClient() {
    override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
      delegate.shouldOverrideUrlLoading(view, request)

    override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
      delegate.shouldInterceptRequest(view, request)

    override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
      delegate.onPageStarted(view, url, favicon)
    }

    override fun onPageFinished(view: WebView, url: String) {
      delegate.onPageFinished(view, url)
    }

    override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) {
      delegate.doUpdateVisitedHistory(view, url, isReload)
    }

    override fun onLoadResource(view: WebView, url: String) {
      delegate.onLoadResource(view, url)
    }

    override fun onPageCommitVisible(view: WebView, url: String) {
      delegate.onPageCommitVisible(view, url)
    }

    override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
      delegate.onReceivedError(view, request, error)
    }

    override fun onReceivedHttpError(view: WebView, request: WebResourceRequest, errorResponse: WebResourceResponse) {
      delegate.onReceivedHttpError(view, request, errorResponse)
    }

    override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
      delegate.onReceivedSslError(view, handler, error)
    }

    override fun onReceivedHttpAuthRequest(view: WebView, handler: HttpAuthHandler, host: String, realm: String) {
      delegate.onReceivedHttpAuthRequest(view, handler, host, realm)
    }

    override fun onReceivedClientCertRequest(view: WebView, request: ClientCertRequest) {
      delegate.onReceivedClientCertRequest(view, request)
    }

    override fun onFormResubmission(view: WebView, dontResend: Message, resend: Message) {
      delegate.onFormResubmission(view, dontResend, resend)
    }

    override fun onReceivedLoginRequest(view: WebView, realm: String, account: String?, args: String) {
      delegate.onReceivedLoginRequest(view, realm, account, args)
    }

    override fun shouldOverrideKeyEvent(view: WebView, event: KeyEvent): Boolean =
      delegate.shouldOverrideKeyEvent(view, event)

    override fun onUnhandledKeyEvent(view: WebView, event: KeyEvent) {
      delegate.onUnhandledKeyEvent(view, event)
    }

    override fun onScaleChanged(view: WebView, oldScale: Float, newScale: Float) {
      delegate.onScaleChanged(view, oldScale, newScale)
    }

    override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
      Log.w(TAG, "WebView render process gone (didCrash=${detail.didCrash()}, started=$isActivityStarted)")
      // Android requires detaching and destroying the dead WebView instance after returning true
      if (activeWebView === view) {
        activeWebView = null
      }
      runCatching {
        (view.parent as? ViewGroup)?.removeView(view)
        view.destroy()
      }
      if (isActivityStarted) {
        scheduleActivityRecovery("onRenderProcessGone")
      } else {
        pendingRendererRecovery = true
      }
      return true
    }
  }

  private fun cancelHeartbeat() {
    heartbeatRunnable?.let { watchdogHandler.removeCallbacks(it) }
    heartbeatTimeoutRunnable?.let { watchdogHandler.removeCallbacks(it) }
    heartbeatRunnable = null
    heartbeatTimeoutRunnable = null
  }

  private fun scheduleActivityRecovery(reason: String) {
    watchdogHandler.post {
      if (isFinishing || isDestroyed) return@post
      val now = SystemClock.elapsedRealtime()
      if (now - lastRecoveryElapsedMs < 4000L) {
        Log.w(TAG, "Skipping rapid recovery ($reason)")
        return@post
      }
      lastRecoveryElapsedMs = now
      Log.w(TAG, "Recovering MainActivity WebView ($reason)")
      recreate()
    }
  }

  override fun onResume() {
    super.onResume()
    isActivityStarted = true
    SpotMelAudioBridge.setForeground(true)

    if (pendingRendererRecovery) {
      pendingRendererRecovery = false
      scheduleActivityRecovery("pending-renderer-gone-resume")
      return
    }

    val wv = activeWebView
    if (wv == null) {
      if (stoppedSinceElapsedMs > 0L) {
        scheduleActivityRecovery("missing-webview")
      }
      return
    }

    installRendererRecoveryClient(wv)

    val bgDurationMs = if (stoppedSinceElapsedMs > 0L) {
      SystemClock.elapsedRealtime() - stoppedSinceElapsedMs
    } else {
      0L
    }
    stoppedSinceElapsedMs = 0L

    wv.onResume()
    wv.resumeTimers()
    wv.post {
      wv.requestLayout()
      wv.invalidate()
      wv.evaluateJavascript("window.dispatchEvent(new Event('spotmel-resume'))", null)
    }

    // Verify WebView renderer responsiveness after returning from background
    cancelHeartbeat()
    val probe = Runnable {
      if (isFinishing || isDestroyed) return@Runnable
      val timeout = Runnable {
        scheduleActivityRecovery("js-heartbeat-timeout")
      }
      heartbeatTimeoutRunnable = timeout
      watchdogHandler.postDelayed(timeout, 1500L)

      wv.evaluateJavascript(
        "(function(){try{var r=document.getElementById('root');if(!r||r.children.length===0)return 'empty';if(!window.__TAURI_INTERNALS__)return 'empty';if(document.querySelector('.splash-screen'))return 'splash';return 'ok';}catch(e){return 'empty';}})()"
      ) { raw ->
        watchdogHandler.removeCallbacks(timeout)
        val state = raw?.trim('"', ' ') ?: "empty"
        if (state == "empty" || (state == "splash" && bgDurationMs >= 2500L)) {
          Log.w(TAG, "WebView DOM anomaly on resume (state=$state, bgMs=$bgDurationMs)")
          scheduleActivityRecovery("dom-$state")
        }
      }
    }
    heartbeatRunnable = probe
    watchdogHandler.postDelayed(probe, 380L)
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
