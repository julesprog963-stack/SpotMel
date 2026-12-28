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
import androidx.activity.OnBackPressedCallback
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import com.google.android.gms.auth.api.identity.AuthorizationRequest
import com.google.android.gms.auth.api.identity.Identity
import com.google.android.gms.common.api.ApiException
import com.google.android.gms.common.api.CommonStatusCodes
import com.google.android.gms.common.api.Scope
import androidx.core.app.ActivityCompat
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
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

  private val googleAuthLauncher =
    registerForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { result ->
      handleGoogleAuthResult(result.resultCode, result.data)
    }

  private val localAudioPermissionLauncher =
    registerForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
      SpotMelAudioBridge.nativeOnLocalAudioPermission(granted)
    }

  private val localFolderPickerLauncher =
    registerForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri ->
      if (uri != null) {
        runCatching {
          contentResolver.takePersistableUriPermission(
            uri,
            Intent.FLAG_GRANT_READ_URI_PERMISSION
          )
        }
        SpotMelAudioBridge.nativeOnLocalDirPicked(uri.toString())
      } else {
        SpotMelAudioBridge.nativeOnLocalDirPicked("")
      }
    }

  fun requestLocalAudioPermission() {
    val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
      Manifest.permission.READ_MEDIA_AUDIO
    } else {
      Manifest.permission.READ_EXTERNAL_STORAGE
    }
    if (ContextCompat.checkSelfPermission(this, perm) == PackageManager.PERMISSION_GRANTED) {
      SpotMelAudioBridge.nativeOnLocalAudioPermission(true)
      return
    }
    localAudioPermissionLauncher.launch(perm)
  }

  fun launchLocalFolderPicker() {
    runCatching {
      localFolderPickerLauncher.launch(null)
    }.onFailure { err ->
      Log.w(TAG, "launchLocalFolderPicker failed", err)
      SpotMelAudioBridge.nativeOnLocalDirPicked("")
    }
  }

  fun launchGoogleDriveAuth(silentOnly: Boolean) {
    val request = AuthorizationRequest.builder()
      .setRequestedScopes(
        listOf(
          Scope("https://www.googleapis.com/auth/drive.appdata"),
          Scope("https://www.googleapis.com/auth/userinfo.email"),
          Scope("https://www.googleapis.com/auth/userinfo.profile")
        )
      )
      .build()

    Identity.getAuthorizationClient(this)
      .authorize(request)
      .addOnSuccessListener { authResult ->
        if (authResult.hasResolution()) {
          if (silentOnly) {
            SpotMelAudioBridge.nativeOnGoogleError("NEEDS_INTERACTION")
            return@addOnSuccessListener
          }
          val pendingIntent = authResult.pendingIntent
          if (pendingIntent != null) {
            runCatching {
              googleAuthLauncher.launch(
                IntentSenderRequest.Builder(pendingIntent.intentSender).build()
              )
            }.onFailure { err ->
              SpotMelAudioBridge.nativeOnGoogleError(
                "No se pudo abrir el selector de cuenta Google: ${err.localizedMessage ?: "error"}"
              )
            }
          } else {
            SpotMelAudioBridge.nativeOnGoogleError("Google no devolvió pantalla de autorización.")
          }
        } else {
          val token = authResult.accessToken
          if (!token.isNullOrBlank()) {
            SpotMelAudioBridge.nativeOnGoogleToken(token)
          } else {
            SpotMelAudioBridge.nativeOnGoogleError("Google no devolvió un token de acceso.")
          }
        }
      }
      .addOnFailureListener { exc ->
        val apiEx = exc as? ApiException
        val msg = when (apiEx?.statusCode) {
          CommonStatusCodes.DEVELOPER_ERROR ->
            "Google Auth sin configurar para esta firma APK (error 10). Verifica el SHA-1 en Google Cloud Console (ver docs/GOOGLE_DRIVE_SETUP.md)."
          CommonStatusCodes.CANCELED ->
            "Inicio de sesión con Google cancelado."
          CommonStatusCodes.NETWORK_ERROR ->
            "Sin conexión de red para conectar con Google."
          else ->
            exc.localizedMessage ?: "No se pudo autorizar Google Drive."
        }
        SpotMelAudioBridge.nativeOnGoogleError(msg)
      }
  }

  private fun handleGoogleAuthResult(resultCode: Int, data: android.content.Intent?) {
    if (resultCode != RESULT_OK || data == null) {
      SpotMelAudioBridge.nativeOnGoogleError("Inicio de sesión con Google cancelado.")
      return
    }
    try {
      val authResult = Identity.getAuthorizationClient(this).getAuthorizationResultFromIntent(data)
      val token = authResult.accessToken
      if (!token.isNullOrBlank()) {
        SpotMelAudioBridge.nativeOnGoogleToken(token)
      } else {
        SpotMelAudioBridge.nativeOnGoogleError("No se recibió token de acceso de Google.")
      }
    } catch (e: ApiException) {
      val msg = if (e.statusCode == CommonStatusCodes.CANCELED) {
        "Inicio de sesión con Google cancelado."
      } else {
        "Error completando acceso a Google Drive (${e.statusCode}): ${e.localizedMessage ?: ""}".trim()
      }
      SpotMelAudioBridge.nativeOnGoogleError(msg)
    } catch (e: Exception) {
      SpotMelAudioBridge.nativeOnGoogleError(
        e.localizedMessage ?: "Error inesperado completando Google Drive."
      )
    }
  }

  override fun onCreate(savedInstanceState: Bundle?) {
    enableEdgeToEdge(
      statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
      navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT)
    )
    super.onCreate(savedInstanceState)
    SpotMelAudioBridge.initialize(applicationContext)
    SpotMelAudioBridge.setHostActivity(this)
    SpotMelAudioBridge.setForeground(true)
    requestNotificationPermissionIfNeeded()
    handleSpotifyIntent(intent)

    onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
      override fun handleOnBackPressed() {
        val wv = activeWebView
        if (wv == null) {
          moveTaskToBack(true)
          return
        }
        wv.evaluateJavascript(
          "(function(){ return window.__spotmelHandleBack ? window.__spotmelHandleBack() : false; })()"
        ) { result ->
          if (result != "true") {
            moveTaskToBack(true)
          }
        }
      }
    })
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

  private var lastInsetTopDp: Int = 0
  private var lastInsetBottomDp: Int = 0

  private fun applySafeAreaCssVars(view: WebView) {
    val topDp = lastInsetTopDp
    val bottomDp = lastInsetBottomDp
    view.evaluateJavascript(
      "document.documentElement.style.setProperty('--spotmel-inset-top','${topDp}px');" +
        "document.documentElement.style.setProperty('--spotmel-inset-bottom','${bottomDp}px');",
      null
    )
  }

  override fun onWebViewCreate(webView: WebView) {
    super.onWebViewCreate(webView)
    activeWebView = webView
    webView.setBackgroundColor(Color.parseColor("#08090C"))
    ViewCompat.setOnApplyWindowInsetsListener(webView) { view, insets ->
      val bars = insets.getInsets(
        WindowInsetsCompat.Type.statusBars() or WindowInsetsCompat.Type.displayCutout()
      )
      val nav = insets.getInsets(WindowInsetsCompat.Type.navigationBars())
      val density = view.resources.displayMetrics.density.coerceAtLeast(1f)
      val topDp = kotlin.math.ceil(bars.top / density).toInt()
      val bottomDp = kotlin.math.ceil(nav.bottom / density).toInt()
      if (topDp != lastInsetTopDp || bottomDp != lastInsetBottomDp) {
        lastInsetTopDp = topDp
        lastInsetBottomDp = bottomDp
        applySafeAreaCssVars(webView)
      }
      insets
    }
    ViewCompat.requestApplyInsets(webView)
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
      applySafeAreaCssVars(view)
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
    if (intent == null) return
    val uri = intent.data
    if (uri != null) {
      if (uri.scheme == "spotmel" && uri.host == "callback") {
        val err = uri.getQueryParameter("error")
        if (!err.isNullOrBlank()) {
          runCatching { SpotMelAudioBridge.nativeOnOAuthError(err) }
          return
        }
        val code = uri.getQueryParameter("code") ?: return
        runCatching { SpotMelAudioBridge.nativeOnOAuthCode(code) }
        return
      }
      val scheme = uri.scheme?.lowercase()
      val host = uri.host?.lowercase()
      if (scheme == "spotify" ||
        scheme == "spotmel" ||
        host == "open.spotify.com" ||
        host == "spotify.link" ||
        host == "spoti.fi" ||
        host == "music.youtube.com" ||
        host == "youtu.be"
      ) {
        runCatching { SpotMelAudioBridge.nativeOnExternalUrl(uri.toString()) }
        return
      }
    }

    val sharedText = when (intent.action) {
      Intent.ACTION_SEND -> intent.getStringExtra(Intent.EXTRA_TEXT)
      Intent.ACTION_PROCESS_TEXT -> intent.getCharSequenceExtra(Intent.EXTRA_PROCESS_TEXT)?.toString()
      else -> null
    }
    if (!sharedText.isNullOrBlank()) {
      val match = Regex("(https?://\\S+|spotify:\\S+|spotmel:\\S+)", RegexOption.IGNORE_CASE).find(sharedText) ?: return
      val candidate = match.value.trimEnd('.', ',', ';', ')', ']', '>')
      runCatching { SpotMelAudioBridge.nativeOnExternalUrl(candidate) }
    }
  }
}
