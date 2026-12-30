package com.spotmel.app

import android.content.Context
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.media3.common.Player
import java.lang.ref.WeakReference

/**
 * Thin JNI facade preserving every `@JvmStatic` and `external fun native*` signature
 * expected by Rust (`src-tauri/src/audio/android.rs`) and Android components.
 * Core responsibilities live in dedicated helpers:
 * - [CrossfadeDeckController] (dual-deck ExoPlayer, AudioFocus, MediaSession)
 * - [ChunkedGoogDataSource] (bounded Range requests for googlevideo.com)
 * - [AudioEffectsController] (Equalizer & LoudnessEnhancer)
 * - [NewPipeExtractorBridge] (YouTube stream URL extraction)
 * - [AndroidLocalAudioScanner] (MediaStore + SAF local library scanning)
 * - [AndroidPlatformBridge] (auth WebViews, cookies, sharing, intents, network)
 */
object SpotMelAudioBridge {
    private const val TAG = "SpotMelAudioBridge"

    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var hostActivityRef: WeakReference<MainActivity>? = null

    private val mainHandler = Handler(Looper.getMainLooper())

    private val deckController = CrossfadeDeckController(
        mainHandler = mainHandler,
        contextProvider = { appContext },
        onAudioEvent = { kind, num, text -> safeEmitEvent(kind, num, text) },
        onMediaAction = { action -> safeEmitMediaAction(action) },
        onWidgetPosition = { ctx, pos, dur -> SpotMelWidgetProvider.position(ctx, pos, dur) }
    )

    // -----------------------------------------------------------------------
    // Native JNI callbacks (implemented in src-tauri/src/audio/android.rs)
    // -----------------------------------------------------------------------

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

    external fun nativeOnGoogleToken(token: String)
    external fun nativeOnGoogleError(error: String)
    external fun nativeOnLocalAudioPermission(granted: Boolean)
    external fun nativeOnLocalDirPicked(uri: String)

    // -----------------------------------------------------------------------
    // Lifecycle & host activity
    // -----------------------------------------------------------------------

    @JvmStatic
    fun initialize(context: Context) {
        appContext = context.applicationContext
        NewPipeExtractorBridge.ensureInitialized()
        try {
            nativeInit()
        } catch (t: Throwable) {
            Log.e(TAG, "nativeInit error", t)
        }
    }

    @JvmStatic
    fun setHostActivity(activity: MainActivity) {
        hostActivityRef = WeakReference(activity)
    }

    @JvmStatic
    fun setForeground(foreground: Boolean) {
        runCatching { nativeSetForeground(foreground) }
    }

    private fun safeEmitEvent(kind: String, num: Long, text: String) {
        try {
            nativeOnAudioEvent(kind, num, text)
        } catch (t: Throwable) {
            Log.w(TAG, "nativeOnAudioEvent failed: $kind", t)
        }
    }

    @JvmStatic
    fun safeEmitMediaAction(action: String) {
        runCatching {
            nativeOnMediaAction(action)
        }.onFailure {
            Log.w(TAG, "nativeOnMediaAction failed: $action", it)
        }
    }

    // -----------------------------------------------------------------------
    // Dual-deck playback, MediaSession, EQ & stream extraction
    // -----------------------------------------------------------------------

    fun mediaSessionPlayer(context: Context): Player =
        deckController.mediaSessionPlayer(context)

    @JvmStatic
    fun extractAudioUrl(videoId: String, quality: String): String =
        NewPipeExtractorBridge.extractAudioUrl(videoId, quality)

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

