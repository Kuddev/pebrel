package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.foundation.layout.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.semantics.SemanticsActions
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [28], qualifiers = "w320dp-h640dp-mdpi")
class FloatingDockTest {
    @get:Rule val compose = createComposeRule()

    @Test fun wholeTabsSelectOnceAndNewStaysASeparateTargetAtLargeFontScale() {
        val selections = mutableListOf<MainDestination>()
        var created = 0
        compose.setContent { MaterialTheme {
            CompositionLocalProvider(LocalDensity provides Density(1f, 2f)) {
                var selected by remember { mutableStateOf(MainDestination.Workspace) }
                Box(Modifier.width(320.dp)) {
                    FloatingDock(selected, { selected = it; selections += it }, { created++ })
                }
            }
        } }
        compose.onNodeWithText("Devices").assertHeightIsAtLeast(48.dp).assertWidthIsAtLeast(48.dp)
            .performTouchInput { click(Offset(2f, center.y)) }
        compose.onNodeWithText("Devices").assertIsSelected().performClick()
        compose.onNodeWithText("Workspace").assertIsNotSelected()
        for (destination in MainDestination.entries) {
            val tab = compose.onNodeWithTag("dock-tab-${destination.name}").fetchSemanticsNode()
            val node = compose.onNodeWithTag("dock-label-${destination.name}", useUnmergedTree = true)
            val label = node.fetchSemanticsNode()
            assertTrue(label.boundsInRoot.left >= tab.boundsInRoot.left)
            assertTrue(label.boundsInRoot.right <= tab.boundsInRoot.right)
            val layouts = mutableListOf<TextLayoutResult>()
            node.performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
            assertFalse("${destination.name} must fit at 2× font size", layouts.single().hasVisualOverflow)
        }
        compose.onNodeWithContentDescription("New").assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp).performClick()
        compose.runOnIdle { assertEquals(listOf(MainDestination.Devices), selections); assertEquals(1, created) }
    }
}
