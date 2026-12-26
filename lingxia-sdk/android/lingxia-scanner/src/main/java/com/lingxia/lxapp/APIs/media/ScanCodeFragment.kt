package com.lingxia.lxapp.APIs.media

import com.lingxia.lxapp.LxAppDismissal

import android.Manifest
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.Color
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.animation.ObjectAnimator
import android.animation.ValueAnimator
import android.view.Gravity
import android.view.LayoutInflater
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
import android.widget.ImageButton
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ProgressBar
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import androidx.activity.OnBackPressedCallback
import androidx.core.content.ContextCompat
import androidx.fragment.app.Fragment
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.view.PreviewView
import com.google.mlkit.vision.barcode.common.Barcode
import com.google.mlkit.vision.barcode.BarcodeScanner
import com.google.mlkit.vision.barcode.BarcodeScannerOptions
import com.google.mlkit.vision.barcode.BarcodeScanning
import com.google.mlkit.vision.common.InputImage
import com.lingxia.app.media.modules.MediaModuleHost as Lingxia
import com.lingxia.app.media.modules.MediaModuleHost as LxLog
import com.lingxia.app.media.modules.MediaModuleHost as NativeApi
import com.lingxia.lxapp.R
import com.lingxia.app.PermissionGates
import com.lingxia.app.PermissionFeature
import org.json.JSONObject
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import android.graphics.drawable.GradientDrawable

internal class ScanCodeFragment : Fragment() {
    companion object {
        private const val TAG = "LingXia.Scan"
        private const val ARG_ONLY_CAMERA = "only_camera"
        private const val ARG_SCAN_TYPES = "scan_types"
        private const val ARG_CALLBACK_ID = "callback_id"

        // Wire format codes from Rust bridge (ScanType::wire_code 1..=13)
        const val TYPE_AZTEC = 1
        const val TYPE_CODE_128 = 2
        const val TYPE_CODE_39 = 3
        const val TYPE_CODE_93 = 4
        const val TYPE_CODABAR = 5
        const val TYPE_DATA_MATRIX = 6
        const val TYPE_EAN_13 = 7
        const val TYPE_EAN_8 = 8
        const val TYPE_ITF = 9
        const val TYPE_PDF_417 = 10
        const val TYPE_QR = 11
        const val TYPE_UPC_A = 12
        const val TYPE_UPC_E = 13

        // Fast camera starts should show no spinner at all; only surface it past this delay.
        private const val LOADING_APPEAR_DELAY_MS = 300L
        private const val LOADING_FADE_MS = 180L
        private const val STREAM_WATCHDOG_MS = 8_000L

        fun warmUpCameraProvider(context: Context) {
            try {
                ProcessCameraProvider.getInstance(context.applicationContext)
            } catch (error: RuntimeException) {
                // Warm-up is best effort; scanCode reports a concrete failure if binding later fails.
                LxLog.w(TAG, "Unable to warm up camera provider", error)
            }
        }

        fun start(
            activity: AppCompatActivity,
            scanTypes: IntArray,
            onlyFromCamera: Boolean,
            callbackId: Long
        ) {
            val fragment = ScanCodeFragment().apply {
                arguments = Bundle().apply {
                    putBoolean(ARG_ONLY_CAMERA, onlyFromCamera)
                    putLong(ARG_CALLBACK_ID, callbackId)
                    putIntArray(ARG_SCAN_TYPES, scanTypes)
                }
            }
            val fm = activity.supportFragmentManager
            fm.beginTransaction()
                .add(android.R.id.content, fragment, TAG)
                .commitAllowingStateLoss()
            fm.executePendingTransactions()
        }
    }

    private val callbackId: Long get() = arguments?.getLong(ARG_CALLBACK_ID) ?: 0L
    private val onlyFromCamera: Boolean get() = arguments?.getBoolean(ARG_ONLY_CAMERA) ?: true
    private val scanTypes: IntArray
        get() = arguments?.getIntArray(ARG_SCAN_TYPES) ?: intArrayOf()

    private var previewView: PreviewView? = null
    private var closeButton: ImageButton? = null
    private var galleryButton: View? = null
    private var overlayLayer: FrameLayout? = null
    private var scanLine: View? = null
    private var loadingView: View? = null
    private var lineAnimator: ValueAnimator? = null

    private var cameraExecutor: ExecutorService? = null
    private var barcodeScanner: BarcodeScanner? = null
    private var hasReportedResult = false
    private var hasStreamed = false

