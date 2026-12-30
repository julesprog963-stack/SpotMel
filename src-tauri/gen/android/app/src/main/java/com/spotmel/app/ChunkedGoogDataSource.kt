package com.spotmel.app

import android.net.Uri
import androidx.media3.common.C
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.DataSpec
import androidx.media3.datasource.HttpDataSource
import androidx.media3.datasource.TransferListener

internal const val STREAM_USER_AGENT =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/134.0.0.0 Safari/537.36"

internal const val GOOG_CHUNK_BYTES = 1_500_000L

/**
 * Fetches googlevideo.com streams in bounded HTTP Range chunks so YouTube's CDN
 * does not throttle a single long-lived connection mid-song on mobile networks.
 */
@androidx.annotation.OptIn(UnstableApi::class)
internal fun shouldChunkGoogHost(host: String?, httpMethod: Int): Boolean {
    val clean = host?.lowercase().orEmpty()
    return clean.endsWith(".googlevideo.com") && httpMethod == DataSpec.HTTP_METHOD_GET
}

internal fun parseContentRangeTotalLength(headerValue: String?): Long {
    if (headerValue.isNullOrBlank()) return C.LENGTH_UNSET.toLong()
    val slash = headerValue.lastIndexOf('/')
    if (slash < 0 || slash + 1 >= headerValue.length) return C.LENGTH_UNSET.toLong()
    return headerValue.substring(slash + 1).trim().toLongOrNull() ?: C.LENGTH_UNSET.toLong()
}

@androidx.annotation.OptIn(UnstableApi::class)
internal class ChunkedGoogDataSource(
    private val upstream: HttpDataSource
) : DataSource {
    private var baseSpec: DataSpec? = null
    private var currentUri: Uri? = null
    private var chunked = false
    private var nextPos = 0L
    private var remainingTotal = C.LENGTH_UNSET.toLong()
    private var chunkRemaining = 0L
    private var isOpen = false

    override fun addTransferListener(transferListener: TransferListener) {
        upstream.addTransferListener(transferListener)
    }

    override fun open(dataSpec: DataSpec): Long {
        baseSpec = dataSpec
        currentUri = dataSpec.uri
        chunked = shouldChunkGoogHost(dataSpec.uri.host, dataSpec.httpMethod)
        if (!chunked) {
            val len = upstream.open(dataSpec)
            isOpen = true
            return len
        }
        nextPos = dataSpec.position
        remainingTotal = dataSpec.length
        return openNextChunk(isInitial = true)
    }

    private fun parseTotalLengthFromHeaders(): Long {
        val headers = upstream.responseHeaders
        val rangeHeader = headers.entries
            .firstOrNull { it.key.equals("Content-Range", ignoreCase = true) }
            ?.value
            ?.firstOrNull()
        return parseContentRangeTotalLength(rangeHeader)
    }

    private fun openNextChunk(isInitial: Boolean): Long {
        val spec = baseSpec ?: throw java.io.IOException("Missing DataSpec")
        val reqLen = if (remainingTotal != C.LENGTH_UNSET.toLong()) {
            minOf(GOOG_CHUNK_BYTES, remainingTotal)
        } else {
            GOOG_CHUNK_BYTES
        }
        if (reqLen <= 0L) return C.LENGTH_UNSET.toLong()
        val chunkSpec = spec.buildUpon()
            .setPosition(nextPos)
            .setLength(reqLen)
            .build()
        val openedLen = try {
            upstream.open(chunkSpec)
        } catch (e: HttpDataSource.InvalidResponseCodeException) {
            if (isInitial && (e.responseCode == 403 || e.responseCode == 416)) {
                // Retry once without forced bounded Range cap in case the CDN rejected chunked range.
                chunked = false
                runCatching { upstream.close() }
                val directLen = upstream.open(spec)
                isOpen = true
                return directLen
            }
            throw e
        }
        isOpen = true
        val hasContentRange = upstream.responseHeaders.keys
            .any { it.equals("Content-Range", ignoreCase = true) }
        if (isInitial) {
            if (!hasContentRange) {
                // Server ignored Range (e.g. HTTP 200 full stream); read straight to EOF.
                chunked = false
                return openedLen
            }
            if (remainingTotal == C.LENGTH_UNSET.toLong()) {
                val total = parseTotalLengthFromHeaders()
                if (total != C.LENGTH_UNSET.toLong()) {
                    remainingTotal = (total - nextPos).coerceAtLeast(0L)
                }
            }
        }
        chunkRemaining = if (openedLen != C.LENGTH_UNSET.toLong()) openedLen else reqLen
        return if (isInitial) remainingTotal else openedLen
    }

    override fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (!chunked) return upstream.read(buffer, offset, length)
        if (remainingTotal == 0L) return C.RESULT_END_OF_INPUT

        val n = upstream.read(buffer, offset, length)
        if (n > 0) {
            nextPos += n
            if (remainingTotal != C.LENGTH_UNSET.toLong()) {
                remainingTotal = (remainingTotal - n).coerceAtLeast(0L)
            }
            if (chunkRemaining > 0L) {
                chunkRemaining = (chunkRemaining - n).coerceAtLeast(0L)
            }
            return n
        }
        // End of current bounded chunk: transparently open the next Range chunk.
        if (remainingTotal == 0L) return C.RESULT_END_OF_INPUT
        val reachedShortEnd = chunkRemaining > 0L && remainingTotal == C.LENGTH_UNSET.toLong()
        upstream.close()
        isOpen = false
        if (reachedShortEnd) return C.RESULT_END_OF_INPUT
        val nextLen = openNextChunk(isInitial = false)
        if (nextLen == 0L || nextLen == C.LENGTH_UNSET.toLong()) return C.RESULT_END_OF_INPUT
        return read(buffer, offset, length)
    }

    override fun getUri(): Uri? = if (isOpen) upstream.uri ?: currentUri else currentUri

    override fun getResponseHeaders(): Map<String, List<String>> = upstream.responseHeaders

    override fun close() {
        baseSpec = null
        currentUri = null
        chunked = false
        chunkRemaining = 0L
        remainingTotal = C.LENGTH_UNSET.toLong()
        if (isOpen) {
            isOpen = false
            upstream.close()
        }
    }
}
