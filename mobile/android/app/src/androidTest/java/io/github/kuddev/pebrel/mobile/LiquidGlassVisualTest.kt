package io.github.kuddev.pebrel.mobile

import android.os.Environment
import androidx.activity.compose.setContent
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.test.*
import androidx.compose.ui.test.junit4.createAndroidComposeRule
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.UiDevice
import io.github.kuddev.pebrel.mobile.connection.*
import io.github.kuddev.pebrel.mobile.session.*
import io.github.kuddev.pebrel.mobile.ui.*
import io.github.kuddev.pebrel.terminal.*
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.File
import org.junit.Assert.*
import org.junit.Rule
import org.junit.Test

class LiquidGlassVisualTest {
    @get:Rule val compose = createAndroidComposeRule<MainActivity>()

    @Test fun opticalAndFallbackLayersKeepNavigationAndContentIndependent() {
        val app = compose.activity.application as PebrelApplication
        val rendering = mutableStateOf(GlassRendering.Blur)
        val scale = mutableFloatStateOf(1f)
        val count = mutableIntStateOf(0)
        compose.activity.runOnUiThread { compose.activity.setContent {
            Fixture {
                CompositionLocalProvider(LocalGlassRendering provides rendering.value,
                    LocalDensity provides Density(LocalDensity.current.density, scale.floatValue)) {
                    var selected by remember { mutableStateOf(MainDestination.Workspace) }
                    GlassOverlay(Modifier.fillMaxSize().systemBarsPadding(), bottom = {
                        FloatingDock(selected, { selected = it }, { count.intValue++ })
                    }) {
                        Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp)) {
                            repeat(48) { row -> Text("$row  Pebrel · 透明 / liquid RGB", Modifier.fillMaxWidth()
                                .background(if (row % 2 == 0) MaterialTheme.colorScheme.surface else MaterialTheme.colorScheme.background)
                                .padding(12.dp), color = MaterialTheme.colorScheme.onSurface, fontSize = 17.sp) }
                            Spacer(Modifier.height(LocalBottomClearance.current))
                        }
                    }
                }
            }
        } }
        for (name in listOf("Paper", "Nord")) {
            compose.runOnIdle { app.sessions.selectTheme(name) }
            for (mode in listOf(GlassRendering.Blur, GlassRendering.Translucent)) {
                compose.runOnIdle { rendering.value = mode }
                compose.waitForIdle()
                compose.onNodeWithText(compose.activity.getString(R.string.devices)).performClick().assertIsSelected()
                compose.onNodeWithContentDescription(compose.activity.getString(R.string.new_connection)).performClick()
                capture("dock-${name.lowercase()}-${mode.name.lowercase()}")
                if (name == "Paper") measureScroll(mode.name.lowercase())
            }
        }
        compose.runOnIdle { scale.floatValue = 2f }
        compose.onNodeWithText(compose.activity.getString(R.string.workspace)).assertIsDisplayed().performClick().assertIsSelected()
        for (destination in MainDestination.entries) {
            val layouts = mutableListOf<TextLayoutResult>()
            compose.onNodeWithTag("dock-label-${destination.name}", useUnmergedTree = true)
                .performSemanticsAction(SemanticsActions.GetTextLayoutResult) { it(layouts) }
            assertFalse("${destination.name} label must fit at 2× font size", layouts.single().hasVisualOverflow)
        }
        capture("dock-large-text")
        compose.runOnIdle { assertEquals(4, count.intValue) }
    }

    @Test fun sessionSheetUsesFullRowSelectionAndSeparateCloseAction() {
        val pane = DesktopPane(1, 2, "pebrel-core", "/workspace/pebrel", "Claude Code", "waiting_input", 1)
        val tab = DesktopTab(1, "test-tab", 0, "pebrel-core", "terminal", true, pane.id,
            listOf(pane, pane.copy(id = 3, title = "Terminal")), null)
        val desktop = DesktopWorkspace("test-pc", HostProfile("test-host", "Development computer with a long name", "192.0.2.1", 22, "dev"),
            panes = tab.panes, tabs = listOf(tab), status = "ready", transport = "LAN", hasConnected = true, allowInput = true)
        var opened = ""
        var closed = ""
        compose.activity.runOnUiThread { compose.activity.setContent { Fixture {
            SessionSwitcherSheet(emptyList(), listOf(desktop), emptyList(), null, desktop.id, 3, null, 3,
                desktop.host.name, {}, {}, {}, {}, {}, { _, _ -> }, { _, selected -> opened = selected.id.orEmpty() },
                {}, { _, selected -> closed = selected.id.orEmpty() }, {}, {}, {})
        } } }
        compose.onNodeWithText("pebrel-core").assertIsSelected().performClick()
        compose.runOnIdle { assertEquals(tab.id, opened) }
        capture("session-sheet")
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.close_session_confirm, tab.title)).performClick()
        compose.runOnIdle { assertEquals("", closed) }
        compose.onNode(hasText(compose.activity.getString(R.string.tab_close)) and hasClickAction()).performClick()
        compose.runOnIdle { assertEquals(tab.id, closed); assertEquals(tab.id, opened) }
    }

    @Test fun conversationAndGitKeepTheirActionsInsideThePrototypeLayout() {
        val app = compose.activity.application as PebrelApplication
        val identity = ConversationIdentity("claude", "visual", 1)
        val messages = listOf(
            ConversationMessage("user-1", "user", "请把底部胶囊改成液态玻璃", null, null, true, false),
            ConversationMessage("assistant-1", "assistant", "已保留虹色色散与底部内容透视。\n\n```kotlin\nchromaticAberration = true\n```", null, null, true, false),
        )
        val source = object : ConversationSource {
            override val state = kotlinx.coroutines.flow.MutableStateFlow(ConversationPage(identity, messages,
                canSend = true, state = "idle", loaded = true))
            override suspend fun refresh(older: Boolean) = false
            override suspend fun send(text: String) { state.value = state.value.copy(messages = state.value.messages +
                ConversationMessage("sent", "user", text, null, null, true, false)) }
            override suspend fun choose(prompt: ConversationPrompt, index: Int) = Unit
            override suspend fun key(key: String) = Unit
        }
        compose.activity.runOnUiThread { compose.activity.setContent { Fixture {
            Column(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
                ConversationView(source, ConversationHost("pebrel-core", "Claude Code", true, true, "idle", "visual-chat"), app.sessions, {}) { _ ->
                    TerminalHeader("pebrel-core", "Development computer", "ready", {}, {}, conversationActive = true)
                }
            }
        } } }
        compose.onNodeWithText("请把底部胶囊改成液态玻璃").assertIsDisplayed()
        capture("conversation")
        compose.onNode(hasSetTextAction()).performTextInput("继续检查 Git")
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.send)).performClick()
        compose.waitUntil { source.state.value.messages.last().text == "继续检查 Git" }
        assertEquals("", compose.onNode(hasSetTextAction()).fetchSemanticsNode().config[SemanticsProperties.EditableText].text)

        val target = io.github.kuddev.pebrel.mobile.git.DesktopGitTarget("pc", 1, 2, "/workspace/pebrel", 3, 4)
        val scope = kotlinx.coroutines.CoroutineScope(kotlinx.coroutines.SupervisorJob() + kotlinx.coroutines.Dispatchers.Main)
        val calls = mutableListOf<String>()
        val controller = io.github.kuddev.pebrel.mobile.git.DesktopGit(target, scope, { method, _ ->
            calls += method
            when (method) {
                "git.status" -> org.json.JSONObject("""{"root":"/workspace/pebrel","revision":"${"a".repeat(64)}",
                    "status":{"branch":"main","upstream":"origin/main","ahead":0,"behind":0,"entries":[
                    {"path":"README.md","original":null,"index":"A","worktree":".","conflict":false},
                    {"path":"src/Terminal.kt","original":null,"index":".","worktree":"M","conflict":false}]}}""")
                "git.diff" -> org.json.JSONObject().put("text", "+ liquid glass")
                else -> org.json.JSONObject().put("success", true)
            }
        }, { null })
        try {
            compose.activity.runOnUiThread { compose.activity.setContent { Fixture {
                val state by controller.state.collectAsState()
                var draft by remember { mutableStateOf("") }
                LaunchedEffect(controller) { controller.refresh() }
                Box(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
                    GitScreenContent(target, "Development computer", state, null, true, draft, { draft = it }, controller, {})
                }
            } } }
            compose.onNodeWithText("Terminal.kt").assertIsDisplayed()
            capture("git-tree")
            compose.onNodeWithContentDescription("src").performClick()
            compose.onNodeWithText("Terminal.kt").assertDoesNotExist()
            compose.onNodeWithContentDescription("src").performClick()
            compose.onNodeWithContentDescription("src/Terminal.kt").performClick()
            compose.onNodeWithText("+ liquid glass").assertIsDisplayed()
        } finally { scope.coroutineContext[kotlinx.coroutines.Job]?.cancel() }
    }

    @Test fun applicationNavigationKeepsDeviceRowsBelowTheHeaderAndOpensSettings() {
        val context = compose.activity
        compose.onNodeWithText(context.getString(R.string.devices)).performClick()
        val heading = compose.onNode(hasText(context.getString(R.string.devices)) and !isSelectable()).fetchSemanticsNode().boundsInRoot
        val section = compose.onNodeWithText(context.getString(R.string.ssh_hosts)).fetchSemanticsNode().boundsInRoot
        assertTrue("Device list must start below the page heading", section.top >= heading.bottom)
        capture("devices")
        compose.onNodeWithText(context.getString(R.string.settings)).performClick()
        compose.onNodeWithText(context.getString(R.string.theme_settings)).assertIsDisplayed()
        capture("settings")
        compose.onNodeWithText(context.getString(R.string.about)).performScrollTo()
        // The floating dock overlays the scroll viewport; move the row above its hit area.
        compose.onNodeWithTag("settings-scroll").performTouchInput { swipeUp(startY = height * .7f, endY = height * .35f) }
        compose.onNodeWithText(context.getString(R.string.about)).performClick()
        compose.waitUntil(25_000) {
            compose.onAllNodesWithText(context.getString(R.string.update_check)).fetchSemanticsNodes().isNotEmpty() &&
                !(context.application as PebrelApplication).updates.state.value.checking
        }
        compose.onNodeWithText(context.getString(R.string.update_check)).performScrollTo().assertIsDisplayed().performClick()
        compose.waitUntil(25_000) { !(context.application as PebrelApplication).updates.state.value.checking }
        compose.onNodeWithText(context.getString(R.string.update_check)).assertIsEnabled()
        compose.onNodeWithTag("main-dock").assertDoesNotExist()
        capture("about-update")
    }

    @Test fun mainDockSupportsHorizontalSwipeBetweenTabs() {
        val context = compose.activity
        compose.onNodeWithTag("dock-tab-Workspace").assertIsSelected()
        compose.onNodeWithTag("main-pager").performTouchInput {
            swipeLeft(startX = width * .85f, endX = width * .15f)
        }
        compose.waitUntil(5_000) {
            compose.onAllNodesWithTag("devices-page").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("dock-tab-Devices").assertIsSelected()
        capture("swipe-devices")
        compose.onNodeWithTag("main-pager").performTouchInput {
            swipeLeft(startX = width * .85f, endX = width * .15f)
        }
        compose.waitUntil(5_000) {
            compose.onAllNodesWithText(context.getString(R.string.theme_settings)).fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("dock-tab-Settings").assertIsSelected()
        capture("swipe-settings")
        compose.onNodeWithTag("main-pager").performTouchInput {
            swipeRight(startX = width * .15f, endX = width * .85f)
        }
        compose.waitUntil(5_000) {
            compose.onAllNodesWithTag("devices-page").fetchSemanticsNodes().isNotEmpty()
        }
        compose.onNodeWithTag("dock-tab-Devices").assertIsSelected()
        compose.onNodeWithTag("dock-tab-Settings").performClick()
        compose.onNodeWithText(context.getString(R.string.theme_settings)).performClick()
        compose.onNodeWithTag("main-dock").assertDoesNotExist()
        UiDevice.getInstance(InstrumentationRegistry.getInstrumentation()).pressBack()
        compose.onNodeWithTag("dock-tab-Settings").assertIsSelected()
        compose.onNodeWithTag("dock-tab-Workspace").performClick().assertIsSelected()
        compose.onNodeWithTag("dock-tab-Settings").performClick().assertIsSelected()
    }

    @Test fun sftpBrowserFullWidthMetadataAndBreadcrumbs() {
        val app = compose.activity.application as PebrelApplication
        val now = 1796808000L
        fun entry(path: String, name: String, kind: String, size: Long?, modified: Long) = JSONObject()
            .put("path", path).put("name", name).put("kind", kind)
            .put("size", size ?: JSONObject.NULL).put("modified", modified)
            .put("permissions", if (kind == "directory") 493 else 420).put("revision", name)
        val dirs = mapOf(
            "/home/dev/projects" to listOf(
                entry("/home/dev/projects/nebula", "nebula", "directory", null, now - 3600),
                entry("/home/dev/projects/docs", "docs", "directory", null, now - 86400),
                entry("/home/dev/projects/README.md", "README.md", "file", 14_820, now - 7200),
                entry("/home/dev/projects/Cargo.toml", "Cargo.toml", "file", 4_216, now - 12_000),
                entry("/home/dev/projects/deploy.sh", "deploy.sh", "file", 2_048, now - 40_000),
                entry("/home/dev/projects/docker-compose.yml", "docker-compose.yml", "file", 3_192, now - 90_000),
                entry("/home/dev/projects/backup-20261209.tar.gz", "backup-20261209.tar.gz", "file", 48_234_512, now - 180_000),
            ),
            "/home/dev" to listOf(
                entry("/home/dev/projects", "projects", "directory", null, now - 3600),
                entry("/home/dev/.bashrc", ".bashrc", "file", 3_526, now - 400_000),
                entry("/home/dev/notes.txt", "notes.txt", "file", 892, now - 5000),
            ),
        )
        val client = SftpClient({ request ->
            if (request.getString("op") == "close_list") return@SftpClient JSONObject()
            val path = request.getString("path")
            val rows = JSONArray()
            dirs[path].orEmpty().forEach { rows.put(it) }
            JSONObject().put("path", path).put("entries", rows).put("cursor", JSONObject.NULL).put("skipped", 0)
        })
        val terminal = TerminalSession(object : SessionTransport {
            override fun open(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun resize(columns: Int, rows: Int, cellWidth: Int, cellHeight: Int) = Unit
            override fun input() = ByteArrayInputStream(byteArrayOf())
            override fun output() = ByteArrayOutputStream()
            override fun awaitExit() = 0
            override fun close() = Unit
        }, TerminalCallbacks())
        val host = HostProfile("visual-sftp", "ubuntu-sg-01", "10.0.0.12", 22, "dev", icon = "ubuntu")
        val session = LocalSession("visual-sftp-session", "ubuntu-sg-01", "SSH", terminal, status = "ready", host = host, files = client)
        try {
            compose.activity.runOnUiThread {
                compose.activity.setContent {
                    Fixture {
                        Box(Modifier.fillMaxSize().systemBarsPadding()) {
                            SftpBrowserScreen(session, "/home/dev/projects", {}, {}, {})
                        }
                    }
                }
            }
            compose.waitUntil(5_000) { compose.onAllNodesWithText("Cargo.toml").fetchSemanticsNodes().isNotEmpty() }
            val screenWidth = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation()).displayWidth.toFloat()
            val listBounds = compose.onNodeWithTag("sftp-file-list").fetchSemanticsNode().boundsInRoot
            assertEquals("SFTP list should reach left edge", 0f, listBounds.left, 2f)
            assertEquals("SFTP list should reach right edge", screenWidth, listBounds.right, 2f)
            compose.runOnIdle { app.sessions.selectTheme("Paper") }
            capture("sftp-browser-light")
            compose.runOnIdle { app.sessions.selectTheme("Nord") }
            capture("sftp-browser-dark")
            compose.onNode(hasText("dev") and hasClickAction()).performClick()
            compose.waitUntil(5_000) { compose.onAllNodesWithText("notes.txt").fetchSemanticsNodes().isNotEmpty() }
        } finally {
            terminal.finishIfRunning()
        }
    }

    @Test fun hostFormMatchesPrototypeAndOpensIconPickerSheet() {
        val app = compose.activity.application as PebrelApplication
        val context = compose.activity
        compose.activity.runOnUiThread {
            compose.activity.setContent {
                Fixture {
                    HostForm(
                        initial = HostProfile("edit-visual", "ubuntu-sg-01", "10.0.0.12", 22, "dev", icon = "ubuntu", group = "production"),
                        onCancel = {},
                        passwordSaved = true,
                        busy = false,
                        onClearPassword = {},
                        onDelete = {},
                        onSave = { _, _, _, _ -> },
                    )
                }
            }
        }
        compose.runOnIdle { app.sessions.selectTheme("Paper") }
        compose.onNodeWithText("ubuntu-sg-01").assertIsDisplayed()
        capture("host-form-light")
        compose.runOnIdle { app.sessions.selectTheme("Nord") }
        capture("host-form-dark")
        compose.onNodeWithContentDescription(context.getString(R.string.host_icon)).performClick()
        compose.onNodeWithText("Debian").assertIsDisplayed()
        capture("host-icon-picker")
        compose.onNodeWithText("Debian").performClick()
        compose.onNodeWithText(context.getString(R.string.auth_key)).performScrollTo().performClick()
        compose.onNodeWithText(context.getString(R.string.ssh_choose_key)).performScrollTo().assertIsDisplayed()
        capture("host-form-key-auth")
    }

    @Test fun deviceLibrarySearchAndHostActionsUseTheSelectedProfile() {
        val app = compose.activity.application as PebrelApplication
        val hosts = listOf(
            HostProfile("prod", "ubuntu-sg-01", "192.0.2.1", 22, "dev", icon = "ubuntu", group = "production"),
            HostProfile("build", "Build machine", "192.0.2.2", 2222, "build", icon = "debian", group = "development"),
        )
        var opened = ""
        var edited = ""
        compose.activity.runOnUiThread { compose.activity.setContent { Fixture {
            Box(Modifier.fillMaxSize().systemBarsPadding()) {
                DevicesScreen(hosts, emptyList(), emptyList(), { opened = it.id }, { edited = it.id }, {}, {}, {}, {}, {}, {})
            }
        } } }
        for (name in listOf("Paper", "Nord")) {
            compose.runOnIdle { app.sessions.selectTheme(name) }
            capture("device-library-${name.lowercase()}")
        }
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.search_hosts)).performTextInput("192.0.2.2")
        compose.onNodeWithText("ubuntu-sg-01").assertDoesNotExist()
        compose.onNodeWithText("Build machine").performClick()
        compose.runOnIdle { assertEquals("build", opened) }
        compose.onNodeWithContentDescription("${compose.activity.getString(R.string.host_actions)} · Build machine").performClick()
        compose.onNodeWithText(compose.activity.getString(R.string.edit_host)).performClick()
        compose.runOnIdle { assertEquals("build", edited) }
        compose.onNodeWithText(compose.activity.getString(R.string.computers)).performClick()
        compose.onNodeWithText(compose.activity.getString(R.string.relay_connect)).assertIsDisplayed()
    }

    @Test fun terminalToolbarKeepsOneGlassSurfaceAndShortcutActions() {
        val app = compose.activity.application as PebrelApplication
        val pressed = mutableStateOf("")
        val editing = mutableStateOf(false)
        compose.activity.runOnUiThread { compose.activity.setContent { Fixture {
            GlassOverlay(Modifier.fillMaxSize().systemBarsPadding(), bottom = {
                Box(Modifier.fillMaxWidth().padding(16.dp)) {
                    ComposerToolbar(onEdit = { editing.value = true }, keyboardVisible = false,
                        keyboardEnabled = true, onImeToggle = {}, enabled = true,
                        shortcuts = listOf("Shift+←", "Ctrl+Z", "Ctrl+C", "Tab", "Esc"),
                        onKey = { pressed.value = it }, onEditShortcuts = {})
                }
            }) {
                Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp)) {
                    repeat(40) { row -> Text("$row  ssh dev@pebrel · npm test", Modifier.padding(vertical = 10.dp)) }
                }
            }
        } } }
        for (name in listOf("MintLight", "Paper", "Nord")) {
            compose.runOnIdle { app.sessions.selectTheme(name) }
            capture("toolbar-${name.lowercase()}")
        }
        compose.onNodeWithContentDescription("Shift+←").performClick()
        compose.runOnIdle { assertEquals("Shift+←", pressed.value) }
        val moreLabel = compose.activity.getString(R.string.terminal_shortcuts_more)
        if (compose.onAllNodesWithContentDescription(moreLabel).fetchSemanticsNodes().isNotEmpty()) {
            compose.onNodeWithContentDescription(moreLabel).performClick()
            compose.onNode(hasText("Esc") and hasAnyAncestor(isPopup())).performClick()
        } else {
            compose.onNodeWithContentDescription("Esc").performClick()
        }
        compose.runOnIdle { assertEquals("Esc", pressed.value) }
        compose.onNodeWithContentDescription(compose.activity.getString(R.string.composer_mode_edit)).performClick()
        compose.runOnIdle { assertTrue(editing.value) }
    }

    @Composable
    private fun Fixture(content: @Composable () -> Unit) {
        PebrelTheme {
            Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) { content() }
        }
    }

    private fun measureScroll(mode: String) {
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        device.executeShellCommand("dumpsys gfxinfo ${compose.activity.packageName} reset")
        repeat(8) { index ->
            val top = device.displayHeight / 4
            val bottom = device.displayHeight * 3 / 4
            device.swipe(device.displayWidth / 2, if (index % 2 == 0) bottom else top,
                device.displayWidth / 2, if (index % 2 == 0) top else bottom, 25)
        }
        compose.waitForIdle()
        val directory = compose.activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)!!.resolve("liquid-glass")
        directory.mkdirs()
        File(directory, "frames-$mode.txt").writeText(device.executeShellCommand("dumpsys gfxinfo ${compose.activity.packageName}"))
    }

    private fun capture(name: String) {
        compose.waitForIdle()
        val directory = compose.activity.getExternalFilesDir(Environment.DIRECTORY_PICTURES)!!.resolve("liquid-glass")
        directory.mkdirs()
        val device = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())
        device.waitForIdle(1_000)
        assertTrue(device.takeScreenshot(File(directory, "$name.png")))
    }
}
