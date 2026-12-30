package com.spotmel.app

import android.util.Log
import okhttp3.OkHttpClient
import okhttp3.RequestBody.Companion.toRequestBody
import org.schabi.newpipe.extractor.NewPipe
import org.schabi.newpipe.extractor.ServiceList
import org.schabi.newpipe.extractor.downloader.Downloader
import org.schabi.newpipe.extractor.downloader.Request
import org.schabi.newpipe.extractor.downloader.Response
import org.schabi.newpipe.extractor.stream.AudioStream
import java.util.concurrent.TimeUnit

private class SpotMelNewPipeDownloader : Downloader() {
    private val client: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .callTimeout(25, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
        .build()

    override fun execute(request: Request): Response {
        val builder = okhttp3.Request.Builder()
            .url(request.url())
            .method(request.httpMethod(), request.dataToSend()?.toRequestBody())

        request.headers().forEach { (k, values) ->
            values.forEach { v -> builder.addHeader(k, v) }
        }
        if (!request.headers().containsKey("User-Agent") &&
            !request.headers().containsKey("user-agent")
        ) {
            builder.header("User-Agent", STREAM_USER_AGENT)
        }

        client.newCall(builder.build()).execute().use { resp ->
            val body = resp.body?.string().orEmpty()
            return Response(
                resp.code,
                resp.message,
                resp.headers.toMultimap(),
                body,
                resp.request.url.toString()
            )
        }
    }
}

internal object NewPipeExtractorBridge {
    private const val TAG = "SpotMelAudioBridge"

    @Volatile
    private var initialized = false

    @Synchronized
    fun ensureInitialized() {
        if (initialized) return
        NewPipe.init(SpotMelNewPipeDownloader())
        initialized = true
    }

    fun extractAudioUrl(videoId: String, quality: String): String {
        return try {
            ensureInitialized()
            val extractor = ServiceList.YouTube.getStreamExtractor(
                "https://www.youtube.com/watch?v=$videoId"
            )
            extractor.fetchPage()
            val candidates: List<AudioStream> = extractor.audioStreams
                .filter { it.isUrl && !it.content.isNullOrBlank() }

            val m4aCandidates = candidates.filter {
                (it.format?.suffix ?: "").equals("m4a", ignoreCase = true)
            }
            val picked: AudioStream? = when (quality) {
                "m4a_fallback" -> m4aCandidates.minByOrNull { streamBitrate(it) }
                    ?: candidates.minByOrNull { streamBitrate(it) }
                "low", "medium" -> (m4aCandidates.ifEmpty { candidates }).minByOrNull { streamBitrate(it) }
                "normal", "high" -> (m4aCandidates.ifEmpty { candidates })
                    .sortedBy { kotlin.math.abs(streamBitrate(it) - 128_000) }
                    .firstOrNull()
                else -> (m4aCandidates.ifEmpty { candidates }).maxByOrNull { streamScoreBest(it) }
            }

            if (picked != null) {
                val ext = picked.format?.suffix?.lowercase()?.takeIf { it.isNotBlank() } ?: "m4a"
                "$ext|${picked.content}"
            } else {
                val prog = extractor.videoStreams.firstOrNull { it.isUrl && !it.content.isNullOrBlank() }
                if (prog != null) {
                    val ext = prog.format?.suffix?.lowercase()?.takeIf { it.isNotBlank() } ?: "mp4"
                    "$ext|${prog.content}"
                } else {
                    "ERR:No hay streams disponibles para $videoId"
                }
            }
        } catch (t: Throwable) {
            Log.e(TAG, "extractAudioUrl failed for $videoId", t)
            "ERR:${t.message ?: t::class.java.simpleName}"
        }
    }

    private fun streamBitrate(s: AudioStream): Int {
        return if (s.bitrate > 0) s.bitrate else s.averageBitrate.coerceAtLeast(64_000)
    }

    private fun streamScoreBest(s: AudioStream): Int {
        val opusBonus = if ((s.format?.suffix ?: "").equals("webm", ignoreCase = true) ||
            (s.codec ?: "").contains("opus", ignoreCase = true)
        ) 50_000 else 0
        return streamBitrate(s) + opusBonus
    }
}
