package dev.leftcar.viewer.stream

import android.graphics.Bitmap
import android.graphics.Canvas
import android.os.Handler
import android.os.Looper
import android.util.Base64
import android.view.PixelCopy
import java.io.ByteArrayOutputStream
import java.util.concurrent.Executors
import kotlin.math.roundToInt

internal object StreamPreviewCapture {
    private val encoder = Executors.newSingleThreadExecutor()
    private const val MAX_EDGE = 384

    fun capture(surfaces: StreamSurfaces, current: () -> Boolean, complete: (String?) -> Unit) {
        val views = listOfNotNull(surfaces.left, surfaces.right)
        if (!current() || views.any { it.width <= 0 || it.height <= 0 }) return complete(null)
        val width = views.sumOf { it.width }
        val height = views.first().height
        val scale = minOf(1.0, MAX_EDGE.toDouble() / maxOf(width, height))
        val w = (width * scale).roundToInt().coerceAtLeast(views.size)
        val h = (height * scale).roundToInt().coerceAtLeast(1)
        val main = Handler(Looper.getMainLooper())
        val tiles = mutableListOf<Bitmap>()
        fun fail() {
            tiles.forEach { it.recycle() }
            complete(null)
        }
        fun copy(index: Int, offset: Int) {
            if (!current()) return fail()
            val tileWidth = if (index == views.lastIndex) w - offset else
                (views[index].width * scale).roundToInt().coerceIn(1, w - 1)
            val tile = Bitmap.createBitmap(tileWidth, h, Bitmap.Config.ARGB_8888)
            tiles += tile
            try {
                PixelCopy.request(views[index], tile, { status ->
                    when {
                        status != PixelCopy.SUCCESS || !current() -> fail()
                        index < views.lastIndex -> copy(index + 1, offset + tileWidth)
                        else -> encoder.execute {
                            val image = try { encode(tiles, w, h) } finally { tiles.forEach { it.recycle() } }
                            main.post { complete(image.takeIf { current() }) }
                        }
                    }
                }, main)
            } catch (_: IllegalArgumentException) {
                fail()
            }
        }
        copy(0, 0)
    }

    internal fun encode(tiles: List<Bitmap>, width: Int, height: Int): String? {
        val image = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
        return try {
            val canvas = Canvas(image)
            var x = 0
            for (tile in tiles) {
                canvas.drawBitmap(tile, x.toFloat(), 0f, null)
                x += tile.width
            }
            val bytes = ByteArrayOutputStream()
            if (!image.compress(Bitmap.CompressFormat.JPEG, 75, bytes)) return null
            "data:image/jpeg;base64," + Base64.encodeToString(bytes.toByteArray(), Base64.NO_WRAP)
        } catch (_: RuntimeException) {
            null
        } finally {
            image.recycle()
        }
    }
}
