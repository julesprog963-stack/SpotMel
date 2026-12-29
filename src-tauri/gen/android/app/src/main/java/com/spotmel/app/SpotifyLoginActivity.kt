package com.spotmel.app

import android.annotation.SuppressLint
import android.graphics.Color
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.webkit.CookieManager
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.ImageButton
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import androidx.activity.OnBackPressedCallback
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat

class SpotifyLoginActivity : AppCompatActivity() {
    private lateinit var webView: WebView
    private lateinit var progressBar: ProgressBar
    private var completed = false

    @SuppressLint("SetJavaScriptEnabled")
    override fun onCreate(savedInstanceState: Bundle?) {
        enableEdgeToEdge()
        super.onCreate(savedInstanceState)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#090D16"))
            layoutParams = ViewGroup.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
        }

        val header = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setBackgroundColor(Color.parseColor("#0D1322"))
            val padH = dp(16)
            val padV = dp(12)
            setPadding(padH, padV, padH, padV)
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            )
        }

        val title = TextView(this).apply {
            text = "Iniciar sesión en Spotify"
            setTextColor(Color.parseColor("#F6F8FC"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 16f)
            paint.isFakeBoldText = true
            layoutParams = LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f)
        }

        val closeBtn = ImageButton(this).apply {
            contentDescription = "Cerrar"
            setImageResource(android.R.drawable.ic_menu_close_clear_cancel)
            setColorFilter(Color.parseColor("#F6F8FC"))
            setBackgroundColor(Color.TRANSPARENT)
            minimumWidth = dp(48)
            minimumHeight = dp(48)
            setOnClickListener {
                cancelAndFinish()
            }
        }

        header.addView(title)
        header.addView(closeBtn)

        progressBar = ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal).apply {
            max = 100
            progress = 10
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                dp(3)
            )
        }

        webView = WebView(this).apply {
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
            setBackgroundColor(Color.parseColor("#090D16"))
        }

        root.addView(header)
        root.addView(progressBar)
        root.addView(webView)
        setContentView(root)

        ViewCompat.setOnApplyWindowInsetsListener(root) { v, insets ->
            val bars = insets.getInsets(WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.ime())
            v.setPadding(bars.left, bars.top, bars.right, bars.bottom)
            insets
        }

        val cookieManager = CookieManager.getInstance()
        cookieManager.setAcceptCookie(true)
        cookieManager.setAcceptThirdPartyCookies(webView, true)

        webView.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            databaseEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            cacheMode = WebSettings.LOAD_NO_CACHE
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            userAgentString = userAgentString
                .replace("; wv", "")
                .replace("Version/4.0 ", "")
        }

        webView.webChromeClient = object : WebChromeClient() {
            override fun onProgressChanged(view: WebView?, newProgress: Int) {
                progressBar.progress = newProgress
                progressBar.visibility = if (newProgress >= 100) View.GONE else View.VISIBLE
            }
        }

        webView.webViewClient = object : WebViewClient() {
            override fun shouldOverrideUrlLoading(
                view: WebView?,
                request: WebResourceRequest?
            ): Boolean {
                val uri = request?.url ?: return true
                val url = uri.toString()
                if (tryCaptureSpotifySession(url)) {
                    return true
                }
                return !isAllowedSpotifyLoginUrl(uri)
            }

            override fun doUpdateVisitedHistory(view: WebView?, url: String?, isReload: Boolean) {
                super.doUpdateVisitedHistory(view, url, isReload)
                if (!url.isNullOrBlank()) {
                    tryCaptureSpotifySession(url)
                }
            }

            override fun onPageFinished(view: WebView?, url: String?) {
                super.onPageFinished(view, url)
                if (!url.isNullOrBlank()) {
                    tryCaptureSpotifySession(url)
                }
            }
        }

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                if (webView.canGoBack()) {
                    webView.goBack()
                } else {
                    cancelAndFinish()
                }
            }
        })

        webView.loadUrl("https://accounts.spotify.com/")
    }

    private fun isAllowedSpotifyLoginUrl(uri: android.net.Uri): Boolean {
        return isAllowedSpotifyLoginUrl(uri.scheme, uri.host, uri.port, uri.userInfo)
    }

    private fun tryCaptureSpotifySession(url: String): Boolean {
        if (completed) return true
        val parsed = runCatching { android.net.Uri.parse(url.trim()) }.getOrNull() ?: return false
        val scheme = parsed.scheme?.lowercase() ?: return false
        val host = parsed.host?.lowercase() ?: return false
        if (scheme != "https" || parsed.port != -1 || !parsed.userInfo.isNullOrEmpty()) {
            return false
        }
        val path = parsed.path?.trimEnd('/').orEmpty()
        val isStatusPage = host == "accounts.spotify.com" && path.endsWith("/status")
        val isOpenSpotify = host == "open.spotify.com"
        if (!isStatusPage && !isOpenSpotify) {
            return false
        }

        val cm = CookieManager.getInstance()
        val spDc = extractSpDc(cm.getCookie("https://open.spotify.com"))
            ?: extractSpDc(cm.getCookie("https://accounts.spotify.com"))

        if (!spDc.isNullOrBlank()) {
            completed = true
            cm.flush()
            runCatching { SpotMelAudioBridge.nativeOnSpotifyCookie(spDc) }
            finish()
            return true
        }
        return false
    }

    private fun extractSpDc(cookieHeader: String?): String? {
        if (cookieHeader.isNullOrBlank()) return null
        for (part in cookieHeader.split(";")) {
            val trimmed = part.trim()
            if (trimmed.startsWith("sp_dc=")) {
                val value = trimmed.removePrefix("sp_dc=").trim()
                if (value.isNotEmpty()) return value
            }
        }
        return null
    }

    private fun cancelAndFinish() {
        if (!completed) {
            completed = true
            runCatching { SpotMelAudioBridge.nativeOnSpotifyAuthError("Inicio de sesión cancelado") }
        }
        finish()
    }

    companion object {
        private val GOOGLE_REGIONAL_ACCOUNTS_REGEX =
            Regex("^accounts\\.google\\.[a-z]{2,3}(\\.[a-z]{2})?$")

        internal fun isAllowedSpotifyLoginUrl(
            schemeRaw: String?,
            hostRaw: String?,
            port: Int,
            userInfo: String?
        ): Boolean {
            val scheme = schemeRaw?.lowercase() ?: return false
            if (scheme != "https" || port != -1 || !userInfo.isNullOrEmpty()) return false
            val host = hostRaw?.lowercase()?.trimEnd('.') ?: return false
            if (host.isEmpty()) return false
            val exactOrSubdomain = listOf(
                "spotify.com",
                "scdn.co",
                "spotifycdn.com",
                "google.com",
                "gstatic.com",
                "googleusercontent.com",
                "appleid.apple.com",
                "facebook.com",
                "fbcdn.net",
                "recaptcha.net",
                "hcaptcha.com",
                "arkoselabs.com",
                "funcaptcha.com"
            )
            return exactOrSubdomain.any { host == it || host.endsWith(".$it") } ||
                GOOGLE_REGIONAL_ACCOUNTS_REGEX.matches(host)
        }
    }

    override fun onDestroy() {
        if (!completed) {
            runCatching { SpotMelAudioBridge.nativeOnSpotifyAuthError("Inicio de sesión cancelado") }
        }
        webView.destroy()
        super.onDestroy()
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics
        ).toInt()
    }
}
