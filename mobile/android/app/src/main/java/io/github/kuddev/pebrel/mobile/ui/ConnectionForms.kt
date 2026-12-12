package io.github.kuddev.pebrel.mobile.ui

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.*
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.interaction.collectIsHoveredAsState
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.github.kuddev.pebrel.mobile.R

/** Full-page sheet geometry from the approved HTML, with Android touch targets. */
@Composable
fun ConnectionForm(title: String, onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    Dialog(onClose, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        Surface(Modifier.fillMaxSize(), color = MaterialTheme.colorScheme.background) {
            Column(Modifier.fillMaxSize().systemBarsPadding().imePadding().verticalScroll(rememberScrollState())
                .padding(start = 20.dp, end = 20.dp, top = 10.dp, bottom = 24.dp)) {
                ConnectionHeading(title, onClose)
                Spacer(Modifier.height(20.dp))
                content()
            }
        }
    }
}

@Composable
fun ConnectionPageForm(
    title: String,
    onClose: () -> Unit,
    trailing: @Composable RowScope.() -> Unit = {},
    footer: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val hairline = glassPalette().hairline
    Dialog(onClose, properties = DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false)) {
        val view = LocalView.current
        val light = colors.background.luminance() >= .5f
        SideEffect {
            (view.parent as? DialogWindowProvider)?.window?.let { window ->
                WindowCompat.getInsetsController(window, view).apply {
                    isAppearanceLightStatusBars = light
                    isAppearanceLightNavigationBars = light
                }
            }
        }
        Surface(Modifier.fillMaxSize(), color = colors.background) {
            Column(Modifier.fillMaxSize().systemBarsPadding().imePadding()) {
                Row(
                    Modifier.fillMaxWidth().glassBar().heightIn(min = 56.dp).padding(horizontal = 4.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    GlyphButton(R.drawable.ic_back, stringResource(R.string.close), onClose)
                    Text(
                        title,
                        fontSize = 16.sp,
                        fontWeight = FontWeight.SemiBold,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f).padding(horizontal = 6.dp),
                    )
                    trailing()
                }
                Column(
                    Modifier.weight(1f).fillMaxWidth().verticalScroll(rememberScrollState())
                        .padding(horizontal = 16.dp, vertical = 14.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                    content = content,
                )
                if (footer != null) {
                    Box(
                        Modifier.fillMaxWidth().background(colors.background)
                            .drawBehind {
                                val stroke = GlassHairline.toPx()
                                drawLine(hairline, Offset(0f, stroke / 2f), Offset(size.width, stroke / 2f), strokeWidth = stroke)
                            }
                            .padding(horizontal = 16.dp, vertical = 12.dp),
                    ) {
                        footer()
                    }
                }
            }
        }
    }
}

@Composable
internal fun FormSectionCard(
    title: String,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable ColumnScope.() -> Unit,
) {
    val colors = MaterialTheme.colorScheme
    val shape = RoundedCornerShape(16.dp)
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(title, fontSize = 12.sp, fontWeight = FontWeight.Medium, color = colors.onSurfaceVariant)
            trailing?.invoke()
        }
        Column(
            Modifier.fillMaxWidth().clip(shape).background(colors.surface)
                .border(GlassHairline, glassPalette().hairline, shape)
                .padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
            content = content,
        )
    }
}

