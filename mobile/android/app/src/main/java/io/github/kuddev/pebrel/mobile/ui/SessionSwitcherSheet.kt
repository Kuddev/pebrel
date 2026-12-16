package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.foundation.*
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.kuddev.pebrel.mobile.R
import io.github.kuddev.pebrel.mobile.connection.*
import io.github.kuddev.pebrel.mobile.session.*

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun SessionSwitcherSheet(
    sessions: List<LocalSession>, desktops: List<DesktopWorkspace>, sftpTabs: List<SftpTab>,
    selectedSession: String?, selectedDesktop: String?, selectedPane: Long?, selectedFile: String?,
    hostCount: Int, sameTargetName: String, onDismiss: () -> Unit, onNew: () -> Unit, onHosts: () -> Unit, onLocal: () -> Unit,
    onSession: (String) -> Unit, onPane: (String, DesktopPane) -> Unit, onTab: (String, DesktopTab) -> Unit,
    onDesktop: (String) -> Unit, onCloseTab: (String, DesktopTab) -> Unit, onCloseSession: (String) -> Unit,
    onSftp: (SftpTab) -> Unit, onCloseSftp: (SftpTab) -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val cards = sessionCards(sessions, desktops)
    var closing by remember { mutableStateOf<LocalSession?>(null) }
    var closingTab by remember { mutableStateOf<Pair<String, DesktopTab>?>(null) }
    ModalBottomSheet(onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true),
        shape = RoundedCornerShape(topStart = 26.dp, topEnd = 26.dp),
        containerColor = colors.background, tonalElevation = 0.dp,
        scrimColor = colors.scrim.copy(alpha = .36f),
        dragHandle = { Box(Modifier.padding(top = 10.dp, bottom = 16.dp).size(36.dp, 4.dp)
            .background(colors.onSurfaceVariant.copy(alpha = .32f), RoundedCornerShape(50))) }) {
        Column(Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(start = 20.dp, end = 20.dp, bottom = 30.dp)) {
            Row(Modifier.fillMaxWidth().padding(bottom = 14.dp), verticalAlignment = Alignment.CenterVertically) {
                Text(stringResource(R.string.all_sessions), Modifier.weight(1f), fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                HelperText(stringResource(R.string.sessions_count, cards.size))
            }
            Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min).padding(bottom = 18.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                QuickSessionAction(R.drawable.ic_plus, R.string.tab_new_terminal, sameTargetName, Modifier.weight(1f), onNew)
                QuickSessionAction(R.drawable.ic_server, R.string.sessions_connect_ssh,
                    stringResource(R.string.sessions_hosts_count, hostCount), Modifier.weight(1f), onHosts)
                QuickSessionAction(R.drawable.ic_terminal, R.string.local_terminal,
                    stringResource(R.string.local_device), Modifier.weight(1f), onLocal)
            }
            if (cards.isEmpty()) HelperText(stringResource(R.string.no_sessions), Modifier.padding(18.dp))
            if (sessions.isNotEmpty()) {
                SessionGroup(stringResource(R.string.sessions_local_group)) {
                    sessions.forEachIndexed { index, session ->
                        if (index > 0) SettingDivider()
                        SessionSwitchRow(session.title, "${session.source} · ${statusLabel(session.status)}",
                            if (session.host == null) R.drawable.ic_terminal else R.drawable.ic_server, session.id == selectedSession,
                            onClick = { onSession(session.id) }, onClose = { closing = session })
                        sftpTabs.filter { it.session == session.id }.forEach { file ->
                            SftpTabRow(file, session.host?.name ?: session.title, selectedFile == file.id,
                                { onSftp(file) }, { onCloseSftp(file) })
                        }
                    }
                }
            }
            desktops.filter { it.hasConnected }.forEach { computer ->
                SessionGroup(computer.host.name) {
                    val entries = cards.filter { it.desktop?.id == computer.id }
                    entries.forEachIndexed { index, card ->
                        if (index > 0) SettingDivider()
                        val active = computer.id == selectedDesktop &&
                            (card.tab?.id == selectedFile && selectedFile != null || selectedPane != null &&
                                (card.pane?.id == selectedPane || card.tab?.panes?.any { it.id == selectedPane } == true))
                        SessionSwitchRow(card.tab?.displayTitle ?: card.pane?.displayTitle ?: computer.host.name,
                            listOf(card.pane?.cwd.orEmpty(), statusLabel(if (computer.status == "ready") card.pane?.state ?: computer.status else computer.status)).filter(String::isNotBlank).joinToString(" · "),
                            card.tab?.let(::tabIcon) ?: R.drawable.ic_monitor, active, onClick = {
                                card.tab?.let { onTab(computer.id, it) }
                                    ?: card.pane?.let { onPane(computer.id, it) } ?: onDesktop(computer.id)
                            }, onClose = card.tab?.takeIf { it.id != null && computer.allowInput && computer.status == "ready" }?.let { tab ->
                                { closingTab = computer.id to tab }
                            })
                    }
                    SessionSwitchRow(stringResource(R.string.tab_manage), "", R.drawable.ic_more, false,
                        onClick = { onDesktop(computer.id) })
                }
            }
        }
    }
    closing?.let { session ->
        AlertDialog(onDismissRequest = { closing = null }, title = { Text(stringResource(R.string.close_session)) },
            text = { Text(stringResource(R.string.close_session_confirm, session.title)) },
            confirmButton = { TextButton({ closing = null; onCloseSession(session.id) }) { Text(stringResource(R.string.close_session)) } },
            dismissButton = { TextButton({ closing = null }) { Text(stringResource(R.string.cancel)) } })
    }
    closingTab?.let { (computer, tab) ->
        AlertDialog(onDismissRequest = { closingTab = null }, title = { Text(stringResource(R.string.tab_close)) },
            text = { Text(stringResource(R.string.tab_close_confirm, tab.displayTitle)) },
            confirmButton = { TextButton({ closingTab = null; onCloseTab(computer, tab) }) { Text(stringResource(R.string.tab_close)) } },
            dismissButton = { TextButton({ closingTab = null }) { Text(stringResource(R.string.cancel)) } })
    }

}

