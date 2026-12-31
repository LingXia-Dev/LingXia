package com.lingxia.lxapp

import android.app.Activity
import android.app.Dialog
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.graphics.Typeface
import android.graphics.drawable.ColorDrawable
import android.graphics.drawable.GradientDrawable
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.Window
import android.view.WindowManager
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import com.lingxia.app.NativeApi
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

internal object DevPairingNative {
    @JvmStatic external fun initStorage(initialJson: String, fallbackDir: String)
    @JvmStatic external fun setDeviceName(name: String)
    @JvmStatic external fun injectUsbBootstrap(token: String)
    @JvmStatic external fun snapshot(): String
    @JvmStatic external fun updateDiscovered(json: String): Boolean
    @JvmStatic external fun removeDiscovered(serviceName: String)
    @JvmStatic external fun unpair(cliId: String): String
    @JvmStatic external fun startPin(): String
    @JvmStatic external fun cancelPin()
}

/**
 * Android mobile dev-bridge pairing manager:
 * - Storage init + USB `lxDevBootstrap` Intent extraction
 * - `NsdManager` mDNS browsing for `_lingxia-dev._tcp.`
 * - Pure native pairing panel card (never exposed to lxapp)
 *
 * In release builds without `dev-bridge`, native JNI symbols are absent and
 * every entry point is a silent no-op.
 */
internal object DevPairingManager {
    private const val TAG = "LingXia.DevPairing"
    private const val SERVICE_TYPE = "_lingxia-dev._tcp."
    private const val USB_BOOTSTRAP_EXTRA = "lxDevBootstrap"

    private val available = AtomicBoolean(false)
    private val bootstrapped = AtomicBoolean(false)
    private val browsing = AtomicBoolean(false)
    private var nsdManager: NsdManager? = null
    private var discoveryListener: NsdManager.DiscoveryListener? = null
    private var multicastLock: android.net.wifi.WifiManager.MulticastLock? = null
    private val resolveQueue = java.util.ArrayDeque<NsdServiceInfo>()
    private var resolving = false
    private val mainHandler = Handler(Looper.getMainLooper())

    fun isAvailable(): Boolean = available.get()

    fun bootstrapBeforePrefetch(context: Context, intent: Intent?) {
        if (!NativeApi.ensureLoaded()) return
        if (bootstrapped.compareAndSet(false, true)) {
            try {
                val storageDir = File(context.filesDir, "lingxia").apply { mkdirs() }
                DevPairingNative.initStorage("", storageDir.absolutePath)
                val deviceName = listOfNotNull(Build.MANUFACTURER, Build.MODEL)
                    .joinToString(" ")
                    .trim()
                    .ifEmpty { "Android" }
                DevPairingNative.setDeviceName(deviceName)
                available.set(true)
            } catch (_: UnsatisfiedLinkError) {
                available.set(false)
                return
            }
        }
        handleIntent(intent)
    }

    fun handleIntent(intent: Intent?) {
        if (!available.get() || intent == null) return
        val usbToken = intent.getStringExtra(USB_BOOTSTRAP_EXTRA)
        if (!usbToken.isNullOrBlank()) {
            try {
                DevPairingNative.injectUsbBootstrap(usbToken)
                Log.i(TAG, "Injected USB dev bootstrap token from launch intent")
            } catch (_: UnsatisfiedLinkError) {
            }
        }
    }

