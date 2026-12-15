package com.bludosdev.bbe

import android.os.Build
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

object BbeColors {
    val CanvasBg = Color(0xFF0E1117)
    val PanelBg = Color(0xFF131720)
    val PanelHeaderBg = Color(0xFF171C27)
    val CardBg = Color(0xFF1B2130)
    val InputBg = Color(0xFF151A25)
    val Hairline = Color(0xFF283042)
    val SubtleText = Color(0xFF8A94A8)
    val AccentGreen = Color(0xFF34D399)
    val AccentAmber = Color(0xFFF5B851)
    val AccentCyan = Color(0xFF5CE1E6)
    val AccentRose = Color(0xFFF87171)
    val AxisX = Color(0xFFEF5350)
    val AxisY = Color(0xFF66BB6A)
    val AxisZ = Color(0xFF42A5F5)
}

private val StudioFallbackDarkScheme = darkColorScheme(
    primary = Color(0xFF8AB4F8),
    onPrimary = Color(0xFF0A192F),
    primaryContainer = Color(0xFF1D2D48),
    onPrimaryContainer = Color(0xFFD8E6FF),
    secondary = Color(0xFFF5B851),
    onSecondary = Color(0xFF241700),
    secondaryContainer = Color(0xFF3A2D18),
    onSecondaryContainer = Color(0xFFFFE0A6),
    tertiary = Color(0xFF5CE1E6),
    onTertiary = Color(0xFF002022),
    tertiaryContainer = Color(0xFF14353A),
    onTertiaryContainer = Color(0xFFBDF7FA),
    background = BbeColors.CanvasBg,
    onBackground = Color(0xFFE6ECF5),
    surface = BbeColors.PanelBg,
    onSurface = Color(0xFFE6ECF5),
    surfaceVariant = BbeColors.CardBg,
    onSurfaceVariant = Color(0xFF98A3B8),
    surfaceContainerLowest = Color(0xFF0B0E14),
    surfaceContainerLow = BbeColors.PanelBg,
    surfaceContainer = BbeColors.PanelHeaderBg,
    surfaceContainerHigh = BbeColors.CardBg,
    surfaceContainerHighest = Color(0xFF232B3D),
    outline = Color(0xFF3A445C),
    outlineVariant = BbeColors.Hairline,
    error = Color(0xFFF87171),
    onError = Color(0xFF3B0808)
)

private fun blendWithStudioSurfaces(dynamicScheme: ColorScheme): ColorScheme {
    val tint = dynamicScheme.primary
    return dynamicScheme.copy(
        background = lerp(BbeColors.CanvasBg, tint, 0.03f),
        surface = lerp(BbeColors.PanelBg, tint, 0.04f),
        surfaceVariant = lerp(BbeColors.CardBg, tint, 0.06f),
        surfaceContainerLowest = lerp(Color(0xFF0B0E14), tint, 0.02f),
        surfaceContainerLow = lerp(BbeColors.PanelBg, tint, 0.04f),
        surfaceContainer = lerp(BbeColors.PanelHeaderBg, tint, 0.05f),
        surfaceContainerHigh = lerp(BbeColors.CardBg, tint, 0.07f),
        surfaceContainerHighest = lerp(Color(0xFF242C3E), tint, 0.09f),
        outline = lerp(Color(0xFF3A445C), tint, 0.14f),
        outlineVariant = lerp(BbeColors.Hairline, tint, 0.10f)
    )
}

val BbeStudioShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(6.dp),
    medium = RoundedCornerShape(8.dp),
    large = RoundedCornerShape(12.dp),
    extraLarge = RoundedCornerShape(16.dp)
)

val BbeStudioTypography = Typography(
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 14.sp,
        lineHeight = 18.sp
    ),
    titleSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 12.sp,
        lineHeight = 16.sp
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 16.sp
    ),
    bodySmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 11.sp,
        lineHeight = 14.sp
    ),
    labelLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 14.sp
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 10.sp,
        lineHeight = 12.sp
    )
)

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BbeStudioTheme(
    useDynamicMaterialYou: Boolean = true,
    content: @Composable () -> Unit
) {
    val context = LocalContext.current
    val colorScheme = if (useDynamicMaterialYou && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        blendWithStudioSurfaces(dynamicDarkColorScheme(context))
    } else {
        StudioFallbackDarkScheme
    }

    MaterialExpressiveTheme(
        colorScheme = colorScheme,
        shapes = BbeStudioShapes,
        typography = BbeStudioTypography,
        content = content
    )
}
