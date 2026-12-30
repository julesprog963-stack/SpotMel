package com.spotmel.app

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.net.Uri
import android.net.wifi.WifiManager
import android.os.Build
import android.os.Handler
import android.os.PowerManager
import android.util.Base64
import androidx.core.content.ContextCompat
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.datasource.DefaultHttpDataSource
import androidx.media3.datasource.HttpDataSource
import androidx.media3.exoplayer.DefaultLoadControl
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.source.DefaultMediaSourceFactory
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import com.google.common.util.concurrent.ListenableFuture
import java.io.File

internal fun computeEqualPowerCrossfadeGains(progress: Float, baseVolume: Float): Pair<Float, Float> {
    val p = progress.coerceIn(0f, 1f)
    val base = baseVolume.coerceIn(0f, 1f)
    val theta = p * (Math.PI / 2.0)
    val fadeIn = (base * kotlin.math.sin(theta).toFloat()).coerceIn(0f, 1f)
    val fadeOut = (base * kotlin.math.cos(theta).toFloat()).coerceIn(0f, 1f)
    return fadeIn to fadeOut
}

internal class CrossfadeDeckController(
    private val mainHandler: Handler,
    private val contextProvider: () -> Context?,
    private val onAudioEvent: (String, Long, String) -> Unit,
    private val onMediaAction: (String) -> Unit,
    private val onWidgetPosition: (Context, Long, Long) -> Unit
) {
    private val audioEffects = AudioEffectsController()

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
    private var savedVolume = 0.85f
    private var isMuted = false
    private var transitionWakeLock: PowerManager.WakeLock? = null
    private var transitionWifiLock: WifiManager.WifiLock? = null
    private var rustTransitionActive = false
    private var playerBufferingActive = false
    private val wakeSafetyRelease = Runnable {
        rustTransitionActive = false
        playerBufferingActive = false
        releaseTransitionLocksOnMain()
    }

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

    private val positionTicker = object : Runnable {
        override fun run() {
            val player = exoPlayer ?: return
            if (player.isPlaying) {
                onAudioEvent("position", player.currentPosition.coerceAtLeast(0L), "")
                contextProvider()?.let { onWidgetPosition(it, player.currentPosition, player.duration) }
                mainHandler.postDelayed(this, 250L)
            } else if (player.playWhenReady && player.playbackState == Player.STATE_BUFFERING) {
                mainHandler.postDelayed(this, 450L)
            }
        }
    }

    private fun syncTransitionLocksOnMain() {
        val needed = rustTransitionActive || playerBufferingActive
        if (!needed) {
            mainHandler.removeCallbacks(wakeSafetyRelease)
            releaseTransitionLocksOnMain()
            return
        }
        val ctx = contextProvider()?.applicationContext ?: return
        runCatching {
            val wl = transitionWakeLock ?: (ctx.getSystemService(Context.POWER_SERVICE) as? PowerManager)
                ?.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SpotMel:TransitionWakeLock")
                ?.apply { setReferenceCounted(false) }
                ?.also { transitionWakeLock = it }
            if (wl != null && !wl.isHeld) {
                wl.acquire(45_000L)
            }
        }
        runCatching {
            @Suppress("DEPRECATION")
            val mode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                WifiManager.WIFI_MODE_FULL_LOW_LATENCY
            } else {
                WifiManager.WIFI_MODE_FULL_HIGH_PERF
            }
            val wifi = transitionWifiLock ?: (ctx.getSystemService(Context.WIFI_SERVICE) as? WifiManager)
                ?.createWifiLock(mode, "SpotMel:TransitionWifiLock")
                ?.apply { setReferenceCounted(false) }
                ?.also { transitionWifiLock = it }
            if (wifi != null && !wifi.isHeld) {
                wifi.acquire()
            }
        }
        mainHandler.removeCallbacks(wakeSafetyRelease)
        mainHandler.postDelayed(wakeSafetyRelease, 45_000L)
    }

    private fun releaseTransitionLocksOnMain() {
        runCatching {
            transitionWakeLock?.let { if (it.isHeld) it.release() }
        }
        runCatching {
            transitionWifiLock?.let { if (it.isHeld) it.release() }
        }
    }

    fun setTransitionWakeLock(active: Boolean) {
        mainHandler.post {
            rustTransitionActive = active
            syncTransitionLocksOnMain()
        }
    }

    private fun effectiveVolume(): Float =
        if (isMuted) 0f else (savedVolume * duckFactor).coerceIn(0f, 1f)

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
                    onAudioEvent("paused", 0L, "")
                    onAudioEvent("position", player.currentPosition.coerceAtLeast(0L), "")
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
                        onAudioEvent("paused", 1L, "")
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
                    Player.STATE_BUFFERING -> {
                        if (player.playWhenReady) {
                            playerBufferingActive = true
                            syncTransitionLocksOnMain()
                        }
                    }
                    Player.STATE_READY -> {
                        suppressPausedDuringLoad = false
                        playerBufferingActive = false
                        syncTransitionLocksOnMain()
                        val dur = player.duration
                        if (dur > 0 && dur != C.TIME_UNSET) {
                            onAudioEvent("duration", dur, "")
                        }
                        onAudioEvent("position", player.currentPosition.coerceAtLeast(0L), "")
                        if (player.isPlaying || player.playWhenReady) {
                            if (player.isPlaying) {
                                onAudioEvent("paused", 0L, "")
                            }
                            mainHandler.removeCallbacks(positionTicker)
                            mainHandler.post(positionTicker)
                        }
                    }
                    Player.STATE_ENDED -> {
                        suppressPausedDuringLoad = true
                        // Hold CPU/Wi-Fi awake immediately so Rust can resolve the next online track under Doze.
                        playerBufferingActive = true
                        syncTransitionLocksOnMain()
                        mainHandler.removeCallbacks(positionTicker)
                        onAudioEvent("ended", 0L, "")
                    }
                }
            }

            override fun onPositionDiscontinuity(
                oldPosition: Player.PositionInfo,
                newPosition: Player.PositionInfo,
                reason: Int
            ) {
                if (player !== exoPlayer) return
                onAudioEvent("position", newPosition.positionMs.coerceAtLeast(0L), "")
            }

            override fun onAudioSessionIdChanged(audioSessionId: Int) {
                if (player !== exoPlayer) return
                audioEffects.attachToSession(audioSessionId)
            }

            override fun onPlayerError(error: PlaybackException) {
                if (player === pendingCrossfadePlayer) {
                    cancelCrossfadeOnMain(stopOutgoing = true)
                    exoPlayer?.stop()
                } else if (player !== exoPlayer) {
                    return
                }
                suppressPausedDuringLoad = false
                playerBufferingActive = false
                syncTransitionLocksOnMain()
                mainHandler.removeCallbacks(positionTicker)
                val cause = error.cause
                val detail = if (cause is HttpDataSource.InvalidResponseCodeException) {
                    "${error.message ?: "Source error"} (HTTP ${cause.responseCode})"
                } else {
                    error.message ?: "ExoPlayer error"
                }
                onAudioEvent("error", 0L, detail)
            }
        })
        return player
    }

    private fun ensurePlayerOnMain(context: Context): ExoPlayer {
        exoPlayer?.let { return it }
        val player = buildExoPlayer(context)
        exoPlayer = player
        audioEffects.attachToSession(player.audioSessionId)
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

        audioEffects.attachToSession(incoming.audioSessionId)
        SpotMelPlaybackService.refreshMediaSessionPlayer()

        val dur = incoming.duration
        if (dur > 0 && dur != C.TIME_UNSET) {
            onAudioEvent("duration", dur, "")
        }
        onAudioEvent("position", incoming.currentPosition.coerceAtLeast(0L), "")
        onAudioEvent("paused", 0L, "")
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

    fun mediaSessionPlayer(context: Context): Player {
        val ctx = contextProvider() ?: context.applicationContext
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
                onMediaAction("next")
            }

            override fun seekToNextMediaItem() {
                onMediaAction("next")
            }

            override fun seekToPrevious() {
                if (currentPosition > 4000L) {
                    seekTo(0L)
                } else {
                    onMediaAction("prev")
                }
            }

            override fun seekToPreviousMediaItem() {
                if (currentPosition > 4000L) {
                    seekTo(0L)
                } else {
                    onMediaAction("prev")
                }
            }
        }
    }

    fun loadTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String,
        startPositionMs: Long
    ) {
        val ctx = contextProvider() ?: return
        mainHandler.post {
            cancelCrossfadeOnMain(stopOutgoing = true)
            mainHandler.removeCallbacks(positionTicker)
            suppressPausedDuringLoad = true
            playerBufferingActive = true
            syncTransitionLocksOnMain()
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

    fun crossfadeToTrack(
        url: String,
        title: String,
        artist: String,
        album: String,
        artworkUrl: String,
        fadeMs: Long
    ) {
        val ctx = contextProvider() ?: return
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

    fun setPaused(paused: Boolean) {
        mainHandler.post {
            val player = exoPlayer ?: return@post
            if (paused) {
                pausedByTransientFocus = false
                suppressPausedDuringLoad = false
                playerBufferingActive = false
                rustTransitionActive = false
                syncTransitionLocksOnMain()
                player.pause()
                fadingOutPlayer?.pause()
                pendingCrossfadePlayer?.playWhenReady = false
            } else {
                contextProvider()?.let { requestAudioFocusIfNeeded(it) }
                player.play()
                if (isCrossfading) fadingOutPlayer?.play()
                pendingCrossfadePlayer?.playWhenReady = true
            }
        }
    }

    fun stop() {
        mainHandler.post {
            suppressPausedDuringLoad = true
            mainHandler.removeCallbacks(positionTicker)
            cancelCrossfadeOnMain(stopOutgoing = true)
            exoPlayer?.stop()
            secondaryPlayer?.stop()
            playerBufferingActive = false
            // Keep AudioFocus & WakeLock while Rust is actively resolving the next track in a skip/EOF transition.
            if (!rustTransitionActive) {
                contextProvider()?.let { abandonAudioFocus(it) }
            }
            syncTransitionLocksOnMain()
        }
    }

    fun seekMs(positionMs: Long) {
        mainHandler.post {
            val player = exoPlayer ?: return@post
            val target = positionMs.coerceAtLeast(0L)
            player.seekTo(target)
            onAudioEvent("position", target, "")
            if (player.isPlaying || player.playWhenReady) {
                mainHandler.removeCallbacks(positionTicker)
                mainHandler.post(positionTicker)
            }
        }
    }

    fun setVolume(volumePercent: Int) {
        val clamped = (volumePercent.coerceIn(0, 100)) / 100f
        savedVolume = clamped
        mainHandler.post {
            if (!isCrossfading) {
                exoPlayer?.volume = effectiveVolume()
            }
        }
    }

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

    fun applyAudioEffects(bandsDb: FloatArray, normalize: Boolean) {
        val snapshot = bandsDb.copyOf()
        mainHandler.post {
            audioEffects.applyOnMain(snapshot, normalize)
        }
    }

    fun togglePlayPause(ctx: Context) {
        mainHandler.post {
            val player = ensurePlayerOnMain(ctx.applicationContext)
            if (player.isPlaying) player.pause() else player.play()
        }
    }

    fun currentPositionAndDurationOnMain(): Pair<Long, Long> {
        val player = exoPlayer
        return (player?.currentPosition ?: 0L) to (player?.duration ?: 0L)
    }
}
