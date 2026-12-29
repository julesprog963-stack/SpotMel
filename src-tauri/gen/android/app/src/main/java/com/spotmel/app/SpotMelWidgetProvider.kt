package com.spotmel.app

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.Base64
import android.widget.RemoteViews
import java.io.ByteArrayOutputStream
import java.io.InputStream
import java.net.InetAddress
import java.net.URL
import java.net.UnknownHostException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import okhttp3.Dns
import okhttp3.OkHttpClient
import okhttp3.Request

class SpotMelWidgetProvider : AppWidgetProvider() {

    override fun onUpdate(
        context: Context,
        appWidgetManager: AppWidgetManager,
        appWidgetIds: IntArray
    ) {
        val state = loadState(context)
        for (id in appWidgetIds) {
            appWidgetManager.updateAppWidget(id, buildViews(context, state, cachedBitmapFor(state.coverUrl)))
        }
        if (state.coverUrl.isNotEmpty() && cachedBitmapFor(state.coverUrl) == null) {
            fetchCoverAsync(context.applicationContext, state.coverUrl)
        }
    }

    override fun onReceive(context: Context, intent: Intent) {
        super.onReceive(context, intent)
        when (intent.action) {
            ACTION_PLAY_PAUSE -> SpotMelAudioBridge.togglePlayPause(context.applicationContext)
            ACTION_NEXT -> SpotMelAudioBridge.safeEmitMediaAction("next")
            ACTION_PREV -> SpotMelAudioBridge.safeEmitMediaAction("prev")
            ACTION_TOGGLE_LIKE -> SpotMelAudioBridge.safeEmitMediaAction("toggle_like")
        }
    }

