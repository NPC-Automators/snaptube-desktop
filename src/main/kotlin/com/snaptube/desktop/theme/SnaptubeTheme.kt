package com.snaptube.desktop.theme

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.snaptube.desktop.model.ThemeMode

/** Exact SnapTube color palette tokens derived from APK resources.arsc. */
object SnaptubePalette {
    val LibYellow05 = Color(0xFF271F04)
    val LibYellow10 = Color(0xFF362B04)
    val LibYellow40 = Color(0xFF7F6406)
    val LibYellow70 = Color(0xFFE7B801)
    val LibYellow80 = Color(0xFFFFCD22)
    val LibYellow90 = Color(0xFFFFE8B7)
    val LibYellow95 = Color(0xFFFFF3E1)

    val LibGray00 = Color(0xFF171717)
    val LibGray05 = Color(0xFF202020)
    val LibGray10 = Color(0xFF2F2F2F)
    val LibGray20 = Color(0xFF3E3E3E)
    val LibGray30 = Color(0xFF535353)
    val LibGray40 = Color(0xFF676767)
    val LibGray60 = Color(0xFF929292)
    val LibGray70 = Color(0xFFADADAD)
    val LibGray80 = Color(0xFFCACACA)
    val LibGray90 = Color(0xFFE4E4E4)
    val LibGray95 = Color(0xFFF5F5F5)
    val LibGray100 = Color(0xFFFFFFFF)

    val AccentRed = Color(0xFFFF4D4F)
    val AccentGreen = Color(0xFF33C585)
    val AccentBlue = Color(0xFF3B82F6)
    val BrandCornerDark = Color(0xFF0F1226)
}

@Immutable
data class SnaptubeColors(
    val isDark: Boolean,
    val bg: Color,
    val bgElevated: Color,
    val bgCard: Color,
    val bgInput: Color,
    val bgBottomBar: Color,
    val border: Color,
    val brandMain: Color,
    val brandText: Color,
    val brandBg: Color,
    val textPrimary: Color,
    val textSecondary: Color,
    val textMuted: Color,
    val onBrand: Color,
    val danger: Color,
    val success: Color
)

private val DarkSnaptubeColors = SnaptubeColors(
    isDark = true,
    bg = SnaptubePalette.LibGray00,
    bgElevated = SnaptubePalette.LibGray05,
    bgCard = Color(0xFF242424),
    bgInput = Color(0xFF1E1E1E),
    bgBottomBar = Color(0xFF1C1C1C),
    border = SnaptubePalette.LibGray20,
    brandMain = SnaptubePalette.LibYellow80,
    brandText = SnaptubePalette.LibYellow70,
    brandBg = SnaptubePalette.LibYellow05,
    textPrimary = SnaptubePalette.LibGray100,
    textSecondary = SnaptubePalette.LibGray60,
    textMuted = SnaptubePalette.LibGray40,
    onBrand = Color(0xFF1A1A1A),
    danger = SnaptubePalette.AccentRed,
    success = SnaptubePalette.AccentGreen
)

private val LightSnaptubeColors = SnaptubeColors(
    isDark = false,
    bg = SnaptubePalette.LibGray100,
    bgElevated = SnaptubePalette.LibGray95,
    bgCard = SnaptubePalette.LibGray100,
    bgInput = SnaptubePalette.LibGray95,
    bgBottomBar = Color(0xFFFAFAFA),
    border = SnaptubePalette.LibGray90,
    brandMain = SnaptubePalette.LibYellow80,
    brandText = SnaptubePalette.LibYellow40,
    brandBg = SnaptubePalette.LibYellow95,
    textPrimary = SnaptubePalette.LibGray10,
    textSecondary = SnaptubePalette.LibGray60,
    textMuted = SnaptubePalette.LibGray70,
    onBrand = Color(0xFF1A1A1A),
    danger = SnaptubePalette.AccentRed,
    success = SnaptubePalette.AccentGreen
)

val LocalSnaptubeColors = staticCompositionLocalOf { DarkSnaptubeColors }

private val SnaptubeTypography = Typography(
    headlineLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.ExtraBold,
        fontSize = 30.sp,
        letterSpacing = (-0.5).sp
    ),
    headlineMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 22.sp
    ),
    titleLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Bold,
        fontSize = 18.sp
    ),
    titleMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp
    ),
    bodyLarge = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp
    ),
    bodyMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp
    ),
    labelMedium = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp
    ),
    labelSmall = TextStyle(
        fontFamily = FontFamily.SansSerif,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp
    )
)

@Composable
fun SnaptubeTheme(
    themeMode: ThemeMode = ThemeMode.DARK,
    content: @Composable () -> Unit
) {
    val isDark = when (themeMode) {
        ThemeMode.DARK -> true
        ThemeMode.LIGHT -> false
        ThemeMode.SYSTEM -> isSystemInDarkTheme()
    }
    val colors = if (isDark) DarkSnaptubeColors else LightSnaptubeColors
    val materialScheme = if (isDark) {
        darkColorScheme(
            primary = colors.brandMain,
            onPrimary = colors.onBrand,
            secondary = colors.brandText,
            background = colors.bg,
            surface = colors.bgElevated,
            surfaceVariant = colors.bgCard,
            onBackground = colors.textPrimary,
            onSurface = colors.textPrimary,
            onSurfaceVariant = colors.textSecondary,
            outline = colors.border,
            error = colors.danger
        )
    } else {
        lightColorScheme(
            primary = colors.brandMain,
            onPrimary = colors.onBrand,
            secondary = colors.brandText,
            background = colors.bg,
            surface = colors.bgElevated,
            surfaceVariant = colors.bgCard,
            onBackground = colors.textPrimary,
            onSurface = colors.textPrimary,
            onSurfaceVariant = colors.textSecondary,
            outline = colors.border,
            error = colors.danger
        )
    }

    CompositionLocalProvider(LocalSnaptubeColors provides colors) {
        MaterialTheme(
            colorScheme = materialScheme,
            typography = SnaptubeTypography,
            content = content
        )
    }
}