    fun startBrowsing(context: Context) {
        if (!available.get() || !browsing.compareAndSet(false, true)) return
        val appCtx = context.applicationContext
        try {
            val wifi = appCtx.getSystemService(Context.WIFI_SERVICE) as? android.net.wifi.WifiManager
            // A refresh browses again: the lock it took before goes first, or each one stays held.
            multicastLock?.takeIf { it.isHeld }?.release()
            multicastLock = wifi?.createMulticastLock("lingxia-dev-mdns")?.apply {
                setReferenceCounted(false)
                acquire()
            }
        } catch (_: Throwable) {
            // Permission may not be present in all host manifests; NsdManager still runs.
        }
        val mgr = appCtx.getSystemService(Context.NSD_SERVICE) as? NsdManager ?: return
        nsdManager = mgr
        val listener = object : NsdManager.DiscoveryListener {
            override fun onDiscoveryStarted(regType: String) = Unit
            override fun onDiscoveryStopped(serviceType: String) = Unit
            override fun onStartDiscoveryFailed(serviceType: String, errorCode: Int) {
                Log.w(TAG, "NSD start discovery failed: $errorCode")
                browsing.set(false)
            }
            override fun onStopDiscoveryFailed(serviceType: String, errorCode: Int) = Unit

            override fun onServiceFound(serviceInfo: NsdServiceInfo) {
                synchronized(resolveQueue) {
                    resolveQueue.addLast(serviceInfo)
                    if (!resolving) {
                        drainResolveQueueLocked(mgr)
                    }
                }
            }

            override fun onServiceLost(serviceInfo: NsdServiceInfo) {
                try {
                    DevPairingNative.removeDiscovered(serviceInfo.serviceName)
                } catch (_: UnsatisfiedLinkError) {
                }
            }
        }
        discoveryListener = listener
        try {
            mgr.discoverServices(SERVICE_TYPE, NsdManager.PROTOCOL_DNS_SD, listener)
        } catch (err: Throwable) {
            Log.w(TAG, "NSD discoverServices failed: $err")
            browsing.set(false)
        }
    }

    @Suppress("DEPRECATION")
    private fun drainResolveQueueLocked(mgr: NsdManager) {
        val next = resolveQueue.pollFirst()
        if (next == null) {
            resolving = false
            return
        }
        resolving = true
        mgr.resolveService(next, object : NsdManager.ResolveListener {
            override fun onResolveFailed(info: NsdServiceInfo, errorCode: Int) {
                synchronized(resolveQueue) { drainResolveQueueLocked(mgr) }
            }

            override fun onServiceResolved(info: NsdServiceInfo) {
                val attrs = info.attributes ?: emptyMap()
                fun txt(k: String): String = attrs[k]?.let { String(it, Charsets.UTF_8) } ?: ""
                val txtIp = txt("ip")
                val hostAddr = txtIp.ifEmpty { info.host?.hostAddress ?: "" }
                if (hostAddr.isNotEmpty() && !hostAddr.startsWith("fe80:")) {
                    val payload = JSONObject().apply {
                        put("serviceName", info.serviceName)
                        put("cliId", txt("cli"))
                        put("hostId", txt("host"))
                        put("project", txt("project"))
                        put("protocolVersion", txt("v").toIntOrNull() ?: 0)
                        put("pairingOpen", txt("pair") == "1")
                        put("addrs", JSONArray().put(hostAddr))
                        put("port", info.port)
                    }
                    try {
                        Log.i(TAG, "NSD resolved ${info.serviceName} -> $hostAddr:${info.port} cli=${txt("cli")} host=${txt("host")}")
                        DevPairingNative.updateDiscovered(payload.toString())
                    } catch (_: UnsatisfiedLinkError) {
                    }
                }
                synchronized(resolveQueue) { drainResolveQueueLocked(mgr) }
            }
        })
    }

    private fun refreshBrowsing(context: Context) {
        try {
            discoveryListener?.let { nsdManager?.stopServiceDiscovery(it) }
        } catch (_: Throwable) {
        }
        discoveryListener = null
        browsing.set(false)
        startBrowsing(context.applicationContext)
    }

    private fun dp(context: Context, value: Int): Int =
        (value * context.resources.displayMetrics.density).toInt()

