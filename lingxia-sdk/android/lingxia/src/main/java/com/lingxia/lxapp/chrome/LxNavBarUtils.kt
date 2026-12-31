package com.lingxia.lxapp.chrome

import com.lingxia.lxapp.R

import android.content.Context
import android.graphics.Color
import android.graphics.drawable.Drawable
import android.graphics.drawable.GradientDrawable
import android.graphics.drawable.StateListDrawable
import android.view.View
import android.widget.ImageButton
import android.widget.ImageView
import androidx.appcompat.widget.Toolbar
import androidx.core.content.ContextCompat

internal object LxNavBarUtils {

    object Constants {
        const val BUTTON_SIZE_DP = 32
        const val ANIMATION_DURATION_MS = 300L
        const val BACK_ICON_PADDING_DP = 6
    }

    object CapsuleConstants {
        const val CORNER_RADIUS_DP = 16f
        const val STROKE_WIDTH_DP = 0.5f
    }

    private fun dpToPx(context: Context, dp: Float): Float =
        dp * context.resources.displayMetrics.density

    private fun configureNavButton(
        imageView: ImageView,
        iconResId: Int,
        paddingDp: Int
    ) {
        val context = imageView.context
        val paddingPx = dpToPx(context, paddingDp.toFloat()).toInt()

        imageView.apply {
            setImageResource(iconResId)
            scaleType = ImageView.ScaleType.CENTER_INSIDE
            setPadding(paddingPx, paddingPx, paddingPx, paddingPx)
        }
    }

    fun configureBackButton(imageView: ImageView, paddingDp: Int = Constants.BACK_ICON_PADDING_DP) {
        configureNavButton(imageView, R.drawable.icon_back, paddingDp)
        imageView.drawable?.mutate()?.isAutoMirrored = true
    }

    fun configureHomeButton(imageView: ImageView, paddingDp: Int = Constants.BACK_ICON_PADDING_DP) {
        configureNavButton(imageView, R.drawable.icon_home, paddingDp)
    }

    fun configureToolbarBackButton(toolbar: Toolbar, paddingDp: Int = 12) {
        val context = toolbar.context
        val paddingPx = dpToPx(context, paddingDp.toFloat()).toInt()
        ContextCompat.getDrawable(context, R.drawable.icon_back)?.mutate()?.let {
            toolbar.navigationIcon = it
        }

        for (i in 0 until toolbar.childCount) {
            val child = toolbar.getChildAt(i)
            if (child is ImageButton) {
                child.apply {
                    scaleType = ImageView.ScaleType.CENTER_INSIDE
                    setPadding(paddingPx, paddingPx, paddingPx, paddingPx)
                }
                break
            }
        }
    }

    fun applyCapsuleBackground(view: View, backgroundColor: Int, dividerColor: Int) {
        val context = view.context
        val cornerRadiusPx = dpToPx(context, CapsuleConstants.CORNER_RADIUS_DP)
        val strokeWidthPx = dpToPx(context, CapsuleConstants.STROKE_WIDTH_DP)
            .toInt()
            .coerceAtLeast(1)
        view.background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(backgroundColor)
            cornerRadius = cornerRadiusPx
            setStroke(strokeWidthPx, dividerColor)
        }
    }

    fun configureCapsuleMenuButton(imageView: ImageView, color: Int = Color.BLACK) {
        configureCapsuleButton(imageView, R.drawable.icon_capsule_menu, color)
    }

    fun configureCapsuleCloseButton(imageView: ImageView, color: Int = Color.BLACK) {
        configureCapsuleButton(imageView, R.drawable.icon_capsule_close, color)
    }

    // The shared 44x32 master fits a 28x20 box centered in the button, as iOS and Harmony show it.
    private fun configureCapsuleButton(imageView: ImageView, iconResId: Int, color: Int) {
        val density = imageView.resources.displayMetrics.density
        val padX = ((LxAppTheme.Metrics.CAPSULE_BUTTON_WIDTH_DP - LxAppTheme.Metrics.CAPSULE_ICON_WIDTH_DP) / 2f * density).toInt()
        val padY = ((LxAppTheme.Metrics.CAPSULE_HEIGHT_DP - LxAppTheme.Metrics.CAPSULE_ICON_HEIGHT_DP) / 2f * density).toInt()
        imageView.setImageResource(iconResId)
        imageView.setColorFilter(color)
        imageView.scaleType = ImageView.ScaleType.FIT_CENTER
        imageView.setPadding(padX, padY, padX, padY)
    }

    fun applyCapsuleInteraction(view: View, interactionColor: Int) {
        fun background(color: Int) = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(color)
            cornerRadius = dpToPx(view.context, CapsuleConstants.CORNER_RADIUS_DP)
        }
        view.background = StateListDrawable().apply {
            addState(intArrayOf(android.R.attr.state_pressed), background(interactionColor))
            addState(intArrayOf(), background(Color.TRANSPARENT))
        }
    }

    fun createCapsuleDivider(color: Int): Drawable =
        GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(color)
        }
}
