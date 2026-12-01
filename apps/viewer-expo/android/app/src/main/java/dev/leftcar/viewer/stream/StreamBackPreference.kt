package dev.leftcar.viewer.stream

import android.content.Context

internal object StreamBackPreference {
    private const val KEY = "closeStreamOnBack"

    fun closesWindow(context: Context) = context.getSharedPreferences("leftcar_viewer", Context.MODE_PRIVATE)
        .getBoolean(KEY, false)

    fun save(context: Context, close: Boolean) = context.getSharedPreferences("leftcar_viewer", Context.MODE_PRIVATE)
        .edit().putBoolean(KEY, close).commit()
}
