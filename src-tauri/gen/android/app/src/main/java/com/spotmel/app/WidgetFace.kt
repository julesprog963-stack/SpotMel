package com.spotmel.app

import android.content.Context
import android.graphics.*
import android.text.TextPaint
import android.text.TextUtils

/** Coordinates refer to the original, unscaled artwork. Only one shell stays in memory. */
internal object WidgetFace {
    private data class Shell(val resource: Int, val bounds: Rect, val lcd: Rect, val key: Point, val accent: Int)
    private val shells = mapOf(
        "atomic" to Shell(R.drawable.mini_atomic, Rect(30,68,1125,375), Rect(162,155,666,296), Point(861,225),0xffe4a1ff.toInt()),
        "gameboy" to Shell(R.drawable.mini_gameboy, Rect(36,420,1120,725), Rect(142,523,625,665), Point(862,573),0xff223416.toInt()),
        "cassette" to Shell(R.drawable.mini_cassette, Rect(35,760,1126,1044), Rect(355,856,749,991), Point(939,929),0xffffcd85.toInt()),
        "walkman" to Shell(R.drawable.mini_walkman, Rect(29,1087,1120,1323), Rect(291,1143,700,1261), Point(187,1204),0xffff5478.toInt()),
        "classic" to Shell(R.drawable.mini_classic, Rect(64,27,1179,346), Rect(209,117,708,261), Point(901,190),0xffb9d6ff.toInt()),
        "cyber" to Shell(R.drawable.mini_cyber, Rect(64,359,1179,679), Rect(209,448,708,596), Point(902,521),0xff61e5ff.toInt()),
        "titanium" to Shell(R.drawable.mini_titanium, Rect(54,691,1179,994), Rect(209,777,708,914), Point(902,842),0xffffcb79.toInt()),
        "minimal" to Shell(R.drawable.mini_minimal, Rect(64,1008,1179,1261), Rect(209,1080,708,1195), Point(887,1138),0xfff6f7fa.toInt())
    )
    private var cached: Pair<Int, Bitmap>? = null
    @Synchronized
    private fun base(ctx: Context, shell: Shell): Bitmap {
        cached?.let { if (it.first == shell.resource) return it.second }
        val bitmap = BitmapFactory.decodeResource(ctx.resources, shell.resource)
        cached = shell.resource to bitmap
        return bitmap
    }

    // Give the launcher a strip split into screen-sized tiles. ViewFlipper translates
    // adjacent tiles in lockstep, even while the app process is asleep.
    private val faces = mutableMapOf<String, Typeface>()
    private fun face(ctx: Context, id: String): Typeface {
        val file = when (id) {
            "atomic", "cyber" -> "pixel600"
            "gameboy", "cassette", "walkman" -> "vt323"
            "titanium" -> "silkscreen"
            else -> "dotgothic16"
        }
        return synchronized(faces) {
            faces.getOrPut(file) { Typeface.createFromAsset(ctx.assets, "$file.ttf") }
        }
    }

    private fun scaleFor(id: String) = when (id) {
        "atomic", "cyber" -> 1.1f
        "gameboy", "cassette", "walkman" -> 1.22f
        "titanium" -> .91f
        else -> 1f
    }

