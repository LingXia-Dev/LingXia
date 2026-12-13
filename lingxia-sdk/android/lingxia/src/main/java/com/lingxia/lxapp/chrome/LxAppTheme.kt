package com.lingxia.lxapp.chrome

internal object LxAppTheme {

    object Metrics {
        // The iOS and Harmony capsule: 4 + 38 + 0.5 + 38 + 4 = 84.5 by 32, icons in 28 by 20.
        const val CAPSULE_HEIGHT_DP = 32f
        const val CAPSULE_BUTTON_WIDTH_DP = 38f
        const val CAPSULE_DIVIDER_WIDTH_DP = 0.5f
        const val CAPSULE_DIVIDER_HEIGHT_DP = 20f
        const val CAPSULE_PADDING_HORIZONTAL_DP = 4f
        const val CAPSULE_ICON_WIDTH_DP = 28f
        const val CAPSULE_ICON_HEIGHT_DP = 20f

        const val CAPSULE_TRAILING_MARGIN_DP = 12f

        // Keep in sync with LxAppActivity.DEFAULT_NAV_BAR_HEIGHT_DP.
        const val NAV_BAR_CONTENT_HEIGHT_DP = 44f

        // Capsule centerY matches the navbar title centerY:
        // top = statusBar + (navBarContentHeight - capsuleHeight) / 2
        fun calculateCapsuleTopDp(statusBarHeightPx: Int, density: Float): Float {
            val statusBarHeightDp = statusBarHeightPx / density
            return statusBarHeightDp + (NAV_BAR_CONTENT_HEIGHT_DP - CAPSULE_HEIGHT_DP) / 2f
        }

        fun calculateCapsuleTopMargin(statusBarHeightPx: Int, density: Float): Int {
            return (calculateCapsuleTopDp(statusBarHeightPx, density) * density).toInt()
        }
    }
}
