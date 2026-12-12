package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.*
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.kuddev.pebrel.mobile.R
import io.github.kuddev.pebrel.mobile.connection.HostProfile
import io.github.kuddev.pebrel.mobile.connection.RelayProfile
import io.github.kuddev.pebrel.mobile.session.DesktopWorkspace

/** Device library; both segments keep the existing connection and management callbacks. */
@Composable
internal fun DevicesScreen(
    hosts: List<HostProfile>,
    desktops: List<DesktopWorkspace>,
    relays: List<RelayProfile>,
    onLogin: (HostProfile) -> Unit,
    onEdit: (HostProfile) -> Unit,
    onDelete: (HostProfile) -> Unit,
    onAddHost: () -> Unit,
    onDesktop: (String) -> Unit,
    onRelay: (RelayProfile) -> Unit,
    onAddRelay: () -> Unit,
    onForget: (RelayProfile) -> Unit,
) {
    var segment by rememberSaveable { mutableStateOf("hosts") }
    Column(Modifier.fillMaxSize().testTag("devices-page")) {
        Row(Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(start = 22.dp, end = 10.dp),
            verticalAlignment = Alignment.CenterVertically) {
            Text(stringResource(R.string.devices), Modifier.weight(1f), fontSize = 24.sp,
                fontWeight = FontWeight.Bold, color = MaterialTheme.colorScheme.onBackground)
            GlyphButton(R.drawable.ic_plus,
                stringResource(if (segment == "hosts") R.string.add_ssh else R.string.relay_connect),
                if (segment == "hosts") onAddHost else onAddRelay)
        }
        ConnectionSegments(
            listOf("hosts" to stringResource(R.string.ssh_hosts), "computers" to stringResource(R.string.computers)),
            segment, { segment = it }, Modifier.fillMaxWidth().padding(horizontal = 20.dp, vertical = 8.dp),
        )
        if (segment == "hosts") {
            HostsScreen(hosts, onLogin, onEdit, onDelete, Modifier.weight(1f).fillMaxWidth())
        } else {
            Column(Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, top = 12.dp, bottom = LocalBottomClearance.current + 20.dp)) {
                ComputerRows(desktops, relays, onDesktop, onRelay, onAddRelay, onForget)
            }
        }
    }
}
