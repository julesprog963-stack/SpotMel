package com.spotmel.app

import android.Manifest
import android.content.ComponentName
import android.content.ContentUris
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadataRetriever
import android.media.audiofx.Equalizer
import android.media.audiofx.LoudnessEnhancer
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.provider.Settings
import android.util.Base64
import android.util.Log
import android.util.Size
import android.webkit.CookieManager
import androidx.core.content.ContextCompat
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.TransferListener
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import okhttp3.OkHttpClient
import okhttp3.RequestBody.Companion.toRequestBody
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.stream.AudioStream
import java.io.File
import java.util.concurrent.TimeUnit

private const val STREAM_USER_AGENT =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36"

private const val GOOG_CHUNK_BYTES = 1_500_000L

/**
 * Fetches googlevideo.com streams in bounded HTTP Range chunks so YouTube's CDN
 * does not throttle a single long-lived connection mid-song on mobile networks.
 */
@androidx.annotation.OptIn(UnstableApi::class)
internal fun shouldChunkGoogHost(host: String?, httpMethod: Int): Boolean {
    val clean = host?.lowercase().orEmpty()
    return clean.endsWith(".googlevideo.com") && httpMethod == DataSpec.HTTP_METHOD_GET
}

internal fun parseContentRangeTotalLength(headerValue: String?): Long {
    if (headerValue.isNullOrBlank()) return C.LENGTH_UNSET.toLong()
    val slash = headerValue.lastIndexOf('/')
    if (slash < 0 || slash + 1 >= headerValue.length) return C.LENGTH_UNSET.toLong()
    return headerValue.substring(slash + 1).trim().toLongOrNull() ?: C.LENGTH_UNSET.toLong()
}

internal fun computeEqualPowerCrossfadeGains(progress: Float, baseVolume: Float): Pair<Float, Float> {
    val p = progress.coerceIn(0f, 1f)
    val base = baseVolume.coerceIn(0f, 1f)
    val theta = p * (Math.PI / 2.0)
    val fadeIn = (base * kotlin.math.sin(theta).toFloat()).coerceIn(0f, 1f)
    val fadeOut = (base * kotlin.math.cos(theta).toFloat()).coerceIn(0f, 1f)
    return fadeIn to fadeOut
}

private class ChunkedGoogDataSource(
    private val upstream: HttpDataSource
) : DataSource {
    private var baseSpec: DataSpec? = null
    private var currentUri: Uri? = null
    private var chunked = false
    private var nextPos = 0L
    private var remainingTotal = C.LENGTH_UNSET.toLong()
    private var chunkRemaining = 0L
    private var isOpen = false

    override fun addTransferListener(transferListener: TransferListener) {
        upstream.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        baseSpec = dataSpec
        currentUri = dataSpec.uri
        chunked = shouldChunkGoogHost(dataSpec.uri.host, dataSpec.httpMethod)
        if (!chunked) {
            val len = upstream.open(dataSpec)
            isOpen = true
            return len
        }
        nextPos = dataSpec.position
        remainingTotal = dataSpec.length
        return openNextChunk(isInitial = true)
    }

    private fun parseTotalLengthFromHeaders(): Long {
        val headers = upstream.responseHeaders
        val rangeHeader = headers.entries
            .firstOrNull { it.key.equals("Content-Range", ignoreCase = true) }
            ?.value
            ?.firstOrNull()
        return parseContentRangeTotalLength(rangeHeader)
    }

    private fun openNextChunk(isInitial: Boolean): Long {
        val spec = baseSpec ?: throw java.io.IOException("Missing DataSpec")
        val reqLen = if (remainingTotal != C.LENGTH_UNSET.toLong()) {
            minOf(GOOG_CHUNK_BYTES, remainingTotal)
        } else {
            GOOG_CHUNK_BYTES
        }
        if (reqLen <= 0L) return C.LENGTH_UNSET.toLong()
        val chunkSpec = spec.buildUpon()
            .setPosition(nextPos)
            .setLength(reqLen)
            .build()
        val openedLen = upstream.open(chunkSpec)
        isOpen = true
        val hasContentRange = upstream.responseHeaders.keys
            .any { it.equals("Content-Range", ignoreCase = true) }
        if (isInitial) {
            if (!hasContentRange) {
                // Server ignored Range (e.g. HTTP 200 full stream); read straight to EOF.
                chunked = false
                return openedLen
            }
            if (remainingTotal == C.LENGTH_UNSET.toLong()) {
                val total = parseTotalLengthFromHeaders()
                if (total != C.LENGTH_UNSET.toLong()) {
                    remainingTotal = (total - nextPos).coerceAtLeast(0L)
                }
            }
        }
        chunkRemaining = if (openedLen != C.LENGTH_UNSET.toLong()) openedLen else reqLen
        return if (isInitial) remainingTotal else openedLen
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (!chunked) return upstream.read(buffer, offset, length)
        if (remainingTotal == 0L) return C.RESULT_END_OF_INPUT

        val n = upstream.read(buffer, offset, length)
        if (n > 0) {
            nextPos += n
            if (remainingTotal != C.LENGTH_UNSET.toLong()) {
                remainingTotal = (remainingTotal - n).coerceAtLeast(0L)
            }
            if (chunkRemaining > 0L) {
                chunkRemaining = (chunkRemaining - n).coerceAtLeast(0L)
            }
            return n
        }
        // End of current bounded chunk: transparently open the next Range chunk.
        if (remainingTotal == 0L) return C.RESULT_END_OF_INPUT
        val reachedShortEnd = chunkRemaining > 0L && remainingTotal == C.LENGTH_UNSET.toLong()
        upstream.close()
        isOpen = false
        if (reachedShortEnd) return C.RESULT_END_OF_INPUT
        val nextLen = openNextChunk(isInitial = false)
        if (nextLen == 0L || nextLen == C.LENGTH_UNSET.toLong()) return C.RESULT_END_OF_INPUT
        return read(buffer, offset, length)
    }

    override fun getUri(): Uri? = if (isOpen) upstream.uri ?: currentUri else currentUri

    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

    override fun close() {
        baseSpec = null
        currentUri = null
        chunked = false
        chunkRemaining = 0L
        remainingTotal = C.LENGTH_UNSET.toLong()
        if (isOpen) {
            isOpen = false
            upstream.close()
        }
    }
}

private class SpotMelNewPipeDownloader : Downloader() {
    private val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(25, TimeUnit.SECONDS)
        .readTimeout(25, TimeUnit.SECONDS)
        .build()

    override fun execute(request: Request): Response {
        val builder = okhttp3.Request.Builder()
            .url(request.url())
            .method(request.httpMethod(), request.dataToSend()?.toRequestBody())

        request.headers().forEach { (k, values) ->
            values.forEach { v -> builder.addHeader(k, v) }
        }
        if (!request.headers().containsKey("User-Agent") &&
            !request.headers().containsKey("user-agent")
        ) {
            builder.header("User-Agent", STREAM_USER_AGENT)
        }

        client.newCall(builder.build()).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            return Response(
                resp.code,
                resp.message,
                resp.headers.toMultimap(),
                body,
                resp.request.url.toString()
            )
        }
    }
}

object SpotMelAudioBridge {
    private const val TAG = "SpotMelAudioBridge"

    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var newPipeReady = false