@Composable
fun ConnectionHeading(title: String, onClose: () -> Unit) {
    Row(Modifier.fillMaxWidth().heightIn(min = 62.dp).padding(bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(title, fontSize = 19.sp, fontWeight = FontWeight.Medium, modifier = Modifier.weight(1f))
        GlyphButton(R.drawable.ic_close, stringResource(R.string.close), onClose)
    }
    HorizontalDivider(thickness = .5.dp)
}

@Composable
fun ConnectionField(value: String, onChange: (String) -> Unit, label: Int, modifier: Modifier = Modifier,
                    keyboard: KeyboardType = KeyboardType.Text, placeholder: String = "", limit: Int = 253,
                    transformation: VisualTransformation = VisualTransformation.None, showLabel: Boolean = true,
                    monospace: Boolean = false, containerColor: Color = MaterialTheme.colorScheme.surface,
                    trailingContent: (@Composable () -> Unit)? = null) {
    val interactions = remember { MutableInteractionSource() }
    val focused by interactions.collectIsFocusedAsState()
    val colors = MaterialTheme.colorScheme
    val motion = rememberPebrelMotion()
    val shape = RoundedCornerShape(12.dp)
    val accessibleLabel = stringResource(label)
    val borderColor by animateColorAsState(
        targetValue = if (focused) colors.primary else colors.outlineVariant,
        animationSpec = motion.tweenOrSnap(140),
        label = "connection-field-border-color",
    )
    val borderWidth by animateDpAsState(
        targetValue = if (focused) 1.dp else .5.dp,
        animationSpec = motion.tweenOrSnap(140),
        label = "connection-field-border-width",
    )
    val fontFamily = if (monospace) LocalTerminalFont.current else null
    val fontSize = if (monospace) 13.5.sp else 14.sp
    Column(modifier) {
        if (showLabel) {
            Text(accessibleLabel, fontSize = 12.sp, lineHeight = 16.sp, color = colors.onSurfaceVariant)
            Spacer(Modifier.height(6.dp))
        }
        BasicTextField(value, { if (it.length <= limit) onChange(it) },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)
                .clip(shape).background(containerColor).border(borderWidth, borderColor, shape)
                .semantics { contentDescription = accessibleLabel }
                .padding(start = 12.dp, end = if (trailingContent != null) 4.dp else 12.dp, top = 6.dp, bottom = 6.dp),
            singleLine = true, interactionSource = interactions,
            textStyle = TextStyle(color = colors.onSurface, fontSize = fontSize, fontFamily = fontFamily),
            cursorBrush = SolidColor(colors.primary), visualTransformation = transformation,
            keyboardOptions = KeyboardOptions(keyboardType = keyboard, autoCorrectEnabled = false),
            decorationBox = { field ->
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                        if (value.isEmpty()) Text(placeholder, fontSize = fontSize, fontFamily = fontFamily,
                            color = colors.onSurfaceVariant, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        field()
                    }
                    trailingContent?.invoke()
                }
            })
    }
}

@Composable
fun ConnectionSearchField(value: String, onChange: (String) -> Unit, modifier: Modifier = Modifier) {
    val interactions = remember { MutableInteractionSource() }
    val focused by interactions.collectIsFocusedAsState()
    val colors = MaterialTheme.colorScheme
    val motion = rememberPebrelMotion()
    val shape = RoundedCornerShape(14.dp)
    val hint = stringResource(R.string.search_hosts)
    val borderColor by animateColorAsState(
        targetValue = if (focused) colors.primary else colors.outlineVariant,
        animationSpec = motion.tweenOrSnap(140),
        label = "connection-search-border-color",
    )
    val borderWidth by animateDpAsState(
        targetValue = if (focused) 1.dp else .5.dp,
        animationSpec = motion.tweenOrSnap(140),
        label = "connection-search-border-width",
    )
    BasicTextField(value, onChange,
        modifier = modifier.fillMaxWidth().heightIn(min = 48.dp)
            .clip(shape).background(colors.surface).border(borderWidth, borderColor, shape)
            .semantics { contentDescription = hint }
            .padding(horizontal = 12.dp, vertical = 10.dp),
        singleLine = true, interactionSource = interactions,
        textStyle = TextStyle(color = colors.onSurface, fontSize = 13.sp),
        cursorBrush = SolidColor(colors.primary),
        keyboardOptions = KeyboardOptions(autoCorrectEnabled = false),
        decorationBox = { field ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Glyph(R.drawable.ic_search, Modifier.size(18.dp), colors.onSurfaceVariant)
                Spacer(Modifier.width(8.dp))
                Box(Modifier.weight(1f), contentAlignment = Alignment.CenterStart) {
                    if (value.isEmpty()) {
                        Text(hint, fontSize = 13.sp, color = colors.onSurfaceVariant,
                            maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                    field()
                }
            }
        })
}

@Composable
fun ConnectionButton(label: String, enabled: Boolean = true, primary: Boolean = true, onClick: () -> Unit) {
    val modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)
    val shape = RoundedCornerShape(14.dp)
    if (primary) Button(onClick, modifier, enabled = enabled, shape = shape) { Text(label, fontSize = 13.sp) }
    else OutlinedButton(onClick, modifier, enabled = enabled, shape = shape) { Text(label, fontSize = 13.sp) }
}