    private val mainHandler = Handler(Looper.getMainLooper())
    private val showLoadingRunnable = Runnable {
        loadingView?.apply {
            alpha = 0f
            visibility = View.VISIBLE
            animate().alpha(1f).setDuration(LOADING_FADE_MS).start()
        }
    }
    private val streamWatchdogRunnable = Runnable {
        if (!hasStreamed) {
            deliverFailure(1001, "Camera preview did not start")
        }
    }

    private var finishPermissionPrompt: ((Boolean) -> Unit)? = null

    private val permissionLauncher =
        registerForActivityResult(androidx.activity.result.contract.ActivityResultContracts.RequestPermission()) { granted ->
            finishPermissionPrompt?.invoke(granted)
            finishPermissionPrompt = null
            if (granted) {
                startCamera()
            } else {
                deliverFailure(3001, "Camera permission denied")
            }
        }

    override fun onAttach(context: Context) {
        super.onAttach(context)
        cameraExecutor = Executors.newSingleThreadExecutor()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        barcodeScanner = buildScanner()
    }

    override fun onCreateView(
        inflater: LayoutInflater,
        container: ViewGroup?,
        savedInstanceState: Bundle?
    ): View {
        val ctx = requireContext()
        val root = Lingxia.coverLayout(ctx).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.BLACK)
        }

        previewView = PreviewView(ctx).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
            scaleType = PreviewView.ScaleType.FILL_CENTER
        }
        root.addView(previewView)

        // Overlay layer to host the full-width scan line (no scan box)
        overlayLayer = FrameLayout(ctx).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                FrameLayout.LayoutParams.MATCH_PARENT
            )
        }
        root.addView(overlayLayer)

        // Add a running scan line (full-width, blue with long trailing shadow)
        scanLine = View(ctx).apply {
            layoutParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT,
                dp(24f),
                Gravity.TOP
            )
            background = GradientDrawable(
                GradientDrawable.Orientation.TOP_BOTTOM,
                intArrayOf(
                    Color.parseColor("#CC1677FF"), // bright blue head
                    Color.parseColor("#801677FF"), // mid tail
                    Color.parseColor("#331677FF"), // long tail
                    Color.parseColor("#001677FF")  // fade out
                )
            ).apply { shape = GradientDrawable.RECTANGLE }
            visibility = View.INVISIBLE
        }
        overlayLayer?.addView(scanLine)

        loadingView = LinearLayout(ctx).apply {
            visibility = View.GONE
            orientation = LinearLayout.VERTICAL
            gravity = Gravity.CENTER
            setPadding(dp(24f), dp(16f), dp(24f), dp(16f))
            background = GradientDrawable().apply {
                shape = GradientDrawable.RECTANGLE
                cornerRadius = dp(12f).toFloat()
                setColor(Color.parseColor("#99000000"))
            }
            addView(ProgressBar(ctx), LinearLayout.LayoutParams(dp(36f), dp(36f)).apply {
                gravity = Gravity.CENTER_HORIZONTAL
            })
            addView(TextView(ctx).apply {
                text = Lingxia.localizedString(ctx, R.string.lx_camera_preparing)
                setTextColor(Color.WHITE)
                textSize = 16f
                gravity = Gravity.CENTER
            }, LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            ).apply {
                gravity = Gravity.CENTER_HORIZONTAL
                topMargin = dp(12f)
            })
        }
        root.addView(loadingView, FrameLayout.LayoutParams(
            FrameLayout.LayoutParams.WRAP_CONTENT,
            FrameLayout.LayoutParams.WRAP_CONTENT,
            Gravity.CENTER
        ))

        closeButton = ImageButton(ctx).apply {
            // Close icon from SVG (background included in SVG)
            setBackgroundColor(Color.TRANSPARENT)
            setImageResource(R.drawable.icon_close)
            scaleType = android.widget.ImageView.ScaleType.FIT_CENTER
            // Add padding  (40dp container - 12dp padding = 28dp icon)
            val p = dp(6f)
            setPadding(p, p, p, p)
            contentDescription = Lingxia.localizedString(ctx, R.string.lx_common_close)
            setOnClickListener { deliverCancelled() }
        }
        val closeParams = FrameLayout.LayoutParams(
            dp(40f),
            dp(40f),
            Gravity.START or Gravity.TOP
        )
        // Move the close button down a bit more
        closeParams.topMargin = dp(56f)
        closeParams.marginStart = dp(16f)
        root.addView(closeButton, closeParams)

        if (!onlyFromCamera) {
            // Bottom-center album button with icon + label
            val container = LinearLayout(ctx).apply {
                orientation = LinearLayout.VERTICAL
                gravity = Gravity.CENTER_HORIZONTAL
                // No rectangular background; only show the circular icon below
                setPadding(0, 0, 0, 0)
                isClickable = true
                isFocusable = true
                setOnClickListener { openAlbumPicker() }
            }
            val iconWrap = FrameLayout(ctx).apply {
                layoutParams = LinearLayout.LayoutParams(dp(72f), dp(72f)).apply {
                    gravity = Gravity.CENTER_HORIZONTAL
                }
                background = GradientDrawable().apply {
                    shape = GradientDrawable.OVAL
                    setColor(Color.parseColor("#66000000"))
                }
            }
            val icon = ImageView(ctx).apply {
                setImageResource(R.drawable.icon_album)
                setColorFilter(Color.WHITE)
                scaleType = ImageView.ScaleType.FIT_CENTER
                layoutParams = FrameLayout.LayoutParams(dp(36f), dp(36f), Gravity.CENTER)
            }
            iconWrap.addView(icon)
            val label = TextView(ctx).apply {
                text = Lingxia.localizedString(ctx, R.string.lx_album_label)
                setTextColor(Color.WHITE)
                textSize = 16f
                layoutParams = LinearLayout.LayoutParams(
                    LinearLayout.LayoutParams.WRAP_CONTENT,
                    LinearLayout.LayoutParams.WRAP_CONTENT
                ).apply {
                    gravity = Gravity.CENTER_HORIZONTAL
                    topMargin = dp(8f)
                }
            }
            container.addView(iconWrap)
            container.addView(label)
            val galleryParams = FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.WRAP_CONTENT,
                FrameLayout.LayoutParams.WRAP_CONTENT,
                Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL
            ).apply {
                bottomMargin = dp(96f) // not too bottom
            }
            root.addView(container, galleryParams)
            galleryButton = container
        }

        return root
    }

    override fun onViewCreated(view: View, savedInstanceState: Bundle?) {
        super.onViewCreated(view, savedInstanceState)
        requireActivity().onBackPressedDispatcher.addCallback(
            viewLifecycleOwner,
            object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    isEnabled = false
                    deliverCancelled()
                }
            }
        )
        previewView?.previewStreamState?.observe(viewLifecycleOwner) { state ->
            updatePreviewStreamState(state)
        }
        ensurePermissionAndStart()
    }

    // The watchdog only guards the first-ever frame: binding can "succeed" yet never stream
    // (e.g. camera held by another app on some devices). Paused while backgrounded so a
    // startup interrupted by Home doesn't count the time away against the deadline.
    override fun onStart() {
        super.onStart()
        if (!hasStreamed) {
            mainHandler.postDelayed(streamWatchdogRunnable, STREAM_WATCHDOG_MS)
        }
    }

    override fun onStop() {
        super.onStop()
        mainHandler.removeCallbacks(streamWatchdogRunnable)
    }

    override fun onDestroyView() {
        super.onDestroyView()
        finishPermissionPrompt?.invoke(false)
        finishPermissionPrompt = null
        stopScanLineAnimation()
        mainHandler.removeCallbacks(showLoadingRunnable)
        mainHandler.removeCallbacks(streamWatchdogRunnable)
        previewView = null
        closeButton = null
        galleryButton = null
        scanLine = null
        loadingView = null
        overlayLayer = null
    }

    override fun onDestroy() {
        super.onDestroy()
        hasReportedResult = true
        cameraExecutor?.shutdown()
        cameraExecutor = null
        try {
            barcodeScanner?.close()
        } catch (e: Exception) {
            LxLog.w(TAG, "Failed to close barcode scanner", e)
        }
        barcodeScanner = null
    }

    private fun ensurePermissionAndStart() {
        val ctx = context ?: return
        if (ContextCompat.checkSelfPermission(ctx, Manifest.permission.CAMERA) ==
            PackageManager.PERMISSION_GRANTED
        ) {
            startCamera()
            return
        }
        val activity = activity ?: return
        val permissions = arrayOf(Manifest.permission.CAMERA)
        PermissionGates.run(
            activity,
            PermissionFeature.SCAN_CODE,
            permissions,
            declined = { if (isAdded) deliverFailure(3001, "Camera permission denied") },
        ) { finish ->
            if (!isAdded) {
                finish(false)
                return@run
            }
            finishPermissionPrompt = finish
            permissionLauncher.launch(Manifest.permission.CAMERA)
        }
    }

    private fun buildScanner(): BarcodeScanner {
        if (scanTypes.isEmpty()) {
            return BarcodeScanning.getClient()
        }
        val formats = mutableListOf<Int>()
        scanTypes.forEach { code ->
            when (code) {
                TYPE_AZTEC -> formats.add(Barcode.FORMAT_AZTEC)
                TYPE_CODE_128 -> formats.add(Barcode.FORMAT_CODE_128)
                TYPE_CODE_39 -> formats.add(Barcode.FORMAT_CODE_39)
                TYPE_CODE_93 -> formats.add(Barcode.FORMAT_CODE_93)
                TYPE_CODABAR -> formats.add(Barcode.FORMAT_CODABAR)
                TYPE_DATA_MATRIX -> formats.add(Barcode.FORMAT_DATA_MATRIX)
                TYPE_EAN_13 -> formats.add(Barcode.FORMAT_EAN_13)
                TYPE_EAN_8 -> formats.add(Barcode.FORMAT_EAN_8)
                TYPE_ITF -> formats.add(Barcode.FORMAT_ITF)
                TYPE_PDF_417 -> formats.add(Barcode.FORMAT_PDF417)
                TYPE_QR -> formats.add(Barcode.FORMAT_QR_CODE)
                TYPE_UPC_A -> formats.add(Barcode.FORMAT_UPC_A)
                TYPE_UPC_E -> formats.add(Barcode.FORMAT_UPC_E)
            }
        }
        val unique = formats.distinct()
        if (unique.isEmpty()) {
            return BarcodeScanning.getClient()
        }
        val primary = unique.first()
        val options = BarcodeScannerOptions.Builder()
            .setBarcodeFormats(primary, *unique.drop(1).toIntArray())
            .build()
        return BarcodeScanning.getClient(options)
    }

    private fun startCamera() {
        val ctx = context ?: return
        val preview = previewView ?: return
        val executor = ContextCompat.getMainExecutor(ctx)

        val cameraProviderFuture = ProcessCameraProvider.getInstance(ctx)
        cameraProviderFuture.addListener({
            try {
                val cameraProvider = cameraProviderFuture.get()
                val previewUseCase = Preview.Builder().build().also {
                    it.setSurfaceProvider(preview.surfaceProvider)
                }
                val analysis = ImageAnalysis.Builder()
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                val executorService = cameraExecutor ?: Executors.newSingleThreadExecutor().also {
                    cameraExecutor = it
                }
                analysis.setAnalyzer(executorService, BarcodeAnalyzer())

                cameraProvider.unbindAll()
                cameraProvider.bindToLifecycle(
                    this,
                    CameraSelector.DEFAULT_BACK_CAMERA,
                    previewUseCase,
                    analysis
                )
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to start camera", e)
                deliverFailure(1001, "Unable to start camera: ${e.message}")
            }
        }, executor)
    }

    private fun openAlbumPicker() {
        val host = activity as? AppCompatActivity ?: run {
            deliverFailure(1000, "Host not AppCompatActivity")
            return
        }
        NativeApi.pick(
            host,
            maxCount = 1,
            mode = "images",
            allowCamera = false
        ) { uris, _ ->
            val first = uris.firstOrNull() ?: return@pick
            try {
                val ctx = requireContext()
                val image = InputImage.fromFilePath(ctx, first)
                barcodeScanner?.process(image)
                    ?.addOnSuccessListener { barcodes ->
                        if (!barcodes.isNullOrEmpty()) {
                            handleBarcode(barcodes.first())
                        } else {
                            deliverFailure(1001, "No code detected")
                        }
                    }
                    ?.addOnFailureListener { error ->
                        LxLog.e(TAG, "Gallery scan failed", error)
                        deliverFailure(1001, "Failed to scan image")
                    }
            } catch (e: Exception) {
                LxLog.e(TAG, "Failed to process selected image", e)
                deliverFailure(1001, "Failed to process image")
            }
        }
    }

    private inner class BarcodeAnalyzer : ImageAnalysis.Analyzer {
        @androidx.camera.core.ExperimentalGetImage
        override fun analyze(imageProxy: androidx.camera.core.ImageProxy) {
            if (hasReportedResult) {
                imageProxy.close()
                return
            }
            val mediaImage = imageProxy.image
            if (mediaImage == null) {
                imageProxy.close()
                return
            }
            val image =
                InputImage.fromMediaImage(mediaImage, imageProxy.imageInfo.rotationDegrees)
            try {
                barcodeScanner?.process(image)
                    ?.addOnSuccessListener { barcodes ->
                        if (!barcodes.isNullOrEmpty()) {
                            handleBarcode(barcodes.first())
                        }
                    }
                    ?.addOnFailureListener { error ->
                        LxLog.w(TAG, "Camera scan failed: ${error.message}")
                    }
                    ?.addOnCompleteListener {
                        imageProxy.close()
                    }
            } catch (e: Exception) {
                LxLog.e(TAG, "Barcode processing error", e)
                imageProxy.close()
            }
        }
    }

    private fun handleBarcode(barcode: Barcode) {
        if (hasReportedResult) {
            return
        }
        val value = barcode.rawValue ?: barcode.displayValue
        if (value.isNullOrEmpty()) {
            return
        }
        hasReportedResult = true
        val type = mapBarcodeFormatToType(barcode.format)
        val payload = JSONObject().apply {
            put("scanResult", value)
            put("scanType", type)
        }
        NativeApi.onCallback(callbackId, true, payload.toString())
        safeClose()
    }

    private fun mapBarcodeFormatToType(format: Int): String {
        return when (format) {
            Barcode.FORMAT_QR_CODE -> "qr_code"
            Barcode.FORMAT_DATA_MATRIX -> "data_matrix"
            Barcode.FORMAT_PDF417 -> "pdf417"
            Barcode.FORMAT_AZTEC -> "aztec"
            Barcode.FORMAT_CODABAR -> "codabar"
            Barcode.FORMAT_CODE_39 -> "code_39"
            Barcode.FORMAT_CODE_93 -> "code_93"
            Barcode.FORMAT_CODE_128 -> "code_128"
            Barcode.FORMAT_EAN_8 -> "ean_8"
            Barcode.FORMAT_EAN_13 -> "ean_13"
            Barcode.FORMAT_ITF -> "itf"
            Barcode.FORMAT_UPC_A -> "upc_a"
            Barcode.FORMAT_UPC_E -> "upc_e"
            else -> "unknown"
        }
    }

    private fun deliverCancelled() {
        if (hasReportedResult) {
            safeClose()
            return
        }
        hasReportedResult = true
        NativeApi.onCallback(callbackId, false, LxAppDismissal.USER_DISMISSED)
        safeClose()
    }

    private fun deliverFailure(code: Int, message: String) {
        if (hasReportedResult) {
            safeClose()
            return
        }
        hasReportedResult = true
        LxLog.e(TAG, "scanCode failed ($code): $message")
        NativeApi.onCallback(callbackId, false, code.toString())
        safeClose()
    }

    private fun safeClose() {
        previewView = null
        if (isAdded) {
            parentFragmentManager.beginTransaction()
                .remove(this)
                .commitAllowingStateLoss()
        }
    }

    private fun updatePreviewStreamState(state: PreviewView.StreamState) {
        if (state == PreviewView.StreamState.STREAMING) {
            hasStreamed = true
            mainHandler.removeCallbacks(showLoadingRunnable)
            mainHandler.removeCallbacks(streamWatchdogRunnable)
            loadingView?.let { card ->
                if (card.visibility == View.VISIBLE) {
                    card.animate().alpha(0f).setDuration(LOADING_FADE_MS).withEndAction {
                        card.visibility = View.GONE
                        card.alpha = 1f
                    }.start()
                } else {
                    card.visibility = View.GONE
                }
            }
            scanLine?.let { line ->
                if (line.visibility != View.VISIBLE) {
                    line.alpha = 0f
                    line.visibility = View.VISIBLE
                    line.animate().alpha(1f).setDuration(LOADING_FADE_MS).start()
                }
            }
            overlayLayer?.post { startScanLineAnimation() }
        } else {
            mainHandler.removeCallbacks(showLoadingRunnable)
            mainHandler.postDelayed(showLoadingRunnable, LOADING_APPEAR_DELAY_MS)
            scanLine?.visibility = View.INVISIBLE
            stopScanLineAnimation()
        }
    }

    private fun startScanLineAnimation() {
        val layer = overlayLayer ?: return
        val line = scanLine ?: return
        val totalH = layer.height
        val lineH = line.layoutParams.height
        if (totalH <= 0 || lineH <= 0) return
        // Scan within central band of the screen (e.g., 20% to 80%)
        val startY = (totalH * 0.20f)
        val endY = (totalH * 0.80f - lineH)
        if (endY <= startY) return
        line.translationY = startY
        lineAnimator?.cancel()
        lineAnimator = ObjectAnimator.ofFloat(line, View.TRANSLATION_Y, startY, endY).apply {
            duration = 1800L
            repeatCount = ValueAnimator.INFINITE
            repeatMode = ValueAnimator.REVERSE // up and down
            start()
        }
    }

    private fun stopScanLineAnimation() {
        lineAnimator?.cancel()
        lineAnimator = null
    }

    private fun dp(value: Float): Int {
        val d = resources.displayMetrics.density
        return (value * d + 0.5f).toInt()
    }
}
