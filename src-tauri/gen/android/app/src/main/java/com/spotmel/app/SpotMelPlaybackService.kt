package com.spotmel.app

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Intent
import android.os.Build
import androidx.annotation.OptIn
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.session.DefaultMediaNotificationProvider
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService

@OptIn(UnstableApi::class)
class SpotMelPlaybackService : MediaSessionService() {
    private var mediaSession: MediaSession? = null

    override fun onCreate() {
        super.onCreate()
        instance = this
        ensureNotificationChannel()

        setMediaNotificationProvider(
            DefaultMediaNotificationProvider.Builder(this)
                .setChannelId(CHANNEL_ID)
                .setNotificationId(NOTIFICATION_ID)
                .build()
                .apply {
                    setSmallIcon(android.R.drawable.ic_media_play)
                }
        )

        val openAppIntent = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).apply {
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )

        val player = SpotMelAudioBridge.mediaSessionPlayer(applicationContext)
        mediaSession = MediaSession.Builder(this, player)
            .setSessionActivity(openAppIntent)
            .setCallback(object : MediaSession.Callback {
                override fun onConnect(
                    session: MediaSession,
                    controller: MediaSession.ControllerInfo
                ): MediaSession.ConnectionResult {
                    val pkg = controller.packageName
                    val trusted = pkg == packageName ||
                        (controller.isTrusted && (
                            pkg == "com.android.systemui" ||
                            pkg == "android" ||
                            pkg == "com.android.bluetooth" ||
                            pkg == "com.google.android.bluetooth" ||
                            pkg == "com.google.android.projection.gearhead" ||
                            pkg == "com.google.android.wearable.app" ||
                            pkg == "com.samsung.android.app.aodservice" ||
                            pkg == "com.samsung.android.honeyboard"
                        ))
                    val base = super.onConnect(session, controller)
                    if (trusted) return base
                    // Untrusted co-installed apps cannot replace queue/media items.
                    val restrictedPlayer = base.availablePlayerCommands.buildUpon()
                        .remove(Player.COMMAND_SET_MEDIA_ITEM)
                        .remove(Player.COMMAND_CHANGE_MEDIA_ITEMS)
                        .remove(Player.COMMAND_SET_VIDEO_SURFACE)
                        .build()
                    return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                        .setAvailableSessionCommands(base.availableSessionCommands)
                        .setAvailablePlayerCommands(restrictedPlayer)
                        .build()
                }
            })
            .build()
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? {
        return mediaSession
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        if (instance === this) instance = null
        mediaSession?.release()
        mediaSession = null
        super.onDestroy()
    }

    private fun ensureNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java) ?: return
            if (nm.getNotificationChannel(CHANNEL_ID) == null) {
                val channel = NotificationChannel(
                    CHANNEL_ID,
                    "Reproducción SpotMel",
                    NotificationManager.IMPORTANCE_LOW
                ).apply {
                    description = "Controles multimedia de SpotMel"
                    setShowBadge(false)
                }
                nm.createNotificationChannel(channel)
            }
        }
    }

    companion object {
        private const val CHANNEL_ID = "spotmel_playback"
        private const val NOTIFICATION_ID = 43891

        @Volatile
        private var instance: SpotMelPlaybackService? = null

        fun refreshMediaSessionPlayer() {
            val svc = instance ?: return
            val session = svc.mediaSession ?: return
            session.player = SpotMelAudioBridge.mediaSessionPlayer(svc.applicationContext)
        }
    }
}