    private fun titlePaint(ctx: Context, id: String, s: Shell) = TextPaint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = face(ctx, id)
        color = if (id == "gameboy" || id == "cassette") s.accent else Color.WHITE
        textSize = 40f * scaleFor(id)
    }

    private fun titleWidth(id: String, s: Shell): Int {
        val fraction = when (id) {
            "gameboy" -> .24f
            "cassette" -> .17f
            "walkman" -> .20f
            else -> .26f
        }
        return (s.bounds.width() * fraction).toInt()
    }

    private fun scrolls(title: String, paint: TextPaint, width: Int) =
        android.animation.ValueAnimator.areAnimatorsEnabled() && paint.measureText(title) > width

    fun hasScrollingTitle(ctx: Context, skin: String, title: String): Boolean {
        val id = skin.takeIf { it in shells } ?: "walkman"
        val s = shells.getValue(id)
        return scrolls(title, titlePaint(ctx, id, s), titleWidth(id, s))
    }

    // The host reapplies RemoteViews on progress changes. Keep the same children
    // mounted so that reapplying the artwork cannot reset the flipper's index.
    private val slices = intArrayOf(
        R.id.title_part_0, R.id.title_part_1, R.id.title_part_2, R.id.title_part_3,
        R.id.title_part_4, R.id.title_part_5, R.id.title_part_6, R.id.title_part_7,
        R.id.title_part_8, R.id.title_part_9, R.id.title_part_10, R.id.title_part_11
    )

    fun addTitle(ctx: Context, views: android.widget.RemoteViews, skin: String, title: String) {
        val id = skin.takeIf { it in shells } ?: "walkman"
        val s = shells.getValue(id)
        val paint = titlePaint(ctx, id, s)
        val width = titleWidth(id, s)
        if (!scrolls(title, paint, width)) {
            views.setViewVisibility(R.id.widget_ticker, android.view.View.GONE)
            return
        }
        val baseline = s.lcd.top - s.bounds.top + s.lcd.height() * .36f
        // An integral number of copies makes the last-to-first seam identical
        // to every other tile boundary. Allow a short gap between repetitions.
        val stripWidth = width * slices.size
        val text = TextUtils.ellipsize(title, paint, stripWidth - 42f, TextUtils.TruncateAt.END).toString()
        val length = paint.measureText(text)
        val copies = (stripWidth / (length + 42f)).toInt().coerceAtLeast(1)
        val pitch = stripWidth.toFloat() / copies
        paint.textScaleX = ((pitch - 42f) / length).coerceIn(1f, 1.06f)
        for ((i, viewId) in slices.withIndex()) {
            // Transparent rows need little resolution. Keep the payload small for launchers.
            val tile = Bitmap.createBitmap(width, s.bounds.height() * 2 / 3, Bitmap.Config.ARGB_8888)
            val canvas = Canvas(tile)
            canvas.scale(1f, tile.height.toFloat() / s.bounds.height())
            for (copy in 0 until copies) {
                val origin = copy * pitch - i * width
                if (origin < width && origin + pitch > 0) canvas.drawText(text, origin, baseline, paint)
            }
            views.setImageViewBitmap(viewId, tile)
        }
        views.setViewVisibility(R.id.widget_ticker, android.view.View.VISIBLE)
    }

    fun render(ctx: Context, state: SpotMelWidgetProvider.Companion.WidgetState, cover: Bitmap?): Bitmap {
        val id = state.skin.takeIf { it in shells } ?: "walkman"
        val s = shells.getValue(id)
        val face = base(ctx, s).copy(Bitmap.Config.ARGB_8888, true)
        val c = Canvas(face)
        c.translate(-s.bounds.left.toFloat(),-s.bounds.top.toFloat())
        val mono = id == "gameboy"
        val ink = if (mono || id == "cassette") s.accent else Color.WHITE
        val p = TextPaint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val x = s.key.x.toFloat()
        val y = s.key.y.toFloat()
        p.color = when(id) {
            "classic","cassette","walkman" -> 0xff332c28.toInt()
            "gameboy" -> Color.WHITE
            else -> s.accent
        }
        if (state.isPlaying) {
            for (offset in listOf(-10f,10f)) c.drawRoundRect(x+offset-5,y-19,x+offset+5,y+19,4f,4f,p)
        } else c.drawPath(Path().apply { moveTo(x-12,y-21);lineTo(x+20,y);lineTo(x-12,y+21);close() },p)

        val r = RectF(s.lcd)
        val h = r.height()
        val w = r.width()
        c.translate(r.left,r.top)
        val size = h*.76f
        val art = RectF(14f,h*.12f,14f+size,h*.88f)
        c.save()
        c.clipPath(Path().apply { addRoundRect(art,7f,7f,Path.Direction.CW) })
        if (cover != null) {
            val side = minOf(cover.width,cover.height)
            val l = (cover.width-side)/2
            val t = (cover.height-side)/2
            if(mono) p.colorFilter = ColorMatrixColorFilter(floatArrayOf(
                .16f,.32f,.06f,0f,25f, .16f,.32f,.06f,0f,43f, .08f,.16f,.03f,0f,15f, 0f,0f,0f,1f,0f))
            c.drawBitmap(cover,Rect(l,t,l+side,t+side),art,p)
            p.colorFilter = null
        } else {
            p.color = s.accent
            c.drawCircle(art.centerX(),art.centerY(),size*.45f,p)
            p.color = if(mono) 0xffa7ba70.toInt() else Color.BLACK
            c.drawCircle(art.centerX(),art.centerY(),size*.12f,p)
        }
        c.restore()
        val start = art.right + 16f
        val titleEnd = w - 68f
        val artistEnd = if (mono) w - 138f else w - 68f
        fun label(value: String, bold: Boolean, baseline: Float, maxRight: Float) {
            val avail = (maxRight - start).coerceAtLeast(16f)
            p.typeface = face(ctx, id)
            p.color = ink
            p.textSize = (if (bold) 39f else 30f) * scaleFor(id)
            if (p.measureText(value) > avail) p.textSize = (p.textSize - 5f).coerceAtLeast(16f)
            c.save()
            c.clipRect(start, 0f, maxRight, h - 24f)
            c.drawText(
                TextUtils.ellipsize(value, p, avail, TextUtils.TruncateAt.END).toString(),
                start,
                baseline,
                p
            )
            c.restore()
        }
        val title = state.title.ifBlank { "SpotMel" }
        if (!scrolls(title, titlePaint(ctx, id, s), titleWidth(id, s))) label(title, true, h * .34f, titleEnd)
        label(state.artist.ifBlank { "SpotMel" }, false, h * .60f, artistEnd)
        val liked = ctx.getDrawable(if (state.isLiked) R.drawable.ic_widget_heart_filled else R.drawable.ic_widget_heart_outline)!!.mutate()
        liked.setTint(if (state.isLiked) s.accent else ink)
        liked.setBounds(w.toInt() - 58, 12, w.toInt() - 14, 56)
        liked.draw(c)
        val barRight = if (mono) w - 140f else w - 18f
        val barTop = h - 23f
        val barBottom = h - 13f
        p.color = if (mono) 0x5520310c else 0xff41404a.toInt()
        c.drawRoundRect(start, barTop, barRight, barBottom, 5f, 5f, p)
        p.color = s.accent
        val fillRight = start + (barRight - start) * state.progress.coerceIn(0, 100) / 100f
        if (fillRight > start) {
            c.drawRoundRect(start, barTop, fillRight, barBottom, 5f, 5f, p)
        }
        if (mono) for (i in 0..10) {
            val left = w - 125f + i * 10f
            val bars = if (state.isPlaying) 1 + (i * 7 + state.progress / 2) % 4 else 1
            p.color = s.accent
            for (j in 0 until bars) c.drawRect(left, h - 19f - j * 8f, left + 7f, h - 13f - j * 8f, p)
        }
        return face
    }
}