    companion object {
        private const val PREFS_NAME = "spotmel_widget"
        private const val ACTION_PLAY_PAUSE = "com.spotmel.app.WIDGET_PLAY_PAUSE"
        private const val ACTION_NEXT = "com.spotmel.app.WIDGET_NEXT"
        private const val ACTION_PREV = "com.spotmel.app.WIDGET_PREV"
        private const val ACTION_TOGGLE_LIKE = "com.spotmel.app.WIDGET_TOGGLE_LIKE"

        private val coverExecutor = Executors.newSingleThreadExecutor()

        @Volatile
        private var cachedUrl: String = ""

        @Volatile
        private var cachedBitmap: Bitmap? = null

        data class WidgetState(
            val title: String,
            val artist: String,
            val coverUrl: String,
            val isPlaying: Boolean,
            val isLiked: Boolean,
            val skin: String,
            val progress: Int
        )

        private fun cachedBitmapFor(url: String): Bitmap? =
            if (url.isNotEmpty() && url == cachedUrl) cachedBitmap else null

        private fun loadState(ctx: Context): WidgetState {
            val prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            return WidgetState(
                title = prefs.getString("title", "SpotMel") ?: "SpotMel",
                artist = prefs.getString("artist", "") ?: "",
                coverUrl = prefs.getString("coverUrl", "") ?: "",
                isPlaying = prefs.getBoolean("isPlaying", false),
                isLiked = prefs.getBoolean("isLiked", false),
                skin = prefs.getString("skin", "walkman") ?: "walkman",
                progress = prefs.getInt("progress", 0)
            )
        }

        private val renderer = Executors.newSingleThreadExecutor()
        @Volatile private var lastStep = -1

        fun setSkin(ctx: Context, skin: String) {
            val prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            if (prefs.getString("skin", "") == skin) return
            prefs.edit().putString("skin", skin).apply()
            refresh(ctx)
        }

        private fun percent(ms: Long, total: Long) =
            if (total > 0) (ms * 100 / total).coerceIn(0, 100).toInt() else 0

        fun position(ctx: Context, ms: Long, total: Long) {
            val step = percent(ms, total) / 2
            if (lastStep == step) return
            lastStep = step
            val prefs = ctx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            if (!prefs.getBoolean("isPlaying", false)) return
            prefs.edit().putInt("progress", step * 2).apply()
            refresh(ctx)
        }

        private fun refresh(ctx: Context) {
            renderer.execute {
                val state = loadState(ctx)
                runCatching { pushToManager(ctx, state, cachedBitmapFor(state.coverUrl)) }
                    .onFailure { android.util.Log.w("SpotMelWidget", "Cannot refresh", it) }
            }
        }

        fun updateAll(
            ctx: Context,
            title: String,
            artist: String,
            coverUrl: String,
            isPlaying: Boolean,
            isLiked: Boolean,
            ms: Long,
            total: Long
        ) {
            val appCtx = ctx.applicationContext
            appCtx.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                .edit()
                .putString("title", title)
                .putString("artist", artist)
                .putString("coverUrl", coverUrl)
                .putBoolean("isPlaying", isPlaying)
                .putBoolean("isLiked", isLiked)
                .putInt("progress", if (artist.isBlank() && title == "SpotMel") 0 else percent(ms, total))
                .apply()

            refresh(appCtx)
        }

        // Progress and cover refreshes must not restart a long title.
        private var previousTitle: Pair<String, String>? = null
        private var previousIds = emptySet<Int>()
        private var lastSent: WidgetState? = null
        private var lastCover: Bitmap? = null

        private fun pushToManager(ctx: Context, state: WidgetState, cover: Bitmap?) {
            val mgr = AppWidgetManager.getInstance(ctx) ?: return
            val ids = mgr.getAppWidgetIds(ComponentName(ctx, SpotMelWidgetProvider::class.java))
            if (ids.isEmpty()) return
            if (cover == null && state.coverUrl.isNotEmpty()) fetchCoverAsync(ctx, state.coverUrl)
            val key = state.skin to state.title
            val sameLayout = previousTitle == key && previousIds == ids.toSet()
            val previous = lastSent
            val progressOnly = sameLayout && previous != null && lastCover === cover &&
                previous.copy(progress = state.progress) == state
            if (progressOnly && WidgetFace.hasScrollingTitle(ctx, state.skin, state.title)) {
                // Skipping progress-only updates keeps One UI from resetting ViewFlipper
                lastSent = state
                return
            }
            if (sameLayout) {
                mgr.partiallyUpdateAppWidget(ids, faceViews(ctx, state, cover))
            } else {
                mgr.updateAppWidget(ids, buildViews(ctx, state, cover))
                previousTitle = key
                previousIds = ids.toSet()
            }
            lastSent = state
            lastCover = cover
        }

        private val pending = java.util.concurrent.ConcurrentHashMap.newKeySet<String>()

        private const val MAX_COVER_BYTES = 2 * 1024 * 1024
        private val ALLOWED_COVER_DATA_PREFIXES = listOf(
            "data:image/png;base64,",
            "data:image/jpeg;base64,",
            "data:image/webp;base64,",
            "data:image/gif;base64,"
        )

        internal fun isPublicRoutableAddress(addr: InetAddress): Boolean {
            if (addr.isLoopbackAddress || addr.isAnyLocalAddress || addr.isLinkLocalAddress ||
                addr.isSiteLocalAddress || addr.isMulticastAddress
            ) {
                return false
            }
            val raw = addr.address
            if (raw.size == 4) {
                val b0 = raw[0].toInt() and 0xFF
                val b1 = raw[1].toInt() and 0xFF
                // Block 0.0.0.0/8, CGNAT 100.64.0.0/10, benchmark 198.18.0.0/15, reserved 240.0.0.0/4
                if (b0 == 0 || (b0 == 100 && b1 in 64..127) || (b0 == 198 && b1 in 18..19) || b0 >= 240) {
                    return false
                }
            } else if (raw.size == 16) {
                val b0 = raw[0].toInt() and 0xFF
                // Block IPv6 ULA fc00::/7
                if ((b0 and 0xFE) == 0xFC) return false
            }
            return true
        }

        // Resolve and validate once at connect time to prevent DNS rebinding (no TOCTOU window).
        private val pinnedPublicDns = object : Dns {
            override fun lookup(hostname: String): List<InetAddress> {
                val host = hostname.lowercase()
                if (host.isEmpty() || host == "localhost" || host.endsWith(".local")) {
                    throw UnknownHostException("Blocked host: $hostname")
                }
                val addrs = InetAddress.getAllByName(hostname).toList()
                if (addrs.isEmpty() || addrs.any { !isPublicRoutableAddress(it) }) {
                    throw UnknownHostException("Blocked non-public address for $hostname")
                }
                return addrs
            }
        }

        private val coverHttpClient: OkHttpClient by lazy {
            OkHttpClient.Builder()
                .dns(pinnedPublicDns)
                .followRedirects(false)
                .followSslRedirects(false)
                .connectTimeout(6, TimeUnit.SECONDS)
                .readTimeout(6, TimeUnit.SECONDS)
                .build()
        }

        internal fun isSafePublicHttpsUrl(raw: String): URL? {
            return runCatching {
                val parsed = URL(raw)
                if (!parsed.protocol.equals("https", ignoreCase = true)) return null
                if (parsed.port != -1 && parsed.port != 443) return null
                if (!parsed.userInfo.isNullOrEmpty()) return null
                val host = parsed.host?.lowercase().orEmpty()
                if (host.isEmpty() || host == "localhost" || host.endsWith(".local")) return null
                parsed
            }.getOrNull()
        }

        private fun readBoundedBytes(stream: InputStream, maxBytes: Int): ByteArray? {
            val out = ByteArrayOutputStream()
            val buf = ByteArray(8192)
            var total = 0
            while (true) {
                val n = stream.read(buf)
                if (n <= 0) break
                total += n
                if (total > maxBytes) return null
                out.write(buf, 0, n)
            }
            return out.toByteArray()
        }

        private fun fetchCoverAsync(ctx: Context, coverUrl: String) {
            if (!pending.add(coverUrl)) return
            coverExecutor.execute {
                if (loadState(ctx).coverUrl != coverUrl) {
                    pending.remove(coverUrl)
                    return@execute
                }
                val bmp = runCatching {
                    when {
                        ALLOWED_COVER_DATA_PREFIXES.any { coverUrl.startsWith(it, ignoreCase = true) } -> {
                            val b64 = coverUrl.substringAfter("base64,", "")
                            // Reject oversized base64 payload before decoding (~4/3 expansion + line-wrap slack)
                            if (b64.isEmpty() || b64.length > (MAX_COVER_BYTES * 4) / 3 + 65536) null else {
                                val bytes = Base64.decode(b64, Base64.DEFAULT)
                                if (bytes.size > MAX_COVER_BYTES) null else decodeScaled(bytes)
                            }
                        }
                        coverUrl.startsWith("https://", ignoreCase = true) -> {
                            val url = isSafePublicHttpsUrl(coverUrl) ?: return@runCatching null
                            val req = Request.Builder().url(url).get().build()
                            coverHttpClient.newCall(req).execute().use { resp ->
                                val ct = resp.header("Content-Type")?.lowercase().orEmpty()
                                val body = resp.body
                                if (!resp.isSuccessful || body == null || !ct.startsWith("image/") || ct.contains("svg")) {
                                    null
                                } else {
                                    body.byteStream().use { stream ->
                                        val bytes = readBoundedBytes(stream, MAX_COVER_BYTES) ?: return@use null
                                        decodeScaled(bytes)
                                    }
                                }
                            }
                        }
                        else -> null
                    }
                }.getOrNull()

                pending.remove(coverUrl)
                if (bmp != null) {
                    cachedUrl = coverUrl
                    cachedBitmap = bmp
                    val latest = loadState(ctx)
                    if (latest.coverUrl == coverUrl) {
                        refresh(ctx)
                    }
                }
            }
        }

        private fun decodeScaled(bytes: ByteArray): Bitmap? {
            if (bytes.isEmpty() || bytes.size > MAX_COVER_BYTES) return null
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
            var sample = 1
            while (bounds.outWidth / sample > 320 || bounds.outHeight / sample > 320) {
                sample *= 2
            }
            val opts = BitmapFactory.Options().apply { inSampleSize = sample }
            val raw = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, opts) ?: return null
            return if (raw.width > 160 || raw.height > 160) {
                val scaled = Bitmap.createScaledBitmap(raw, 160, 160, true)
                if (scaled !== raw) raw.recycle()
                scaled
            } else {
                raw
            }
        }

