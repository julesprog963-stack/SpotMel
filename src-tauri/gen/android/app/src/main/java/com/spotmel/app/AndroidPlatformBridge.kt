package com.spotmel.app

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.provider.Settings
import android.util.Base64
import android.util.Log
import android.webkit.CookieManager
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import java.io.File
import java.net.URI

internal enum class SpotifyUrlKind { INVALID, HTTPS_OPEN_SPOTIFY, SPOTIFY_SCHEME }

internal fun classifyOpenInSpotifyUrl(url: String): SpotifyUrlKind {
    val trimmed = url.trim()
    if (trimmed.isEmpty() || trimmed.length > 512 || trimmed.any { it.isISOControl() || it.isWhitespace() || it == '\\' }) {
        return SpotifyUrlKind.INVALID
    }
    val parsed = runCatching { URI(trimmed) }.getOrNull() ?: return SpotifyUrlKind.INVALID
    val scheme = parsed.scheme?.lowercase() ?: return SpotifyUrlKind.INVALID
    if (scheme == "spotify") return SpotifyUrlKind.SPOTIFY_SCHEME
    val host = parsed.host?.lowercase()
    val isSpotifyHttps = scheme == "https" &&
        host == "open.spotify.com" &&
        parsed.port == -1 &&
        parsed.rawUserInfo.isNullOrEmpty()
    return if (isSpotifyHttps) SpotifyUrlKind.HTTPS_OPEN_SPOTIFY else SpotifyUrlKind.INVALID
}

internal fun isAllowedExternalWebUrl(url: String): Boolean {
    val trimmed = url.trim()
    if (trimmed.isEmpty() || trimmed.any { it.isISOControl() }) return false
    val parsed = runCatching { URI(trimmed) }.getOrNull() ?: return false
    val scheme = parsed.scheme?.lowercase()
    return (scheme == "https" || scheme == "http") && !parsed.host.isNullOrBlank()
}

internal object AndroidPlatformBridge {
    private const val TAG = "SpotMelAudioBridge"

    fun openSpotifyLogin(ctx: Context) {
        val intent = Intent(ctx, SpotifyLoginActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
    }

    fun openYtMusicLogin(ctx: Context) {
        val intent = Intent(ctx, YtMusicLoginActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        ctx.startActivity(intent)
    }

    fun clearSpotifyCookies(mainHandler: Handler) {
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

    fun clearYtMusicCookies(mainHandler: Handler) {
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

    fun openExternalUrl(ctx: Context, url: String) {
        val trimmed = url.trim()
        if (!isAllowedExternalWebUrl(trimmed)) {
            Log.w(TAG, "Blocked invalid external web URL")
            return
        }
        val parsed = runCatching { Uri.parse(trimmed) }.getOrNull() ?: return
        runCatching {
            val intent = Intent(Intent.ACTION_VIEW, parsed).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
            }
            ctx.startActivity(intent)
        }.onFailure { t ->
            Log.w(TAG, "Could not open external web URL", t)
        }
    }

    fun shareText(ctx: Context, title: String, text: String): Boolean {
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

    fun shareImageBase64(ctx: Context, title: String, text: String, pngBase64: String): Boolean {
        return runCatching {
            if (pngBase64.length > 8 * 1024 * 1024) return false
            val bytes = Base64.decode(pngBase64, Base64.DEFAULT)
            val shareDir = File(ctx.cacheDir, "share").apply { mkdirs() }
            val file = File(shareDir, "spotmel-share-card.png")
            file.outputStream().use { it.write(bytes) }
            val uri = FileProvider.getUriForFile(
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

    fun areSpotifyLinksEnabled(ctx: Context): Boolean {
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

    fun openDefaultLinkSettings(ctx: Context): Boolean {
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

    fun openInSpotify(ctx: Context, url: String): Boolean {
        val kind = classifyOpenInSpotifyUrl(url)
        if (kind == SpotifyUrlKind.INVALID) return false
        val parsed = runCatching { Uri.parse(url.trim()) }.getOrNull() ?: return false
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
        if (kind != SpotifyUrlKind.HTTPS_OPEN_SPOTIFY) return false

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

    fun updateDownloadNotification(
        ctx: Context,
        active: Boolean,
        completed: Int,
        total: Int,
        currentTitle: String,
        progressPct: Int
    ) {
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

    fun hasLocalAudioPermission(ctx: Context): Boolean {
        val perm = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            Manifest.permission.READ_MEDIA_AUDIO
        } else {
            Manifest.permission.READ_EXTERNAL_STORAGE
        }
        return ContextCompat.checkSelfPermission(ctx, perm) == PackageManager.PERMISSION_GRANTED
    }

    fun isUnmeteredNetwork(ctx: Context): Boolean {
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
}
