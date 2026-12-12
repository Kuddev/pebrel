package io.github.kuddev.pebrel.mobile

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.ExperimentalAnimationApi
import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.kuddev.pebrel.mobile.connection.*
import io.github.kuddev.pebrel.mobile.git.DesktopGitTarget
import io.github.kuddev.pebrel.mobile.session.*
import io.github.kuddev.pebrel.mobile.ui.*
import kotlinx.coroutines.launch
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.CancellationException

/** Activity owns navigation only; transports, terminal state and drafts live in the application. */
class MainActivity : ComponentActivity() {
    private val launchTarget = mutableStateOf<Intent?>(null)

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        // Three-button navigation would otherwise sit on a white scrim, a band of another color under every page.
        if (Build.VERSION.SDK_INT >= 29) window.isNavigationBarContrastEnforced = false
        launchTarget.value = intent
        setContent { PebrelTheme { Workspace((application as PebrelApplication).sessions, launchTarget.value) } }
    }

    override fun onNewIntent(intent: Intent) { super.onNewIntent(intent); launchTarget.value = intent }
    override fun onStart() {
        super.onStart()
        (application as PebrelApplication).sessions.foregroundChanged(true)
    }
    override fun onStop() {
        (application as PebrelApplication).sessions.foregroundChanged(false)
        super.onStop()
    }

    @OptIn(ExperimentalAnimationApi::class)
    @Composable
    private fun Workspace(repository: SessionRepository, target: Intent?) {
        LaunchedEffect(Unit) { (application as PebrelApplication).updates.check() }
        val sessions by repository.sessions.collectAsStateWithLifecycle()
        val sftpTabs by repository.sftpTabs.collectAsStateWithLifecycle()
        val desktops by repository.desktops.collectAsStateWithLifecycle()
        val hosts by repository.hosts.collectAsStateWithLifecycle()
        val relays by repository.relays.collectAsStateWithLifecycle()
        val trust by repository.trust.collectAsStateWithLifecycle()
        val error by repository.error.collectAsStateWithLifecycle()
        val savedCredentials by repository.savedCredentials.collectAsStateWithLifecycle()
        val desktopOutput by repository.output.collectAsStateWithLifecycle()
        val credentialScope = rememberCoroutineScope()
        var credentialBusy by remember { mutableStateOf(false) }
        var page by rememberSaveable {
            mutableStateOf(if (repository.display.connectionOnboardingCompleted) "home" else "onboarding")
        }
        var selected by rememberSaveable { mutableStateOf("") }
        var desktopId by rememberSaveable { mutableStateOf("") }
        var paneId by rememberSaveable { mutableLongStateOf(-1L) }
        var windowId by rememberSaveable { mutableLongStateOf(-1L) }
        var paneProcess by rememberSaveable { mutableStateOf<Long?>(null) }
        var fileTabId by rememberSaveable { mutableStateOf("") }
        var sftpTabId by rememberSaveable { mutableStateOf("") }
        var sftpPaths by rememberSaveable { mutableStateOf(mapOf<String, String>()) }
        var chatKind by rememberSaveable { mutableStateOf("") }
        var chatSession by rememberSaveable { mutableStateOf("") }
        var gitCwd by rememberSaveable { mutableStateOf("") }
        var gitGeneration by rememberSaveable { mutableLongStateOf(-1L) }
        var pageDirection by rememberSaveable { mutableStateOf("forward") }
        var settingsInitial by rememberSaveable { mutableStateOf("") }
        var hostForm by rememberSaveable { mutableStateOf(false) }
        var editHost by remember { mutableStateOf<HostProfile?>(null) }
        var deleteHost by remember { mutableStateOf<HostProfile?>(null) }
        var addRelay by remember { mutableStateOf(false) }
        var deployRelay by remember { mutableStateOf(false) }
        var login by remember { mutableStateOf<HostProfile?>(null) }
        var pendingAttachment by remember { mutableStateOf<RemoteAttachment?>(null) }
        var switcher by remember { mutableStateOf(false) }
        var newConnection by remember { mutableStateOf(false) }
        var settingsRoot by remember { mutableStateOf(true) }
        val desktop = desktops.find { it.id == desktopId }
        val pane = desktop?.panes?.find { it.id == paneId && it.window == windowId }
        val fileTab = desktop?.tabs?.find { it.id == fileTabId && it.window == windowId }
        val motion = rememberPebrelMotion()
        fun showPage(destination: String) {
            pageDirection = "forward"
            page = destination
        }
        fun finishOnboarding() {
            if (page == "onboarding") {
                repository.display.completeConnectionOnboarding()
                showPage("home")
            }
        }
        fun openSession(id: String) { selected = id; showPage("terminal"); switcher = false }
        fun openDesktop(id: String) { desktopId = id; paneId = -1L; showPage("desktop"); switcher = false }
        fun openSftpTab(entry: SftpTab) {
            selected = entry.session; sftpTabId = entry.id; switcher = false; showPage("sftp_file")
        }
        fun openSftpFile(entry: SftpEntry) { openSftpTab(repository.openSftpTab(selected, entry)) }
        fun closeSftpTab(entry: SftpTab) {
            repository.closeSftpTab(entry.id)
            if (page == "sftp_file" && sftpTabId == entry.id) {
                val next = repository.sftpTabs.value.lastOrNull { it.session == entry.session }
                if (next == null) showPage("sftp") else openSftpTab(next)
            }
        }
        fun openPane(id: String, entry: DesktopPane) {
            paneProcess = desktops.find { it.id == id }?.runtimeProcess
            desktopId = id; windowId = entry.window; paneId = entry.id; showPage("pane"); switcher = false
        }
        fun openTab(id: String, entry: DesktopTab) {
            val owner = desktops.find { it.id == id } ?: return
            credentialScope.launch {
                try {
                    if (owner.allowInput && owner.status == "ready" && entry.id != null && !entry.active) repository.desktopTabs(id).focus(entry)
                    val terminal = entry.primaryPane
                    if (terminal != null) openPane(id, terminal)
                    else if (entry.readable) {
                        desktopId = id; windowId = entry.window; fileTabId = entry.id.orEmpty()
                        paneProcess = owner.runtimeProcess; switcher = false; showPage("file")
                    }
                } catch (cancelled: CancellationException) { throw cancelled }
                catch (error: Exception) { repository.error.value = tabFailureCode(error) }
            }
        }
        LaunchedEffect(desktopId, relays) {
            if (page in setOf("pane", "desktop", "git", "file", "conversation")) repository.restoreDesktop(desktopId)?.let { desktopId = it }
        }
        fun connectHost(host: HostProfile, attachment: RemoteAttachment? = null) {
            if (credentialBusy) return
            if (!repository.hasSavedPassword(host) && host.keyUri.isEmpty()) {
                pendingAttachment = attachment
                login = host
                return
            }
            credentialBusy = true
            credentialScope.launch {
                var secret: CharArray? = null
                try {
                    secret = repository.passwordForConnection(host, null)
                    if (secret == null) {
                        pendingAttachment = attachment
                        login = host
                    } else {
                        openSession(repository.ssh(host, checkNotNull(secret), attachment))
                        secret = null
                    }
                } finally {
                    secret?.fill('\u0000')
                    credentialBusy = false
                }
            }
        }
        val openLocal = rememberLocalTerminalLauncher {
            val id = repository.local()
            finishOnboarding()
            openSession(id)
        }
        fun newSshTab(source: String, attachment: RemoteAttachment? = null) {
            if (credentialBusy) return
            credentialBusy = true
            credentialScope.launch {
                try { repository.newSshTab(source, attachment)?.let(::openSession) }
                finally { credentialBusy = false }
            }
        }
        var notificationRequested by rememberSaveable { mutableStateOf(false) }
        val notificationPermission = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
        val hasLiveSessions = sessions.any { it.status == "ready" || it.status == "connecting" } ||
            desktops.any { it.status == "ready" || it.status == "connecting" }
        LaunchedEffect(hasLiveSessions) {
            if (hasLiveSessions && !notificationRequested && Build.VERSION.SDK_INT >= 33) {
                notificationRequested = true
                if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
                    notificationPermission.launch(Manifest.permission.POST_NOTIFICATIONS)
                }
            }
        }
        fun back() {
            val destination = when {
                page == "sftp_file" -> "sftp"
                page in setOf("sftp", "ssh_chat") -> "terminal"
                page in setOf("git", "conversation") && desktop != null -> "pane"
                page in setOf("pane", "file") && desktop != null -> "desktop"
                else -> "home"
            }
            pageDirection = "back"
            page = destination
        }
        BackHandler(page != "home" && page != "onboarding") { back() }
        LaunchedEffect(target) {
            if (target?.action == "OPEN_TASK") {
                desktopId = target.getStringExtra("desktop").orEmpty()
                windowId = target.getLongExtra("window", -1)
                paneId = target.getLongExtra("pane", -1)
                paneProcess = target.getLongExtra("process", -1).takeIf { it >= 0 }
                repository.restoreDesktop(desktopId)?.let { desktopId = it }
                showPage("pane")
            }
        }
        val paneFrame = desktopOutput.frame.takeIf {
            page == "pane" && desktopOutput.target == "$desktopId:$windowId:$paneId"
        }
        val mainDestinations = MainDestination.entries
        val isMainRoute = mainDestinations.any { it.route == page }
        val topRoute = if (isMainRoute) "main" else page
        val mainPagerState = rememberPagerState(
            initialPage = mainDestinations.indexOfFirst { it.route == page }.coerceAtLeast(0),
        ) { mainDestinations.size }
        var previousTopRoute by remember { mutableStateOf(topRoute) }
        var requestedMainPage by remember { mutableStateOf<Int?>(null) }
        LaunchedEffect(page) {
            val wasMainRoute = previousTopRoute == "main"
            previousTopRoute = topRoute
            val destination = mainDestinations.find { it.route == page } ?: return@LaunchedEffect
            if (mainPagerState.currentPage != destination.ordinal || mainPagerState.isScrollInProgress) {
                requestedMainPage = destination.ordinal
                try {
                    if (wasMainRoute && motion.animationsEnabled) {
                        mainPagerState.animateScrollToPage(destination.ordinal)
                    } else {
                        mainPagerState.scrollToPage(destination.ordinal)
                    }
                } finally {
                    requestedMainPage = null
                }
            }
        }
        LaunchedEffect(mainPagerState) {
            // Initial/restored routes and dock clicks own their scroll request. Only a
            // subsequently settled swipe should update the route in the other direction.
            snapshotFlow { mainPagerState.settledPage }.drop(1).collect { index ->
                if (requestedMainPage == null && mainDestinations.any { it.route == page }) {
                    val settledRoute = mainDestinations[index].route
                    if (page != settledRoute) {
                        if (settledRoute != "settings") {
                            settingsInitial = ""
                            settingsRoot = true
                        }
                        page = settledRoute
                    }
                }
            }
        }
        // Sheets open in their own window; they blur this recorded window, never their own content.
        val overlay = rememberGlassOverlay()
        CompositionLocalProvider(LocalGlassOverlay provides overlay) {
        DesktopTerminalTheme(paneFrame, systemBars = true) {
        Surface(Modifier.fillMaxSize().glassOverlaySource(overlay), color = MaterialTheme.colorScheme.background) {
            val liveDestination = mainDestinations[mainPagerState.currentPage]
            val dockVisible = isMainRoute && (liveDestination != MainDestination.Settings || settingsRoot)
            val pagerOffset = (mainPagerState.currentPage + mainPagerState.currentPageOffsetFraction)
                .coerceIn(0f, (mainDestinations.size - 1).toFloat())
            GlassOverlay(Modifier.fillMaxSize().systemBarsPadding().imePadding(),
                enabled = dockVisible,
                bottom = {
                    if (isMainRoute) {
                        FloatingDock(
                            selected = liveDestination,
                            onSelect = { next ->
                                settingsInitial = ""; settingsRoot = true; showPage(next.route)
                            },
                            onNew = { newConnection = true },
                            pageOffset = pagerOffset,
                        )
                    }
                }) {
                AnimatedContent(
                    modifier = Modifier.fillMaxSize(),
                    targetState = topRoute,
                    transitionSpec = { motion.pageTransition(if (pageDirection == "back") PebrelNavigationDirection.Backward else PebrelNavigationDirection.Forward) },
                    label = "workspace_page",
                ) { route ->
                Column(Modifier.fillMaxSize()) {
                when (route) {
                    "onboarding" -> ConnectionOnboardingScreen(
                        onComputer = { addRelay = true },
                        onSshHost = { editHost = null; hostForm = true },
                        onLocal = openLocal,
                        onLater = ::finishOnboarding,
                    )
                    "main" -> HorizontalPager(
                        state = mainPagerState,
                        modifier = Modifier.fillMaxSize().testTag("main-pager"),
                        userScrollEnabled = liveDestination != MainDestination.Settings || settingsRoot,
                    ) { index ->
                        val pageModifier = if (index != mainPagerState.currentPage && !mainPagerState.isScrollInProgress) {
                            Modifier.fillMaxSize().clearAndSetSemantics {}
                        } else {
                            Modifier.fillMaxSize()
                        }
                        Box(pageModifier) {
                            when (mainDestinations[index]) {
                                MainDestination.Workspace -> HomeScreen(
                                    sessions, hosts, desktops, relays, ::openSession, { switcher = true }, { showPage("hosts") },
                                    { connectHost(it) }, { editHost = it; hostForm = true }, { deleteHost = it }, { editHost = null; hostForm = true },
                                    ::openDesktop, { openDesktop(repository.connectRelay(it)) }, { showPage("computers") }, { addRelay = true },
                                    openLocal, { deployRelay = true }, ::openPane, ::openTab, sheetOpen = switcher, showNewConnection = false, header = { Column {
                                        HomeHeader({ settingsInitial = ""; showPage("settings") }, { settingsInitial = "notices"; showPage("settings") },
                                            showNotices = !isHomeEmpty(sessions, hosts, desktops, relays), dockNavigation = true)
                                        AppUpdateNotice()
                                    } },
                                )
                                MainDestination.Devices -> DevicesScreen(
                                    hosts, desktops, relays, { connectHost(it) },
                                    { editHost = it; hostForm = true }, { deleteHost = it },
                                    { editHost = null; hostForm = true }, ::openDesktop,
                                    { openDesktop(repository.connectRelay(it)) }, { addRelay = true }, repository::forgetRelay,
                                )
                                MainDestination.Settings -> key(settingsInitial) {
                                    SettingsScreen(repository, ::back, { showPage("computers") }, { enabled ->
                                        if (enabled) SessionService.start(this@MainActivity) else SessionService.stop(this@MainActivity)
                                    }, settingsInitial, onRootChanged = { settingsRoot = it },
                                        active = isMainRoute && liveDestination == MainDestination.Settings)
                                }
                            }
                        }
                    }
                    "hosts" -> GlassPage(topBar = {
                        PageHeader(stringResource(R.string.ssh_hosts), ::back) {
                            GlyphButton(R.drawable.ic_plus, stringResource(R.string.add_ssh), { editHost = null; hostForm = true })
                        }
                    }) { padding, source ->
                        HostsScreen(hosts, { connectHost(it) }, { editHost = it; hostForm = true }, { deleteHost = it },
                            Modifier.fillMaxSize().then(source), padding.calculateTopPadding())
                    }
                    "computers" -> GlassPage(topBar = { PageHeader(stringResource(R.string.computers), ::back) }) { padding, source ->
                        Column(Modifier.fillMaxSize().then(source).verticalScroll(rememberScrollState())
                            .padding(top = padding.calculateTopPadding()).padding(22.dp)) {
                            ComputerRows(desktops, relays, ::openDesktop, { openDesktop(repository.connectRelay(it)) },
                                onAddRelay = { addRelay = true }, onForget = repository::forgetRelay)
                            HelperText(stringResource(R.string.connection_boundary), Modifier.padding(top = 20.dp))
                        }
                    }
                    "terminal" -> {
                        val session = sessions.find { it.id == selected }
                        if (session != null) LocalTerminalScreen(session, repository, ::back, { switcher = true },
                            onRetry = { repository.retrySsh(session.id) },
                            onEdit = { session.host?.let { host ->
                                editHost = hosts.find { it.id == host.id } ?: host; hostForm = true
                                repository.closeTerminal(session.id); back()
                            } },
                            onClose = { repository.closeTerminal(session.id); back() },
                            onFiles = session.files?.let { { showPage("sftp") } },
                            active = page == route,
                            onAttachRemote = { entry -> newSshTab(session.id, entry) },
                            onConversation = { kind -> chatKind = kind; showPage("ssh_chat") })
                        else LaunchedEffect(selected) { showPage("home") }
                    }
                    "ssh_chat" -> {
                        val session = sessions.find { it.id == selected }
                        if (session?.host != null && chatKind.isNotEmpty()) key(selected, chatKind) {
                            SshConversationScreen(session, chatKind, repository, ::back) { switcher = true }
                        } else LaunchedEffect(selected) { showPage("home") }
                    }
                    "sftp" -> {
                        val session = sessions.find { it.id == selected }
                        if (session?.files != null) key(selected) {
                            SftpBrowserScreen(session, sftpPaths[selected] ?: ".", { sftpPaths = sftpPaths + (selected to it) }, ::back, ::openSftpFile)
                        } else LaunchedEffect(selected) { showPage("home") }
                    }
                    "sftp_file" -> {
                        val session = sessions.find { it.id == selected }
                        val entry = sftpTabs.find { it.id == sftpTabId && it.session == selected }
                        if (session?.files != null && entry != null) key(entry.id) {
                            SftpFileScreen(session, entry, ::back, { switcher = true }, ::openSftpFile, { closeSftpTab(entry) })
                        } else LaunchedEffect(selected, sftpTabId) { showPage(if (session?.files != null) "sftp" else "home") }
                    }
                    "pane" -> {
                        if (desktop != null && pane != null && (paneProcess == null || paneProcess == desktop.runtimeProcess)) DesktopTerminalScreen(desktop, pane, repository, ::back, { switcher = true },
                            onGit = {
                                gitCwd = pane.cwd; gitGeneration = desktop.connectionGeneration; paneProcess = desktop.runtimeProcess
                                showPage("git")
                            }, onConversation = {
                                chatKind = pane.agent?.kind.orEmpty(); chatSession = pane.agent?.session.orEmpty()
                                showPage("conversation")
                            })
                        else {
                            PageHeader(stringResource(R.string.computer_tabs), ::back)
                            HelperText(if (desktop?.status == "connecting") stringResource(R.string.desktop_reconnecting)
                                else stringResource(R.string.desktop_session_changed), Modifier.padding(22.dp))
                            if (desktop != null) TextButton({ openDesktop(desktop.id) }) { Text(stringResource(R.string.computer_tabs)) }
                        }
                    }
                    "git" -> GitScreen(DesktopGitTarget(desktopId, windowId, paneId, gitCwd, gitGeneration, paneProcess), repository, ::back)
                    "conversation" -> {
                        if (desktop != null && pane != null && paneProcess == desktop.runtimeProcess &&
                            supportsConversationView(chatKind) && chatSession.isNotEmpty()) {
                            ConversationScreen(desktop, pane, ConversationIdentity(chatKind, chatSession), repository,
                                ::back, { switcher = true }, { openTab(desktopId, it) })
                        } else {
                            PageHeader(stringResource(R.string.chat_title), ::back)
                            HelperText(stringResource(R.string.chat_unavailable), Modifier.padding(22.dp))
                            if (chatSession.isEmpty() && pane?.agent?.kind == chatKind && pane.agent.session != null) {
                                LaunchedEffect(pane.agent.session) { chatSession = pane.agent.session.orEmpty() }
                            }
                        }
                    }
                    "file" -> {
                        if (desktop != null && fileTab?.readable == true && (paneProcess == null || paneProcess == desktop.runtimeProcess)) {
                            key(desktopId, fileTab.key) {
                                DesktopFileScreen(desktop, fileTab, repository, ::back, { switcher = true }, { openTab(desktopId, it) })
                            }
                        } else {
                            PageHeader(stringResource(R.string.computer_tabs), ::back)
                            HelperText(stringResource(R.string.desktop_session_changed), Modifier.padding(22.dp))
                            if (desktop != null) TextButton({ openDesktop(desktop.id) }) { Text(stringResource(R.string.computer_tabs)) }
                        }
                    }
                    "desktop" -> {
                        val profile = desktop?.relayProfile ?: relays.find { it.id == desktop?.host?.id }
                        DesktopTabsPage(desktop, repository, ::back, { openTab(desktopId, it) }, { openPane(desktopId, it) },
                            onRetry = profile?.let { saved -> { openDesktop(repository.connectRelay(saved)) } },
                        ) { repository.closeDesktop(desktopId); back() }
                    }
                    else -> LaunchedEffect(route) { showPage("home") }
                }
                }
                }
            }
        }
        }
        if (newConnection) NewConnectionSheet({ newConnection = false },
            onComputer = { addRelay = true }, onSshHost = { editHost = null; hostForm = true },
            onLocal = openLocal, onDeployRelay = { deployRelay = true })
        if (switcher) SessionSwitcherSheet(sessions, desktops, sftpTabs,
            selectedSession = selected.takeIf { page in setOf("terminal", "ssh_chat", "sftp", "sftp_file") },
            selectedDesktop = desktopId.takeIf { page in setOf("pane", "desktop", "file", "conversation", "git") },
            selectedPane = paneId.takeIf { page in setOf("pane", "conversation", "git") },
            selectedFile = if (page == "sftp_file") sftpTabId else fileTabId.takeIf { page == "file" },
            hostCount = hosts.size, sameTargetName = when (page) {
                "terminal", "ssh_chat", "sftp", "sftp_file" -> sessions.find { it.id == selected }?.host?.name.orEmpty()
                "pane", "desktop", "conversation", "git", "file" -> desktop?.host?.name.orEmpty()
                else -> ""
            }, onDismiss = { switcher = false },
            onNew = {
                switcher = false
                val local = sessions.find { it.id == selected }?.takeIf { page in setOf("terminal", "ssh_chat", "sftp", "sftp_file") }
                when {
                    local?.host != null -> newSshTab(local.id)
                    desktop != null && page in setOf("pane", "desktop", "conversation", "git", "file") -> credentialScope.launch {
                        try {
                            val created = repository.desktopTabs(desktop.id).newTerminal(windowId.takeIf { it >= 0 }, pane?.cwd)
                            openTab(desktop.id, created)
                        } catch (cancelled: CancellationException) { throw cancelled }
                        catch (error: Exception) { repository.error.value = tabFailureCode(error) }
                    }
                    else -> openLocal()
                }
            },
            onHosts = { switcher = false; showPage("hosts") }, onLocal = { switcher = false; openLocal() },
            onSession = ::openSession, onPane = ::openPane, onTab = ::openTab, onDesktop = ::openDesktop,
            onCloseTab = { computer, tab -> credentialScope.launch {
                try {
                    repository.desktopTabs(computer).close(tab)
                    if (computer == desktopId && (tab.id == fileTabId || tab.panes.any { it.id == paneId && it.window == windowId })) openDesktop(computer)
                } catch (cancelled: CancellationException) { throw cancelled }
                catch (error: Exception) { repository.error.value = tabFailureCode(error) }
            } },
            onCloseSession = { id -> repository.closeTerminal(id); if (selected == id && page in setOf("terminal", "ssh_chat", "sftp", "sftp_file")) back() },
            onSftp = ::openSftpTab, onCloseSftp = ::closeSftpTab)
        if (hostForm) HostForm(
            initial = editHost,
            onCancel = { hostForm = false },
            passwordSaved = savedCredentials.isNotEmpty() && editHost?.let(repository::hasSavedPassword) == true,
            busy = credentialBusy,
            onClearPassword = {
                editHost?.let { host ->
                    credentialBusy = true
                    credentialScope.launch {
                        try { repository.clearHostPassword(host) } finally { credentialBusy = false }
                    }
                }
            },
            onDelete = editHost?.let { host -> { hostForm = false; deleteHost = host } },
            onSave = { host, password, rememberPassword, connect ->
                credentialBusy = true
                credentialScope.launch {
                    var connectionPassword: CharArray? = null
                    try {
                        if (connect) connectionPassword = repository.passwordForConnection(host, password)
                        if (connect && connectionPassword == null) repository.error.value = "credential_missing"
                        else if (repository.saveHostWithCredentials(host, password, rememberPassword)) {
                            hostForm = false
                            finishOnboarding()
                            connectionPassword?.let { secret ->
                                val saved = repository.hosts.value.first { it.id == host.id }
                                openSession(repository.ssh(saved, secret))
                                connectionPassword = null
                            }
                        }
                    } finally {
                        password?.fill('\u0000')
                        connectionPassword?.fill('\u0000')
                        credentialBusy = false
                    }
                }
            },
        )
        deleteHost?.let { host -> AlertDialog(onDismissRequest = { deleteHost = null }, title = { Text(stringResource(R.string.delete_host)) },
            text = { Text(stringResource(R.string.delete_host_confirm, host.name)) },
            confirmButton = { TextButton({ repository.deleteHost(host); deleteHost = null }) { Text(stringResource(R.string.delete_host)) } },
            dismissButton = { TextButton({ deleteHost = null }) { Text(stringResource(R.string.cancel)) } }) }
        if (addRelay) RelayForm(onCancel = { addRelay = false }, onConnect = { invitation ->
            repository.importRelay(invitation)?.let { finishOnboarding(); openDesktop(it); addRelay = false }
        }, onDeploy = { addRelay = false; deployRelay = true })
        if (deployRelay) RelayDeploymentFlow(repository, onCancel = { deployRelay = false })
        login?.let { host -> LoginForm(
            host = host,
            onCancel = { login = null; pendingAttachment = null },
            attachmentLabel = pendingAttachment?.title,
            passwordSaved = savedCredentials.isNotEmpty() && repository.hasSavedPassword(host),
            busy = credentialBusy,
            onClearPassword = {
                credentialBusy = true
                credentialScope.launch {
                    try { repository.clearHostPassword(host) } finally { credentialBusy = false }
                }
            },
            onConnect = { password, computer, input, rememberPassword ->
                credentialBusy = true
                credentialScope.launch {
                    var connectionPassword: CharArray? = null
                    try {
                        connectionPassword = repository.passwordForConnection(host, password)
                        if (connectionPassword == null) repository.error.value = "credential_missing"
                        else if (repository.saveHostWithCredentials(host, password, rememberPassword)) {
                            val secret = checkNotNull(connectionPassword)
                            if (computer) openDesktop(repository.connectDesktop(host, secret, input))
                            else openSession(repository.ssh(host, secret, pendingAttachment))
                            pendingAttachment = null
                            connectionPassword = null
                            login = null
                        }
                    } finally {
                        password?.fill('\u0000')
                        connectionPassword?.fill('\u0000')
                        credentialBusy = false
                    }
                }
            },
        ) }
        trust?.takeUnless { page == "terminal" && it.ownerId == selected }?.let { request ->
            HostTrustForm(request, repository::answerTrust)
        }
        error?.let { AlertDialog(onDismissRequest = { repository.error.value = null }, title = { Text(stringResource(R.string.operation_failed)) },
            text = { Text(operationErrorText(it)) }, confirmButton = { TextButton({ repository.error.value = null }) { Text(stringResource(R.string.close)) } }) }
        }
    }
}

internal fun supportsConversationView(kind: String): Boolean = kind in setOf("codex", "claude", "antigravity")