        private fun actionPendingIntent(ctx: Context, action: String, reqCode: Int): PendingIntent {
            val intent = Intent(ctx, SpotMelWidgetProvider::class.java).apply {
                this.action = action
                setPackage(ctx.packageName)
            }
            return PendingIntent.getBroadcast(
                ctx,
                reqCode,
                intent,
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
        }

        private fun layoutFor(skin: String): Int = when (skin) {
            "walkman" -> R.layout.spotmel_widget_usb
            "cassette" -> R.layout.spotmel_widget_tape
            "gameboy" -> R.layout.spotmel_widget_dmg
            else -> R.layout.spotmel_widget
        }

        private fun faceViews(ctx: Context, state: WidgetState, cover: Bitmap?): RemoteViews {
            val views = RemoteViews(ctx.packageName, layoutFor(state.skin))
            views.setImageViewBitmap(R.id.widget_face, WidgetFace.render(ctx, state, cover))
            views.setContentDescription(R.id.widget_btn_open, state.title + " · " + state.artist)
            views.setContentDescription(R.id.widget_btn_play, if (state.isPlaying) "Pausar" else "Reproducir")
            views.setContentDescription(R.id.widget_btn_like, if (state.isLiked) "Quitar de favoritos" else "Me gusta")

            return views
        }

        private fun buildViews(ctx: Context, state: WidgetState, cover: Bitmap?): RemoteViews {
            val views = faceViews(ctx, state, cover)
            WidgetFace.addTitle(ctx, views, state.skin, state.title)
            val openIntent = PendingIntent.getActivity(
                ctx,
                100,
                Intent(ctx, MainActivity::class.java).apply {
                    flags = Intent.FLAG_ACTIVITY_SINGLE_TOP
                },
                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
            )
            views.setOnClickPendingIntent(R.id.widget_btn_open, openIntent)
            views.setOnClickPendingIntent(R.id.widget_btn_open_top, openIntent)
            views.setOnClickPendingIntent(R.id.widget_btn_open_bot, openIntent)
            views.setOnClickPendingIntent(R.id.widget_btn_play, actionPendingIntent(ctx, ACTION_PLAY_PAUSE, 101))
            views.setOnClickPendingIntent(R.id.widget_btn_prev, actionPendingIntent(ctx, ACTION_PREV, 102))
            views.setOnClickPendingIntent(R.id.widget_btn_next, actionPendingIntent(ctx, ACTION_NEXT, 103))
            views.setOnClickPendingIntent(R.id.widget_btn_like, actionPendingIntent(ctx, ACTION_TOGGLE_LIKE, 104))
            return views
        }
    }
}
