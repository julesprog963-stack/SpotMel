package com.spotmel.app

import androidx.media3.common.C
import androidx.media3.datasource.DataSpec
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs

class AudioCrossfadeAndChunkTest {

    @Test
    fun parseContentRangeTotalLength_parsesValidAndRejectsInvalidHeaders() {
        assertEquals(9_876_543L, parseContentRangeTotalLength("bytes 0-1572863/9876543"))
        assertEquals(42L, parseContentRangeTotalLength("bytes 0-41/ 42 "))
        assertEquals(C.LENGTH_UNSET.toLong(), parseContentRangeTotalLength("bytes 0-100/*"))
        assertEquals(C.LENGTH_UNSET.toLong(), parseContentRangeTotalLength("bytes 0-100"))
        assertEquals(C.LENGTH_UNSET.toLong(), parseContentRangeTotalLength(""))
        assertEquals(C.LENGTH_UNSET.toLong(), parseContentRangeTotalLength(null))
    }

    @Test
    fun shouldChunkGoogHost_onlyMatchesGooglevideoGetRequests() {
        assertTrue(shouldChunkGoogHost("rr3---sn-4g5e6nzz.googlevideo.com", DataSpec.HTTP_METHOD_GET))
        assertTrue(shouldChunkGoogHost("RR1.GOOGLEVIDEO.COM", DataSpec.HTTP_METHOD_GET))

        assertFalse(shouldChunkGoogHost("rr3---sn-4g5e6nzz.googlevideo.com", DataSpec.HTTP_METHOD_HEAD))
        assertFalse(shouldChunkGoogHost("googlevideo.com.evil.org", DataSpec.HTTP_METHOD_GET))
        assertFalse(shouldChunkGoogHost("cdn.example.com", DataSpec.HTTP_METHOD_GET))
        assertFalse(shouldChunkGoogHost(null, DataSpec.HTTP_METHOD_GET))
    }

    @Test
    fun equalPowerCrossfadeGains_preservesPowerAndBounds() {
        val (in0, out0) = computeEqualPowerCrossfadeGains(0f, 0.85f)
        assertEquals(0f, in0, 1e-4f)
        assertEquals(0.85f, out0, 1e-4f)

        val (in1, out1) = computeEqualPowerCrossfadeGains(1f, 0.85f)
        assertEquals(0.85f, in1, 1e-4f)
        assertEquals(0f, out1, 1e-4f)

        val (inMid, outMid) = computeEqualPowerCrossfadeGains(0.5f, 0.8f)
        val power = inMid * inMid + outMid * outMid
        assertTrue("Equal-power invariant broken: $power", abs(power - 0.64f) < 1e-3f)

        // Clamps out-of-range inputs cleanly
        assertEquals(computeEqualPowerCrossfadeGains(0f, 1f), computeEqualPowerCrossfadeGains(-5f, 2f))
        assertEquals(computeEqualPowerCrossfadeGains(1f, 0f), computeEqualPowerCrossfadeGains(5f, -1f))
    }
}
