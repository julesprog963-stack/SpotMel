package com.spotmel.app

import android.content.ContentUris
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.MediaStore
import android.util.Base64
import android.util.Log
import android.util.Size
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.io.File

internal val SUPPORTED_LOCAL_AUDIO_EXTS = setOf(
    "mp3", "flac", "ogg", "opus", "m4a", "m4b", "mp4",
    "wav", "aac", "webm", "mpeg", "mpga", "3gp", "amr",
    "mka", "aif", "aiff", "wma"
)

internal fun isSupportedLocalAudioExt(ext: String): Boolean =
    ext.trim().lowercase() in SUPPORTED_LOCAL_AUDIO_EXTS

internal fun parseFallbackArtistTitle(stem: String): Pair<String, String> {
    val clean = stem.trim()
    return if (clean.contains(" - ")) {
        val artist = clean.substringBefore(" - ").trim().ifBlank { "Archivo local" }
        val title = clean.substringAfter(" - ").trim().ifBlank { "Pista local" }
        artist to title
    } else {
        "Archivo local" to clean.ifBlank { "Pista local" }
    }
}

internal object AndroidLocalAudioScanner {
    private const val TAG = "SpotMelAudioBridge"
    private val videoContainerExts = setOf("mp4", "3gp", "webm")

    fun scan(ctx: Context, dirsJson: String, hasPerm: Boolean): String {
        val dirs = runCatching {
            val arr = JSONArray(dirsJson)
            (0 until arr.length()).mapNotNull { i -> arr.optString(i)?.trim()?.takeIf { it.isNotEmpty() } }
        }.getOrDefault(emptyList())

        val outList = JSONArray()
        val seenIds = HashSet<String>()
        val seenRelKeys = HashSet<String>()
        val albumCache = HashMap<Long, String?>()
        val safCoverCache = HashMap<String, String?>()

        if (dirs.isEmpty()) {
            if (hasPerm) {
                queryMediaStoreAudio(ctx, null, null, outList, seenIds, seenRelKeys, albumCache)
            }
            return outList.toString()
        }

        for (dir in dirs) {
            if (dir.startsWith("content://")) {
                val treeUri = runCatching { Uri.parse(dir) }.getOrNull() ?: continue
                val treeDocId = runCatching { DocumentsContract.getTreeDocumentId(treeUri) }.getOrNull() ?: continue
                if (treeDocId.startsWith("primary:") && hasPerm && Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    val rel = treeDocId.removePrefix("primary:").trim('/')
                    if (rel.isEmpty()) {
                        queryMediaStoreAudio(ctx, null, null, outList, seenIds, seenRelKeys, albumCache)
                    } else {
                        queryMediaStoreAudio(
                            ctx,
                            "${MediaStore.Audio.Media.RELATIVE_PATH} LIKE ?",
                            arrayOf("$rel/%"),
                            outList,
                            seenIds,
                            seenRelKeys,
                            albumCache
                        )
                    }
                }
                scanSafDocumentTree(
                    ctx,
                    treeUri,
                    treeDocId,
                    0,
                    outList,
                    seenIds,
                    seenRelKeys,
                    safCoverCache
                )
            } else if (dir.startsWith("/") && hasPerm) {
                queryMediaStoreAudio(
                    ctx,
                    "${MediaStore.Audio.Media.DATA} LIKE ?",
                    arrayOf("$dir/%"),
                    outList,
                    seenIds,
                    seenRelKeys,
                    albumCache
                )
            }
        }
        return outList.toString()
    }

