package com.spotmel.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class LoginAllowlistTest {

    @Test
    fun spotifyLoginAllowlist_allowsTrustedDomainsAndRegionalGoogleAccounts() {
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.spotify.com", -1, null))
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "open.spotify.com", -1, null))
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.google.com", -1, null))
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.google.com.mx", -1, null))
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.google.es", -1, null))
        assertTrue(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "appleid.apple.com", -1, null))
    }

    @Test
    fun spotifyLoginAllowlist_blocksCleartextPortsUserInfoAndSpoofedHosts() {
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("http", "accounts.spotify.com", -1, null))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.spotify.com", 8443, null))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "accounts.spotify.com", -1, "attacker"))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "evilspotify.com", -1, null))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "spotify.com.evil.org", -1, null))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("javascript", "accounts.spotify.com", -1, null))
        assertFalse(SpotifyLoginActivity.isAllowedSpotifyLoginUrl("https", "", -1, null))
    }

    @Test
    fun ytMusicLoginAllowlist_allowsTrustedDomainsAndBlocksSpoofs() {
        assertTrue(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "music.youtube.com", -1, null))
        assertTrue(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "accounts.google.com", -1, null))
        assertTrue(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "accounts.google.com.ar", -1, null))
        assertTrue(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "rr1---sn.googlevideo.com", -1, null))

        assertFalse(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("http", "music.youtube.com", -1, null))
        assertFalse(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "music.youtube.com", 443, null))
        assertFalse(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "music.youtube.com", -1, "u:p"))
        assertFalse(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "youtube.com.phish.net", -1, null))
        assertFalse(YtMusicLoginActivity.isAllowedYtMusicLoginUrl("https", "accounts.spotify.com", -1, null))
    }
}
