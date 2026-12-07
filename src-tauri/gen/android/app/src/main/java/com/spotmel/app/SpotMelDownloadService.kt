package com.spotmel.app

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat

class SpotMelDownloadService : Service() {
    private var wakeLock: PowerManager.WakeLock? = null
    private var inForeground = false

    override fun onCreate() {
        super.onCreate()
        ensureChannel()
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        ensureChannel()
        val action = intent?.action ?: ACTION_UPDATE
        val completed = intent?.getIntExtra(EXTRA_COMPLETED, 0) ?: 0
        val total = intent?.getIntExtra(EXTRA_TOTAL, 0) ?: 0
        val title = intent?.getStringExtra(EXTRA_TITLE).orEmpty()
        val pct = (intent?.getIntExtra(EXTRA_PCT, 0) ?: 0).coerceIn(0, 100)

        if (action == ACTION_STOP) {
            releaseWakeLock()
            if (inForeground) {
                ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
                inForeground = false
            }
            val nm = getSystemService(NotificationManager::class.java)
            nm?.cancel(NOTIF_ID)
            if (completed > 0) {
                val doneNotif = NotificationCompat.Builder(this, CHANNEL_ID)
                    .setSmallIcon(android.R.drawable.stat_sys_download_done)
                    .setContentTitle("Descargas completadas")
                    .setContentText(
                        if (completed == 1) "1 canción lista para escuchar sin internet"
                        else "$completed canciones listas para escuchar sin internet"
                    )
                    .setContentIntent(openAppPendingIntent())
                    .setAutoCancel(true)
                    .setOnlyAlertOnce(true)
                    .setPriority(NotificationCompat.PRIORITY_LOW)
                    .build()
                nm?.notify(DONE_NOTIF_ID, doneNotif)
            }
            stopSelf()
            return START_NOT_STICKY
        }

        acquireWakeLock()
        val notif = buildProgressNotification(completed, total, title, pct)
        if (!inForeground) {
            val fgsType = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            } else {
                0
            }
            ServiceCompat.startForeground(this, NOTIF_ID, notif, fgsType)
            inForeground = true
        } else {
            val nm = getSystemService(NotificationManager::class.java)
            nm?.notify(NOTIF_ID, notif)
        }
        return START_STICKY
    }

    override fun onDestroy() {
        releaseWakeLock()
        inForeground = false
        super.onDestroy()
    }

    private fun acquireWakeLock() {
        if (wakeLock?.isHeld == true) return
        runCatching {
            val pm = getSystemService(Context.POWER_SERVICE) as? PowerManager ?: return
            wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "SpotMel:DownloadWakeLock").apply {
                setReferenceCounted(false)
                acquire(60 * 60 * 1000L) // max 60 min safety timeout
            }
        }
    }

    private fun releaseWakeLock() {
        runCatching {
            if (wakeLock?.isHeld == true) {
                wakeLock?.release()
            }
        }
        wakeLock = null
    }

    private fun openAppPendingIntent(): PendingIntent {
        val intent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        return PendingIntent.getActivity(
            this,
            202,
            intent,
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE
        )
    }

    private fun buildProgressNotification(
        completed: Int,
        total: Int,
        currentTitle: String,
        pct: Int
    ): Notification {
        val safeTotal = total.coerceAtLeast(1)
        val header = "Descargando $completed/$safeTotal"
        val body = if (currentTitle.isNotBlank()) currentTitle else "Preparando pistas..."
        return NotificationCompat.Builder(this, CHANNEL_ID)
            .setSmallIcon(android.R.drawable.stat_sys_download)
            .setContentTitle(header)
            .setContentText(body)
            .setSubText("$pct%")
            .setProgress(100, pct, total <= 0)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_PROGRESS)
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
            .setPriority(NotificationCompat.PRIORITY_LOW)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            .setContentIntent(openAppPendingIntent())
            .build()
    }

    private fun ensureChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val nm = getSystemService(NotificationManager::class.java) ?: return
            if (nm.getNotificationChannel(CHANNEL_ID) == null) {
                val channel = NotificationChannel(
                    CHANNEL_ID,
                    "Descargas SpotMel",
                    NotificationManager.IMPORTANCE_LOW
                ).apply {
                    description = "Progreso de descargas offline de SpotMel"
                    setShowBadge(false)
                    enableVibration(false)
                    setSound(null, null)
                }
                nm.createNotificationChannel(channel)
            }
        }
    }

    companion object {
        const val CHANNEL_ID = "spotmel_downloads"
        const val NOTIF_ID = 43892
        const val DONE_NOTIF_ID = 43893
        const val ACTION_UPDATE = "com.spotmel.app.DL_UPDATE"
        const val ACTION_STOP = "com.spotmel.app.DL_STOP"
        const val EXTRA_COMPLETED = "completed"
        const val EXTRA_TOTAL = "total"
        const val EXTRA_TITLE = "title"
        const val EXTRA_PCT = "pct"
    }
}