@Composable
private fun QuickSessionAction(icon: Int, label: Int, detail: String, modifier: Modifier, onClick: () -> Unit) {
    Column(modifier.fillMaxHeight().clip(RoundedCornerShape(16.dp)).background(MaterialTheme.colorScheme.surfaceVariant.copy(alpha = .45f))
        .clickable(role = Role.Button, onClick = onClick).heightIn(min = 86.dp).padding(horizontal = 6.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Glyph(icon, color = if (icon == R.drawable.ic_plus) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant)
        Text(stringResource(label), fontSize = 12.sp, lineHeight = 17.sp, textAlign = androidx.compose.ui.text.style.TextAlign.Center)
        if (detail.isNotEmpty()) Text(detail, fontSize = 11.sp, color = MaterialTheme.colorScheme.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

@Composable
private fun SessionGroup(title: String, content: @Composable ColumnScope.() -> Unit) {
    Column(Modifier.padding(bottom = 18.dp)) {
        HelperText(title, Modifier.padding(start = 4.dp, bottom = 8.dp))
        Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(20.dp)).background(MaterialTheme.colorScheme.surface), content = content)
    }
}

@Composable
private fun SessionSwitchRow(title: String, detail: String, icon: Int, selected: Boolean, onClick: () -> Unit, onClose: (() -> Unit)? = null) {
    val colors = MaterialTheme.colorScheme
    Row(Modifier.fillMaxWidth().background(if (selected) colors.primary.copy(alpha = .11f) else androidx.compose.ui.graphics.Color.Transparent),
        verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).selectable(selected, role = Role.Tab, onClick = onClick).heightIn(min = 64.dp)
            .padding(start = 18.dp, end = 8.dp, top = 12.dp, bottom = 12.dp),
            verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(13.dp)) {
            Glyph(icon, color = if (selected) colors.primary else colors.onSurfaceVariant)
            Column(Modifier.weight(1f)) {
                Text(title, fontSize = 14.sp, lineHeight = 20.sp, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (detail.isNotEmpty()) Text(detail, fontSize = 12.sp, lineHeight = 17.sp, color = colors.onSurfaceVariant,
                    maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            if (selected) Text(stringResource(R.string.sessions_current), fontSize = 12.sp, color = colors.primary, fontWeight = FontWeight.SemiBold)
        }
        if (onClose != null) GlyphButton(R.drawable.ic_close, stringResource(R.string.close_session_confirm, title), onClose)
    }
}
