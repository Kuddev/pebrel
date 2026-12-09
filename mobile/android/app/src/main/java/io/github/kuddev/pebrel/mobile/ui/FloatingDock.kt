package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.material3.ripple
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.kuddev.pebrel.mobile.R

internal enum class MainDestination(val route: String, val label: Int, val icon: Int) {
    Workspace("home", R.string.workspace, R.drawable.ic_terminal),
    Devices("devices", R.string.devices, R.drawable.ic_monitor),
    Settings("settings", R.string.settings, R.drawable.ic_settings),
}

@Composable
internal fun FloatingDock(selected: MainDestination, onSelect: (MainDestination) -> Unit, onNew: () -> Unit) {
    val colors = MaterialTheme.colorScheme
    val height = maxOf(58.dp, with(LocalDensity.current) { 28.dp + (if (fontScale > 1.3f) 32.sp else 24.sp).toDp() })
    Row(Modifier.widthIn(max = 560.dp).fillMaxWidth().padding(horizontal = 18.dp, vertical = 14.dp),
        verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        BoxWithConstraints(Modifier.weight(1f).height(height).testTag("main-dock").liquidGlass().padding(5.dp)) {
            val tabWidth = maxWidth / 3
            val offset by animateDpAsState(tabWidth * selected.ordinal, rememberPebrelMotion().tweenOrSnap(280), label = "dock-selection")
            Box(Modifier.offset(x = offset).width(tabWidth).fillMaxHeight().clip(CircleShape)
                .background(colors.primary.copy(alpha = .16f)))
            Row(Modifier.fillMaxSize().selectableGroup()) {
                MainDestination.entries.forEach { destination ->
                    val active = selected == destination
                    val interactions = remember { MutableInteractionSource() }
                    val focused by interactions.collectIsFocusedAsState()
                    val shape = RoundedCornerShape(50)
                    Column(Modifier.weight(1f).fillMaxHeight().clip(shape)
                        .then(if (focused) Modifier.border(2.dp, colors.primary, shape) else Modifier)
                        .selectable(active, interactions, ripple(), role = Role.Tab, onClick = { if (!active) onSelect(destination) }),
                        horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.Center) {
                        Icon(painterResource(destination.icon), null, Modifier.size(20.dp),
                            tint = if (active) colors.primary else colors.onSurfaceVariant)
                        Text(stringResource(destination.label), fontSize = 11.sp, lineHeight = 14.sp,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                            color = if (active) colors.primary else colors.onSurfaceVariant, maxLines = 2,
                            textAlign = androidx.compose.ui.text.style.TextAlign.Center)
                    }
                }
            }
        }
        IconButton(onNew, modifier = Modifier.size(height).liquidGlass().clip(CircleShape)) {
            Icon(painterResource(R.drawable.ic_plus), stringResource(R.string.new_connection), Modifier.size(25.dp), tint = colors.primary)
        }
    }
}
