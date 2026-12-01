package dev.leftcar.viewer.stream

import android.app.Activity
import android.app.AlertDialog
import android.view.KeyEvent
import android.widget.ArrayAdapter
import android.widget.CheckBox
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Spinner

internal data class ShortcutModifier(val label: String, val code: Int, val mask: Int)

internal val shortcutModifiers = listOf(
    ShortcutModifier("Meta", KeyEvent.KEYCODE_META_LEFT, KeyEvent.META_META_ON),
    ShortcutModifier("Ctrl", KeyEvent.KEYCODE_CTRL_LEFT, KeyEvent.META_CTRL_ON),
    ShortcutModifier("Alt", KeyEvent.KEYCODE_ALT_LEFT, KeyEvent.META_ALT_ON),
    ShortcutModifier("Shift", KeyEvent.KEYCODE_SHIFT_LEFT, KeyEvent.META_SHIFT_ON),
)

internal fun sendShortcut(key: Int, modifiers: List<ShortcutModifier>, send: (Int, Int, Boolean) -> Boolean): Boolean {
    var mask = 0
    for (modifier in modifiers) {
        mask = mask or modifier.mask
        if (!send(modifier.code, mask, true)) return false
    }
    if (!send(key, mask, true) || !send(key, mask, false)) return false
    for (modifier in modifiers.asReversed()) {
        mask = mask and modifier.mask.inv()
        if (!send(modifier.code, mask, false)) return false
    }
    return true
}

internal fun showShortcutDialog(activity: Activity, submit: (Int, List<ShortcutModifier>) -> Unit): AlertDialog {
    val keys = buildList<Pair<String, Int>> {
        add("Space" to KeyEvent.KEYCODE_SPACE)
        add("Tab" to KeyEvent.KEYCODE_TAB)
        add("Esc" to KeyEvent.KEYCODE_ESCAPE)
        val pc = " (Linux / Windows)"
        add("Print Screen$pc" to KeyEvent.KEYCODE_SYSRQ)
        add("Scroll Lock$pc" to KeyEvent.KEYCODE_SCROLL_LOCK)
        add("Pause / Break$pc" to KeyEvent.KEYCODE_BREAK)
        for (i in 1..24) {
            val code = if (i <= 12) KeyEvent.KEYCODE_F1 + i - 1 else KeyEvent.KEYCODE_F13 + i - 13
            add((if (i <= 20) "F$i" else "F$i$pc") to code)
        }
        for (i in 'A'..'Z') add(i.toString() to KeyEvent.KEYCODE_A + (i - 'A'))
        for (i in 0..9) add(i.toString() to KeyEvent.KEYCODE_0 + i)
        addAll(listOf(
            "Enter" to KeyEvent.KEYCODE_ENTER, "Backspace" to KeyEvent.KEYCODE_DEL,
            "Delete" to KeyEvent.KEYCODE_FORWARD_DEL, "Insert" to KeyEvent.KEYCODE_INSERT,
            "Home" to KeyEvent.KEYCODE_MOVE_HOME, "End" to KeyEvent.KEYCODE_MOVE_END,
            "Page Up" to KeyEvent.KEYCODE_PAGE_UP, "Page Down" to KeyEvent.KEYCODE_PAGE_DOWN,
            "↑" to KeyEvent.KEYCODE_DPAD_UP, "↓" to KeyEvent.KEYCODE_DPAD_DOWN,
            "←" to KeyEvent.KEYCODE_DPAD_LEFT, "→" to KeyEvent.KEYCODE_DPAD_RIGHT,
            "Menu$pc" to KeyEvent.KEYCODE_MENU, "Caps Lock" to KeyEvent.KEYCODE_CAPS_LOCK,
            "Num Lock" to KeyEvent.KEYCODE_NUM_LOCK,
            "Vol +" to KeyEvent.KEYCODE_VOLUME_UP, "Vol −" to KeyEvent.KEYCODE_VOLUME_DOWN,
            "Mute" to KeyEvent.KEYCODE_VOLUME_MUTE, "Play / Pause$pc" to KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
            "Stop$pc" to KeyEvent.KEYCODE_MEDIA_STOP, "Next$pc" to KeyEvent.KEYCODE_MEDIA_NEXT,
            "Previous$pc" to KeyEvent.KEYCODE_MEDIA_PREVIOUS,
        ))
        for (code in (KeyEvent.KEYCODE_GRAVE..KeyEvent.KEYCODE_SLASH) +
            (KeyEvent.KEYCODE_COMMA..KeyEvent.KEYCODE_PERIOD) + (KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_EQUALS)) {
            add(KeyEvent.keyCodeToString(code).removePrefix("KEYCODE_").replace('_', ' ') to code)
        }
    }
    val body = LinearLayout(activity).apply { orientation = LinearLayout.VERTICAL }
    val choices = shortcutModifiers.map { modifier ->
        CheckBox(activity).apply {
            text = modifier.label
            isChecked = modifier.code == KeyEvent.KEYCODE_META_LEFT
            body.addView(this)
        }
    }
    val target = Spinner(activity, Spinner.MODE_DIALOG).apply {
        prompt = ViewerStrings.shortcutKey
        adapter = ArrayAdapter(activity, android.R.layout.simple_spinner_dropdown_item, keys.map { it.first })
        body.addView(this)
    }
    return AlertDialog.Builder(activity)
        .setTitle(ViewerStrings.sendShortcut)
        .setView(ScrollView(activity).apply { addView(body) })
        .setNegativeButton(android.R.string.cancel, null)
        .setPositiveButton(ViewerStrings.send) { _, _ ->
            submit(keys[target.selectedItemPosition].second, shortcutModifiers.filterIndexed { index, _ -> choices[index].isChecked })
        }
        .show()
}
