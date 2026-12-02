package dev.leftcar.viewer.stream

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.util.Base64
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class StreamPreviewCaptureTest {
    private fun tile(width: Int, color: Int) = Bitmap.createBitmap(width, 16, Bitmap.Config.ARGB_8888).apply { eraseColor(color) }

    @Test fun `split preview keeps the left and right decoded content in order`() {
        val uri = StreamPreviewCapture.encode(listOf(tile(24, Color.RED), tile(32, Color.BLUE)), 56, 16)!!
        val jpeg = Base64.decode(uri.removePrefix("data:image/jpeg;base64,"), Base64.DEFAULT)
        val result = BitmapFactory.decodeByteArray(jpeg, 0, jpeg.size)
        assertEquals(56, result.width)
        assertEquals(16, result.height)
        assertTrue(Color.red(result.getPixel(8, 8)) > 200)
        assertTrue(Color.blue(result.getPixel(40, 8)) > 200)
    }

    @Test fun `a successful copy of a black desktop is valid content`() {
        val black = tile(16, Color.BLACK)
        assertNotNull(StreamPreviewCapture.encode(listOf(black), 16, 16))
        assertNotNull(StreamPreviewCapture.encode(listOf(tile(16, Color.RED), black), 32, 16))
    }
}
