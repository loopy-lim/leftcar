package dev.leftcar.viewer.stream

import org.junit.Assert.*
import org.junit.Test

class StreamInputLanguageTest {
    @Test fun `the Host input source follows the IME only while a hardware keyboard is attached`() {
        assertTrue(hardwareKeyboardAttached(android.content.res.Configuration.KEYBOARD_QWERTY))
        assertFalse(hardwareKeyboardAttached(android.content.res.Configuration.KEYBOARD_NOKEYS))
        assertFalse(hardwareKeyboardAttached(android.content.res.Configuration.KEYBOARD_UNDEFINED))
        assertFalse(hardwareKeyboardAttached(android.content.res.Configuration.KEYBOARD_12KEY))
    }
    @Test fun `Korean subtype takes priority over its English physical keyboard layout hint`() {
        assertEquals(2, streamInputLanguage("ko-KR", "ko_KR", "en-Latn-US"))
        assertEquals(1, streamInputLanguage("", "", "en-Latn-US"))
        assertEquals(2, streamInputLanguage("", "ko_KR", "en"))
        assertNull(streamInputLanguage("ja-JP", "", "en"))
        assertNull(streamInputLanguage("", "", ""))
    }

    @Test fun `only active streams send language and retries do not toggle twice`() {
        val sync = StreamInputLanguageSync()
        val sent = mutableListOf<Int>()
        val send: (Int) -> Boolean = { sent.add(it); true }
        assertFalse(sync.update(2, false, send))
        assertTrue(sent.isEmpty())
        assertTrue(sync.update(2, true, send))
        assertTrue(sync.update(2, true, send))
        assertTrue(sync.update(1, true, send))
        assertEquals(listOf(2, 1), sent)
        sync.update(1, false, send)
        assertTrue(sync.update(1, true, send))
        assertEquals(listOf(2, 1, 1), sent)
    }

    @Test fun `capability not ready is retried before the next hardware key`() {
        val sync = StreamInputLanguageSync()
        assertFalse(sync.update(2, true) { false })
        val order = mutableListOf<String>()
        assertTrue(sync.update(2, true) { order.add("language:$it"); true })
        order.add("key")
        assertEquals(listOf("language:2", "key"), order)
        sync.reset()
        assertFalse(sync.update(null, true) { fail("unknown language must not be sent"); true })
    }

    @Test fun `a rebind adopts the observed language instead of pushing it`() {
        val sync = StreamInputLanguageSync()
        val sent = mutableListOf<Int>()
        val send: (Int) -> Boolean = { sent.add(it); true }
        assertTrue(sync.update(2, true, send))
        sync.hold(2)
        assertFalse(sync.update(1, false, send))
        assertFalse(sync.update(1, true, send))
        assertFalse(sync.update(1, true, send))
        assertTrue(sync.update(1, true, send))
        assertEquals(listOf(2), sent)
        assertTrue(sync.update(2, true, send))
        assertEquals(listOf(2, 2), sent)
        sync.clear()
        assertTrue(sync.update(1, true, send))
        assertEquals(listOf(2, 2, 1), sent)
    }
}
