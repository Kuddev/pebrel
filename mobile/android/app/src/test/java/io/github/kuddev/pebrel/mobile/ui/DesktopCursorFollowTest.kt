package io.github.kuddev.pebrel.mobile.ui

import android.graphics.Color
import android.graphics.Typeface
import android.os.SystemClock
import android.view.MotionEvent
import io.github.kuddev.pebrel.terminal.TerminalFrame
import io.github.kuddev.pebrel.terminal.TerminalHistory
import io.github.kuddev.pebrel.terminal.TerminalInputTarget
import io.github.kuddev.pebrel.terminal.TerminalRow
import io.github.kuddev.pebrel.terminal.TerminalSnapshotView
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28], manifest = Config.NONE)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class DesktopCursorFollowTest {
    private fun view(wrap: Boolean = false) = TerminalSnapshotView(RuntimeEnvironment.getApplication()).apply {
        setFont(Typeface.MONOSPACE, 20)
        wrapLines = wrap
        layout(0, 0, if (wrap) 65 else 600, 150)
    }

    private fun frame(visible: Boolean, x: Int = 1, y: Int = 12, first: Long = 0,
                      application: Boolean = false, marker: Char = 'a') = TerminalFrame(
        Array(40) { n ->
            val text = "$marker$n".padEnd(20)
            val cells = IntArray(text.length * 6)
            for (i in text.indices) {
                cells[i * 6] = i
                cells[i * 6 + 1] = 1
                cells[i * 6 + 2] = 1
                cells[i * 6 + 3] = Color.WHITE
                cells[i * 6 + 4] = Color.BLACK
            }
            TerminalRow(text, cells)
        },
        intArrayOf(20, 40, x, y, if (visible) 1 else 0, Color.BLACK, Color.WHITE, 2),
        history = TerminalHistory(first, 0, first + 40, first, 40, application),
    )

    private fun TerminalSnapshotView.field(name: String) = TerminalSnapshotView::class.java
        .getDeclaredField(name).apply { isAccessible = true }.get(this)
    private val TerminalSnapshotView.offset get() = field("offsetY") as Float
    private val TerminalSnapshotView.rowHeight get() = field("cellHeight") as Float
    private val TerminalSnapshotView.projection get() = field("renderedFrame") as TerminalFrame

    @Test fun hidingAndShowingTheStationaryCursorNeverMovesEitherDesktopScreen() {
        for (application in listOf(false, true)) for (wrap in listOf(false, true)) {
            val view = view(wrap)
            view.frame = frame(true, application = application)
            val y = view.offset
            assertTrue(y > 0f)
            for (visible in listOf(false, false, true, true, false, true)) {
                view.frame = frame(visible, application = application, marker = 'b')
                assertEquals("application=$application wrap=$wrap visible=$visible", y, view.offset, .01f)
                assertEquals(visible, view.projection.cursorVisible)
                assertTrue(view.projection.rows.first()!!.text.startsWith('b'))
            }
        }
    }

    @Test fun aHiddenCursorOnWrappedPaddingDoesNotCollapseItsVisualRows() {
        val view = view(wrap = true)
        view.frame = frame(true, x = 18)
        val rows = view.projection.rows.size
        val y = view.offset
        assertTrue(rows > 40)
        repeat(2) {
            view.frame = frame(false, x = 18)
            assertFalse(view.projection.cursorVisible)
            assertEquals(rows, view.projection.rows.size)
            assertEquals(y, view.offset, .01f)
        }
        view.frame = frame(true, x = 18)
        assertEquals(y, view.offset, .01f)
    }

    @Test fun nearTailSwipeStaysPutUntilTheUserRequestsInput() {
        val view = view()
        view.frame = frame(true)
        val distance = 39 * view.rowHeight - view.height - view.offset
        val down = SystemClock.uptimeMillis()
        fun touch(action: Int, time: Long, y: Float) {
            val e = MotionEvent.obtain(down, down + time, action, 16f, y, 0)
            view.dispatchTouchEvent(e)
            e.recycle()
        }
        touch(MotionEvent.ACTION_DOWN, 0, 100f)
        touch(MotionEvent.ACTION_MOVE, 30, 100f - distance)
        touch(MotionEvent.ACTION_CANCEL, 60, 100f - distance)
        val anchor = view.offset
        assertEquals(39 * view.rowHeight - view.height, anchor, .01f)
        assertTrue(view.field("followOutput") as Boolean)
        for (visible in listOf(false, true, true)) {
            view.frame = frame(visible)
            assertEquals(anchor, view.offset, .01f)
        }
        view.inputTarget = object : TerminalInputTarget {
            override fun text(text: String) = true
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int) = true
        }
        view.showKeyboard()
        assertTrue(view.offset <= 12 * view.rowHeight)
        val typing = view.offset
        view.frame = frame(false)
        assertEquals(typing, view.offset, .01f)
        view.frame = frame(true, y = 35)
        assertTrue(view.offset >= 36 * view.rowHeight - view.height - .01f)
    }

    @Test fun resizingWhileTheCursorIsHiddenStillKeepsItsLineVisible() {
        val view = view()
        view.frame = frame(true)
        view.frame = frame(false)
        view.layout(0, 0, view.width, 90)
        val offset = view.offset
        assertTrue(13 * view.rowHeight - offset <= view.height + .01f)
        assertTrue(offset <= 12 * view.rowHeight)
        view.frame = frame(true)
        assertEquals(offset, view.offset, .01f)
    }

    @Test fun cursorMotionNewHistoryAndFirstHiddenFrameStillFollow() {
        val view = view()
        val tail = 40 * view.rowHeight - view.height
        view.frame = frame(true)
        val initial = view.offset
        view.frame = frame(false)
        view.frame = frame(true, y = 30)
        assertTrue(view.offset > initial)
        view.frame = frame(false, y = 30, first = 1)
        assertEquals(tail, view.offset, .01f)
        view.frame = frame(true, y = 3, first = 1)
        assertTrue(view.offset <= 3 * view.rowHeight)
        view.frame = frame(false, y = 3, application = true)
        assertEquals(tail, view.offset, .01f)
        view.frame = frame(true, y = 10)
        view.frame = null
        view.frame = frame(false, y = 10)
        assertEquals(tail, view.offset, .01f)
    }
}
