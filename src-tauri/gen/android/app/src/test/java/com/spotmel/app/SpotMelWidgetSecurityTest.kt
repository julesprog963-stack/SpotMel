package com.spotmel.app

import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress

class SpotMelWidgetSecurityTest {

    @Test
    fun publicRoutableAddress_blocksPrivateLoopbackCgnatAndUla() {
        val blocked = listOf(
            "127.0.0.1",
            "0.0.0.0",
            "10.0.0.1",
            "172.16.0.1",
            "192.168.1.50",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.254",
            "198.18.0.1",
            "224.0.0.1",
            "240.0.0.1",
            "::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1"
        )
        for (ip in blocked) {
            val addr = InetAddress.getByName(ip)
            assertFalse("Expected $ip to be blocked", SpotMelWidgetProvider.isPublicRoutableAddress(addr))
        }
    }

    @Test
    fun publicRoutableAddress_allowsPublicAddresses() {
        val allowed = listOf(
            "8.8.8.8",
            "1.1.1.1",
            "142.250.190.78",
            "2606:4700:4700::1111"
        )
        for (ip in allowed) {
            val addr = InetAddress.getByName(ip)
            assertTrue("Expected $ip to be allowed", SpotMelWidgetProvider.isPublicRoutableAddress(addr))
        }
    }

    @Test
    fun safePublicHttpsUrl_enforcesHttpsPortAndHostRules() {
        assertNotNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://i.scdn.co/image/abc123"))
        assertNotNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://i.ytimg.com:443/vi/abc/hqdefault.jpg"))

        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("http://i.scdn.co/image/abc123"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://i.scdn.co:8443/image/abc123"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://user:pass@i.scdn.co/image/abc"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://localhost/cover.png"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("https://printer.local/cover.png"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("file:///etc/passwd"))
        assertNull(SpotMelWidgetProvider.isSafePublicHttpsUrl("not a url"))
    }
}
