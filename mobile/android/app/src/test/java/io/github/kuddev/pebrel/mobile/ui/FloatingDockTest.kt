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
        compose.onNodeWithContentDescription("New").assertWidthIsAtLeast(48.dp).assertHeightIsAtLeast(48.dp).performClick()
        compose.runOnIdle { assertEquals(listOf(MainDestination.Devices), selections); assertEquals(1, created) }
    }
}