    private fun pillButton(
        context: Context,
        label: String,
        bgHex: String,
        fgHex: String,
        topMarginDp: Int = 12,
        onClick: () -> Unit,
    ): TextView = TextView(context).apply {
        text = label
        setTextSize(TypedValue.COMPLEX_UNIT_SP, 15f)
        typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
        setTextColor(Color.parseColor(fgHex))
        gravity = Gravity.CENTER
        background = GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            cornerRadius = dp(context, 20).toFloat()
            setColor(Color.parseColor(bgHex))
        }
        layoutParams = LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.MATCH_PARENT,
            dp(context, 40),
        ).apply {
            topMargin = dp(context, topMarginDp)
        }
        setOnClickListener { onClick() }
    }

    fun showPairingPanel(activity: Activity) {
        if (!available.get() || activity.isFinishing || activity.isDestroyed) return
        val snap = runCatching { JSONObject(DevPairingNative.snapshot()) }.getOrNull() ?: return
        val status = snap.optString("status", "unpaired")
        if (status == "unpaired") {
            showCardDialog(activity, initialPairingMode = true)
            return
        }
        showCardDialog(activity, initialPairingMode = false)
    }

    private fun showCardDialog(activity: Activity, initialPairingMode: Boolean, resuming: Boolean = false) {
        val initialSnap = runCatching { JSONObject(DevPairingNative.snapshot()) }.getOrNull() ?: return
        val initialPairedCount = initialSnap.optJSONArray("pairedClis")?.length() ?: 0
        var pairingMode = initialPairingMode

        val dialog = Dialog(activity).apply {
            requestWindowFeature(Window.FEATURE_NO_TITLE)
            setCanceledOnTouchOutside(true)
        }

        val card = LinearLayout(activity).apply {
            orientation = LinearLayout.VERTICAL
            val pad = dp(activity, 20)
            setPadding(pad, pad, pad, pad)
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                cornerRadius = dp(activity, 24).toFloat()
                setColor(Color.WHITE)
            }
        }

        val titleView = TextView(activity).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 17f)
            typeface = Typeface.create("sans-serif-medium", Typeface.NORMAL)
            setTextColor(Color.parseColor("#111827"))
        }
        val errorView = TextView(activity).apply {
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            setTextColor(Color.parseColor("#DC2626"))
            setPadding(0, dp(activity, 8), 0, 0)
            visibility = View.GONE
        }
        val pinView = TextView(activity).apply {
            text = "--- ---"
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 34f)
            typeface = Typeface.create(Typeface.MONOSPACE, Typeface.BOLD)
            setTextColor(Color.parseColor("#111827"))
            letterSpacing = 0.08f
            gravity = Gravity.CENTER
            setPadding(0, dp(activity, 14), 0, dp(activity, 4))
        }
        val pinStatusView = TextView(activity).apply {
            text = "Searching Wi-Fi…"
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setTextColor(Color.parseColor("#6B7280"))
            gravity = Gravity.CENTER
            setPadding(0, dp(activity, 4), 0, dp(activity, 6))
        }

        val pairNewBtn = pillButton(activity, "Pair new host", "#2563EB", "#FFFFFF", topMarginDp = 14) {}
        val unpairBtn = pillButton(activity, "Unpair", "#FEE2E2", "#DC2626", topMarginDp = 10) {}
        val closeBtn = pillButton(activity, "Close", "#E5E7EB", "#111827", topMarginDp = 10) {
            dialog.dismiss()
        }

        card.addView(titleView)
        card.addView(errorView)
        card.addView(pinView)
        card.addView(pinStatusView)
        card.addView(pairNewBtn)
        card.addView(unpairBtn)
        card.addView(closeBtn)

        var currentPairedCliId = ""

        fun applySnapshot(s: JSONObject) {
            val rawStatus = s.optString("status", "unpaired")
            val label = rawStatus.replaceFirstChar { it.uppercase() }
            titleView.text = if (pairingMode) "Dev · Pair" else "Dev · $label"

            if (pairingMode) {
                errorView.visibility = View.GONE
                pairNewBtn.visibility = View.GONE
                unpairBtn.visibility = View.GONE
                pinView.visibility = View.VISIBLE
                pinStatusView.visibility = View.VISIBLE
                val activePin = s.optString("activePin", "")
                val pinStatus = s.optString("pinStatus", "")
                if (activePin.isNotEmpty()) pinView.text = activePin
                if (pinStatus.isNotEmpty()) pinStatusView.text = pinStatus
            } else {
                pinView.visibility = View.GONE
                pinStatusView.visibility = View.GONE
                pairNewBtn.visibility = View.VISIBLE
                val err = s.optString("lastError", "")
                if (err.isNotEmpty()) {
                    errorView.text = err
                    errorView.visibility = View.VISIBLE
                } else {
                    errorView.visibility = View.GONE
                }
                val paired = s.optJSONArray("pairedClis") ?: JSONArray()
                if (paired.length() > 0) {
                    val cli = paired.getJSONObject(0)
                    currentPairedCliId = cli.optString("cliId")
                    val name = cli.optString("label", "").ifEmpty { currentPairedCliId.take(8) }
                    unpairBtn.text = "Unpair $name"
                    unpairBtn.visibility = View.VISIBLE
                } else {
                    currentPairedCliId = ""
                    unpairBtn.visibility = View.GONE
                }
            }
        }

        fun enterPinMode() {
            pairingMode = true
            refreshBrowsing(activity)
            val pin = runCatching { DevPairingNative.startPin() }.getOrDefault("")
            if (pin.isNotEmpty()) pinView.text = pin
            pinStatusView.text = "Searching Wi-Fi…"
            val s = runCatching { JSONObject(DevPairingNative.snapshot()) }.getOrNull() ?: initialSnap
            applySnapshot(s)
        }

        pairNewBtn.setOnClickListener { enterPinMode() }
        unpairBtn.setOnClickListener {
            val id = currentPairedCliId
            if (id.isNotEmpty()) {
                Thread({
                    runCatching { DevPairingNative.unpair(id) }
                    mainHandler.post {
                        Toast.makeText(activity, "Unpaired", Toast.LENGTH_SHORT).show()
                        DevServiceMark.refresh(activity)
                    }
                }, "lingxia-dev-unpair").start()
            }
            dialog.dismiss()
        }

        if (pairingMode && !resuming) {
            enterPinMode()
        } else {
            applySnapshot(initialSnap)
        }

        dialog.setContentView(card)
        dialog.window?.apply {
            setBackgroundDrawable(ColorDrawable(Color.TRANSPARENT))
            setLayout(dp(activity, 310), WindowManager.LayoutParams.WRAP_CONTENT)
        }

        var dismissed = false
        val poll = object : Runnable {
            override fun run() {
                if (dismissed || activity.isFinishing || activity.isDestroyed || !dialog.isShowing) return
                val s = runCatching { JSONObject(DevPairingNative.snapshot()) }.getOrNull()
                if (s != null) {
                    if (pairingMode) {
                        val activePin = s.optString("activePin", "")
                        val pairedNow = s.optJSONArray("pairedClis")?.length() ?: 0
                        if (pairedNow > initialPairedCount && activePin.isEmpty()) {
                            dismissed = true
                            dialog.dismiss()
                            Toast.makeText(activity, "Paired", Toast.LENGTH_SHORT).show()
                            DevServiceMark.refresh(activity)
                            return
                        }
                    }
                    applySnapshot(s)
                }
                mainHandler.postDelayed(this, 500L)
            }
        }

        dialog.setOnDismissListener {
            if (!dismissed) {
                dismissed = true
                mainHandler.removeCallbacks(poll)
                if (pairingMode) {
                    runCatching { DevPairingNative.cancelPin() }
                }
            }
        }
        dialog.show()
        activity.refreshWhileShowing(dialog) {
            // Keep the outstanding PIN and its expiry while replacing the card.
            dismissed = true
            mainHandler.removeCallbacks(poll)
            dialog.dismiss()
            showCardDialog(activity, pairingMode, resuming = true)
        }
        mainHandler.postDelayed(poll, 500L)
    }
}
