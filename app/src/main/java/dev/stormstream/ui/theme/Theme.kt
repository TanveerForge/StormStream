package dev.stormstream.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

val Obsidian = Color(0xFF0A0D14)
val SlateSurface = Color(0xFF121722)
val SlateElevated = Color(0xFF1A2233)
val SkyAccent = Color(0xFF38BDF8)
val IndigoAccent = Color(0xFF818CF8)
val MintOk = Color(0xFF34D399)
val AmberWarn = Color(0xFFFBBF24)
val RoseDanger = Color(0xFFF87171)
val TextPrimary = Color(0xFFE2E8F0)
val TextMuted = Color(0xFF94A3B8)

private val StormColors = darkColorScheme(
    primary = SkyAccent,
    onPrimary = Color(0xFF06101B),
    secondary = IndigoAccent,
    onSecondary = Color(0xFF06101B),
    background = Obsidian,
    onBackground = TextPrimary,
    surface = SlateSurface,
    onSurface = TextPrimary,
    surfaceVariant = SlateElevated,
    onSurfaceVariant = TextMuted,
    error = RoseDanger,
)

@Composable
fun StormStreamTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = StormColors,
        content = content,
    )
}