    private val mainHandler = Handler(Looper.getMainLooper())
    private var exoPlayer: ExoPlayer? = null
    private var secondaryPlayer: ExoPlayer? = null
    private var fadingOutPlayer: ExoPlayer? = null
    private var pendingCrossfadePlayer: ExoPlayer? = null
    private var pendingCrossfadeMs = 0L
    private var fadeGen = 0L
    private var fadeRunnable: Runnable? = null
    private var isCrossfading = false
    private var audioFocusRequest: AudioFocusRequest? = null
    private var hasAudioFocus = false
    private var pausedByTransientFocus = false
    private var duckFactor = 1f
    private var controllerFuture: ListenableFuture<MediaController>? = null
    private var equalizer: Equalizer? = null
    private var loudnessEnhancer: LoudnessEnhancer? = null
    private var lastBandsDb: FloatArray? = null
    private var lastNormalize = false
    private var savedVolume = 0.85f
    private var isMuted = false
    @Volatile
    private var suppressPausedDuringLoad = false

    private val audioFocusListener = AudioManager.OnAudioFocusChangeListener { change ->
        mainHandler.post {
            when (change) {
                AudioManager.AUDIOFOCUS_GAIN -> {
                    hasAudioFocus = true
                    duckFactor = 1f
                    if (!isCrossfading) {
                        exoPlayer?.volume = effectiveVolume()
                    }
                    if (pausedByTransientFocus) {
                        pausedByTransientFocus = false
                        exoPlayer?.play()
                        if (isCrossfading) fadingOutPlayer?.play()
                    }
                }
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                    duckFactor = 0.25f
                    if (!isCrossfading) {
                        exoPlayer?.volume = effectiveVolume()
                    }
                }
                AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                    val activeWasPlaying = exoPlayer?.isPlaying == true || fadingOutPlayer?.isPlaying == true
                    pausedByTransientFocus = activeWasPlaying
                    exoPlayer?.pause()
                    fadingOutPlayer?.pause()
                }
                AudioManager.AUDIOFOCUS_LOSS -> {
                    hasAudioFocus = false
                    pausedByTransientFocus = false
                    cancelCrossfadeOnMain(stopOutgoing = true)
                    exoPlayer?.pause()
                }
            }
        }
    }

    private fun effectiveVolume(): Float = if (isMuted) 0f else (savedVolume * duckFactor).coerceIn(0f, 1f)

    private fun requestAudioFocusIfNeeded(context: Context): Boolean {
        if (hasAudioFocus) return true
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return true
        val req = audioFocusRequest ?: AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                android.media.AudioAttributes.Builder()
                    .setContentType(android.media.AudioAttributes.CONTENT_TYPE_MUSIC)
                    .setUsage(android.media.AudioAttributes.USAGE_MEDIA)
                    .build()
            )
            .setOnAudioFocusChangeListener(audioFocusListener, mainHandler)
            .build()
            .also { audioFocusRequest = it }
        val res = am.requestAudioFocus(req)
        hasAudioFocus = res == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
        return hasAudioFocus
    }

    private fun abandonAudioFocus(context: Context) {
        if (!hasAudioFocus && audioFocusRequest == null) return
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager ?: return
        audioFocusRequest?.let { runCatching { am.abandonAudioFocusRequest(it) } }
        hasAudioFocus = false
        pausedByTransientFocus = false
        duckFactor = 1f
    }

    private fun cancelCrossfadeOnMain(stopOutgoing: Boolean) {
        fadeGen++
        fadeRunnable?.let { mainHandler.removeCallbacks(it) }
        fadeRunnable = null
        isCrossfading = false
        pendingCrossfadePlayer?.let { pending ->
            if (pending !== exoPlayer) {
                pending.stop()
            }
        }
        pendingCrossfadePlayer = null
        pendingCrossfadeMs = 0L
        if (stopOutgoing) {
            fadingOutPlayer?.let { out ->
                if (out !== exoPlayer) {
                    out.stop()
                }
            }
            fadingOutPlayer = null
        }
        exoPlayer?.volume = effectiveVolume()
    }

    private val positionTicker = object : Runnable {
        override fun run() {
            val player = exoPlayer ?: return
            if (player.isPlaying) {
                safeEmitEvent("position", player.currentPosition.coerceAtLeast(0L), "")
                appContext?.let { SpotMelWidgetProvider.position(it, player.currentPosition, player.duration) }
                mainHandler.postDelayed(this, 250L)
            } else if (player.playWhenReady && player.playbackState == Player.STATE_BUFFERING) {
                mainHandler.postDelayed(this, 450L)
            }
        }
    }

    @JvmStatic
    external fun nativeInit()

    @JvmStatic
    external fun nativeSetForeground(foreground: Boolean)

    @JvmStatic
    external fun nativeOnAudioEvent(kind: String, numValue: Long, textValue: String)

    @JvmStatic
    external fun nativeOnMediaAction(action: String)

    @JvmStatic
    external fun nativeOnOAuthCode(code: String)

    @JvmStatic
    external fun nativeOnOAuthError(error: String)

    @JvmStatic
    external fun nativeOnSpotifyCookie(spDc: String)

    @JvmStatic
    external fun nativeOnSpotifyAuthError(error: String)

    @JvmStatic
    external fun nativeOnYtMusicCookie(cookie: String)

    @JvmStatic
    external fun nativeOnYtMusicAuthError(error: String)

    @JvmStatic
    external fun nativeOnExternalUrl(url: String)

    @JvmStatic
    fun openSpotifyLogin() {
        val ctx = appContext ?: return
        val intent = Intent(ctx, SpotifyLoginActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
    }

    @JvmStatic
    fun openYtMusicLogin() {
        val ctx = appContext ?: return
        val intent = Intent(ctx, YtMusicLoginActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
    }

    @JvmStatic
    fun clearSpotifyCookies() {
        mainHandler.post {
            runCatching {
                val cm = CookieManager.getInstance()
                for (origin in listOf("https://open.spotify.com", "https://accounts.spotify.com")) {
                    cm.setCookie(origin, "sp_dc=; Max-Age=0; path=/; Secure; HttpOnly")
                    cm.setCookie(origin, "sp_dc=; Max-Age=0; path=/; Domain=.spotify.com; Secure; HttpOnly")
                }
                cm.flush()
            }
        }
    }

    @JvmStatic
    fun clearYtMusicCookies() {
        mainHandler.post {
            runCatching {
                val cm = CookieManager.getInstance()
                val ytCookies = listOf(
                    "SAPISID", "APISID", "__Secure-3PAPISID", "__Secure-1PAPISID",
                    "SID", "HSID", "SSID", "SIDCC", "LOGIN_INFO",
                    "__Secure-1PSID", "__Secure-3PSID",
                    "__Secure-1PSIDTS", "__Secure-3PSIDTS",
                    "__Secure-1PSIDCC", "__Secure-3PSIDCC"
                )
                for (host in listOf("https://music.youtube.com", "https://youtube.com", "https://accounts.google.com")) {
                    val domainAttr = if (host.contains("google.com")) "Domain=.google.com; " else "Domain=.youtube.com; "
                    for (name in ytCookies) {
                        cm.setCookie(host, "$name=; Max-Age=0; path=/; Secure")
                        cm.setCookie(host, "$name=; Max-Age=0; path=/; ${domainAttr}Secure")
                    }
                }
                cm.flush()
            }
        }
    }

    @JvmStatic
    fun openExternalUrl(url: String) {
        val ctx = appContext ?: return
        val trimmed = url.trim()
        val parsed = runCatching { Uri.parse(trimmed) }.getOrNull() ?: return
        val scheme = parsed.scheme?.lowercase()
        if ((scheme != "https" && scheme != "http") || parsed.host.isNullOrBlank()) {
            Log.w(TAG, "Blocked invalid external web URL")
            return
        }
        runCatching {
            val intent = Intent(Intent.ACTION_VIEW, parsed).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
        }.onFailure { t ->
            Log.w(TAG, "Could not open external web URL", t)
        }
    }

    @JvmStatic
    fun shareText(title: String, text: String): Boolean {
        val ctx = appContext ?: return false
        return runCatching {
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_SUBJECT, title)
                putExtra(Intent.EXTRA_TEXT, text)
            }
            val chooser = Intent.createChooser(send, title).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(chooser)
            true
        }.getOrElse { t ->
            Log.w(TAG, "shareText failed", t)
            false
        }
    }

    @JvmStatic
    fun shareImageBase64(title: String, text: String, pngBase64: String): Boolean {
        val ctx = appContext ?: return false
        return runCatching {
            if (pngBase64.length > 8 * 1024 * 1024) return false
            val bytes = android.util.Base64.decode(pngBase64, android.util.Base64.DEFAULT)
            val shareDir = File(ctx.cacheDir, "share").apply { mkdirs() }
            val file = File(shareDir, "spotmel-share-card.png")
            file.outputStream().use { it.write(bytes) }
            val uri = androidx.core.content.FileProvider.getUriForFile(
                ctx,
                "${ctx.packageName}.fileprovider",
                file
            )
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "image/png"
                putExtra(Intent.EXTRA_SUBJECT, title)
                putExtra(Intent.EXTRA_TEXT, text)
                putExtra(Intent.EXTRA_STREAM, uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            val chooser = Intent.createChooser(send, title).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            ctx.startActivity(chooser)
            true
        }.getOrElse { t ->
            Log.w(TAG, "shareImageBase64 failed", t)
            false
        }
    }

    @JvmStatic
    fun areSpotifyLinksEnabled(): Boolean {
        val ctx = appContext ?: return false
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return true
        return runCatching {
            val dvm = ctx.getSystemService(android.content.pm.verify.domain.DomainVerificationManager::class.java)
                ?: return false
            val state = dvm.getDomainVerificationUserState(ctx.packageName) ?: return false
            val hostState = state.hostToStateMap["open.spotify.com"]
            hostState == android.content.pm.verify.domain.DomainVerificationUserState.DOMAIN_STATE_SELECTED ||
                hostState == android.content.pm.verify.domain.DomainVerificationUserState.DOMAIN_STATE_VERIFIED
        }.getOrDefault(false)
    }

    @JvmStatic
    fun openDefaultLinkSettings(): Boolean {
        val ctx = appContext ?: return false
        return runCatching {
            val action = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                Settings.ACTION_APP_OPEN_BY_DEFAULT_SETTINGS
            } else {
                Settings.ACTION_APPLICATION_DETAILS_SETTINGS
            }
            val intent = Intent(action, Uri.parse("package:${ctx.packageName}")).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
            true
        }.getOrElse { t ->
            Log.w(TAG, "openDefaultLinkSettings failed", t)
            runCatching {
                val fallback = Intent(
                    Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                    Uri.parse("package:${ctx.packageName}")
                ).apply {
                    addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                }
                ctx.startActivity(fallback)
                true
            }.getOrDefault(false)
        }
    }

    @JvmStatic
    fun openInSpotify(url: String): Boolean {
        val ctx = appContext ?: return false
        val trimmed = url.trim()
        if (trimmed.isEmpty() || trimmed.length > 512 || trimmed.any { it.isISOControl() || it.isWhitespace() || it == '\\' }) {
            return false
        }
        val parsed = runCatching { Uri.parse(trimmed) }.getOrNull() ?: return false
        val scheme = parsed.scheme?.lowercase() ?: return false
        val host = parsed.host?.lowercase()
        val isSpotifyHttps = scheme == "https" && host == "open.spotify.com" && parsed.port == -1 && parsed.userInfo.isNullOrEmpty()
        val isSpotifyScheme = scheme == "spotify"
        if (!isSpotifyHttps && !isSpotifyScheme) return false
        val pm = ctx.packageManager

        for (pkg in listOf("com.spotify.music", "com.spotify.lite")) {
            val spotifyIntent = Intent(Intent.ACTION_VIEW, parsed).apply {
                setPackage(pkg)
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            if (spotifyIntent.resolveActivity(pm) != null) {
                return runCatching {
                    ctx.startActivity(spotifyIntent)
                    true
                }.getOrDefault(false)
            }
        }

        // Only open non-Spotify browser fallback for verified https://open.spotify.com links
        if (!isSpotifyHttps) return false

        // Fallback: launch a non-SpotMel viewer (browser) so we never loop back into SpotMel
        return runCatching {
            val base = Intent(Intent.ACTION_VIEW, parsed)
            val resolved = pm.queryIntentActivities(base, 0)
            val externalTarget = resolved.firstOrNull { info ->
                val pkg = info.activityInfo?.packageName ?: ""
                pkg.isNotEmpty() && pkg != ctx.packageName && !pkg.startsWith("com.spotmel.")
            }
            val launch = Intent(Intent.ACTION_VIEW, parsed).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                if (externalTarget != null) {
                    setPackage(externalTarget.activityInfo.packageName)
                }
            }
            ctx.startActivity(launch)
            true
        }.getOrElse { t ->
            Log.w(TAG, "openInSpotify failed", t)
            false
        }
    }

    @JvmStatic
    fun setForeground(foreground: Boolean) {
        runCatching { nativeSetForeground(foreground) }
    }

    @JvmStatic
    fun initialize(context: Context) {
        appContext = context.applicationContext
        ensureNewPipeInitialized()
        try {
            nativeInit()
        } catch (t: Throwable) {
            Log.e(TAG, "nativeInit error", t)
        }
    }

    @Synchronized
    private fun ensureNewPipeInitialized() {
        if (newPipeReady) return
        NewPipe.init(SpotMelNewPipeDownloader())
        newPipeReady = true
    }

    private fun safeEmitEvent(kind: String, num: Long, text: String) {
        try {
            nativeOnAudioEvent(kind, num, text)
        } catch (t: Throwable) {
            Log.w(TAG, "nativeOnAudioEvent failed: $kind", t)
        }
    }

    @androidx.annotation.OptIn(UnstableApi::class)
    private fun buildExoPlayer(context: Context): ExoPlayer {
        val httpFactory = DefaultHttpDataSource.Factory()
            .setUserAgent(STREAM_USER_AGENT)
            .setAllowCrossProtocolRedirects(true)
            .setConnectTimeoutMs(15_000)
            .setReadTimeoutMs(20_000)
        val chunkedHttpFactory = DataSource.Factory { ChunkedGoogDataSource(httpFactory.createDataSource()) }
        val dataSourceFactory = DefaultDataSource.Factory(context.applicationContext, chunkedHttpFactory)

        // Preload full 3-5 min audio tracks quickly (bounded to 16 MB per deck) so
        // brief 5G/Wi-Fi dips or googlevideo.com stalls never interrupt playback mid-song.
        val loadControl = DefaultLoadControl.Builder()
            .setBufferDurationsMs(120_000, 300_000, 1_500, 3_000)
            .setTargetBufferBytes(16 * 1024 * 1024)
            .setPrioritizeTimeOverSizeThresholds(true)
            .setBackBuffer(30_000, false)
            .build()

        // Manage audio focus centrally so overlapping crossfade decks never fight for focus.
        val player = ExoPlayer.Builder(context.applicationContext)
            .setLoadControl(loadControl)
            .setMediaSourceFactory(DefaultMediaSourceFactory(dataSourceFactory))
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
                    .setUsage(C.USAGE_MEDIA)
                    .build(),
                false
            )
            .setHandleAudioBecomingNoisy(true)
            .build()

        player.trackSelectionParameters = player.trackSelectionParameters
            .buildUpon()
            .setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, true)
            .build()

        player.volume = effectiveVolume()
        player.addListener(object : Player.Listener {
            override fun onIsPlayingChanged(isPlaying: Boolean) {
                if (isPlaying && player === pendingCrossfadePlayer) {
                    beginCrossfadeRampOnMain(player)
                    return
                }
                if (player !== exoPlayer) return
                if (isPlaying) {
                    suppressPausedDuringLoad = false
                    safeEmitEvent("paused", 0L, "")
                    safeEmitEvent("position", player.currentPosition.coerceAtLeast(0L), "")
                    mainHandler.removeCallbacks(positionTicker)
                    mainHandler.post(positionTicker)
                } else {
                    if (!player.playWhenReady || player.playbackState != Player.STATE_BUFFERING) {
                        mainHandler.removeCallbacks(positionTicker)
                    }
                    val st = player.playbackState
                    // Don't emit a spurious "paused" event while transitioning between tracks
                    if (!suppressPausedDuringLoad &&
                        st != Player.STATE_BUFFERING &&
                        st != Player.STATE_IDLE &&
                        st != Player.STATE_ENDED
                    ) {
                        safeEmitEvent("paused", 1L, "")
                    }
                }
            }

            override fun onPlaybackStateChanged(playbackState: Int) {
                if (playbackState == Player.STATE_READY && player === pendingCrossfadePlayer) {
                    beginCrossfadeRampOnMain(player)
                    return
                }
                if (player !== exoPlayer) return
                when (playbackState) {
                    Player.STATE_READY -> {
                        suppressPausedDuringLoad = false
                        val dur = player.duration
                        if (dur > 0 && dur != C.TIME_UNSET) {
                            safeEmitEvent("duration", dur, "")
                        }
                        safeEmitEvent("position", player.currentPosition.coerceAtLeast(0L), "")
                        if (player.isPlaying || player.playWhenReady) {
                            if (player.isPlaying) {
                                safeEmitEvent("paused", 0L, "")
                            }
                            mainHandler.removeCallbacks(positionTicker)
                            mainHandler.post(positionTicker)
                        }
                    }
                    Player.STATE_ENDED -> {
                        suppressPausedDuringLoad = true
                        mainHandler.removeCallbacks(positionTicker)
                        safeEmitEvent("ended", 0L, "")
                    }
                }
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int
            ) {
                if (player !== exoPlayer) return
                safeEmitEvent("position", newPosition.positionMs.coerceAtLeast(0L), "")
            }

            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                if (player !== exoPlayer) return
                setupAudioEffects(audioSessionId)
            }

            override fun onPlayerError(error: PlaybackException) {
                if (player === pendingCrossfadePlayer) {
                    cancelCrossfadeOnMain(stopOutgoing = true)
                    exoPlayer?.stop()
                } else if (player !== exoPlayer) {
                    return
                }
                suppressPausedDuringLoad = false
                mainHandler.removeCallbacks(positionTicker)
                val cause = error.cause
                val detail = if (cause is HttpDataSource.InvalidResponseCodeException) {
                    "${error.message ?: "Source error"} (HTTP ${cause.responseCode})"
                } else {
                    error.message ?: "ExoPlayer error"
                }
                safeEmitEvent("error", 0L, detail)
            }
        })
        return player
    }

    private fun ensurePlayerOnMain(context: Context): ExoPlayer {
        exoPlayer?.let { return it }
        val player = buildExoPlayer(context)
        exoPlayer = player
        setupAudioEffects(player.audioSessionId)
        return player
    }

    private fun ensureStandbyPlayerOnMain(context: Context): ExoPlayer {
        val active = exoPlayer
        val existing = secondaryPlayer
        if (existing != null && existing !== active) {
            return existing
        }
        val standby = buildExoPlayer(context)
        secondaryPlayer = standby
        return standby
    }

    private fun beginCrossfadeRampOnMain(incoming: ExoPlayer) {
        if (pendingCrossfadePlayer !== incoming) return
        val outgoing = exoPlayer
        val requestedMs = pendingCrossfadeMs.coerceAtLeast(250L)
        pendingCrossfadePlayer = null
        pendingCrossfadeMs = 0L

        if (outgoing == null || outgoing === incoming) {
            incoming.volume = effectiveVolume()
            return
        }

        // Swap decks so MediaSession, EQ, position ticks, pause, and seek follow the new track.
        secondaryPlayer = outgoing
        exoPlayer = incoming
        fadingOutPlayer = outgoing
        isCrossfading = true
        suppressPausedDuringLoad = false

        setupAudioEffects(incoming.audioSessionId)
        SpotMelPlaybackService.refreshMediaSessionPlayer()

        val dur = incoming.duration
        if (dur > 0 && dur != C.TIME_UNSET) {
            safeEmitEvent("duration", dur, "")
        }
        safeEmitEvent("position", incoming.currentPosition.coerceAtLeast(0L), "")
        safeEmitEvent("paused", 0L, "")
        mainHandler.removeCallbacks(positionTicker)
        mainHandler.post(positionTicker)

        val outRemaining = if (outgoing.duration > 0 && outgoing.duration != C.TIME_UNSET) {
            (outgoing.duration - outgoing.currentPosition).coerceAtLeast(1000L)
        } else {
            requestedMs
        }
        val fadeMs = minOf(requestedMs, outRemaining).coerceAtLeast(400L)
        val steps = 24
        val stepMs = (fadeMs / steps).coerceAtLeast(25L)
        val myFade = ++fadeGen
        var step = 0

        val tick = object : Runnable {
            override fun run() {
                if (fadeGen != myFade) return
                if (!incoming.isPlaying && !incoming.playWhenReady) {
                    // Paused mid-crossfade: wait without advancing the ramp.
                    mainHandler.postDelayed(this, stepMs)
                    return
                }
                step += 1
                val baseVol = effectiveVolume()
                val (fadeIn, fadeOut) = computeEqualPowerCrossfadeGains(
                    step.toFloat() / steps.toFloat(),
                    baseVol
                )
                incoming.volume = fadeIn
                outgoing.volume = fadeOut
                if (step < steps) {
                    mainHandler.postDelayed(this, stepMs)
                } else {
                    incoming.volume = baseVol
                    outgoing.stop()
                    if (fadingOutPlayer === outgoing) fadingOutPlayer = null
                    isCrossfading = false
                    fadeRunnable = null
                }
            }
        }
        fadeRunnable = tick
        incoming.volume = 0f
        mainHandler.postDelayed(tick, stepMs)
    }

    private fun setupAudioEffects(sessionId: Int) {
        runCatching { equalizer?.release() }
        runCatching { loudnessEnhancer?.release() }
        equalizer = null
        loudnessEnhancer = null
        if (sessionId == C.AUDIO_SESSION_ID_UNSET || sessionId == 0) return
        equalizer = runCatching { Equalizer(0, sessionId) }.getOrNull()
        loudnessEnhancer = runCatching { LoudnessEnhancer(sessionId) }.getOrNull()
        lastBandsDb?.let { applyAudioEffectsOnMain(it, lastNormalize) }
    }

    fun mediaSessionPlayer(context: Context): Player {
        val ctx = appContext ?: context.applicationContext
        val inner = ensurePlayerOnMain(ctx)
        return object : ForwardingPlayer(inner) {
            override fun getAvailableCommands(): Player.Commands {
                return super.getAvailableCommands().buildUpon()
                    .addAll(
                        Player.COMMAND_SEEK_TO_NEXT,
                        Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                        Player.COMMAND_SEEK_TO_PREVIOUS,
                        Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM
                    )
                    .build()
            }

            override fun isCommandAvailable(command: Int): Boolean {
                return when (command) {
                    Player.COMMAND_SEEK_TO_NEXT,
                    Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
                    Player.COMMAND_SEEK_TO_PREVIOUS,
                    Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> true
                    else -> super.isCommandAvailable(command)
                }
            }

            override fun seekToNext() {
                runCatching { nativeOnMediaAction("next") }
            }

            override fun seekToNextMediaItem() {
                runCatching { nativeOnMediaAction("next") }
            }

            override fun seekToPrevious() {
                if (currentPosition > 4000L) {
                    seekTo(0L)
                } else {
                    runCatching { nativeOnMediaAction("prev") }
                }
            }

            override fun seekToPreviousMediaItem() {
                if (currentPosition > 4000L) {
                    seekTo(0L)
                } else {
                    runCatching { nativeOnMediaAction("prev") }
                }
            }
        }
    }

    @JvmStatic
    fun extractAudioUrl(videoId: String, quality: String): String {
        return try {
            ensureNewPipeInitialized()
            val extractor = ServiceList.YouTube.getStreamExtractor(
                "https://www.youtube.com/watch?v=$videoId"
            )
            extractor.fetchPage()
            val candidates: List<AudioStream> = extractor.audioStreams
                .filter { it.isUrl && !it.content.isNullOrBlank() }

            val m4aCandidates = candidates.filter {
                (it.format?.suffix ?: "").equals("m4a", ignoreCase = true)
            }
            val picked: AudioStream? = when (quality) {
                "m4a_fallback" -> m4aCandidates.minByOrNull { streamBitrate(it) }
                    ?: candidates.minByOrNull { streamBitrate(it) }
                "low", "medium" -> (m4aCandidates.ifEmpty { candidates }).minByOrNull { streamBitrate(it) }
                "normal", "high" -> (m4aCandidates.ifEmpty { candidates })
                    .sortedBy { kotlin.math.abs(streamBitrate(it) - 128_000) }
                    .firstOrNull()
                else -> (m4aCandidates.ifEmpty { candidates }).maxByOrNull { streamScoreBest(it) }
            }

            if (picked != null) {
                val ext = picked.format?.suffix?.lowercase()?.takeIf { it.isNotBlank() } ?: "m4a"
                "$ext|${picked.content}"
            } else {
                val prog = extractor.videoStreams.firstOrNull { it.isUrl && !it.content.isNullOrBlank() }
                if (prog != null) {
                    val ext = prog.format?.suffix?.lowercase()?.takeIf { it.isNotBlank() } ?: "mp4"
                    "$ext|${prog.content}"
                } else {
                    "ERR:No hay streams disponibles para $videoId"
                }
            }
        } catch (t: Throwable) {
            Log.e(TAG, "extractAudioUrl failed for $videoId", t)
            "ERR:${t.message ?: t::class.java.simpleName}"
        }
    }

    private fun streamBitrate(s: AudioStream): Int {
        return if (s.bitrate > 0) s.bitrate else s.averageBitrate.coerceAtLeast(64_000)
    }

    private fun streamScoreBest(s: AudioStream): Int {
        val opusBonus = if ((s.format?.suffix ?: "").equals("webm", ignoreCase = true) ||
            (s.codec ?: "").contains("opus", ignoreCase = true)
        ) 50_000 else 0
        return streamBitrate(s) + opusBonus
    }

    private fun ensureMediaServiceBound(ctx: Context) {
        if (controllerFuture != null) return
        runCatching {
            val token = SessionToken(ctx, ComponentName(ctx, SpotMelPlaybackService::class.java))
            controllerFuture = MediaController.Builder(ctx, token).buildAsync()
        }
        runCatching {
            val svcIntent = Intent(ctx, SpotMelPlaybackService::class.java)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                ContextCompat.startForegroundService(ctx, svcIntent)
            } else {
                ctx.startService(svcIntent)
            }
        }.onFailure {
            runCatching { ctx.startService(Intent(ctx, SpotMelPlaybackService::class.java)) }
        }
    }

    @JvmStatic
    fun loadTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String
    ) {
        loadTrack(url, title, artist, album, artworkUrl, 0L)
    }

    private fun buildMediaItem(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String
    ): MediaItem {
        val uri = if (url.startsWith("/")) {
            Uri.fromFile(File(url))
        } else {
            Uri.parse(url)
        }
        val meta = MediaMetadata.Builder()
            .setTitle(title.ifBlank { "SpotMel" })
            .setArtist(artist.ifBlank { "Artista desconocido" })
            .apply {
                if (album.isNotBlank()) setAlbumTitle(album)
                if (artworkUrl.startsWith("data:image/")) {
                    val comma = artworkUrl.indexOf(',')
                    if (comma > 0) {
                        runCatching {
                            val raw = Base64.decode(artworkUrl.substring(comma + 1), Base64.DEFAULT)
                            if (raw.isNotEmpty()) {
                                setArtworkData(raw, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                            }
                        }
                    }
                } else if (artworkUrl.isNotBlank()) {
                    setArtworkUri(Uri.parse(artworkUrl))
                }
            }
            .build()
        return MediaItem.Builder()
            .setUri(uri)
            .setMediaMetadata(meta)
            .build()
    }

    @JvmStatic
    fun loadTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String,
        startPositionMs: Long
    ) {
        val ctx = appContext ?: return
        mainHandler.post {
            cancelCrossfadeOnMain(stopOutgoing = true)
            mainHandler.removeCallbacks(positionTicker)
            suppressPausedDuringLoad = true
            val player = ensurePlayerOnMain(ctx)
            ensureMediaServiceBound(ctx)
            requestAudioFocusIfNeeded(ctx)
            player.volume = effectiveVolume()
            val item = buildMediaItem(url, title, artist, album, artworkUrl)
            player.setMediaItem(item, startPositionMs.coerceAtLeast(0L))
            player.prepare()
            player.play()
        }
    }

    @JvmStatic
    fun crossfadeToTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String,
        fadeMs: Long
    ) {
        val ctx = appContext ?: return
        mainHandler.post {
            val outgoing = exoPlayer
            if (outgoing == null || !outgoing.isPlaying || fadeMs < 250L) {
                loadTrack(url, title, artist, album, artworkUrl, 0L)
                return@post
            }
            cancelCrossfadeOnMain(stopOutgoing = true)
            ensureMediaServiceBound(ctx)
            requestAudioFocusIfNeeded(ctx)
            val incoming = ensureStandbyPlayerOnMain(ctx)
            incoming.volume = 0f
            pendingCrossfadePlayer = incoming
            pendingCrossfadeMs = fadeMs
            val item = buildMediaItem(url, title, artist, album, artworkUrl)
            incoming.setMediaItem(item, 0L)
            incoming.prepare()
            incoming.playWhenReady = true
        }
    }

    @JvmStatic
    fun setPaused(paused: Boolean) {
        mainHandler.post {
            val player = exoPlayer ?: return@post
            if (paused) {
                pausedByTransientFocus = false
                suppressPausedDuringLoad = false
                player.pause()
                fadingOutPlayer?.pause()
                pendingCrossfadePlayer?.playWhenReady = false
            } else {
                appContext?.let { requestAudioFocusIfNeeded(it) }
                player.play()
                if (isCrossfading) fadingOutPlayer?.play()
                pendingCrossfadePlayer?.playWhenReady = true
            }
        }
    }

    @JvmStatic
    fun stop() {
        mainHandler.post {
            suppressPausedDuringLoad = true
            mainHandler.removeCallbacks(positionTicker)
            cancelCrossfadeOnMain(stopOutgoing = true)
            exoPlayer?.stop()
            secondaryPlayer?.stop()
            appContext?.let { abandonAudioFocus(it) }
        }
    }

    @JvmStatic
    fun seekMs(positionMs: Long) {
        mainHandler.post {
            val player = exoPlayer ?: return@post
            val target = positionMs.coerceAtLeast(0L)
            player.seekTo(target)
            safeEmitEvent("position", target, "")
            if (player.isPlaying || player.playWhenReady) {
                mainHandler.removeCallbacks(positionTicker)
                mainHandler.post(positionTicker)
            }
        }
    }

    @JvmStatic
    fun setVolume(volumePercent: Int) {
        val clamped = (volumePercent.coerceIn(0, 100)) / 100f
        savedVolume = clamped
        mainHandler.post {
            if (!isCrossfading) {
                exoPlayer?.volume = effectiveVolume()
            }
        }
    }

    @JvmStatic
    fun setMuted(muted: Boolean) {
        isMuted = muted
        mainHandler.post {
            if (muted) {
                exoPlayer?.volume = 0f
                fadingOutPlayer?.volume = 0f
            } else if (!isCrossfading) {
                exoPlayer?.volume = effectiveVolume()
            }
        }
    }

    @JvmStatic
    fun updateDownloadNotification(
        active: Boolean,
        completed: Int,
        total: Int,
        currentTitle: String,
        progressPct: Int
    ) {
        val ctx = appContext ?: return
        runCatching {
            val intent = Intent(ctx, SpotMelDownloadService::class.java).apply {
                action = if (active) SpotMelDownloadService.ACTION_UPDATE else SpotMelDownloadService.ACTION_STOP
                putExtra(SpotMelDownloadService.EXTRA_COMPLETED, completed)
                putExtra(SpotMelDownloadService.EXTRA_TOTAL, total)
                putExtra(SpotMelDownloadService.EXTRA_TITLE, currentTitle)
                putExtra(SpotMelDownloadService.EXTRA_PCT, progressPct)
            }
            if (active) {
                ContextCompat.startForegroundService(ctx, intent)
            } else {
                ctx.startService(intent)
            }
        }.onFailure { t ->
            Log.w(TAG, "updateDownloadNotification failed", t)
        }
    }

    @JvmStatic
    fun applyAudioEffects(bandsDb: FloatArray, normalize: Boolean) {
        val snapshot = bandsDb.copyOf()
        mainHandler.post {
            lastBandsDb = snapshot
            lastNormalize = normalize
            applyAudioEffectsOnMain(snapshot, normalize)
        }
    }

    private fun applyAudioEffectsOnMain(bandsDb: FloatArray, normalize: Boolean) {
        runCatching {
            equalizer?.let { eq ->
                val bandCount = eq.numberOfBands.toInt()
                val levelRange = eq.bandLevelRange
                val minMb = levelRange[0].toInt()
                val maxMb = levelRange[1].toInt()
                val enabled = bandsDb.any { kotlin.math.abs(it) > 0.25f }
                eq.enabled = enabled
                for (i in 0 until bandCount) {
                    val srcIdx = if (bandsDb.isNotEmpty()) {
                        (i * bandsDb.size / bandCount).coerceIn(0, bandsDb.size - 1)
                    } else 0
                    val db = bandsDb.getOrNull(srcIdx) ?: 0f
                    val millibels = (db * 100f).toInt().coerceIn(minMb, maxMb)
                    eq.setBandLevel(i.toShort(), millibels.toShort())
                }
            }
        }
        runCatching {
            loudnessEnhancer?.let { le ->
                le.enabled = normalize
                le.setTargetGain(if (normalize) 450 else 0)
            }
        }
    }

    @Volatile
    private var hostActivityRef: java.lang.ref.WeakReference<MainActivity>? = null

    @JvmStatic
    fun setHostActivity(activity: MainActivity) {
        hostActivityRef = java.lang.ref.WeakReference(activity)
    }

    external fun nativeOnGoogleToken(token: String)
    external fun nativeOnGoogleError(error: String)
    external fun nativeOnLocalAudioPermission(granted: Boolean)
    external fun nativeOnLocalDirPicked(uri: String)

    @JvmStatic
    fun hasLocalAudioPermission(): Boolean {
        val ctx = appContext ?: return false
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_AUDIO
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        return ContextCompat.checkSelfPermission(ctx, perm) == PackageManager.PERMISSION_GRANTED
    }

    @JvmStatic
    fun requestLocalAudioPermission() {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnLocalAudioPermission(hasLocalAudioPermission())
            return
        }
        mainHandler.post {
            act.requestLocalAudioPermission()
        }
    }

    @JvmStatic
    fun pickLocalMusicFolder() {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnLocalDirPicked("")
            return
        }
        mainHandler.post {
            act.launchLocalFolderPicker()
        }
    }

    private val supportedLocalExts = setOf(
        "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4",
        "wav", "aac", "webm", "mpeg", "mpga", "3gp", "amr",
        "mka", "aif", "aiff", "wma"
    )
    private val videoContainerExts = setOf("mp4", "3gp", "webm")

    private fun shrinkArtToDataUrl(rawBytes: ByteArray?): String? {
        if (rawBytes == null || rawBytes.isEmpty()) return null
        return runCatching {
            val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, opts)
            val maxDim = maxOf(opts.outWidth, opts.outHeight)
            var sample = 1
            while (maxDim / sample > 384) {
                sample *= 2
            }
            val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sample }
            val bmp = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, decodeOpts) ?: return null
            val scale = minOf(192f / bmp.width, 192f / bmp.height, 1f)
            val finalBmp = if (scale < 0.99f) {
                Bitmap.createScaledBitmap(
                    bmp,
                    maxOf(1, (bmp.width * scale).toInt()),
                    maxOf(1, (bmp.height * scale).toInt()),
                    true
                )
            } else {
                bmp
            }
            val baos = ByteArrayOutputStream()
            finalBmp.compress(Bitmap.CompressFormat.JPEG, 76, baos)
            if (finalBmp !== bmp) finalBmp.recycle()
            bmp.recycle()
            val out = baos.toByteArray()
            if (out.size > 80 * 1024) return null
            "data:image/jpeg;base64," + Base64.encodeToString(out, Base64.NO_WRAP)
        }.getOrNull()
    }

    private fun buildTrackJson(
        id: String,
        title: String,
        artist: String,
        album: String?,
        durationMs: Long,
        coverUrl: String?,
        localPath: String,
        localFolder: String? = null
    ): JSONObject {
        val artistsArr = JSONArray().put(
            JSONObject().put("id", "").put("name", artist.ifBlank { "Archivo local" })
        )
        val albumObj = album?.takeIf { it.isNotBlank() }?.let { al ->
            JSONObject()
                .put("id", al)
                .put("name", al)
                // Avoid duplicating base64 artwork inside album; UI reads track.coverUrl.
                .put("coverUrl", JSONObject.NULL)
        }
        return JSONObject()
            .put("id", id)
            .put("provider", "local")
            .put("title", title.ifBlank { "Pista local" })
            .put("artists", artistsArr)
            .put("album", albumObj ?: JSONObject.NULL)
            .put("durationMs", durationMs.coerceAtLeast(0L))
            .put("coverUrl", coverUrl ?: JSONObject.NULL)
            .put("isrc", JSONObject.NULL)
            .put("explicit", false)
            .put("externalUri", JSONObject.NULL)
            .put("localPath", localPath)
            .put("localFolder", localFolder?.takeIf { it.isNotBlank() } ?: JSONObject.NULL)
            .put("ytVideoId", JSONObject.NULL)
    }

    private fun loadAlbumArtFromMediaStore(
        ctx: Context,
        mediaUri: Uri,
        albumId: Long,
        cache: HashMap<Long, String?>
    ): String? {
        if (albumId > 0 && cache.containsKey(albumId)) {
            return cache[albumId]
        }
        if (cache.size >= 60) {
            return null
        }
        var art: String? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            art = runCatching {
                val bmp = ctx.contentResolver.loadThumbnail(mediaUri, Size(192, 192), null)
                val baos = ByteArrayOutputStream()
                bmp.compress(Bitmap.CompressFormat.JPEG, 76, baos)
                bmp.recycle()
                val bytes = baos.toByteArray()
                if (bytes.size <= 80 * 1024) {
                    "data:image/jpeg;base64," + Base64.encodeToString(bytes, Base64.NO_WRAP)
                } else null
            }.getOrNull()
        }
        if (art == null) {
            art = runCatching {
                val mmr = MediaMetadataRetriever()
                mmr.setDataSource(ctx, mediaUri)
                val pic = mmr.embeddedPicture
                mmr.release()
                shrinkArtToDataUrl(pic)
            }.getOrNull()
        }
        if (albumId > 0) {
            cache[albumId] = art
        }
        return art
    }

    private fun queryMediaStoreAudio(
        ctx: Context,
        selection: String?,
        selectionArgs: Array<String>?,
        outList: JSONArray,
        seenIds: HashSet<String>,
        seenRelKeys: HashSet<String>,
        albumCache: HashMap<Long, String?>
    ) {
        val projection = mutableListOf(
            MediaStore.Audio.Media._ID,
            MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST,
            MediaStore.Audio.Media.ALBUM,
            MediaStore.Audio.Media.ALBUM_ID,
            MediaStore.Audio.Media.DURATION,
            MediaStore.Audio.Media.DISPLAY_NAME,
            MediaStore.Audio.Media.DATA
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            projection.add(MediaStore.Audio.Media.RELATIVE_PATH)
        }
        runCatching {
            ctx.contentResolver.query(
                MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                projection.toTypedArray(),
                selection,
                selectionArgs,
                "${MediaStore.Audio.Media.ALBUM} ASC, ${MediaStore.Audio.Media.TITLE} ASC"
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
                val titleCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
                val artistCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
                val albumCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
                val albumIdCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM_ID)
                val durCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DISPLAY_NAME)
                val dataCol = cursor.getColumnIndex(MediaStore.Audio.Media.DATA)
                val relPathCol = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    cursor.getColumnIndex(MediaStore.Audio.Media.RELATIVE_PATH)
                } else -1

                while (cursor.moveToNext()) {
                    val mediaId = cursor.getLong(idCol)
                    val displayName = cursor.getString(nameCol).orEmpty()
                    val dataPath = if (dataCol >= 0) cursor.getString(dataCol).orEmpty() else ""
                    val relPath = if (relPathCol >= 0) cursor.getString(relPathCol).orEmpty() else ""
                    val extSource = displayName.ifBlank { dataPath }
                    val ext = extSource.substringAfterLast('.', "").lowercase()
                    if (ext !in supportedLocalExts) continue

                    val canonicalRelKey = if (relPath.isNotBlank() && displayName.isNotBlank()) {
                        "${relPath.trim('/')}/$displayName".lowercase()
                    } else if (dataPath.startsWith("/storage/emulated/0/")) {
                        dataPath.removePrefix("/storage/emulated/0/").trim('/').lowercase()
                    } else {
                        ""
                    }
                    if (canonicalRelKey.isNotBlank() && !seenRelKeys.add(canonicalRelKey)) continue

                    val contentUri = ContentUris.withAppendedId(
                        MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                        mediaId
                    )
                    val uriStr = contentUri.toString()
                    if (!seenIds.add(uriStr)) continue
                    if (dataPath.isNotBlank()) seenIds.add(dataPath)

                    val localFolder = relPath.trim('/')
                        .substringAfterLast('/')
                        .takeIf { it.isNotBlank() }
                        ?: dataPath.takeIf { it.isNotBlank() }
                            ?.let { File(it).parentFile?.name }
                            ?.takeIf { it.isNotBlank() }

                    val rawTitle = cursor.getString(titleCol).orEmpty().trim()
                    val stem = displayName.substringBeforeLast('.')
                    val title = if (rawTitle.isNotBlank() && rawTitle != "<unknown>") {
                        rawTitle
                    } else {
                        stem.substringAfter(" - ", stem).trim().ifBlank { "Pista local" }
                    }
                    val rawArtist = cursor.getString(artistCol).orEmpty().trim()
                    val artist = if (rawArtist.isNotBlank() && rawArtist != "<unknown>") {
                        rawArtist
                    } else if (stem.contains(" - ")) {
                        stem.substringBefore(" - ").trim()
                    } else {
                        "Archivo local"
                    }
                    val rawAlbum = cursor.getString(albumCol).orEmpty().trim()
                    val album = rawAlbum.takeIf { it.isNotBlank() && it != "<unknown>" }
                    val albumId = cursor.getLong(albumIdCol)
                    val durationMs = cursor.getLong(durCol).coerceAtLeast(0L)
                    val coverUrl = loadAlbumArtFromMediaStore(ctx, contentUri, albumId, albumCache)

                    outList.put(
                        buildTrackJson(
                            id = uriStr,
                            title = title,
                            artist = artist,
                            album = album,
                            durationMs = durationMs,
                            coverUrl = coverUrl,
                            localPath = uriStr,
                            localFolder = localFolder
                        )
                    )
                }
            }
        }.onFailure { err ->
            Log.w(TAG, "queryMediaStoreAudio failed", err)
        }
    }

    private fun scanSafDocumentTree(
        ctx: Context,
        treeUri: Uri,
        docId: String,
        depth: Int,
        outList: JSONArray,
        seenIds: HashSet<String>,
        seenRelKeys: HashSet<String>,
        folderCoverCache: HashMap<String, String?>
    ) {
        if (depth > 5 || outList.length() >= 1500) return
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE
        )
        val folderName = docId.substringAfterLast('/').substringAfterLast(':').trim().takeIf { it.isNotBlank() }
        runCatching {
            ctx.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                val nameCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                val mimeCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_MIME_TYPE)
                while (cursor.moveToNext()) {
                    val childId = cursor.getString(idCol) ?: continue
                    val name = cursor.getString(nameCol).orEmpty()
                    val mime = cursor.getString(mimeCol).orEmpty()
                    if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                        scanSafDocumentTree(
                            ctx,
                            treeUri,
                            childId,
                            depth + 1,
                            outList,
                            seenIds,
                            seenRelKeys,
                            folderCoverCache
                        )
                        continue
                    }
                    val ext = name.substringAfterLast('.', "").lowercase()
                    if (ext !in supportedLocalExts) continue
                    val relKey = childId.removePrefix("primary:").trim('/').lowercase()
                    if (relKey.isNotBlank() && !seenRelKeys.add(relKey)) continue
                    val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId)
                    val uriStr = docUri.toString()
                    if (!seenIds.add(uriStr)) continue

                    val stem = name.substringBeforeLast('.')
                    var title = stem.substringAfter(" - ", stem).trim()
                    var artist = if (stem.contains(" - ")) stem.substringBefore(" - ").trim() else "Archivo local"
                    var album: String? = folderName
                    var durationMs = 0L
                    var coverUrl: String? = null
                    var skipSilentVideo = false

                    runCatching {
                        val mmr = MediaMetadataRetriever()
                        try {
                            mmr.setDataSource(ctx, docUri)
                            if (ext in videoContainerExts) {
                                val hasVideo = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO)
                                val hasAudio = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO)
                                if (hasVideo == "yes" && hasAudio == null) {
                                    skipSilentVideo = true
                                }
                            }
                            if (!skipSilentVideo) {
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { title = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { artist = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { album = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                                    ?.toLongOrNull()?.let { durationMs = it }
                                if (!folderCoverCache.containsKey(docId) && folderCoverCache.size < 60) {
                                    folderCoverCache[docId] = shrinkArtToDataUrl(mmr.embeddedPicture)
                                }
                                coverUrl = folderCoverCache[docId]
                            }
                        } finally {
                            runCatching { mmr.release() }
                        }
                    }

                    if (skipSilentVideo) continue

                    outList.put(
                        buildTrackJson(
                            id = uriStr,
                            title = title,
                            artist = artist,
                            album = album,
                            durationMs = durationMs,
                            coverUrl = coverUrl,
                            localPath = uriStr,
                            localFolder = folderName
                        )
                    )
                }
            }
        }.onFailure { err ->
            Log.w(TAG, "scanSafDocumentTree failed for $docId", err)
        }
    }

    @JvmStatic
    fun scanAndroidLocalAudio(dirsJson: String): String {
        val ctx = appContext ?: return "[]"
        val dirs = runCatching {
            val arr = JSONArray(dirsJson)
            (0 until arr.length()).mapNotNull { i -> arr.optString(i)?.trim()?.takeIf { it.isNotEmpty() } }
        }.getOrDefault(emptyList())

        val outList = JSONArray()
        val seenIds = HashSet<String>()
        val seenRelKeys = HashSet<String>()
        val albumCache = HashMap<Long, String?>()
        val safCoverCache = HashMap<String, String?>()
        val hasPerm = hasLocalAudioPermission()

        if (dirs.isEmpty()) {
            if (hasPerm) {
                queryMediaStoreAudio(ctx, null, null, outList, seenIds, seenRelKeys, albumCache)
            }
            return outList.toString()
        }

        for (dir in dirs) {
            if (dir.startsWith("content://")) {
                val treeUri = runCatching { Uri.parse(dir) }.getOrNull() ?: continue
                val treeDocId = runCatching { DocumentsContract.getTreeDocumentId(treeUri) }.getOrNull() ?: continue
                if (treeDocId.startsWith("primary:") && hasPerm && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    val rel = treeDocId.removePrefix("primary:").trim('/')
                    if (rel.isEmpty()) {
                        queryMediaStoreAudio(ctx, null, null, outList, seenIds, seenRelKeys, albumCache)
                    } else {
                        queryMediaStoreAudio(
                            ctx,
                            "${MediaStore.Audio.Media.RELATIVE_PATH} LIKE ?",
                            arrayOf("$rel/%"),
                            outList,
                            seenIds,
                            seenRelKeys,
                            albumCache
                        )
                    }
                }
                scanSafDocumentTree(
                    ctx,
                    treeUri,
                    treeDocId,
                    0,
                    outList,
                    seenIds,
                    seenRelKeys,
                    safCoverCache
                )
            } else if (dir.startsWith("/") && hasPerm) {
                queryMediaStoreAudio(
                    ctx,
                    "${MediaStore.Audio.Media.DATA} LIKE ?",
                    arrayOf("$dir/%"),
                    outList,
                    seenIds,
                    seenRelKeys,
                    albumCache
                )
            }
        }
        return outList.toString()
    }

    @JvmStatic
    fun startGoogleDriveAuth(silentOnly: Boolean) {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnGoogleError("La ventana de SpotMel no está activa para abrir Google.")
            return
        }
        mainHandler.post {
            act.launchGoogleDriveAuth(silentOnly)
        }
    }

    @JvmStatic
    fun isUnmeteredNetwork(): Boolean {
        val ctx = appContext ?: return true
        return runCatching {
            val cm = ctx.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return true
            val net = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(net) ?: return false
            caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
                || caps.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)
                || caps.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET)
        }.getOrDefault(true)
    }

    @JvmStatic
    fun safeEmitMediaAction(action: String) {
        runCatching {
            nativeOnMediaAction(action)
        }.onFailure {
            Log.w(TAG, "nativeOnMediaAction failed: $action", it)
        }
    }

    @JvmStatic
    fun togglePlayPause(ctx: Context) {
        mainHandler.post {
            val player = ensurePlayerOnMain(ctx.applicationContext)
            if (player.isPlaying) player.pause() else player.play()
        }
    }

    @JvmStatic
    fun setWidgetSkin(skin: String) {
        val ctx = appContext ?: return
        SpotMelWidgetProvider.setSkin(ctx, skin)
    }

    @JvmStatic
    fun translateLyricsOnDevice(linesJson: String, targetLang: String): String {
        return SpotMelLyricsTranslator.translateBatch(linesJson, targetLang)
    }

    @JvmStatic
    fun updateWidget(
        title: String,
        artist: String,
        coverUrl: String,
        isPlaying: Boolean,
        isLiked: Boolean
    ) {
        val ctx = appContext ?: return
        runCatching {
            mainHandler.post {
                val player = exoPlayer
                SpotMelWidgetProvider.updateAll(ctx, title, artist, coverUrl, isPlaying, isLiked,
                    player?.currentPosition ?: 0L, player?.duration ?: 0L)
            }
        }.onFailure {
            Log.w(TAG, "updateWidget failed", it)
        }
    }
}