    @JvmStatic
    fun loadTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String,
        startPositionMs: Long
    ) {
        deckController.loadTrack(url, title, artist, album, artworkUrl, startPositionMs)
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
        deckController.crossfadeToTrack(url, title, artist, album, artworkUrl, fadeMs)
    }

    @JvmStatic
    fun setPaused(paused: Boolean) = deckController.setPaused(paused)

    @JvmStatic
    fun stop() = deckController.stop()

    @JvmStatic
    fun seekMs(positionMs: Long) = deckController.seekMs(positionMs)

    @JvmStatic
    fun setVolume(volumePercent: Int) = deckController.setVolume(volumePercent)

    @JvmStatic
    fun setMuted(muted: Boolean) = deckController.setMuted(muted)

    @JvmStatic
    fun setTransitionWakeLock(active: Boolean) = deckController.setTransitionWakeLock(active)

    @JvmStatic
    fun applyAudioEffects(bandsDb: FloatArray, normalize: Boolean) =
        deckController.applyAudioEffects(bandsDb, normalize)

    @JvmStatic
    fun togglePlayPause(ctx: Context) = deckController.togglePlayPause(ctx)

    // -----------------------------------------------------------------------
    // Platform intents, auth, cookies, sharing, downloads & network
    // -----------------------------------------------------------------------

    @JvmStatic
    fun openSpotifyLogin() {
        appContext?.let { AndroidPlatformBridge.openSpotifyLogin(it) }
    }

    @JvmStatic
    fun openYtMusicLogin() {
        appContext?.let { AndroidPlatformBridge.openYtMusicLogin(it) }
    }

    @JvmStatic
    fun clearSpotifyCookies() = AndroidPlatformBridge.clearSpotifyCookies(mainHandler)

    @JvmStatic
    fun clearYtMusicCookies() = AndroidPlatformBridge.clearYtMusicCookies(mainHandler)

    @JvmStatic
    fun openExternalUrl(url: String) {
        appContext?.let { AndroidPlatformBridge.openExternalUrl(it, url) }
    }

    @JvmStatic
    fun shareText(title: String, text: String): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.shareText(ctx, title, text)
    }

    @JvmStatic
    fun shareImageBase64(title: String, text: String, pngBase64: String): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.shareImageBase64(ctx, title, text, pngBase64)
    }

    @JvmStatic
    fun areSpotifyLinksEnabled(): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.areSpotifyLinksEnabled(ctx)
    }

    @JvmStatic
    fun openDefaultLinkSettings(): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.openDefaultLinkSettings(ctx)
    }

    @JvmStatic
    fun openInSpotify(url: String): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.openInSpotify(ctx, url)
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
        AndroidPlatformBridge.updateDownloadNotification(
            ctx, active, completed, total, currentTitle, progressPct
        )
    }

    @JvmStatic
    fun isUnmeteredNetwork(): Boolean {
        val ctx = appContext ?: return true
        return AndroidPlatformBridge.isUnmeteredNetwork(ctx)
    }

    // -----------------------------------------------------------------------
    // Local audio permissions, folder picker, MediaStore/SAF & Google Drive
    // -----------------------------------------------------------------------

    @JvmStatic
    fun hasLocalAudioPermission(): Boolean {
        val ctx = appContext ?: return false
        return AndroidPlatformBridge.hasLocalAudioPermission(ctx)
    }

    @JvmStatic
    fun requestLocalAudioPermission() {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnLocalAudioPermission(hasLocalAudioPermission())
            return
        }
        mainHandler.post { act.requestLocalAudioPermission() }
    }

    @JvmStatic
    fun pickLocalMusicFolder() {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnLocalDirPicked("")
            return
        }
        mainHandler.post { act.launchLocalFolderPicker() }
    }

    @JvmStatic
    fun scanAndroidLocalAudio(dirsJson: String): String {
        val ctx = appContext ?: return "[]"
        return AndroidLocalAudioScanner.scan(ctx, dirsJson, hasLocalAudioPermission())
    }

    @JvmStatic
    fun startGoogleDriveAuth(silentOnly: Boolean) {
        val act = hostActivityRef?.get()
        if (act == null || act.isFinishing || act.isDestroyed) {
            nativeOnGoogleError("La ventana de SpotMel no está activa para abrir Google.")
            return
        }
        mainHandler.post { act.launchGoogleDriveAuth(silentOnly) }
    }

    // -----------------------------------------------------------------------
    // Widgets & on-device lyrics translation
    // -----------------------------------------------------------------------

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
                val (pos, dur) = deckController.currentPositionAndDurationOnMain()
                SpotMelWidgetProvider.updateAll(
                    ctx, title, artist, coverUrl, isPlaying, isLiked, pos, dur
                )
            }
        }.onFailure {
            Log.w(TAG, "updateWidget failed", it)
        }
    }
}
