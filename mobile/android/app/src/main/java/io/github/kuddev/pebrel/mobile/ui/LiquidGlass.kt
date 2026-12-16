package io.github.kuddev.pebrel.mobile.ui

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawWithCache
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.graphics.*
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.graphics.drawscope.*
import androidx.compose.ui.graphics.layer.drawLayer
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.kyant.backdrop.Backdrop
import com.kyant.backdrop.backdrops.LayerBackdrop
import com.kyant.backdrop.backdrops.layerBackdrop
import com.kyant.backdrop.backdrops.rememberLayerBackdrop
import com.kyant.backdrop.drawBackdrop
import com.kyant.backdrop.effects.blur
import com.kyant.backdrop.effects.lens
import com.kyant.backdrop.effects.vibrancy
import com.kyant.backdrop.highlight.Highlight

internal val LocalLiquidBackdrop = staticCompositionLocalOf<Backdrop?> { null }
internal val LocalBottomClearance = staticCompositionLocalOf { 0.dp }

/** Captures only the content; controls and their labels never enter the glass input. */
@Composable
internal fun GlassOverlay(
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    bottom: @Composable () -> Unit,
    content: @Composable () -> Unit,
) {
    val backdrop = rememberLayerBackdrop()
    val rendering = LocalGlassRendering.current
    // Translucent mode vetoes live backdrop recording (power save, reduced motion, low-RAM, tests).
    val recordBackdrop = enabled && rendering == GlassRendering.Blur
    val optical = Build.VERSION.SDK_INT >= 33 && recordBackdrop
    val density = LocalDensity.current
    var bottomHeight by remember { mutableIntStateOf(0) }
    val clearance = with(density) { bottomHeight.toDp() }
    val background = MaterialTheme.colorScheme.background
    Box(modifier) {
        CompositionLocalProvider(LocalBottomClearance provides if (enabled) clearance else 0.dp) {
            Box(Modifier.fillMaxSize().then(if (recordBackdrop) Modifier.layerBackdrop(backdrop) else Modifier)
                .background(background)) { content() }
        }
        if (enabled) {
            if (recordBackdrop && !optical) {
                LegacyGlassFade(backdrop, clearance + 28.dp, Modifier.align(Alignment.BottomCenter))
            } else if (!recordBackdrop) {
                TranslucentGlassFade(clearance + 28.dp, Modifier.align(Alignment.BottomCenter))
            }
            CompositionLocalProvider(LocalLiquidBackdrop provides if (recordBackdrop) backdrop else null) {
                Box(Modifier.align(Alignment.BottomCenter).fillMaxWidth().onSizeChanged { bottomHeight = it.height },
                    contentAlignment = Alignment.Center) {
                    bottom()
                }
            }
        }
    }
}

/** The HTML's 2 px haze and optional RGB dispersion are applied to the sampled background. */
@Composable
internal fun Modifier.liquidGlass(
    shape: RoundedCornerShape = RoundedCornerShape(50),
    backdrop: Backdrop? = LocalLiquidBackdrop.current,
    chromaticAberration: Boolean = true,
): Modifier {
    val colors = MaterialTheme.colorScheme
    val dark = colors.background.luminance() < .5f
    val optical = Build.VERSION.SDK_INT >= 33 && LocalGlassRendering.current == GlassRendering.Blur
    val tint = colors.surface.copy(alpha = if (dark) .54f else .50f)
    // When live blur is unavailable or vetoed, keep a crisp translucent capsule without backdrop recording.
    if (!optical || backdrop == null) {
        return background(tint, shape).border(.5.dp, colors.onSurface.copy(alpha = .08f), shape)
    }
    return drawBackdrop(
        backdrop = backdrop,
        shape = { shape },
        effects = {
            vibrancy()
            blur(2.dp.toPx())
            lens(22.dp.toPx(), 18.dp.toPx(), chromaticAberration = chromaticAberration)
        },
        highlight = { Highlight.Plain.copy(alpha = if (dark) .22f else .32f) },
        shadow = null,
        onDrawSurface = { drawRect(tint) },
    )
}

/** A downsampled GPU layer keeps the pre-Android-12 fallback free of bitmap readback. */
@Composable
private fun LegacyGlassFade(backdrop: LayerBackdrop, height: Dp, modifier: Modifier) {
    val background = MaterialTheme.colorScheme.background
    val softened = rememberGraphicsLayer()
    Box(modifier.fillMaxWidth().height(height).drawWithCache {
        val mask = Brush.verticalGradient(listOf(Color.Transparent, Color.Black), endY = size.height * .55f)
        val fade = Brush.verticalGradient(
            0f to background.copy(alpha = 0f), .35f to background.copy(alpha = .20f),
            .75f to background.copy(alpha = .85f), 1f to background,
        )
        val bounds = Rect(Offset.Zero, size)
        val layerPaint = Paint()
        val scale = .16f
        val sampleSize = IntSize((size.width * scale).toInt().coerceAtLeast(1), (size.height * scale).toInt().coerceAtLeast(1))
        softened.compositingStrategy = androidx.compose.ui.graphics.layer.CompositingStrategy.Offscreen
        softened.clip = true
        onDrawBehind {
            val source = backdrop.graphicsLayer
            if (source.size.width <= 0 || source.size.height <= 0 || size.width <= 0f || size.height <= 0f) {
                drawRect(fade)
                return@onDrawBehind
            }
            val top = source.size.height - size.height
            softened.record(size = sampleSize) {
                scale(scale, scale, pivot = Offset.Zero) {
                    translate(0f, -top) { drawLayer(source) }
                }
            }
            drawContext.canvas.saveLayer(bounds, layerPaint)
            scale(1f / scale, 1f / scale, pivot = Offset.Zero) { drawLayer(softened) }
            drawRect(mask, blendMode = BlendMode.DstIn)
            drawContext.canvas.restore()
            drawRect(fade)
        }
    })
}

/** Lightweight gradient scrim for reduced-effects / Translucent mode without offscreen backdrop recording. */
@Composable
private fun TranslucentGlassFade(height: Dp, modifier: Modifier) {
    val background = MaterialTheme.colorScheme.background
    Box(modifier.fillMaxWidth().height(height).drawWithCache {
        val fade = Brush.verticalGradient(
            0f to background.copy(alpha = 0f), .35f to background.copy(alpha = .20f),
            .75f to background.copy(alpha = .85f), 1f to background,
        )
        onDrawBehind { drawRect(fade) }
    })
}

@Composable
internal fun LiquidPage(
    topBar: @Composable () -> Unit,
    bottomBar: @Composable () -> Unit,
    content: @Composable (PaddingValues, Modifier) -> Unit,
) {
    Column(Modifier.fillMaxSize()) {
        topBar()
        GlassOverlay(Modifier.weight(1f).fillMaxWidth(), bottom = bottomBar) {
            content(PaddingValues(bottom = LocalBottomClearance.current), Modifier)
        }
    }
}
