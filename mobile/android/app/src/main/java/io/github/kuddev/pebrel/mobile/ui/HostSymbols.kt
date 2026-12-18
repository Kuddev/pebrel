package io.github.kuddev.pebrel.mobile.ui

import android.graphics.Paint
import android.graphics.Rect
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.kuddev.pebrel.mobile.HostIconSpec
import io.github.kuddev.pebrel.mobile.PebrelApplication
import io.github.kuddev.pebrel.mobile.R

private val linuxIconIds = setOf(
    "linux", "ubuntu", "debian", "centos", "rhel", "fedora", "rocky",
    "alpine", "arch", "suse", "nixos", "kali", "freebsd",
)

@Composable
internal fun hostIconLabel(icon: HostIconSpec): String =
    if (LocalConfiguration.current.locales[0].language == "zh") icon.zh else icon.en

@Composable
internal fun resolveHostIcon(id: String): HostIconSpec {
    val app = LocalContext.current.applicationContext as PebrelApplication
    return app.hostIcons.find { it.id == id } ?: app.hostIcons.last { it.id == "term" }
}

@Composable
fun HostSymbol(id: String, modifier: Modifier = Modifier, tint: Color = MaterialTheme.colorScheme.onSurfaceVariant) {
    val app = LocalContext.current.applicationContext as PebrelApplication
    val icon = app.hostIcons.find { it.id == id } ?: app.hostIcons.last { it.id == "term" }
    val paint = remember { Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = app.terminalTypeface } }
    val bounds = remember { Rect() }
    val color = tint.toArgb()
    Canvas(modifier.size(24.dp)) {
        paint.color = color
        paint.textSize = size.height
        paint.getTextBounds(icon.glyph, 0, icon.glyph.length, bounds)
        val scale = minOf(size.width / bounds.width().coerceAtLeast(1), size.height / bounds.height().coerceAtLeast(1)) * .85f
        paint.textSize *= scale
        paint.getTextBounds(icon.glyph, 0, icon.glyph.length, bounds)
        drawIntoCanvas { it.nativeCanvas.drawText(icon.glyph,
            (size.width - bounds.width()) / 2 - bounds.left,
            (size.height - bounds.height()) / 2 - bounds.top, paint) }
    }
}

@Composable
fun HostIconChoice(id: String, onSelect: (String) -> Unit) {
    var open by remember { mutableStateOf(false) }
    HostIconTrigger(id) { open = true }
    if (open) HostIconPickerSheet(id, onSelect = { onSelect(it); open = false }, onDismiss = { open = false })
}

@Composable
internal fun HostIconTrigger(id: String, enabled: Boolean = true, onClick: () -> Unit) {
    val icon = resolveHostIcon(id)
    val label = stringResource(R.string.host_icon)
    val selectedLabel = hostIconLabel(icon)
    val colors = MaterialTheme.colorScheme
    OutlinedIconButton(
        onClick = onClick,
        enabled = enabled,
        shape = RoundedCornerShape(14.dp),
        colors = IconButtonDefaults.outlinedIconButtonColors(containerColor = colors.background),
        border = BorderStroke(GlassHairline, glassPalette().hairline),
        modifier = Modifier.size(48.dp).semantics {
            contentDescription = label
            stateDescription = selectedLabel
        },
    ) {
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            HostSymbol(icon.id, Modifier.size(22.dp), tint = colors.primary)
            Glyph(R.drawable.ic_down, Modifier.align(Alignment.BottomEnd).padding(4.dp).size(9.dp))
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun HostIconPickerSheet(selectedId: String, onSelect: (String) -> Unit, onDismiss: () -> Unit) {
    val app = LocalContext.current.applicationContext as PebrelApplication
    val icons = app.hostIcons
    val linux = remember(icons) { icons.filter { it.id in linuxIconIds } }
    val platform = remember(icons) { icons.filter { it.id !in linuxIconIds } }
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
    val windowHeight = LocalWindowInfo.current.containerSize.height
    val maxHeight = with(LocalDensity.current) { windowHeight.toDp() * .8f }
    GlassSheet(onDismissRequest = onDismiss, sheetState = sheetState) {
        Column(Modifier.fillMaxWidth().heightIn(max = maxHeight).verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 8.dp)) {
            Row(
                Modifier.fillMaxWidth().padding(bottom = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(stringResource(R.string.host_icon), fontSize = 16.sp, fontWeight = FontWeight.SemiBold)
                Text(stringResource(R.string.ssh_icon_count, icons.size), fontSize = 12.sp,
                    color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            if (linux.isNotEmpty()) {
                HostIconGridGroup(stringResource(R.string.ssh_icon_group_linux), linux, selectedId, onSelect)
            }
            if (platform.isNotEmpty()) {
                Spacer(Modifier.height(14.dp))
                HostIconGridGroup(stringResource(R.string.ssh_icon_group_platform), platform, selectedId, onSelect)
            }
            Spacer(Modifier.height(8.dp))
        }
    }
}

@Composable
private fun HostIconGridGroup(title: String, icons: List<HostIconSpec>, selectedId: String, onSelect: (String) -> Unit) {
    val colors = MaterialTheme.colorScheme
    Text(title, fontSize = 12.sp, color = colors.onSurfaceVariant, modifier = Modifier.padding(start = 2.dp, bottom = 8.dp))
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        icons.chunked(4).forEach { row ->
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                row.forEach { entry ->
                    val active = entry.id == selectedId
                    val label = hostIconLabel(entry)
                    val shape = RoundedCornerShape(13.dp)
                    Column(
                        Modifier.weight(1f).heightIn(min = 62.dp).clip(shape)
                            .background(if (active) colors.primary.copy(alpha = .13f) else colors.surfaceVariant.copy(alpha = .45f))
                            .then(if (active) Modifier.border(1.5.dp, colors.primary, shape) else Modifier)
                            .pressClickable(role = Role.RadioButton, onClick = { onSelect(entry.id) })
                            .semantics { selected = active }
                            .padding(horizontal = 4.dp, vertical = 9.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                        verticalArrangement = Arrangement.spacedBy(6.dp, Alignment.CenterVertically),
                    ) {
                        HostSymbol(entry.id, Modifier.size(22.dp), tint = if (active) colors.primary else colors.onSurfaceVariant)
                        Text(label, fontSize = 11.sp, lineHeight = 14.sp, maxLines = 1, overflow = TextOverflow.Ellipsis,
                            textAlign = TextAlign.Center,
                            fontWeight = if (active) FontWeight.SemiBold else FontWeight.Normal,
                            color = if (active) colors.primary else colors.onSurface)
                    }
                }
                repeat(4 - row.size) { Spacer(Modifier.weight(1f)) }
            }
        }
    }
}
