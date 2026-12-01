package dev.leftcar.viewer.stream

import android.content.DialogInterface
import android.content.Intent
import android.view.InputDevice
import android.view.KeyEvent
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.Shadows.shadowOf
import android.os.Looper
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.shadows.ShadowAlertDialog
import org.robolectric.util.ReflectionHelpers
import org.robolectric.util.ReflectionHelpers.ClassParameter.from

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], manifest = Config.NONE, shadows = [PresentationNativeShadow::class, ValidSurfaceShadow::class, PresentationSurfaceViewShadow::class])
class StreamWindowSafetyTest {
    @org.junit.After fun resetInputGate() {
        PresentationNativeShadow.inputEnabled = 0
        PresentationNativeShadow.keyEvents.clear()
    }

    @Test fun `mouse back events cannot close the stream or open an exit dialog`() {
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "mouse-back-safety").putExtra("host", "192.168.0.2")).create().start().resume()
        val activity = controller.get()
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
            val event = KeyEvent(1L, 2L, action, KeyEvent.KEYCODE_BACK, 0, 0, 3, 0, 0, InputDevice.SOURCE_MOUSE)
            assertTrue(activity.dispatchKeyEvent(event))
        }
        assertFalse(activity.isFinishing)
        assertNull(ShadowAlertDialog.getLatestAlertDialog())
        controller.pause().stop().destroy()
    }

    @Test fun `receiver feedback timeout retains the stream window for reconnection`() {
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "feedback-safety").putExtra("host", "192.168.0.2")).create()
        ReflectionHelpers.callInstanceMethod<Void>(controller.get(), "handleTermination", from(Int::class.javaPrimitiveType!!, 1))
        assertFalse(controller.get().isFinishing)
        controller.destroy()
    }

    @Test fun `gesture and virtual Back send Escape only when control is granted`() {
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "system-back").putExtra("host", "192.168.0.2")).create().start().resume()
        val activity = controller.get()
        assertFalse(StreamBackPreference.closesWindow(activity))
        PresentationNativeShadow.inputEnabled = 0
        activity.onBackPressedDispatcher.onBackPressed()
        assertTrue(PresentationNativeShadow.keyEvents.isEmpty())
        PresentationNativeShadow.inputEnabled = 1
        activity.onBackPressedDispatcher.onBackPressed()
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
            activity.dispatchKeyEvent(KeyEvent(action, KeyEvent.KEYCODE_BACK))
        }
        val tap = listOf(Triple(KeyEvent.KEYCODE_ESCAPE, true, 0), Triple(KeyEvent.KEYCODE_ESCAPE, false, 0))
        assertEquals(tap + tap, PresentationNativeShadow.keyEvents)
        assertNull(ShadowAlertDialog.getLatestAlertDialog())
        assertFalse(activity.isFinishing)
        controller.pause().stop().destroy()
    }

    @Test fun `system back offers to close only when selected and cancel keeps it open`() {
        PresentationNativeShadow.inputEnabled = 1
        PresentationNativeShadow.keyEvents.clear()
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "back-escape").putExtra("host", "192.168.0.2")).create().start().resume()
        val activity = controller.get()
        assertTrue(StreamBackPreference.save(activity.applicationContext, true))
        activity.onBackPressedDispatcher.onBackPressed()
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse(activity.isFinishing)
        val dialog = ShadowAlertDialog.getLatestAlertDialog()
        assertTrue(dialog.isShowing)
        dialog.getButton(DialogInterface.BUTTON_NEGATIVE).performClick()
        shadowOf(Looper.getMainLooper()).idle()
        assertFalse(dialog.isShowing)
        assertFalse(activity.isFinishing)
        assertTrue(PresentationNativeShadow.keyEvents.isEmpty())
        controller.pause().stop().destroy()
    }

    @Test fun `hardware keyboard back key sends remote Escape down and up`() {
        PresentationNativeShadow.inputEnabled = 1
        PresentationNativeShadow.keyEvents.clear()
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "hw-back-escape").putExtra("host", "192.168.0.2")).create().start().resume()
        val activity = controller.get()
        for (action in listOf(KeyEvent.ACTION_DOWN, KeyEvent.ACTION_UP)) {
            val event = KeyEvent(1L, 2L, action, KeyEvent.KEYCODE_BACK, 0, 0, 3, 0, 0, InputDevice.SOURCE_KEYBOARD)
            assertTrue(activity.dispatchKeyEvent(event))
        }
        assertFalse(activity.isFinishing)
        assertNull(ShadowAlertDialog.getLatestAlertDialog())
        assertEquals(
            listOf(Triple(KeyEvent.KEYCODE_ESCAPE, true, 0), Triple(KeyEvent.KEYCODE_ESCAPE, false, 0)),
            PresentationNativeShadow.keyEvents,
        )
        controller.pause().stop().destroy()
    }

    @Test fun `stream activity keeps screen on while visible`() {
        val controller = Robolectric.buildActivity(StreamActivity::class.java,
            Intent().putExtra("instance", "keep-screen-on").putExtra("host", "192.168.0.2")).create().start().resume()
        val activity = controller.get()
        assertTrue((activity.window.attributes.flags and android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) != 0)
        controller.pause().stop().destroy()
    }
}
