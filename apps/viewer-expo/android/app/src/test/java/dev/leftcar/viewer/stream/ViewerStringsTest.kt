package dev.leftcar.viewer.stream

import org.junit.Assert.assertTrue
import org.junit.Test

class ViewerStringsTest {
    @Test
    fun `the request names the action and the confirmation names the computer in both languages`() {
        try {
            ViewerStrings.applyLanguage("ko")
            assertTrue(ViewerStrings.inputLockedBanner.contains("허용 요청"))
            assertTrue(ViewerStrings.inputRequestSent.contains("컴퓨터에서 허용"))
            ViewerStrings.applyLanguage("en")
            assertTrue(ViewerStrings.inputLockedBanner.contains("Request control"))
            assertTrue(ViewerStrings.inputRequestSent.contains("Approve on the computer"))
        } finally {
            ViewerStrings.applyLanguage("ko")
        }
    }

}
