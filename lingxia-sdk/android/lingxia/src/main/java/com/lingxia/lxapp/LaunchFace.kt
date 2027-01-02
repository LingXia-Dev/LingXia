package com.lingxia.lxapp

/** What the launch shows in one window. The CLI, iOS and HarmonyOS choose by the same rule. */
internal enum class LaunchFace {
    IMAGE,
    LANDSCAPE,

    /** The ground with the centred icon. */
    ICON;

    companion object {
        /**
         * The share of an image, in tenths, that filling the window must leave in sight, unless
         * it is an upright phone's.
         */
        private const val MIN_VISIBLE_TENTHS = 7
        private const val WIDE_DP = 600f

        /** The window in px with [scale] of them to a dp; an image size of zero is no image. */
        fun choose(
            width: Int,
            height: Int,
            scale: Float,
            imageWidth: Int,
            imageHeight: Int,
            hasLandscape: Boolean
        ): LaunchFace {
            if (hasLandscape && width > height) return LANDSCAPE
            if (imageWidth <= 0 || imageHeight <= 0) return ICON
            if (width <= height && width / scale < WIDE_DP) return IMAGE
            // Whole numbers, so that exactly 70 % counts on every platform.
            val a = width.toLong() * imageHeight
            val b = height.toLong() * imageWidth
            return if (10 * minOf(a, b) >= MIN_VISIBLE_TENTHS * maxOf(a, b)) IMAGE else ICON
        }
    }
}
