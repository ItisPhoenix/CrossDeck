package io.github.itisphoenix.crossdeck3.ui.theme

import android.content.Context
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.core.graphics.toColorInt
import io.github.itisphoenix.crossdeck3.R
import org.json.JSONObject

enum class ThemeMode {
    SYSTEM, LIGHT, DARK, AMOLED
}

data class AccentOption(val name: String, val hex: String)

val ACCENT_PALETTE = listOf(
    AccentOption("CrossDeck Blue", "#4568DC"),
    AccentOption("Electric Cyan", "#00A3FF"),
    AccentOption("Emerald Teal", "#10B981"),
    AccentOption("Sky Blue", "#0284C7"),
    AccentOption("Royal Violet", "#8B5CF6"),
    AccentOption("Sunset Ember", "#F97316"),
    AccentOption("Vivid Rose", "#F43F5E"),
    AccentOption("Solar Amber", "#D97706")
)

data class Metrics(
    val xs: Dp = 4.dp,
    val small: Dp = 8.dp,
    val medium: Dp = 16.dp,
    val large: Dp = 24.dp,
    val xl: Dp = 32.dp,
    val cardRadius: Dp = 20.dp,
    val surfaceRadius: Dp = 28.dp,
    val pillRadius: Dp = 999.dp
)

val LocalMetrics = staticCompositionLocalOf { Metrics() }

val InterFontFamily = FontFamily(
    Font(R.font.inter_variable, FontWeight.W400),
    Font(R.font.inter_variable, FontWeight.W500),
    Font(R.font.inter_variable, FontWeight.W600),
    Font(R.font.inter_variable, FontWeight.W700)
)

val CrossDeckTypography = Typography(
    displayLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 40.sp, letterSpacing = (-1.2).sp),
    displayMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 32.sp, letterSpacing = (-0.8).sp),
    headlineLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 28.sp, letterSpacing = (-0.6).sp),
    headlineMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 24.sp, letterSpacing = (-0.4).sp),
    titleLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 20.sp, letterSpacing = (-0.2).sp),
    titleMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 16.sp),
    titleSmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Medium, fontSize = 14.sp),
    bodyLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 16.sp, lineHeight = 24.sp),
    bodyMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 14.sp, lineHeight = 20.sp),
    bodySmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Normal, fontSize = 12.sp, lineHeight = 16.sp),
    labelLarge = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.SemiBold, fontSize = 13.sp, letterSpacing = 0.5.sp),
    labelMedium = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Medium, fontSize = 12.sp),
    labelSmall = TextStyle(fontFamily = InterFontFamily, fontWeight = FontWeight.Bold, fontSize = 10.sp, letterSpacing = 1.sp)
)

@Composable
fun CrossDeckTheme(
    context: Context,
    themeMode: ThemeMode = ThemeMode.SYSTEM,
    selectedAccentHex: String = "#4568DC",
    content: @Composable () -> Unit
) {
    val systemInDark = isSystemInDarkTheme()
    val isDark = when (themeMode) {
        ThemeMode.SYSTEM -> systemInDark
        ThemeMode.LIGHT -> false
        ThemeMode.DARK, ThemeMode.AMOLED -> true
    }

    val tokensJson = remember {
        runCatching {
            context.assets.open("tokens.json").bufferedReader().use { JSONObject(it.readText()) }
        }.getOrNull()
    }

    val paletteKey = when {
        themeMode == ThemeMode.AMOLED -> "amoled"
        isDark -> "dark"
        else -> "light"
    }

    val colorsObj = tokensJson?.optJSONObject(paletteKey)
    fun resolveColor(key: String, fallback: String): Color {
        val hex = colorsObj?.optString(key) ?: fallback
        return runCatching { Color(hex.toColorInt()) }.getOrDefault(Color(fallback.toColorInt()))
    }

    val backgroundColor = resolveColor("background", if (themeMode == ThemeMode.AMOLED) "#000000" else if (isDark) "#0E1422" else "#EFF2FA")
    val surfaceColor = resolveColor("surface", if (themeMode == ThemeMode.AMOLED) "#141414" else if (isDark) "#1C2538" else "#FFFFFF")
    val textColor = resolveColor("text", if (isDark) "#F4F6FC" else "#182036")
    val mutedColor = resolveColor("muted", if (isDark) "#B9C4DA" else "#505B72")
    val successColor = resolveColor("success", if (isDark) "#77D4AB" else "#17613D")
    val warningColor = resolveColor("warning", if (isDark) "#F4C36B" else "#805000")

    val accentColor = runCatching { Color(selectedAccentHex.toColorInt()) }.getOrDefault(Color(0xFF4568DC))

    val colorScheme = if (isDark) {
        darkColorScheme(
            primary = accentColor,
            onPrimary = Color.White,
            secondary = accentColor.copy(alpha = 0.8f),
            background = backgroundColor,
            onBackground = textColor,
            surface = surfaceColor,
            onSurface = textColor,
            surfaceVariant = if (themeMode == ThemeMode.AMOLED) Color(0xFF1E1E1E) else Color(0xFF242E44),
            onSurfaceVariant = mutedColor,
            outline = Color.White.copy(alpha = 0.12f)
        )
    } else {
        lightColorScheme(
            primary = accentColor,
            onPrimary = Color.White,
            secondary = accentColor.copy(alpha = 0.85f),
            background = backgroundColor,
            onBackground = textColor,
            surface = surfaceColor,
            onSurface = textColor,
            surfaceVariant = Color(0xFFE4E8F2),
            onSurfaceVariant = mutedColor,
            outline = Color.Black.copy(alpha = 0.08f)
        )
    }

    val metrics = remember { Metrics() }

    CompositionLocalProvider(LocalMetrics provides metrics) {
        MaterialTheme(
            colorScheme = colorScheme,
            typography = CrossDeckTypography,
            content = content
        )
    }
}
