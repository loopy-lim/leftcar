package dev.leftcar.viewer.stream

import android.app.Activity
import android.graphics.Typeface
import android.widget.TextView
import kotlin.math.roundToInt

internal data class RenderedFpsPoint(val frames: Long, val sampledAtMs: Long)
internal data class RenderedFpsSample(val history: List<RenderedFpsPoint>, val displayedFps: Double?)
internal const val FPS_WINDOW_POINTS = 8
internal const val FPS_WINDOW_MIN_MS = 500L

internal fun nextRenderedFpsSample(previous: RenderedFpsSample?, renderedFrames: Long, nowMs: Long): RenderedFpsSample {
    val newest = previous?.history?.lastOrNull()
    if (previous == null || newest == null || renderedFrames < newest.frames || nowMs <= newest.sampledAtMs) {
        return RenderedFpsSample(listOf(RenderedFpsPoint(renderedFrames, nowMs)), null)
    }
    val history = (previous.history + RenderedFpsPoint(renderedFrames, nowMs)).takeLast(FPS_WINDOW_POINTS)
    val anchor = history.first()
    val elapsedMs = (nowMs - anchor.sampledAtMs).coerceAtLeast(1L)
    val displayedFps = if (elapsedMs >= FPS_WINDOW_MIN_MS) {
        ((renderedFrames - anchor.frames) * 1_000.0 / elapsedMs).coerceIn(0.0, 240.0)
    } else previous.displayedFps
    return RenderedFpsSample(history, displayedFps)
}

internal const val HUD_FPS_IDLE_ENTER_RATIO = 0.85
internal const val HUD_FPS_IDLE_EXIT_RATIO = 0.93
internal const val HUD_FPS_IDLE_HOLD_MS = 1_500L
internal enum class HudFpsBadgeMode { ACTIVE, IDLE }
internal data class HudFpsBadgeState(val mode: HudFpsBadgeMode = HudFpsBadgeMode.ACTIVE, val lowFpsSinceMs: Long? = null)

internal fun nextHudFpsBadgeState(previous: HudFpsBadgeState, displayedFps: Double?, sourceFps: Int, lossDelta: Int, staleDelta: Int, nowMs: Long): HudFpsBadgeState {
    if (lossDelta > 0 || staleDelta > 0 || displayedFps == null || sourceFps <= 0) return HudFpsBadgeState()
    return when {
        displayedFps < sourceFps * HUD_FPS_IDLE_ENTER_RATIO -> {
            val since = previous.lowFpsSinceMs ?: nowMs
            val idle = previous.mode == HudFpsBadgeMode.IDLE || nowMs - since >= HUD_FPS_IDLE_HOLD_MS
            HudFpsBadgeState(if (idle) HudFpsBadgeMode.IDLE else HudFpsBadgeMode.ACTIVE, since)
        }
        displayedFps >= sourceFps * HUD_FPS_IDLE_EXIT_RATIO -> HudFpsBadgeState()
        else -> previous
    }
}

internal fun persistentFpsText(displayedFps: Double?): String =
    displayedFps?.takeIf { it.isFinite() && it >= 0.0 }?.let { "${it.roundToInt()} FPS" } ?: "-- FPS"

internal fun persistentFpsBadgeText(displayedFps: Double?, mode: HudFpsBadgeMode, language: String = ViewerStrings.language): String = when (mode) {
    HudFpsBadgeMode.ACTIVE -> persistentFpsText(displayedFps)
    HudFpsBadgeMode.IDLE -> if (language == "en") "IDLE(${persistentFpsText(displayedFps)})" else "유휴(${persistentFpsText(displayedFps)})"
}

internal fun persistentFpsContentDescription(displayedFps: Double?, mode: HudFpsBadgeMode = HudFpsBadgeMode.ACTIVE, language: String = ViewerStrings.language): String {
    val rate = persistentFpsText(displayedFps)
    return when (mode) {
        HudFpsBadgeMode.ACTIVE -> if (language == "en") "Actual render rate $rate" else "실제 렌더링 속도 $rate"
        HudFpsBadgeMode.IDLE -> if (language == "en") "Screen idle, render rate $rate" else "화면 유휴, 렌더링 속도 $rate"
    }
}

internal class StreamFpsLabel(activity: Activity) : TextView(activity) {
    init {
        setTextColor(StreamUiTokens.INK)
        textSize = 13f * StreamPanelDensity.scaleOf(activity)
        typeface = Typeface.MONOSPACE
        update(null)
    }

    fun update(rate: Double?, mode: HudFpsBadgeMode = HudFpsBadgeMode.ACTIVE) {
        val next = persistentFpsBadgeText(rate, mode)
        if (text.toString() == next) return
        text = next
        contentDescription = persistentFpsContentDescription(rate, mode)
    }
}
