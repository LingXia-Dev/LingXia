package com.lingxia.lxapp.chrome

import android.content.Context
import android.content.res.Configuration
import android.graphics.Color
import com.lingxia.app.NativeApi

/**
 * Colors for chrome that belongs to no single page — sheets, menus and the aside's bar: the
 * host theme's roles, or fixed greys when the product ships no theme.
 * Resolved per presentation from the activity's ui mode: an lxapp that pinned
 * its own scheme sets the activity's night mode, so this follows the lxapp
 * first and the system second.
 */
internal data class OverlayPalette(
    val scrim: Int,
    val surface: Int,
    /** A bar beside a page, which does not float. */
    val bar: Int,
    val title: Int,
    val body: Int,
    val secondaryFill: Int,
    val secondaryText: Int,
    /** Labels and icons of a menu's actions. */
    val action: Int,
    val separator: Int
) {
    companion object {
        fun of(context: Context): OverlayPalette {
            val dark = (context.resources.configuration.uiMode and Configuration.UI_MODE_NIGHT_MASK) ==
                Configuration.UI_MODE_NIGHT_YES
            return forScheme(dark)
        }

        fun forScheme(dark: Boolean): OverlayPalette {
            return ofHost(dark) ?: if (dark) {
                OverlayPalette(
                    scrim = Color.parseColor("#A6000000"),
                    surface = Color.parseColor("#1C1C1E"),
                    bar = Color.parseColor("#1C1C1E"),
                    title = Color.WHITE,
                    body = Color.parseColor("#A1A1AA"),
                    secondaryFill = Color.parseColor("#2C2C2E"),
                    secondaryText = Color.parseColor("#E5E5E7"),
                    action = Color.parseColor("#E5E5E7"),
                    separator = Color.parseColor("#3A3A3C")
                )
            } else {
                OverlayPalette(
                    scrim = Color.parseColor("#80000000"),
                    surface = Color.WHITE,
                    bar = Color.WHITE,
                    title = Color.BLACK,
                    body = Color.parseColor("#666666"),
                    secondaryFill = Color.parseColor("#F5F5F5"),
                    secondaryText = Color.parseColor("#666666"),
                    action = Color.parseColor("#666666"),
                    separator = Color.parseColor("#E0E0E0")
                )
            }
        }

        private fun ofHost(dark: Boolean): OverlayPalette? {
            fun role(name: String): Int? = NativeApi.themeColor("", name, dark)
            return OverlayPalette(
                scrim = role("scrim") ?: return null,
                surface = role("surface-overlay") ?: return null,
                bar = role("surface") ?: return null,
                title = role("text") ?: return null,
                body = role("text-muted") ?: return null,
                secondaryFill = role("neutral-soft") ?: return null,
                secondaryText = role("text-muted") ?: return null,
                action = role("text") ?: return null,
                separator = role("line-on-overlay") ?: return null
            )
        }
    }
}