    private fun shrinkArtToDataUrl(rawBytes: ByteArray?): String? {
        if (rawBytes == null || rawBytes.isEmpty()) return null
        return runCatching {
            val opts = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, opts)
            val maxDim = maxOf(opts.outWidth, opts.outHeight)
            var sample = 1
            while (maxDim / sample > 384) {
                sample *= 2
            }
            val decodeOpts = BitmapFactory.Options().apply { inSampleSize = sample }
            val bmp = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size, decodeOpts) ?: return null
            val scale = minOf(192f / bmp.width, 192f / bmp.height, 1f)
            val finalBmp = if (scale < 0.99f) {
                Bitmap.createScaledBitmap(
                    bmp,
                    maxOf(1, (bmp.width * scale).toInt()),
                    maxOf(1, (bmp.height * scale).toInt()),
                    true
                )
            } else {
                bmp
            }
            val baos = ByteArrayOutputStream()
            finalBmp.compress(Bitmap.CompressFormat.JPEG, 76, baos)
            if (finalBmp !== bmp) finalBmp.recycle()
            bmp.recycle()
            val out = baos.toByteArray()
            if (out.size > 80 * 1024) return null
            "data:image/jpeg;base64," + Base64.encodeToString(out, Base64.NO_WRAP)
        }.getOrNull()
    }

    private fun buildTrackJson(
        id: String,
        title: String,
        artist: String,
        album: String?,
        durationMs: Long,
        coverUrl: String?,
        localPath: String,
        localFolder: String? = null
    ): JSONObject {
        val artistsArr = JSONArray().put(
            JSONObject().put("id", "").put("name", artist.ifBlank { "Archivo local" })
        )
        val albumObj = album?.takeIf { it.isNotBlank() }?.let { al ->
            JSONObject()
                .put("id", al)
                .put("name", al)
                // Avoid duplicating base64 artwork inside album; UI reads track.coverUrl.
                .put("coverUrl", JSONObject.NULL)
        }
        return JSONObject()
            .put("id", id)
            .put("provider", "local")
            .put("title", title.ifBlank { "Pista local" })
            .put("artists", artistsArr)
            .put("album", albumObj ?: JSONObject.NULL)
            .put("durationMs", durationMs.coerceAtLeast(0L))
            .put("coverUrl", coverUrl ?: JSONObject.NULL)
            .put("isrc", JSONObject.NULL)
            .put("explicit", false)
            .put("externalUri", JSONObject.NULL)
            .put("localPath", localPath)
            .put("localFolder", localFolder?.takeIf { it.isNotBlank() } ?: JSONObject.NULL)
            .put("ytVideoId", JSONObject.NULL)
    }

    private fun loadAlbumArtFromMediaStore(
        ctx: Context,
        mediaUri: Uri,
        albumId: Long,
        cache: HashMap<Long, String?>
    ): String? {
        if (albumId > 0 && cache.containsKey(albumId)) {
            return cache[albumId]
        }
        if (cache.size >= 60) {
            return null
        }
        var art: String? = null
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            art = runCatching {
                val bmp = ctx.contentResolver.loadThumbnail(mediaUri, Size(192, 192), null)
                val baos = ByteArrayOutputStream()
                bmp.compress(Bitmap.CompressFormat.JPEG, 76, baos)
                bmp.recycle()
                val bytes = baos.toByteArray()
                if (bytes.size <= 80 * 1024) {
                    "data:image/jpeg;base64," + Base64.encodeToString(bytes, Base64.NO_WRAP)
                } else null
            }.getOrNull()
        }
        if (art == null) {
            art = runCatching {
                val mmr = MediaMetadataRetriever()
                mmr.setDataSource(ctx, mediaUri)
                val pic = mmr.embeddedPicture
                mmr.release()
                shrinkArtToDataUrl(pic)
            }.getOrNull()
        }
        if (albumId > 0) {
            cache[albumId] = art
        }
        return art
    }

    private fun queryMediaStoreAudio(
        ctx: Context,
        selection: String?,
        selectionArgs: Array<String>?,
        outList: JSONArray,
        seenIds: HashSet<String>,
        seenRelKeys: HashSet<String>,
        albumCache: HashMap<Long, String?>
    ) {
        val projection = mutableListOf(
            MediaStore.Audio.Media._ID,
            MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST,
            MediaStore.Audio.Media.ALBUM,
            MediaStore.Audio.Media.ALBUM_ID,
            MediaStore.Audio.Media.DURATION,
            MediaStore.Audio.Media.DISPLAY_NAME,
            MediaStore.Audio.Media.DATA
        )
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            projection.add(MediaStore.Audio.Media.RELATIVE_PATH)
        }
        runCatching {
            ctx.contentResolver.query(
                MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                projection.toTypedArray(),
                selection,
                selectionArgs,
                "${MediaStore.Audio.Media.ALBUM} ASC, ${MediaStore.Audio.Media.TITLE} ASC"
            )?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media._ID)
                val titleCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.TITLE)
                val artistCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ARTIST)
                val albumCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM)
                val albumIdCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.ALBUM_ID)
                val durCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DURATION)
                val nameCol = cursor.getColumnIndexOrThrow(MediaStore.Audio.Media.DISPLAY_NAME)
                val dataCol = cursor.getColumnIndex(MediaStore.Audio.Media.DATA)
                val relPathCol = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                    cursor.getColumnIndex(MediaStore.Audio.Media.RELATIVE_PATH)
                } else -1

                while (cursor.moveToNext()) {
                    val mediaId = cursor.getLong(idCol)
                    val displayName = cursor.getString(nameCol).orEmpty()
                    val dataPath = if (dataCol >= 0) cursor.getString(dataCol).orEmpty() else ""
                    val relPath = if (relPathCol >= 0) cursor.getString(relPathCol).orEmpty() else ""
                    val extSource = displayName.ifBlank { dataPath }
                    val ext = extSource.substringAfterLast('.', "").lowercase()
                    if (!isSupportedLocalAudioExt(ext)) continue

                    val canonicalRelKey = if (relPath.isNotBlank() && displayName.isNotBlank()) {
                        "${relPath.trim('/')}/$displayName".lowercase()
                    } else if (dataPath.startsWith("/storage/emulated/0/")) {
                        dataPath.removePrefix("/storage/emulated/0/").trim('/').lowercase()
                    } else {
                        ""
                    }
                    if (canonicalRelKey.isNotBlank() && !seenRelKeys.add(canonicalRelKey)) continue

                    val contentUri = ContentUris.withAppendedId(
                        MediaStore.Audio.Media.EXTERNAL_CONTENT_URI,
                        mediaId
                    )
                    val uriStr = contentUri.toString()
                    if (!seenIds.add(uriStr)) continue
                    if (dataPath.isNotBlank()) seenIds.add(dataPath)

                    val localFolder = relPath.trim('/')
                        .substringAfterLast('/')
                        .takeIf { it.isNotBlank() }
                        ?: dataPath.takeIf { it.isNotBlank() }
                            ?.let { File(it).parentFile?.name }
                            ?.takeIf { it.isNotBlank() }

                    val rawTitle = cursor.getString(titleCol).orEmpty().trim()
                    val stem = displayName.substringBeforeLast('.')
                    val (fallbackArtist, fallbackTitle) = parseFallbackArtistTitle(stem)
                    val title = if (rawTitle.isNotBlank() && rawTitle != "<unknown>") {
                        rawTitle
                    } else {
                        fallbackTitle
                    }
                    val rawArtist = cursor.getString(artistCol).orEmpty().trim()
                    val artist = if (rawArtist.isNotBlank() && rawArtist != "<unknown>") {
                        rawArtist
                    } else {
                        fallbackArtist
                    }
                    val rawAlbum = cursor.getString(albumCol).orEmpty().trim()
                    val album = rawAlbum.takeIf { it.isNotBlank() && it != "<unknown>" }
                    val albumId = cursor.getLong(albumIdCol)
                    val durationMs = cursor.getLong(durCol).coerceAtLeast(0L)
                    val coverUrl = loadAlbumArtFromMediaStore(ctx, contentUri, albumId, albumCache)

                    outList.put(
                        buildTrackJson(
                            id = uriStr,
                            title = title,
                            artist = artist,
                            album = album,
                            durationMs = durationMs,
                            coverUrl = coverUrl,
                            localPath = uriStr,
                            localFolder = localFolder
                        )
                    )
                }
            }
        }.onFailure { err ->
            Log.w(TAG, "queryMediaStoreAudio failed", err)
        }
    }

    private fun scanSafDocumentTree(
        ctx: Context,
        treeUri: Uri,
        docId: String,
        depth: Int,
        outList: JSONArray,
        seenIds: HashSet<String>,
        seenRelKeys: HashSet<String>,
        folderCoverCache: HashMap<String, String?>
    ) {
        if (depth > 5 || outList.length() >= 1500) return
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, docId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE
        )
        val folderName = docId.substringAfterLast('/').substringAfterLast(':').trim().takeIf { it.isNotBlank() }
        runCatching {
            ctx.contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
                val idCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DOCUMENT_ID)
                val nameCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
                val mimeCol = cursor.getColumnIndexOrThrow(DocumentsContract.Document.COLUMN_MIME_TYPE)
                while (cursor.moveToNext()) {
                    val childId = cursor.getString(idCol) ?: continue
                    val name = cursor.getString(nameCol).orEmpty()
                    val mime = cursor.getString(mimeCol).orEmpty()
                    if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                        scanSafDocumentTree(
                            ctx,
                            treeUri,
                            childId,
                            depth + 1,
                            outList,
                            seenIds,
                            seenRelKeys,
                            folderCoverCache
                        )
                        continue
                    }
                    val ext = name.substringAfterLast('.', "").lowercase()
                    if (!isSupportedLocalAudioExt(ext)) continue
                    val relKey = childId.removePrefix("primary:").trim('/').lowercase()
                    if (relKey.isNotBlank() && !seenRelKeys.add(relKey)) continue
                    val docUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childId)
                    val uriStr = docUri.toString()
                    if (!seenIds.add(uriStr)) continue

                    val stem = name.substringBeforeLast('.')
                    var (artist, title) = parseFallbackArtistTitle(stem)
                    var album: String? = folderName
                    var durationMs = 0L
                    var coverUrl: String? = null
                    var skipSilentVideo = false

                    runCatching {
                        val mmr = MediaMetadataRetriever()
                        try {
                            mmr.setDataSource(ctx, docUri)
                            if (ext in videoContainerExts) {
                                val hasVideo = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO)
                                val hasAudio = mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO)
                                if (hasVideo == "yes" && hasAudio == null) {
                                    skipSilentVideo = true
                                }
                            }
                            if (!skipSilentVideo) {
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_TITLE)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { title = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ARTIST)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { artist = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_ALBUM)
                                    ?.trim()?.takeIf { it.isNotBlank() }?.let { album = it }
                                mmr.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
                                    ?.toLongOrNull()?.let { durationMs = it }
                                if (!folderCoverCache.containsKey(docId) && folderCoverCache.size < 60) {
                                    folderCoverCache[docId] = shrinkArtToDataUrl(mmr.embeddedPicture)
                                }
                                coverUrl = folderCoverCache[docId]
                            }
                        } finally {
                            runCatching { mmr.release() }
                        }
                    }

                    if (skipSilentVideo) continue

                    outList.put(
                        buildTrackJson(
                            id = uriStr,
                            title = title,
                            artist = artist,
                            album = album,
                            durationMs = durationMs,
                            coverUrl = coverUrl,
                            localPath = uriStr,
                            localFolder = folderName
                        )
                    )
                }
            }
        }.onFailure { err ->
            Log.w(TAG, "scanSafDocumentTree failed for $docId", err)
        }
    }
}