@Composable
fun ConnectionSegments(options: List<Pair<String, String>>, value: String, onSelect: (String) -> Unit,
                       modifier: Modifier = Modifier, disabled: Set<String> = emptySet(), compact: Boolean = false) {
    if (options.isEmpty()) return
    val colors = MaterialTheme.colorScheme
    val motion = rememberPebrelMotion()
    val pill = RoundedCornerShape(50)
    val preferredWidth = if (compact) {
        val density = LocalDensity.current
        val measurer = rememberTextMeasurer()
        val style = LocalTextStyle.current.copy(fontSize = 12.sp, lineHeight = 18.sp, fontWeight = FontWeight.Medium)
        // 滑块依赖 BoxWithConstraints，不能用固有尺寸；实际测字后保留 48dp 命中宽度。
        val labelWidth = remember(options, style, density, measurer) {
            options.maxOf { measurer.measure(it.second, style, softWrap = false, maxLines = 1).size.width }
        }
        (with(density) { labelWidth.toDp() } + 18.dp).coerceAtLeast(48.dp) * options.size +
            2.dp * (options.size - 1) + 6.dp
    } else null
    // Keep the track quiet and let one shared indicator carry the selected state.
    // Each child keeps a 48 dp hit target while the visual track stays compact.
    BoxWithConstraints(
        (if (preferredWidth != null) modifier.width(preferredWidth) else modifier).selectableGroup().clip(pill)
            .drawBehind {
                val inset = 6.dp.toPx()
                val height = (size.height - inset * 2).coerceAtLeast(0f)
                drawRoundRect(colors.onSurface.copy(alpha = .06f), Offset(0f, inset),
                    Size(size.width, height), CornerRadius(height / 2))
            }
            .padding(horizontal = 3.dp),
    ) {
        val gap = 2.dp
        val slotWidth = ((maxWidth - gap * (options.size - 1)).coerceAtLeast(0.dp)) / options.size
        val selectedIndex = options.indexOfFirst { it.first == value }.coerceAtLeast(0)
        val targetOffset = (slotWidth + gap) * selectedIndex
        val indicatorOffset by animateDpAsState(
            targetValue = targetOffset,
            animationSpec = motion.tweenOrSnap(180),
            label = "connection-segment-indicator-offset",
        )

        // The indicator is measured against the actual row height. Its 8 dp
        // vertical inset is the 6 dp track inset plus 2 dp of inner breathing room.
        Box(Modifier.fillMaxWidth()) {
            Box(Modifier.matchParentSize().padding(vertical = 8.dp)) {
                Box(Modifier.align(Alignment.CenterStart).offset(x = indicatorOffset)
                    .width(slotWidth).fillMaxHeight().clip(pill).background(colors.background))
            }
            Row(Modifier.fillMaxWidth().heightIn(min = 48.dp), horizontalArrangement = Arrangement.spacedBy(gap)) {
                options.forEach { (id, label) ->
                    val selected = id == value
                    val enabled = id !in disabled
                    val interactions = remember(id) { MutableInteractionSource() }
                    val pressed by interactions.collectIsPressedAsState()
                    val focused by interactions.collectIsFocusedAsState()
                    val hovered by interactions.collectIsHoveredAsState()
                    Box(Modifier.weight(1f).heightIn(min = 48.dp).clip(pill)
                        .clickable(
                            interactionSource = interactions,
                            indication = null,
                            enabled = enabled,
                            role = Role.RadioButton,
                        ) { onSelect(id) }
                        .drawBehind {
                            if (pressed && enabled) {
                                val inset = 6.dp.toPx()
                                val height = (size.height - inset * 2).coerceAtLeast(0f)
                                drawRoundRect(colors.primary.copy(alpha = .10f), Offset(0f, inset),
                                    Size(size.width, height), CornerRadius(height / 2))
                            } else if (hovered && enabled) {
                                val inset = 6.dp.toPx()
                                val height = (size.height - inset * 2).coerceAtLeast(0f)
                                drawRoundRect(colors.primary.copy(alpha = .05f), Offset(0f, inset),
                                    Size(size.width, height), CornerRadius(height / 2))
                            }
                            if (focused && enabled) {
                                val stroke = 1.dp.toPx()
                                val inset = stroke / 2
                                drawRoundRect(colors.primary.copy(alpha = .48f), Offset(inset, inset),
                                    Size(size.width - stroke, size.height - stroke), CornerRadius((size.height - stroke) / 2),
                                    style = androidx.compose.ui.graphics.drawscope.Stroke(stroke))
                            }
                        }
                        .semantics { this.selected = selected }
                        .padding(horizontal = 9.dp, vertical = 12.dp),
                        contentAlignment = Alignment.Center) {
                        Text(label, fontSize = 12.sp, lineHeight = 18.sp,
                            fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                            color = (if (selected) colors.onSurface else colors.onSurfaceVariant)
                                .copy(alpha = if (enabled) 1f else .45f))
                    }
                }
            }
        }
    }
}
