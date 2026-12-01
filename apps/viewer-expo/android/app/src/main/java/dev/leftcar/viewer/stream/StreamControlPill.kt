package dev.leftcar.viewer.stream

import android.content.Context
import android.view.View
import android.view.ViewGroup

internal class StreamControlPill(context: Context) : ViewGroup(context) {
    private data class Line(val children: MutableList<View> = mutableListOf(), var width: Int = 0, var height: Int = 0)
    private val lines = mutableListOf<Line>()

    override fun generateDefaultLayoutParams() = LayoutParams(LayoutParams.WRAP_CONTENT, LayoutParams.WRAP_CONTENT)

    override fun onMeasure(widthMeasureSpec: Int, heightMeasureSpec: Int) {
        val horizontal = paddingLeft + paddingRight
        val available = (MeasureSpec.getSize(widthMeasureSpec) - horizontal).coerceAtLeast(0)
        lines.clear()
        for (i in 0 until childCount) {
            val child = getChildAt(i)
            if (child.visibility == GONE) continue
            measureChild(child, widthMeasureSpec, heightMeasureSpec)
            val line = lines.lastOrNull()?.takeIf { it.width + child.measuredWidth <= available }
                ?: Line().also(lines::add)
            line.children.add(child)
            line.width += child.measuredWidth
            line.height = maxOf(line.height, child.measuredHeight)
        }
        setMeasuredDimension(
            resolveSize(horizontal + (lines.maxOfOrNull { it.width } ?: 0), widthMeasureSpec),
            resolveSize(paddingTop + lines.sumOf { it.height } + paddingBottom, heightMeasureSpec),
        )
    }

    override fun onLayout(changed: Boolean, left: Int, top: Int, right: Int, bottom: Int) {
        var y = paddingTop
        for (line in lines) {
            var x = paddingLeft + (width - paddingLeft - paddingRight - line.width) / 2
            for (child in line.children) {
                val childY = y + (line.height - child.measuredHeight) / 2
                child.layout(x, childY, x + child.measuredWidth, childY + child.measuredHeight)
                x += child.measuredWidth
            }
            y += line.height
        }
    }
}
