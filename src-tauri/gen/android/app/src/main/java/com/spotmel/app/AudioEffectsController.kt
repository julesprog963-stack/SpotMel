package com.spotmel.app

import android.media.audiofx.Equalizer
import android.media.audiofx.LoudnessEnhancer
import androidx.media3.common.C
import kotlin.math.abs

internal fun shouldEnableEqualizer(bandsDb: FloatArray): Boolean {
    return bandsDb.any { abs(it) > 0.25f }
}

internal fun computeEqBandMillibel(
    bandsDb: FloatArray,
    bandIndex: Int,
    bandCount: Int,
    minMb: Int,
    maxMb: Int
): Short {
    if (bandCount <= 0 || bandsDb.isEmpty()) return 0
    val srcIdx = (bandIndex * bandsDb.size / bandCount).coerceIn(0, bandsDb.size - 1)
    val db = bandsDb.getOrNull(srcIdx) ?: 0f
    return (db * 100f).toInt().coerceIn(minMb, maxMb).toShort()
}

internal class AudioEffectsController {
    private var equalizer: Equalizer? = null
    private var loudnessEnhancer: LoudnessEnhancer? = null
    private var lastBandsDb: FloatArray? = null
    private var lastNormalize = false

    fun attachToSession(sessionId: Int) {
        runCatching { equalizer?.release() }
        runCatching { loudnessEnhancer?.release() }
        equalizer = null
        loudnessEnhancer = null
        if (sessionId == C.AUDIO_SESSION_ID_UNSET || sessionId == 0) return
        equalizer = runCatching { Equalizer(0, sessionId) }.getOrNull()
        loudnessEnhancer = runCatching { LoudnessEnhancer(sessionId) }.getOrNull()
        lastBandsDb?.let { applyOnMain(it, lastNormalize) }
    }

    fun applyOnMain(bandsDb: FloatArray, normalize: Boolean) {
        lastBandsDb = bandsDb
        lastNormalize = normalize
        runCatching {
            equalizer?.let { eq ->
                val bandCount = eq.numberOfBands.toInt()
                val levelRange = eq.bandLevelRange
                val minMb = levelRange[0].toInt()
                val maxMb = levelRange[1].toInt()
                eq.enabled = shouldEnableEqualizer(bandsDb)
                for (i in 0 until bandCount) {
                    val millibels = computeEqBandMillibel(bandsDb, i, bandCount, minMb, maxMb)
                    eq.setBandLevel(i.toShort(), millibels)
                }
            }
        }
        runCatching {
            loudnessEnhancer?.let { le ->
                le.enabled = normalize
                le.setTargetGain(if (normalize) 450 else 0)
            }
        }
    }
}
