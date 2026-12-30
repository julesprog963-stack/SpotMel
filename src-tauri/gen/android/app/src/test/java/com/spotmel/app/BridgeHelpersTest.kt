package com.spotmel.app

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.lang.reflect.Modifier

class BridgeHelpersTest {

    @Test
    fun equalizerHelpers_clampMillibelsAndDetectFlatCurve() {
        assertFalse(shouldEnableEqualizer(floatArrayOf(0f, 0.1f, -0.25f, 0f)))
        assertTrue(shouldEnableEqualizer(floatArrayOf(0f, 0f, 0.3f, 0f)))
        assertTrue(shouldEnableEqualizer(floatArrayOf(-3.5f, 0f, 0f)))

        val bands = floatArrayOf(-12f, 0f, 6.5f, 20f)
        assertEquals((-1200).toShort(), computeEqBandMillibel(bands, 0, 4, -1500, 1500))
        assertEquals(650.toShort(), computeEqBandMillibel(bands, 2, 4, -1500, 1500))
        // Clamped to hardware max
        assertEquals(1500.toShort(), computeEqBandMillibel(bands, 3, 4, -1500, 1500))
        // Empty bands or zero bandCount never throw
        assertEquals(0.toShort(), computeEqBandMillibel(floatArrayOf(), 0, 5, -1500, 1500))
        assertEquals(0.toShort(), computeEqBandMillibel(bands, 0, 0, -1500, 1500))
    }

    @Test
    fun localAudioScannerHelpers_validateExtensionsAndFallbackNames() {
        assertTrue(isSupportedLocalAudioExt("mp3"))
        assertTrue(isSupportedLocalAudioExt(" FLAC "))
        assertTrue(isSupportedLocalAudioExt("opus"))
        assertFalse(isSupportedLocalAudioExt("jpg"))
        assertFalse(isSupportedLocalAudioExt("txt"))
        assertFalse(isSupportedLocalAudioExt(""))

        assertEquals("Soda Stereo" to "De Música Ligera", parseFallbackArtistTitle("Soda Stereo - De Música Ligera"))
        assertEquals("Archivo local" to "Track01", parseFallbackArtistTitle("Track01"))
        assertEquals("Archivo local" to "Pista local", parseFallbackArtistTitle("   "))
    }

    @Test
    fun platformBridgeUrlValidators_blockSpoofingAndCleartext() {
        assertEquals(
            SpotifyUrlKind.HTTPS_OPEN_SPOTIFY,
            classifyOpenInSpotifyUrl("https://open.spotify.com/track/4cOdK2wGLETKBW3PvgPWqT")
        )
        assertEquals(
            SpotifyUrlKind.SPOTIFY_SCHEME,
            classifyOpenInSpotifyUrl("spotify:track:4cOdK2wGLETKBW3PvgPWqT")
        )
        assertEquals(SpotifyUrlKind.INVALID, classifyOpenInSpotifyUrl("http://open.spotify.com/track/123"))
        assertEquals(SpotifyUrlKind.INVALID, classifyOpenInSpotifyUrl("https://open.spotify.com.evil.org/track/123"))
        assertEquals(SpotifyUrlKind.INVALID, classifyOpenInSpotifyUrl("https://user@open.spotify.com/track/123"))
        assertEquals(SpotifyUrlKind.INVALID, classifyOpenInSpotifyUrl("https://open.spotify.com:8443/track/123"))
        assertEquals(SpotifyUrlKind.INVALID, classifyOpenInSpotifyUrl("javascript:alert(1)"))

        assertTrue(isAllowedExternalWebUrl("https://github.com/julesprog963-stack/SpotMel"))
        assertTrue(isAllowedExternalWebUrl("http://192.168.1.10:8080/jam"))
        assertFalse(isAllowedExternalWebUrl("file:///etc/passwd"))
        assertFalse(isAllowedExternalWebUrl("javascript:alert(1)"))
        assertFalse(isAllowedExternalWebUrl("https://"))
    }

    @Test
    fun spotMelAudioBridge_preservesAllRustJniStaticSignatures() {
        val cls = SpotMelAudioBridge::class.java
        val expected = listOf(
            "shareText" to arrayOf(String::class.java, String::class.java),
            "shareImageBase64" to arrayOf(String::class.java, String::class.java, String::class.java),
            "areSpotifyLinksEnabled" to emptyArray(),
            "openDefaultLinkSettings" to emptyArray(),
            "openInSpotify" to arrayOf(String::class.java),
            "openSpotifyLogin" to emptyArray(),
            "clearSpotifyCookies" to emptyArray(),
            "openYtMusicLogin" to emptyArray(),
            "clearYtMusicCookies" to emptyArray(),
            "openExternalUrl" to arrayOf(String::class.java),
            "extractAudioUrl" to arrayOf(String::class.java, String::class.java),
            "loadTrack" to arrayOf(
                String::class.java,
                String::class.java,
                String::class.java,
                String::class.java,
                String::class.java,
                Long::class.javaPrimitiveType!!
            ),
            "crossfadeToTrack" to arrayOf(
                String::class.java,
                String::class.java,
                String::class.java,
                String::class.java,
                String::class.java,
                Long::class.javaPrimitiveType!!
            ),
            "setPaused" to arrayOf(Boolean::class.javaPrimitiveType!!),
            "stop" to emptyArray(),
            "seekMs" to arrayOf(Long::class.javaPrimitiveType!!),
            "setVolume" to arrayOf(Int::class.javaPrimitiveType!!),
            "setMuted" to arrayOf(Boolean::class.javaPrimitiveType!!),
            "setTransitionWakeLock" to arrayOf(Boolean::class.javaPrimitiveType!!),
            "updateDownloadNotification" to arrayOf(
                Boolean::class.javaPrimitiveType!!,
                Int::class.javaPrimitiveType!!,
                Int::class.javaPrimitiveType!!,
                String::class.java,
                Int::class.javaPrimitiveType!!
            ),
            "applyAudioEffects" to arrayOf(FloatArray::class.java, Boolean::class.javaPrimitiveType!!),
            "startGoogleDriveAuth" to arrayOf(Boolean::class.javaPrimitiveType!!),
            "hasLocalAudioPermission" to emptyArray(),
            "requestLocalAudioPermission" to emptyArray(),
            "pickLocalMusicFolder" to emptyArray(),
            "scanAndroidLocalAudio" to arrayOf(String::class.java),
            "isUnmeteredNetwork" to emptyArray(),
            "setWidgetSkin" to arrayOf(String::class.java),
            "translateLyricsOnDevice" to arrayOf(String::class.java, String::class.java),
            "updateWidget" to arrayOf(
                String::class.java,
                String::class.java,
                String::class.java,
                Boolean::class.javaPrimitiveType!!,
                Boolean::class.javaPrimitiveType!!
            )
        )

        for ((name, params) in expected) {
            val method = cls.getDeclaredMethod(name, *params)
            assertNotNull("Missing JNI method $name", method)
            assertTrue("JNI method $name must be static", Modifier.isStatic(method.modifiers))
            assertTrue("JNI method $name must be public", Modifier.isPublic(method.modifiers))
        }
    }
}
