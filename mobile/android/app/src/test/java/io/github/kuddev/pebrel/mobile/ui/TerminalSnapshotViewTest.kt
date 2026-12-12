package io.github.kuddev.pebrel.mobile.ui

import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.Paint
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View
import android.app.Activity
import android.view.KeyEvent
import android.view.inputmethod.EditorInfo
import androidx.test.core.app.ApplicationProvider
import io.github.kuddev.pebrel.mobile.connection.decodeDesktopScreen
import io.github.kuddev.pebrel.terminal.GhosttyView
import io.github.kuddev.pebrel.terminal.SessionTransport
import io.github.kuddev.pebrel.terminal.TerminalCallbacks
import io.github.kuddev.pebrel.terminal.TerminalHistory
import io.github.kuddev.pebrel.terminal.TerminalFrame
import io.github.kuddev.pebrel.terminal.TerminalRow
import io.github.kuddev.pebrel.terminal.TerminalSession
import io.github.kuddev.pebrel.terminal.TerminalSnapshotView
import io.github.kuddev.pebrel.terminal.TerminalInputTarget
import io.github.kuddev.pebrel.mobile.session.DisplayPreferences
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.Robolectric
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class TerminalSnapshotViewTest {
    @Test fun floatingComposerKeepsTheCursorAboveItsInset() {
        val view = view(*Array(30) { row("abcd") }, height = 200)
        val frame = TerminalFrame(Array(30) { row("abcd") }, intArrayOf(4, 30, 0, 29, 1, background, red, 2))
        view.frame = frame
        view.bottomOverlayInset = 72
        val cellHeight = TerminalSnapshotView::class.java.getDeclaredField("cellHeight").apply { isAccessible = true }.getFloat(view)
        val offset = TerminalSnapshotView::class.java.getDeclaredField("offsetY").apply { isAccessible = true }.getFloat(view)
        assertTrue((frame.cursorY + 1) * cellHeight - offset <= 128.01f)
        assertSame(frame, view.frame)
        view.bottomOverlayInset = 0
        val restored = TerminalSnapshotView::class.java.getDeclaredField("offsetY").apply { isAccessible = true }.getFloat(view)
        assertTrue((frame.cursorY + 1) * cellHeight - restored <= 200.01f)
    }

    @Test fun pagingKeepsTheSamePhysicalCellVisibleWithAndWithoutPhoneReflow() {
        for (wrapped in listOf(false, true)) {
            val view = view(*Array(200) { row("abcd") }, width = 39, height = 160)
            view.wrapLines = wrapped
            fun page(first: Long) = TerminalFrame(Array(200) { row("abcd") },
                intArrayOf(4, 200, 0, 0, 0, background, red, 2),
                history = TerminalHistory(first, 0, 500, 480, 20, false))
            view.frame = page(100)
            val y = TerminalSnapshotView::class.java.getDeclaredField("offsetY").apply { isAccessible = true }
            val height = TerminalSnapshotView::class.java.getDeclaredField("cellHeight").apply { isAccessible = true }.getFloat(view)
            TerminalSnapshotView::class.java.getDeclaredField("followOutput").apply { isAccessible = true }.setBoolean(view, false)
            val rowsPerSource = projected(view).rows.size / 200
            val before = 5.25f * height
            y.setFloat(view, before)
            view.frame = page(50)
            assertEquals("page replacement preserves physical cell and sub-row pixels, wrap=$wrapped",
                before + 50 * rowsPerSource * height, y.getFloat(view), .01f)
            val requests = mutableListOf<Long?>()
            view.onHistoryPage = { requests += it }
            view.scrollTarget = object : TerminalInputTarget {
                override val supportsScroll = true
                override fun scroll(lines: Int, column: Int, row: Int): Boolean = error("history reading must not move the PC")
                override fun text(text: String): Boolean = error("history reading must not type")
                override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int): Boolean = error("history reading must not send keys")
            }
            val down = eventTime
            touch(view, down, MotionEvent.ACTION_DOWN, 10f to 20f)
            touch(view, down, MotionEvent.ACTION_MOVE, 10f to 20000f)
            touch(view, down, MotionEvent.ACTION_CANCEL, 10f to 20000f)
            assertTrue("read-only swipe requests the preceding page, wrap=$wrapped", requests.any { it != null && it < 50 })
            assertNull(view.inputTarget)
        }
    }

    @Test fun flingSurvivesAnInFlightHistoryPageAndKeyboardRequestsTheLiveTail() {
        val view = view(*Array(200) { row("abcd") }, height = 160)
        fun page(first: Long) = TerminalFrame(Array(200) { row("abcd") },
            intArrayOf(4, 200, 0, 0, 0, background, red, 2),
            history = TerminalHistory(first, 0, 500, 480, 20, false))
        view.frame = page(100)
        val requests = mutableListOf<Long?>()
        view.onHistoryPage = { requests += it }
        val y = TerminalSnapshotView::class.java.getDeclaredField("offsetY").apply { isAccessible = true }
        y.setFloat(view, 0f)
        eventTime = android.os.SystemClock.uptimeMillis()
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 20f to 20f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 70f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 130f)
        touch(view, down, MotionEvent.ACTION_UP, 20f to 150f)
        repeat(3) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        view.frame = page(50)
        val received = y.getFloat(view)
        repeat(3) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        assertTrue("page arrival must not require a second swipe", y.getFloat(view) < received)
        view.inputTarget = object : TerminalInputTarget {
            override fun text(text: String) = true
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int) = true
        }
        view.showKeyboard()
        assertNull("typing returns to the live tail", requests.last())
    }

    @Test fun localHistoryKeepsMovingAfterReleaseAndStopsAtTheNextTouch() {
        val view = view(*Array(80) { row("abcd") }, height = 160)
        val original = view.frame
        fun offset() = TerminalSnapshotView::class.java.getDeclaredField("offsetY")
            .apply { isAccessible = true }.getFloat(view)
        eventTime = android.os.SystemClock.uptimeMillis()
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 20f to 20f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 60f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 120f)
        touch(view, down, MotionEvent.ACTION_UP, 20f to 140f)
        val released = offset()
        repeat(4) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        assertTrue("history should coast after the finger lifts", offset() < released)
        val again = eventTime
        touch(view, again, MotionEvent.ACTION_DOWN, 20f to 100f)
        val stopped = offset()
        repeat(4) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        assertEquals("a new touch owns scrolling immediately", stopped, offset(), .01f)
        touch(view, again, MotionEvent.ACTION_CANCEL, 20f to 100f)
        assertSame("inertia never rewrites the source grid", original, view.frame)
    }

    @Test fun remoteEdgeFlingStopsWhenItsInputOwnerIsRemoved() {
        val view = view(row("abcd"), height = 200)
        val scrolls = mutableListOf<Int>()
        view.scrollTarget = object : TerminalInputTarget {
            override val supportsScroll = true
            override fun scroll(lines: Int, column: Int, row: Int): Boolean {
                scrolls += lines
                return true
            }
            override fun text(text: String): Boolean = error("fling must not type")
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int): Boolean =
                error("fling must not synthesize command keys")
        }
        eventTime = android.os.SystemClock.uptimeMillis()
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 20f to 20f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 80f)
        touch(view, down, MotionEvent.ACTION_MOVE, 20f to 140f)
        touch(view, down, MotionEvent.ACTION_UP, 20f to 170f)
        val released = scrolls.size
        repeat(5) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        assertTrue("inertia should continue the existing wheel route", scrolls.size > released)
        assertTrue(scrolls.all { it in 1..32 })
        view.scrollTarget = null
        val removed = scrolls.size
        repeat(5) {
            org.robolectric.shadows.ShadowSystemClock.advanceBy(java.time.Duration.ofMillis(16))
            view.computeScroll()
        }
        assertEquals("old ownership must not keep sending wheel requests", removed, scrolls.size)
    }

    @Test fun boundarySwipeForwardsWheelInComposerModeWithoutTypingOrResizing() {
        val view = view(row("abcd"), height = 200)
        val original = view.frame
        val scrolls = mutableListOf<Triple<Int, Int, Int>>()
        view.scrollTarget = object : TerminalInputTarget {
            override val supportsScroll = true
            override fun scroll(lines: Int, column: Int, row: Int): Boolean {
                scrolls += Triple(lines, column, row)
                return true
            }
            override fun text(text: String): Boolean = error("swipe must not type")
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int): Boolean =
                error("swipe must not send Page Up or cursor keys from the phone")
        }
        assertNull(view.inputTarget)
        fun swipe(from: Float, to: Float) {
            val down = eventTime
            touch(view, down, MotionEvent.ACTION_DOWN, 16f to from)
            touch(view, down, MotionEvent.ACTION_MOVE, 16f to to)
            touch(view, down, MotionEvent.ACTION_UP, 16f to to)
        }
        swipe(24f, 160f)
        assertTrue(scrolls.any { it.first > 0 })
        swipe(160f, 24f)
        assertTrue(scrolls.any { it.first < 0 })
        assertTrue(scrolls.all { it.second in 0..3 && it.third == 0 })
        val count = scrolls.size
        pinch(view)
        assertEquals(count, scrolls.size)
        view.scrollTarget = null
        swipe(24f, 160f)
        assertEquals(count, scrolls.size)
        assertSame(original, view.frame)
    }

    @Test fun reflowedAlternateScreenSwipeUsesOriginalCellsAndKeepsHistoryReadOnly() {
        val view = view(row("abcdefgh"), width = 39, height = 200)
        view.frame = TerminalFrame(arrayOf(row("abcdefgh")),
            intArrayOf(8, 1, 0, 0, 0, background, red, 2),
            history = TerminalHistory(0, 0, 1, 0, 1, true))
        view.wrapLines = true
        val scrolls = mutableListOf<Triple<Int, Int, Int>>()
        view.scrollTarget = object : TerminalInputTarget {
            override val supportsScroll = true
            override fun scroll(lines: Int, column: Int, row: Int): Boolean {
                scrolls += Triple(lines, column, row)
                return true
            }
            override fun text(text: String): Boolean = error("scroll must not type")
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int): Boolean =
                error("application scroll is encoded by the desktop")
        }
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 10f to 10f)
        touch(view, down, MotionEvent.ACTION_MOVE, 10f to 140f)
        touch(view, down, MotionEvent.ACTION_CANCEL, 10f to 140f)
        assertTrue("phone reflow must not disable application scrolling", scrolls.isNotEmpty())
        assertTrue("coordinates refer to the original one-row grid", scrolls.all { it.second in 0..7 && it.third == 0 })
        val count = scrolls.size
        view.frame = TerminalFrame(Array(200) { row("abcdefgh") },
            intArrayOf(8, 200, 0, 0, 0, background, red, 2),
            history = TerminalHistory(100, 0, 500, 480, 20, false))
        val requests = mutableListOf<Long?>()
        view.onHistoryPage = { requests += it }
        val next = eventTime
        touch(view, next, MotionEvent.ACTION_DOWN, 10f to 10f)
        touch(view, next, MotionEvent.ACTION_MOVE, 10f to 20000f)
        touch(view, next, MotionEvent.ACTION_CANCEL, 10f to 20000f)
        assertEquals("primary history never sends a PC wheel", count, scrolls.size)
        assertTrue(requests.any { it != null && it < 100 })
    }

    @Test fun doubleTapCopiesWordAndTripleTapCopiesOnlyItsVisualRow() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = TerminalSnapshotView(activity).apply {
            setFont(Typeface.MONOSPACE, 20)
            frame = TerminalFrame(arrayOf(row("alpha beta"), row("next line ")),
                intArrayOf(10, 2, 0, 0, 0, this@TerminalSnapshotViewTest.background, red, 2))
        }
        activity.setContentView(view)
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idle()
        view.layout(0, 0, 400, 160)
        val clipboard = activity.getSystemService(android.content.ClipboardManager::class.java)
        val width = Paint().apply { typeface = Typeface.MONOSPACE; textSize = 20 * view.resources.displayMetrics.scaledDensity }.measureText("M")
        fun tap() {
            val down = eventTime
            touch(view, down, MotionEvent.ACTION_DOWN, width * 2.5f to 8f)
            touch(view, down, MotionEvent.ACTION_UP, width * 2.5f to 8f)
        }
        tap(); tap()
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(350))
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        assertEquals("alpha", clipboard.primaryClip?.getItemAt(0)?.text.toString())
        eventTime += 500
        tap(); tap(); tap()
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(350))
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        assertEquals("alpha beta", clipboard.primaryClip?.getItemAt(0)?.text.toString())
        activity.finish()
    }

    @Test fun liveSelectionSupportsWordLineAndTapAwayWithoutChangingTheFrame() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val frame = TerminalFrame(arrayOf(row("alpha beta"), row("next line ")), intArrayOf(10, 2, 0, 0, 0, background, red, 2))
        val transport = object : SessionTransport {
            override fun open(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun input() = ByteArrayInputStream(byteArrayOf())
            override fun output() = ByteArrayOutputStream()
            override fun resize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun awaitExit() = 0
            override fun close() = Unit
        }
        val session = TerminalSession(transport, TerminalCallbacks())
        TerminalSession::class.java.getDeclaredField("frame").apply { isAccessible = true }.set(session, frame)
        val live = GhosttyView(activity).apply { this.session = session }
        activity.setContentView(live)
        live.layout(0, 0, 800, 400)
        fun metric(name: String) = GhosttyView::class.java.getDeclaredField(name).apply { isAccessible = true }.getFloat(live)
        fun selected(): Any? {
            val selection = GhosttyView::class.java.getDeclaredField("selection").apply { isAccessible = true }.get(live)
            return selection.javaClass.getDeclaredMethod("selectedText").apply { isAccessible = true }.invoke(selection)
        }
        val x = metric("cellWidth") * 2.5f
        val y = metric("cellHeight") * .4f
        fun tap(px: Float = x, py: Float = y) {
            val down = eventTime
            touch(live, down, MotionEvent.ACTION_DOWN, px to py)
            touch(live, down, MotionEvent.ACTION_UP, px to py)
        }
        fun pixels() = Bitmap.createBitmap(live.width, live.height, Bitmap.Config.ARGB_8888).also { live.draw(Canvas(it)) }
        val unselected = pixels()
        try {
            tap(); tap()
            assertEquals("alpha", selected())
            pixels().let { image ->
                assertFalse("selection must visibly highlight text", image.sameAs(unselected))
                image.recycle()
            }
            tap()
            assertEquals("alpha beta", selected())
            eventTime += 500
            tap(700f, 250f)
            assertEquals("", selected())
            assertSame(frame, session.frame)
            pixels().let { image ->
                assertTrue("dismissal must remove the painted highlight, not only the copy menu", image.sameAs(unselected))
                image.recycle()
            }
        } finally { unselected.recycle(); live.session = null; session.finishIfRunning(); activity.finish() }
    }

    private fun longPress(view: TerminalSnapshotView, x: Float, y: Float): Long {
        eventTime = android.os.SystemClock.uptimeMillis()
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, x to y)
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper())
            .idleFor(java.time.Duration.ofMillis(700))
        eventTime = android.os.SystemClock.uptimeMillis()
        return down
    }

    @Test fun longPressFreezesUnicodeCellsUntilCopyAndThenReleasesTheHighlight() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val theme = intArrayOf(Color.WHITE, background, Color.WHITE) + IntArray(16) { Color.RED }
        val original = decodeDesktopScreen(JSONObject("""{"version":1,"columns":8,"rows":[
            [["中",2,14251863,-258,0],["é",1,14251863,-258,0],["😀",2,14251863,-258,0],
             ["█",1,65280,-258,0],["A",1,14251863,-258,0],[" ",1,-257,255,0]]
            ],"cursor":[0,0,0],"palette":[]}"""), theme)
        val view = TerminalSnapshotView(activity).apply { frame = original }
        activity.setContentView(view)
        view.layout(0, 0, 300, 120)
        val down = longPress(view, 10f, 8f)
        touch(view, down, MotionEvent.ACTION_UP, 10f to 8f)
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_A,
            KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_A, 0, KeyEvent.META_CTRL_ON)))
        view.onKeyUp(KeyEvent.KEYCODE_A, KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_A))
        view.frame = TerminalFrame(arrayOf(row("NEW")), intArrayOf(3, 1, 0, 0, 0, background, red, 2))
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        val clip = activity.getSystemService(android.content.ClipboardManager::class.java).primaryClip
        assertEquals("中é😀█A", clip?.getItemAt(0)?.text.toString())
        assertFalse("copy must end selection", view.performAccessibilityAction(
            android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        val fresh = TerminalSnapshotView(activity).apply { frame = view.frame; layout(0, 0, view.width, view.height) }
        assertTrue("selection cannot leave stale pixels", render(fresh).sameAs(render(view)))
        activity.finish()
    }

    @Test fun copyingWrappedSelectionKeepsHardBreaksAndSpacesAndUsesTheFrozenProjection() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val original = TerminalFrame(arrayOf(row("ab cd ef"), row("gh      "), row("next    ")),
            intArrayOf(8, 3, 0, 0, 0, background, red, 2), booleanArrayOf(true, false, false))
        val view = TerminalSnapshotView(activity).apply {
            setFont(Typeface.MONOSPACE, 20); wrapLines = true; frame = original
        }
        activity.setContentView(view)
        view.layout(0, 0, 39, 480)
        assertTrue(projected(view).columns in 2..3)
        val down = longPress(view, 5f, 8f)
        touch(view, down, MotionEvent.ACTION_UP, 5f to 8f)
        assertTrue(view.onKeyDown(KeyEvent.KEYCODE_A,
            KeyEvent(0, 0, KeyEvent.ACTION_DOWN, KeyEvent.KEYCODE_A, 0, KeyEvent.META_CTRL_ON)))
        view.onKeyUp(KeyEvent.KEYCODE_A, KeyEvent(KeyEvent.ACTION_UP, KeyEvent.KEYCODE_A))
        view.frame = TerminalFrame(arrayOf(row("NEW")), intArrayOf(3, 1, 0, 0, 0, background, red, 2))
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        assertEquals("ab cd efgh\nnext", activity.getSystemService(android.content.ClipboardManager::class.java)
            .primaryClip?.getItemAt(0)?.text.toString())
        val again = longPress(view, 5f, 8f)
        touch(view, again, MotionEvent.ACTION_UP, 5f to 8f)
        view.wrapLines = false
        assertFalse("changing the projection must clear obsolete cell coordinates", view.performAccessibilityAction(
            android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        activity.finish()
    }

    @Test fun draggingTheEndHandleAcrossTheStartPreservesItsIdentity() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = TerminalSnapshotView(activity).apply {
            setFont(Typeface.MONOSPACE, 20)
            frame = TerminalFrame(arrayOf(row("AAA BBB CCC")), intArrayOf(11, 1, 0, 0, 0, this@TerminalSnapshotViewTest.background, red, 2))
        }
        activity.setContentView(view)
        view.layout(0, 0, 350, 120)
        val metrics = android.graphics.Paint().apply { typeface = Typeface.MONOSPACE; textSize = 20 * view.resources.displayMetrics.scaledDensity }
        val cell = metrics.measureText("M")
        val down = longPress(view, 5.5f * cell, 8f)
        touch(view, down, MotionEvent.ACTION_MOVE, 0.5f * cell to 8f)
        touch(view, down, MotionEvent.ACTION_UP, 0.5f * cell to 8f)
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        assertEquals("A ", activity.getSystemService(android.content.ClipboardManager::class.java)
            .primaryClip?.getItemAt(0)?.text.toString())
        activity.finish()
    }

    @Test fun readOnlySelectionCannotPasteAndRejectedPasteKeepsSelection() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = TerminalSnapshotView(activity).apply {
            frame = TerminalFrame(arrayOf(row("copy")), intArrayOf(4, 1, 0, 0, 0, this@TerminalSnapshotViewTest.background, red, 2))
        }
        activity.setContentView(view)
        view.layout(0, 0, 300, 120)
        val down = longPress(view, 10f, 8f)
        touch(view, down, MotionEvent.ACTION_UP, 10f to 8f)
        val clipboard = activity.getSystemService(android.content.ClipboardManager::class.java)
        clipboard.setPrimaryClip(android.content.ClipData.newPlainText("fixture", "paste"))
        val info = android.view.accessibility.AccessibilityNodeInfo.obtain()
        view.onInitializeAccessibilityNodeInfo(info)
        assertFalse(info.actionList.contains(android.view.accessibility.AccessibilityNodeInfo.AccessibilityAction.ACTION_PASTE))
        var pasted = 0
        var accept = false
        view.pasteTarget = object : TerminalInputTarget {
            override fun text(text: String) = false
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int) = false
            override fun paste(text: String): Boolean { assertEquals("paste", text); pasted++; return accept }
        }
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_PASTE, null))
        accept = true
        assertTrue(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_PASTE, null))
        assertEquals(2, pasted)
        assertFalse(view.performAccessibilityAction(android.view.accessibility.AccessibilityNodeInfo.ACTION_COPY, null))
        activity.finish()
    }

    @Test fun tappingPcSurfaceOpensDirectInputAndStaleImeCannotWriteAfterToggle() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val messages = mutableListOf<String>()
        val target = object : TerminalInputTarget {
            override fun text(text: String): Boolean { messages += text; return true }
            override fun key(code: Int, modifiers: Int, action: Int, text: String, unshifted: Int): Boolean {
                messages += "key:$code"; return true
            }
        }
        val view = TerminalSnapshotView(activity).apply { inputTarget = target }
        activity.setContentView(view)
        view.clearFocus()
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 12f to 12f)
        touch(view, down, MotionEvent.ACTION_UP, 12f to 12f)
        org.robolectric.Shadows.shadowOf(android.os.Looper.getMainLooper()).idleFor(java.time.Duration.ofMillis(350))
        assertTrue(view.hasFocus())
        assertTrue(view.onCheckIsTextEditor())
        val ime = checkNotNull(view.onCreateInputConnection(EditorInfo()))
        assertTrue(ime.setComposingText("中", 1))
        assertTrue("preedit must remain local", messages.isEmpty())
        assertTrue(ime.commitText("中文😀", 1))
        assertTrue(ime.deleteSurroundingText(1, 0))
        assertEquals(listOf("中文😀", "key:${KeyEvent.KEYCODE_DEL}"), messages)
        view.inputTarget = null
        assertNull(view.onCreateInputConnection(EditorInfo()))
        assertFalse(ime.commitText("stale", 1))
        view.inputTarget = target
        assertFalse("re-entering direct mode must not revive old IME", ime.commitText("stale", 1))
        assertEquals(2, messages.size)
        activity.finish()
    }

    @Test fun pcReadOnlyTapDoesNotCreateAnInputConnection() {
        val activity = Robolectric.buildActivity(Activity::class.java).setup().get()
        val view = TerminalSnapshotView(activity)
        activity.setContentView(view)
        view.performClick()
        assertFalse(view.onCheckIsTextEditor())
        assertNull(view.onCreateInputConnection(EditorInfo()))
        activity.finish()
    }

    @Test fun widePcGridDoesNotShrinkTheChosenFontToFitPhoneWidth() {
        val small = view(row("████"), width = 240)
        val wide = view(row("█".repeat(200)), width = 240)
        assertEquals(colorBounds(render(small), red).height(), colorBounds(render(wide), red).height())
    }

    private fun projected(view: TerminalSnapshotView): TerminalFrame =
        TerminalSnapshotView::class.java.getDeclaredField("renderedFrame").apply { isAccessible = true }.get(view) as TerminalFrame

    @Test fun phoneWrappingJoinsDesktopSoftLinesPreservesHardBreaksAndCanReturnToRawGrid() {
        val original = TerminalFrame(arrayOf(row("abcdefgh"), row("ij      "), row("next    ")),
            intArrayOf(8, 3, 0, 0, 0, background, red, 2), booleanArrayOf(true, false, false))
        val view = view(row("abcdefgh"), width = 39, height = 480).apply { frame = original; wrapLines = true }
        val wrapped = projected(view)
        assertTrue(wrapped.columns in 2..3)
        assertEquals("abcdefghij", wrapped.rows.takeWhile { !it!!.text.startsWith("n") }.joinToString("") { it!!.text })
        assertEquals("next", wrapped.rows.dropWhile { !it!!.text.startsWith("n") }.joinToString("") { it!!.text })
        assertSame("only the phone projection changes", original, view.frame)
        view.wrapLines = false
        assertSame(original, projected(view))
    }

    @Test fun phoneWrappingKeepsWideGlyphsColorsCombiningTextAndTheCursorOnTheirCells() {
        val theme = intArrayOf(Color.WHITE, background, Color.WHITE) + IntArray(16) { Color.RED }
        val original = decodeDesktopScreen(JSONObject("""{"version":1,"columns":8,"rows":[
            [["中",2,16711680,-258,0],["é",1,16711680,-258,1],["😀",2,65280,-258,0],
             ["█",1,65280,-258,0],["A",1,255,-258,0],[" ",1,-257,-258,0]]
            ],"cursor":[6,0,1],"palette":[],"wrapped":[false]}"""), theme)
        val context = ApplicationProvider.getApplicationContext<Context>()
        val cell = Paint().apply { typeface = Typeface.MONOSPACE; textSize = 20 * context.resources.displayMetrics.scaledDensity }.measureText("M")
        val view = TerminalSnapshotView(context).apply {
            setFont(Typeface.MONOSPACE, 20); wrapLines = true; frame = original
            layout(0, 0, kotlin.math.ceil(cell * 3).toInt(), 480)
        }
        val result = projected(view)
        assertEquals(3, result.columns)
        assertEquals(listOf("中é", "😀█", "A"), result.rows.map { it!!.text })
        assertEquals(0, result.cursorX)
        assertEquals(2, result.cursorY)
        assertEquals(2, result.rows[0]!!.cells[2])
        assertEquals(red, result.rows[0]!!.cells[3])
        assertEquals(green, result.rows[1]!!.cells[3])
        val bitmap = render(view)
        assertFalse(colorBounds(bitmap, red).isEmpty)
        assertFalse(colorBounds(bitmap, green).isEmpty)
        bitmap.recycle()
    }
    private val red = 0xffff0000.toInt()
    private val green = 0xff00ff00.toInt()
    private val background = 0xff101010.toInt()

    private fun row(text: String, foreground: Int = red, fill: Int = background, flags: Int = 0): TerminalRow {
        val cells = IntArray(text.length * 6)
        text.indices.forEach { x ->
            intArrayOf(x, 1, 1, foreground, fill, flags).copyInto(cells, x * 6)
        }
        return TerminalRow(text, cells)
    }

    private fun view(vararg rows: TerminalRow, width: Int = 240, height: Int = 120): TerminalSnapshotView {
        val context = ApplicationProvider.getApplicationContext<Context>()
        return TerminalSnapshotView(context).apply {
            setFont(Typeface.MONOSPACE, 20)
            frame = TerminalFrame(arrayOf(*rows), intArrayOf(rows[0].cells.size / 6, rows.size, 0, 0, 0,
                this@TerminalSnapshotViewTest.background, red, 2))
            layout(0, 0, width, height)
        }
    }

    private fun render(view: TerminalSnapshotView): Bitmap =
        Bitmap.createBitmap(view.width, view.height, Bitmap.Config.ARGB_8888).also { view.draw(Canvas(it)) }

    private fun colorBounds(bitmap: Bitmap, color: Int): android.graphics.Rect {
        val bounds = android.graphics.Rect(bitmap.width, bitmap.height, 0, 0)
        for (y in 0 until bitmap.height) for (x in 0 until bitmap.width) {
            if (bitmap.getPixel(x, y) == color) {
                bounds.left = minOf(bounds.left, x)
                bounds.top = minOf(bounds.top, y)
                bounds.right = maxOf(bounds.right, x + 1)
                bounds.bottom = maxOf(bounds.bottom, y + 1)
            }
        }
        return bounds
    }

    @Test fun narrowAndWideViewsPreserveColoredBlocksOnOnePhysicalRow() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val view = TerminalSnapshotView(context)
        val row = TerminalRow("██", intArrayOf(0, 1, 1, red, background, 0, 1, 1, 1, green, background, 0))
        view.frame = TerminalFrame(arrayOf(row), intArrayOf(2, 1, 0, 0, 0, background, red, 2))
        for (width in listOf(12, 120)) {
            view.layout(0, 0, width, 80)
            val image = Bitmap.createBitmap(width, 80, Bitmap.Config.ARGB_8888)
            view.draw(Canvas(image))
            val redRows = mutableSetOf<Int>()
            val greenRows = mutableSetOf<Int>()
            for (y in 0 until image.height) for (x in 0 until image.width) {
                when (image.getPixel(x, y)) { red -> redRows += y; green -> greenRows += y }
            }
            assertTrue("red foreground must reach pixels", redRows.isNotEmpty())
            assertEquals("next colored cell must not wrap to another row", redRows, greenRows)
            assertTrue(redRows.size < image.height / 2)
            image.recycle()
        }
    }

    @Test fun backgroundCannotEraseSiblingChromeOutsideTheView() {
        val view = view(row("██"), width = 80, height = 60)
        val bitmap = Bitmap.createBitmap(140, 120, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(Color.MAGENTA)
        canvas.translate(20f, 30f)
        view.draw(canvas)
        assertEquals("left sibling", Color.MAGENTA, bitmap.getPixel(19, 50))
        assertEquals("top chrome", Color.MAGENTA, bitmap.getPixel(40, 29))
        assertEquals("right sibling", Color.MAGENTA, bitmap.getPixel(100, 50))
        assertEquals("bottom composer", Color.MAGENTA, bitmap.getPixel(40, 90))
        assertEquals(background, bitmap.getPixel(90, 80))
        bitmap.recycle()
    }

    @Test fun mascotQuadrantsAndBlankBackgroundsHaveNoFontGaps() {
        val view = view(row("▐▛███▜▌"), row("       ", fill = green))
        val bitmap = render(view)
        val block = colorBounds(bitmap, red)
        val fill = colorBounds(bitmap, green)
        assertEquals("adjacent physical rows share an edge", block.bottom, fill.top)
        val cw = fill.width() / 7f
        val ch = fill.height().toFloat()
        fun sample(cell: Int, x: Float, y: Float) = bitmap.getPixel(((cell + x) * cw).toInt(), (y * ch).toInt())
        assertEquals(background, sample(0, .25f, .25f))
        assertEquals(red, sample(0, .75f, .25f))
        assertEquals(background, sample(1, .75f, .75f))
        assertEquals(red, sample(1, .25f, .75f))
        assertEquals(background, sample(5, .25f, .75f))
        assertEquals(red, sample(5, .75f, .75f))
        assertEquals(background, sample(6, .75f, .25f))
        for (x in (2 * cw).toInt() until (5 * cw).toInt()) {
            assertEquals("full block seam at $x", red, bitmap.getPixel(x, (ch / 2).toInt()))
        }
        bitmap.recycle()
    }

    @Test fun hiddenGlyphKeepsItsBackgroundAndDimDoesNotAffectTheNextCell() {
        val cells = intArrayOf(0, 1, 1, red, green, 32, 1, 1, 1, red, background, 16,
            2, 1, 1, red, background, 0)
        val view = view(TerminalRow("███", cells))
        val bitmap = render(view)
        val hidden = colorBounds(bitmap, green)
        val cw = hidden.width()
        val y = hidden.height() / 2
        assertEquals(green, bitmap.getPixel(cw / 2, y))
        val dim = bitmap.getPixel(cw + cw / 2, y)
        assertTrue(Color.red(dim) in 100..220)
        assertEquals(red, bitmap.getPixel(cw * 2 + cw / 2, y))
        bitmap.recycle()
    }

    @Test fun tuiModeSymbolsKeepBothPauseBarsAndThePlayTipInsideTheirCells() {
        // 文本形式检查线条几何；默认/Emoji 形式的彩色背景由真实 Android 字体测试覆盖。
        val text = TerminalRow("\u23f8\ufe0e\u23f5", intArrayOf(
            0, 2, 1, red, background, 0, 2, 1, 1, red, background, 0))
        val bitmap = render(view(text, row("  ", fill = green)))
        val fill = colorBounds(bitmap, green)
        val cw = fill.width() / 2f
        val ch = fill.height().toFloat()
        fun sample(column: Int, x: Float, y: Float) =
            bitmap.getPixel(((column + x) * cw).toInt(), (y * ch).toInt())
        assertEquals("left pause bar", red, sample(0, .3f, .5f))
        assertEquals("pause gap must stay open", background, sample(0, .5f, .5f))
        assertEquals("right pause bar must not be clipped", red, sample(0, .7f, .5f))
        assertEquals("play tip reaches the right half", red, sample(1, .65f, .5f))
        assertEquals("space above play tip", background, sample(1, .7f, .2f))
        bitmap.recycle()
    }

    @Test fun fallbackGlyphWidthMismatchKeepsItsRightStrokeAndTheNextCell() {
        val frame = TerminalFrame(arrayOf(row("\u4e2d\u2588", fill = background)),
            intArrayOf(2, 1, 0, 0, 0, background, red, 2))
        frame.rows[0]!!.cells[9] = green
        val view = view(frame.rows[0]!!).apply { this.frame = frame }
        val bitmap = render(view)
        val next = colorBounds(bitmap, green)
        val glyph = colorBounds(bitmap, red)
        assertFalse(glyph.isEmpty)
        assertEquals("the adjacent cell keeps its full background and position", next.left, next.width())
        assertTrue("the complete glyph must leave its right side bearing before the next cell",
            glyph.right < next.left)
        bitmap.recycle()
    }

    @Test fun liveLocalAndSshPainterMatchesPcColorsAndMixedWidthPlacement() {
        val theme = intArrayOf(Color.WHITE, background, Color.WHITE) + IntArray(16) { Color.RED }
        val frame = decodeDesktopScreen(JSONObject("""{"version":1,"columns":8,"rows":[
            [["中",2,14251863,-258,0],["é",1,14251863,-258,0],["😀",2,14251863,-258,0],
             ["█",1,65280,-258,0],["A",1,14251863,-258,0],[" ",1,-257,255,0]]
            ],"cursor":[0,0,0],"palette":[]}"""), theme)
        val context = ApplicationProvider.getApplicationContext<Context>()
        val mirror = view(frame.rows[0]!!).apply { this.frame = frame }
        // Exercise the production live View with a prepared JNI-shaped frame;
        // no native parser/SSH connection is claimed by this Canvas regression.
        val transport = object : SessionTransport {
            override fun open(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun input() = ByteArrayInputStream(byteArrayOf())
            override fun output() = ByteArrayOutputStream()
            override fun resize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun awaitExit() = 0
            override fun close() = Unit
        }
        val session = TerminalSession(transport, TerminalCallbacks())
        TerminalSession::class.java.getDeclaredField("frame").apply { isAccessible = true }.set(session, frame)
        val live = GhosttyView(context).apply {
            setFont(Typeface.MONOSPACE, 20 * resources.displayMetrics.scaledDensity)
            this.session = session
            layout(0, 0, mirror.width, mirror.height)
        }
        try {
            val pcImage = render(mirror)
            val liveImage = Bitmap.createBitmap(live.width, live.height, Bitmap.Config.ARGB_8888)
            live.draw(Canvas(liveImage))
            assertTrue("same frame must have identical local/SSH/PC pixels", pcImage.sameAs(liveImage))
            val marker = colorBounds(pcImage, green)
            assertFalse(marker.isEmpty)
            val lastBackground = colorBounds(pcImage, Color.BLUE)
            assertFalse(lastBackground.isEmpty)
            val cw = lastBackground.width()
            assertEquals("CJK + combining + emoji occupy 5 cells, not their UTF-16 length", 5f,
                marker.left.toFloat() / cw, .15f)
            val report = File("build/reports/terminal-color/mixed-width.png")
            val reportDirectory = checkNotNull(report.parentFile)
            check(reportDirectory.mkdirs() || reportDirectory.isDirectory)
            report.outputStream().use { check(pcImage.compress(Bitmap.CompressFormat.PNG, 100, it)) }
            pcImage.recycle()
            liveImage.recycle()
        } finally {
            live.session = null
            session.finishIfRunning()
        }
    }

    @Test fun keyboardHeightChangeKeepsTheLatestPhysicalRowVisible() {
        val rows = Array(20) { row("████", if (it == 19) green else red) }
        val view = view(*rows, height = 200)
        assertFalse(colorBounds(render(view), green).isEmpty)
        view.layout(0, 0, 240, 70)
        val image = render(view)
        assertFalse("opening keyboard must not lose the tail", colorBounds(image, green).isEmpty)
        image.recycle()
    }

    @Test fun initialCursorNearTheTopDoesNotHideThePromptAboveItInABlankDesktopScreen() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val rows = Array(40) { row("████", if (it == 0) green else background) }
        val frame = TerminalFrame(arrayOf(*rows), intArrayOf(4, 40, 0, 2, 1, background, red, 2))
        for (beforeLayout in listOf(true, false)) {
            val view = TerminalSnapshotView(context).apply { setFont(Typeface.MONOSPACE, 20) }
            if (beforeLayout) view.frame = frame
            view.layout(0, 0, 240, 200)
            if (!beforeLayout) view.frame = frame
            val image = render(view)
            assertFalse("first real output must remain visible, beforeLayout=$beforeLayout", colorBounds(image, green).isEmpty)
            image.recycle()
        }
    }

    private var eventTime = 1_000L
    private fun touch(view: View, down: Long, action: Int, vararg points: Pair<Float, Float>) {
        eventTime += 20
        val properties = Array(points.size) { MotionEvent.PointerProperties().apply { id = it; toolType = MotionEvent.TOOL_TYPE_FINGER } }
        val coordinates = Array(points.size) { i -> MotionEvent.PointerCoords().apply {
            x = points[i].first; y = points[i].second; pressure = 1f; size = 1f
        } }
        val event = MotionEvent.obtain(down, eventTime, action, points.size, properties, coordinates,
            0, 0, 1f, 1f, 0, 0, InputDevice.SOURCE_TOUCHSCREEN, 0)
        view.dispatchTouchEvent(event)
        event.recycle()
    }

    private fun pinch(view: View) {
        val down = eventTime
        touch(view, down, MotionEvent.ACTION_DOWN, 20f to 40f)
        touch(view, down, MotionEvent.ACTION_POINTER_DOWN or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), 20f to 40f, 120f to 40f)
        touch(view, down, MotionEvent.ACTION_MOVE, 5f to 40f, 180f to 40f)
        touch(view, down, MotionEvent.ACTION_MOVE, 0f to 40f, 230f to 40f)
        touch(view, down, MotionEvent.ACTION_POINTER_UP or (1 shl MotionEvent.ACTION_POINTER_INDEX_SHIFT), 0f to 40f, 230f to 40f)
        touch(view, down, MotionEvent.ACTION_UP, 0f to 40f)
    }

    @Test fun successivePinchesZoomThePixelsWithoutMutatingTheGrid() {
        val view = view(row("████"), height = 200)
        val original = view.frame
        val feedback = mutableListOf<Pair<Int, Boolean>>()
        view.onZoomChanged = { size, gesturing -> feedback += size to gesturing }
        val before = colorBounds(render(view), red).height()
        pinch(view)
        val first = colorBounds(render(view), red).height()
        pinch(view)
        val second = colorBounds(render(view), red).height()
        assertTrue("first pinch", first > before)
        assertTrue("second pinch", second > first)
        assertSame("phone zoom must not resize the PC's grid", original, view.frame)
        assertTrue(feedback.first().second)
        assertFalse(feedback.last().second)
        assertTrue(feedback.last().first > feedback.first().first)
        val count = feedback.size
        view.pinchZoom = false
        pinch(view)
        assertEquals(second, colorBounds(render(view), red).height())
        assertEquals("disabled pinch has no size or haptic feedback", count, feedback.size)
    }

    @Test fun desktopZoomKeepsItsFullRangeAndResetPersistsWithoutChangingTheBaseFont() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val preferences = DisplayPreferences(context)
        preferences.update { it.copy(desktopZoom = 3.125f) }
        fun restored() = view(row("████"), height = 300).apply {
            setFont(Typeface.MONOSPACE, preferences.state.value.fontSize)
            setZoomScale(DisplayPreferences(context).state.value.desktopZoom)
            onZoomScaleChanged = { value -> preferences.update { it.copy(desktopZoom = value) } }
            onZoomChanged = { _, _ -> setZoomScale(preferences.state.value.desktopZoom) }
        }
        val first = restored()
        val initial = colorBounds(render(first), red).height()
        assertEquals(3.125f, DisplayPreferences(context).state.value.desktopZoom, 0f)
        assertEquals(initial, colorBounds(render(restored()), red).height())
        pinch(first)
        assertTrue("a stale preference reapplied during the gesture cannot cancel it",
            preferences.state.value.desktopZoom > 3.125f)
        assertEquals(16, preferences.state.value.fontSize)
        assertEquals(colorBounds(render(first), red).height(), colorBounds(render(restored()), red).height())

        eventTime += 500
        repeat(2) {
            val down = eventTime
            touch(first, down, MotionEvent.ACTION_DOWN, 180f to 290f)
            touch(first, down, MotionEvent.ACTION_UP, 180f to 290f)
        }
        assertEquals("double tap on blank space saves the reset", 1f,
            DisplayPreferences(context).state.value.desktopZoom, 0f)
        assertTrue(colorBounds(render(restored()), red).height() < initial)
        for ((requested, expected) in listOf(.1f to .5f, 8f to 5f, Float.NaN to 1f)) {
            preferences.update { it.copy(desktopZoom = requested) }
            assertEquals(expected, DisplayPreferences(context).state.value.desktopZoom, 0f)
        }
    }

    @Test fun localPinchSurvivesPreferenceReapplicationFromTheLiveIndicator() {
        val context = ApplicationProvider.getApplicationContext<Context>()
        val view = GhosttyView(context)
        val sizes = mutableListOf<Int>()
        val feedback = mutableListOf<Pair<Int, Boolean>>()
        fun applyOldPreferences() {
            view.setTerminalPreferences(Typeface.MONOSPACE, 14, "block", false, true, { sizes += it })
        }
        applyOldPreferences()
        view.layout(0, 0, 240, 200)
        view.onZoomChanged = { size, gesturing ->
            feedback += size to gesturing
            if (gesturing) applyOldPreferences()
        }
        pinch(view)
        assertEquals(1, sizes.size)
        assertTrue(sizes.single() > 14)
        assertEquals(sizes.single(), feedback.last().first)
        assertFalse(feedback.last().second)
    }
}
