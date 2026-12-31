package com.lingxia.lxapp

import android.app.AlertDialog
import android.os.Handler
import android.os.Looper
import android.view.View
import android.webkit.CookieManager
import android.webkit.WebView
import android.webkit.WebView.HitTestResult
import androidx.annotation.StringRes
import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.APIs.LxAppClipboard

/** The browser's menu of the link or the image under a long press. */
internal object WebTargetMenu {
    private const val LONGEST_TITLE = 120

    enum class Item(@StringRes val label: Int) {
        OPEN_IN_NEW_TAB(R.string.lx_browser_open_link_in_new_tab),
        COPY_LINK(R.string.lx_browser_copy_link_address),
        COPY_IMAGE(R.string.lx_browser_copy_image),
        DOWNLOAD_IMAGE(R.string.lx_browser_download_image),
    }

    /** Either address may be empty. */
    fun items(link: String, image: String): List<Item> = buildList {
        if (isWeb(link)) add(Item.OPEN_IN_NEW_TAB)
        if (link.isNotEmpty()) add(Item.COPY_LINK)
        // A `blob:` is known to its page alone.
        if (isWeb(image) || image.substringBefore(',').matches(EMBEDDED_IMAGE)) add(Item.COPY_IMAGE)
        if (isWeb(image)) add(Item.DOWNLOAD_IMAGE)
    }

    fun install(view: WebView, tabId: String) {
        view.setOnLongClickListener {
            val hit = view.hitTestResult
            when (hit.type) {
                HitTestResult.IMAGE_TYPE -> show(view, tabId, "", hit.extra.orEmpty())
                HitTestResult.SRC_ANCHOR_TYPE -> show(view, tabId, hit.extra.orEmpty(), "")
                // What the engine tells at once of these is not the address of the link.
                HitTestResult.SRC_IMAGE_ANCHOR_TYPE -> showWhenKnown(view, tabId, hit.extra.orEmpty())
                HitTestResult.PHONE_TYPE, HitTestResult.EMAIL_TYPE, HitTestResult.GEO_TYPE ->
                    showWhenKnown(view, tabId, "")
                // Text: the engine selects it.
                else -> false
            }
        }
    }

    private fun showWhenKnown(view: WebView, tabId: String, image: String): Boolean {
        val answer = Handler(Looper.getMainLooper()) { message ->
            show(view, tabId, message.data?.getString("url").orEmpty(), image)
            true
        }
        view.requestFocusNodeHref(answer.obtainMessage())
        return true
    }

    private fun show(view: WebView, tabId: String, link: String, image: String): Boolean {
        val items = items(link, image)
        val activity = WebViews.activityOf(view)
            ?.takeIf { view.isAttachedToWindow && !it.isFinishing && !it.isDestroyed }
        if (items.isEmpty() || activity == null) return false
        val text = { id: Int -> Lingxia.localizedString(activity, id) }
        val menu = AlertDialog.Builder(activity)
            // The address of an embedded image is the image itself.
            .setTitle(link.ifEmpty { image.takeIf(::isWeb) }?.take(LONGEST_TITLE))
            .setItems(items.map { text(it.label) }.toTypedArray()) { _, at -> run(view, tabId, items[at], link, image) }
            .setNegativeButton(text(R.string.lx_common_cancel), null)
            .create()
        val gone = object : View.OnAttachStateChangeListener {
            override fun onViewAttachedToWindow(view: View) = Unit
            override fun onViewDetachedFromWindow(view: View) = menu.dismiss()
        }
        view.addOnAttachStateChangeListener(gone)
        menu.setOnDismissListener { view.removeOnAttachStateChangeListener(gone) }
        menu.show()
        activity.refreshWhileShowing(menu) {
            menu.dismiss()
            show(view, tabId, link, image)
        }
        return true
    }

    private fun run(view: WebView, tabId: String, item: Item, link: String, image: String) {
        when (item) {
            Item.OPEN_IN_NEW_TAB -> (view as? WebPage)?.openInNewWindow(link)
            Item.COPY_LINK -> LxAppClipboard.write("text", link)
            Item.COPY_IMAGE -> NativeApi.browserCopyImage(
                tabId,
                image,
                view.settings.userAgentString.orEmpty(),
                if (isWeb(image)) CookieManager.getInstance().getCookie(image).orEmpty() else ""
            )
            Item.DOWNLOAD_IMAGE -> (view as? WebPage)?.download(image)
        }
    }

    private val EMBEDDED_IMAGE = Regex("data:image/.*;base64", RegexOption.IGNORE_CASE)

    private fun isWeb(url: String) = url.startsWith("https://") || url.startsWith("http://")
}
