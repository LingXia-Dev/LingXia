package com.lingxia.lxapp.APIs

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.provider.OpenableColumns
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.webkit.MimeTypeMap
import android.util.Log
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import com.lingxia.app.Lingxia
import com.lingxia.app.LxLog
import com.lingxia.lxapp.LxApp
import com.lingxia.lxapp.LxAppActivity
import com.lingxia.lxapp.HostFileDialogResult
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.APIs.document.PdfViewerActivity
import com.lingxia.lxapp.APIs.document.LingxiaDocumentProvider
import com.lingxia.lxapp.APIs.file.LocalFileChooserActivity
import com.lingxia.lxapp.APIs.media.MediaPreviewFragment
import com.lingxia.lxapp.APIs.media.PreviewMediaPayload
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.Locale
import org.json.JSONArray
import org.json.JSONObject

internal object LxAppFile {
    private const val TAG = "LingXia.LxAppFile"
    /** Business code 6000: surfaces to JS as E_NOT_SUPPORTED. */
    private const val ERR_FEATURE_NOT_SUPPORTED = "6000"
    private val WPS_PACKAGES = listOf(
        "cn.wps.moffice_eng",
        "cn.wps.moffice_i18n",
        "cn.wps.moffice_ent"
    )

    @JvmStatic
    fun openDocument(filePath: String, mimeType: String?, showMenu: Boolean): Boolean {
        val resolvedMime = mimeType?.takeIf { it.isNotBlank() } ?: guessMimeType(filePath)
        return if (supportsNativeReview(filePath, resolvedMime)) {
            reviewDocument(filePath, mimeType, showMenu)
        } else {
            openDocumentExternal(filePath, mimeType, showMenu)
        }
    }

    private data class ValidatedRequest(val activity: Activity, val file: File, val resolvedMime: String?)

    private fun validateRequest(caller: String, filePath: String, mimeType: String?): ValidatedRequest? {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            LxLog.w(TAG, "$caller: current activity is null")
            return null
        }
        if (filePath.isBlank()) {
            LxLog.w(TAG, "$caller: empty file path")
            return null
        }
        val file = File(filePath)
        val resolvedMime = mimeType?.takeIf { it.isNotBlank() } ?: guessMimeType(filePath)
        return ValidatedRequest(activity, file, resolvedMime)
    }

    @JvmStatic
    fun reviewDocument(filePath: String, mimeType: String?, showMenu: Boolean): Boolean {
        val req = validateRequest("reviewDocument", filePath, mimeType) ?: return false

        val lowerPath = filePath.lowercase()
        if (req.resolvedMime.equals("application/pdf", true) || lowerPath.endsWith(".pdf")) {
            return launchInternalPdfViewer(req.activity, req.file, showMenu)
        }
        if (isImageFile(req.file, req.resolvedMime)) {
            return launchInternalImagePreview(req.activity, req.file)
        }

        Log.i(TAG, "reviewDocument: no native review handler for $filePath")
        return false
    }

    @JvmStatic
    fun openDocumentExternal(filePath: String, mimeType: String?, showMenu: Boolean): Boolean {
        val req = validateRequest("openDocumentExternal", filePath, mimeType) ?: return false

        val isChineseLocale = isChineseLanguageLocale(req.activity)
        val shouldUseWps = shouldPreferWps(req.file, req.resolvedMime)
        val wpsPackageName = if (shouldUseWps) resolveWpsPackage(req.activity) else null
        if (isChineseLocale && shouldUseWps && wpsPackageName == null) {
            LxLog.w(TAG, "openDocumentExternal: WPS is required for domestic users but not installed")
            promptInstallWps(req.activity)
            return true
        }

        val contentUri: Uri = LingxiaDocumentProvider.uriForFile(req.activity, req.file)

        val intent = Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(contentUri, req.resolvedMime ?: "*/*")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            if (isChineseLocale && shouldUseWps && wpsPackageName != null) {
                `package` = wpsPackageName
            }
        }

        val latch = CountDownLatch(1)
        var success = false

        req.activity.runOnUiThread {
            try {
                req.activity.startActivity(intent)
                success = true
            } catch (error: ActivityNotFoundException) {
                LxLog.e(TAG, "openDocumentExternal: no activity found to handle document", error)
            } catch (error: Exception) {
                LxLog.e(TAG, "openDocumentExternal: failed to launch viewer", error)
            } finally {
                latch.countDown()
            }
        }

        return try {
            latch.await(5, TimeUnit.SECONDS) && success
        } catch (interrupted: InterruptedException) {
            Thread.currentThread().interrupt()
            false
        }
    }

    @JvmStatic
    fun chooseFile(
        multiple: Boolean,
        title: String?,
        startIn: String?,
        filtersJson: String?,
        callbackId: Long
    ): Boolean {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            LxLog.w(TAG, "chooseFile: current activity is null")
            NativeApi.onCallback(callbackId, false, "1000")
            return false
        }

        if (!multiple) {
            val chooserRoot = resolveLocalChooserRoot(startIn)
            if (chooserRoot != null) {
                return launchLocalFileChooser(
                    activity = activity,
                    rootDir = chooserRoot,
                    chooserMode = LocalFileChooserActivity.MODE_FILE,
                    title = title,
                    allowedExtensions = parseExtensions(filtersJson),
                    filtersJson = filtersJson,
                    callbackId = callbackId,
                )
            }
        }

        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            addFlags(
                Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
            )
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, multiple)
            title?.takeIf { it.isNotBlank() }?.let { putExtra(Intent.EXTRA_TITLE, it) }
        }

        val mimeTypes = parseMimeTypes(filtersJson)
        if (mimeTypes.isNotEmpty()) {
            intent.type = mimeTypes.first()
            if (mimeTypes.size > 1 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                intent.putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes.toTypedArray())
            }
        }

        val launched = activity.openHostFileDialog(intent) { result ->
            reportFileDialogResult(callbackId, result)
        }
        if (!launched) {
            NativeApi.onCallback(callbackId, false, "1000")
        }
        return launched
    }

    private fun resolveLocalChooserRoot(startIn: String?): File? {
        val value = startIn?.trim().orEmpty()
        if (value.isEmpty()) {
            return null
        }

        val file = File(value)
        return when {
            file.isDirectory -> file
            file.isFile -> file.parentFile?.takeIf { it.isDirectory }
            else -> null
        }
    }

    private fun launchLocalFileChooser(
        activity: Activity,
        rootDir: File,
        chooserMode: String,
        title: String?,
        allowedExtensions: Set<String>,
        filtersJson: String?,
        callbackId: Long,
    ): Boolean {
        return try {
            val hostActivity = activity as? LxAppActivity
            if (hostActivity == null) {
                NativeApi.onCallback(callbackId, false, "1000")
                return false
            }
            val intent = Intent(activity, LocalFileChooserActivity::class.java).apply {
                putExtra(LocalFileChooserActivity.EXTRA_ROOT_PATH, rootDir.absolutePath)
                putExtra(LocalFileChooserActivity.EXTRA_MODE, chooserMode)
                putExtra(LocalFileChooserActivity.EXTRA_TITLE, title)
                putExtra(LocalFileChooserActivity.EXTRA_FILTERS_JSON, filtersJson)
                putStringArrayListExtra(
                    LocalFileChooserActivity.EXTRA_EXTENSIONS,
                    ArrayList(allowedExtensions.toList()),
                )
            }
            val launched = hostActivity.openHostFileDialog(intent) { result ->
                reportFileDialogResult(callbackId, result)
            }
            if (!launched) {
                NativeApi.onCallback(callbackId, false, "1000")
            }
            launched
        } catch (error: Throwable) {
            LxLog.e(TAG, "launchLocalFileChooser failed", error)
            NativeApi.onCallback(callbackId, false, "1000")
            false
        }
    }

    @JvmStatic
    fun chooseDirectory(
        title: String?,
        startIn: String?,
        callbackId: Long
    ): Boolean {
        val activity = LxApp.getCurrentActivity()
        if (activity == null) {
            LxLog.w(TAG, "chooseDirectory: current activity is null")
            NativeApi.onCallback(callbackId, false, "1000")
            return false
        }

        val chooserRoot = resolveLocalChooserRoot(startIn)
        if (chooserRoot != null) {
            return launchLocalFileChooser(
                activity = activity,
                rootDir = chooserRoot,
                chooserMode = LocalFileChooserActivity.MODE_DIRECTORY,
                title = title,
                allowedExtensions = emptySet(),
                filtersJson = null,
                callbackId = callbackId,
            )
        }

        // ACTION_OPEN_DOCUMENT_TREE yields a SAF tree URI, which no LingXia
        // file API can list or read, so refuse before showing a picker whose
        // result would be unusable. Returning true: the callback is answered.
        NativeApi.onCallback(callbackId, false, ERR_FEATURE_NOT_SUPPORTED)
        return true
    }

    // The core cannot stat a content URI; the provider knows its size.
    private fun contentSize(context: Context, path: String): Long? {
        val uri = Uri.parse(path)
        if (uri.scheme != "content") return null
        return runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.SIZE), null, null, null)?.use { cursor ->
                val index = cursor.getColumnIndex(OpenableColumns.SIZE)
                if (cursor.moveToFirst() && index >= 0 && !cursor.isNull(index)) cursor.getLong(index) else null
            }
        }.getOrNull()
    }

    private fun reportFileDialogResult(callbackId: Long, result: HostFileDialogResult) {
        when (result) {
            is HostFileDialogResult.Selected -> {
                val payload = JSONObject().apply {
                    put("canceled", false)
                    put("paths", JSONArray(result.paths))
                    put("names", JSONArray(result.names.map { it ?: JSONObject.NULL }))
                    val context = Lingxia.applicationContext()
                    put("sizes", JSONArray(result.paths.map { path ->
                        context?.let { contentSize(it, path) } ?: JSONObject.NULL
                    }))
                }
                NativeApi.onCallback(callbackId, true, payload.toString())
            }
            HostFileDialogResult.Canceled -> {
                val payload = JSONObject().apply {
                    put("canceled", true)
                    put("paths", JSONArray())
                }
                NativeApi.onCallback(callbackId, true, payload.toString())
            }
            HostFileDialogResult.Failed -> NativeApi.onCallback(callbackId, false, "1000")
        }
    }

    private fun launchInternalPdfViewer(activity: android.app.Activity, file: File, showMenu: Boolean): Boolean {
        val intent = Intent(activity, PdfViewerActivity::class.java).apply {
            putExtra(PdfViewerActivity.EXTRA_FILE_PATH, file.absolutePath)
            putExtra(PdfViewerActivity.EXTRA_DISPLAY_NAME, file.name)
            putExtra(PdfViewerActivity.EXTRA_SHOW_MENU, showMenu)
        }

        val latch = CountDownLatch(1)
        var success = false

        activity.runOnUiThread {
            try {
                activity.startActivity(intent)
                success = true
            } catch (error: Exception) {
                LxLog.e(TAG, "reviewDocument: failed to start PdfViewerActivity", error)
            } finally {
                latch.countDown()
            }
        }

        return try {
            latch.await(5, TimeUnit.SECONDS) && success
        } catch (interrupted: InterruptedException) {
            Thread.currentThread().interrupt()
            false
        }
    }

    private fun launchInternalImagePreview(activity: Activity, file: File): Boolean {
        val appCompat = activity as? AppCompatActivity ?: return false
        return try {
            appCompat.runOnUiThread {
                MediaPreviewFragment.show(
                    activity = appCompat,
                    payloads = arrayOf(
                        PreviewMediaPayload(
                            path = file.absolutePath,
                            type = 0,
                            rotate = null,
                            objectFit = null,
                            durationMs = null,
                        )
                    ),
                    startIndex = 0,
                    advance = "manual",
                    showIndexIndicator = false,
                    callbackId = 0L,
                    // reviewDocument has no JS-side `presented` Promise or
                    // change stream to coordinate — it's a fire-and-forget
                    // native preview.
                    presentedCallbackId = 0L,
                    changeCallbackId = 0L,
                )
            }
            true
        } catch (error: Throwable) {
            LxLog.e(TAG, "reviewDocument: failed to start image preview", error)
            false
        }
    }

    private fun guessMimeType(path: String): String? {
        val extension = MimeTypeMap.getFileExtensionFromUrl(path)?.lowercase()
        if (!extension.isNullOrEmpty()) {
            val mapped = MimeTypeMap.getSingleton().getMimeTypeFromExtension(extension)
            if (!mapped.isNullOrEmpty()) {
                return mapped
            }
        }
        return null
    }

    private fun supportsNativeReview(filePath: String, mimeType: String?): Boolean {
        val lowerPath = filePath.lowercase(Locale.US)
        return mimeType.equals("application/pdf", true) ||
            lowerPath.endsWith(".pdf") ||
            isImageExtension(lowerPath) ||
            mimeType?.startsWith("image/", ignoreCase = true) == true
    }

    private fun isImageFile(file: File, mimeType: String?): Boolean {
        return mimeType?.startsWith("image/", ignoreCase = true) == true ||
            isImageExtension(file.name.lowercase(Locale.US))
    }

    private fun isImageExtension(lowerName: String): Boolean {
        return lowerName.endsWith(".jpg") ||
            lowerName.endsWith(".jpeg") ||
            lowerName.endsWith(".png") ||
            lowerName.endsWith(".webp") ||
            lowerName.endsWith(".gif") ||
            lowerName.endsWith(".bmp") ||
            lowerName.endsWith(".heic") ||
            lowerName.endsWith(".heif")
    }

    private fun shouldPreferWps(file: File, mimeType: String?): Boolean {
        val normalizedMime = mimeType?.lowercase(Locale.US)
        if (normalizedMime != null) {
            if (
                normalizedMime.startsWith("image/") ||
                normalizedMime.startsWith("video/") ||
                normalizedMime.startsWith("audio/")
            ) {
                return false
            }
            if (
                normalizedMime == "application/msword" ||
                normalizedMime == "application/vnd.ms-excel" ||
                normalizedMime == "application/vnd.ms-powerpoint" ||
                normalizedMime == "text/plain" ||
                normalizedMime.startsWith("application/vnd.openxmlformats-officedocument.")
            ) {
                return true
            }
        }

        val lowerName = file.name.lowercase(Locale.US)
        return lowerName.endsWith(".doc") ||
            lowerName.endsWith(".docx") ||
            lowerName.endsWith(".xls") ||
            lowerName.endsWith(".xlsx") ||
            lowerName.endsWith(".ppt") ||
            lowerName.endsWith(".pptx") ||
            lowerName.endsWith(".txt")
    }

    private fun parseMimeTypes(filtersJson: String?): List<String> {
        if (filtersJson.isNullOrBlank()) {
            return emptyList()
        }
        return try {
            val array = JSONArray(filtersJson)
            buildList {
                for (index in 0 until array.length()) {
                    val raw = array.optString(index).trim()
                    if (raw.isEmpty()) continue
                    if (raw.contains('/')) {
                        add(raw)
                        continue
                    }
                    val ext = raw.trimStart('.')
                    if (ext.isEmpty()) continue
                    val mime = MimeTypeMap.getSingleton()
                        .getMimeTypeFromExtension(ext.lowercase(Locale.US))
                    if (!mime.isNullOrBlank()) {
                        add(mime)
                    }
                }
            }.distinct()
        } catch (error: Exception) {
            LxLog.w(TAG, "parseMimeTypes failed: ${error.message}")
            emptyList()
        }
    }

    private fun parseExtensions(filtersJson: String?): Set<String> {
        if (filtersJson.isNullOrBlank()) {
            return emptySet()
        }
        return try {
            val array = JSONArray(filtersJson)
            buildSet {
                for (index in 0 until array.length()) {
                    val raw = array.optString(index).trim()
                    if (raw.isEmpty()) continue
                    if (raw.contains('/')) continue
                    val ext = raw.trimStart('.').lowercase(Locale.US)
                    if (ext.isNotEmpty()) {
                        add(ext)
                    }
                }
            }
        } catch (error: Exception) {
            LxLog.w(TAG, "parseExtensions failed: ${error.message}")
            emptySet()
        }
    }

    @JvmStatic
    fun readFileReference(
        reference: String,
        destPath: String,
        maxBytes: Long,
        callbackId: Long,
    ): Boolean {
        val context = Lingxia.applicationContext
        if (context == null) {
            NativeApi.onCallback(callbackId, false, "1000")
            return false
        }
        Thread {
            try {
                val uri = Uri.parse(reference)
                val dest = File(destPath)
                dest.parentFile?.mkdirs()
                val input = context.contentResolver.openInputStream(uri)
                    ?: throw java.io.FileNotFoundException("Cannot open URI: $reference")
                var total = 0L
                input.use { stream ->
                    dest.outputStream().use { out ->
                        val buf = ByteArray(64 * 1024)
                        while (true) {
                            val read = stream.read(buf)
                            if (read < 0) break
                            total += read
                            if (maxBytes >= 0L && total > maxBytes) {
                                out.close()
                                dest.delete()
                                val err = JSONObject().put(
                                    "error",
                                    JSONObject()
                                        .put("code", "E_QUOTA")
                                        .put("message", "file exceeds the $maxBytes byte limit")
                                )
                                NativeApi.onCallback(callbackId, true, err.toString())
                                return@Thread
                            }
                            out.write(buf, 0, read)
                        }
                        out.flush()
                    }
                }
                val ok = JSONObject().put("bytes", total)
                NativeApi.onCallback(callbackId, true, ok.toString())
            } catch (e: java.io.FileNotFoundException) {
                File(destPath).delete()
                val err = JSONObject().put(
                    "error",
                    JSONObject()
                        .put("code", "E_NOT_FOUND")
                        .put("message", e.message ?: "file not found")
                )
                NativeApi.onCallback(callbackId, true, err.toString())
            } catch (e: SecurityException) {
                File(destPath).delete()
                val err = JSONObject().put(
                    "error",
                    JSONObject()
                        .put("code", "E_PERMISSION_DENIED")
                        .put("message", e.message ?: "permission denied")
                )
                NativeApi.onCallback(callbackId, true, err.toString())
            } catch (e: Throwable) {
                File(destPath).delete()
                val err = JSONObject().put(
                    "error",
                    JSONObject()
                        .put("code", "E_IO")
                        .put("message", e.message ?: "failed to read file reference")
                )
                NativeApi.onCallback(callbackId, true, err.toString())
            }
        }.start()
        return true
    }

    private fun resolveWpsPackage(context: Context): String? {
        val packageManager = context.packageManager
        WPS_PACKAGES.forEach { pkg ->
            try {
                packageManager.getPackageInfo(pkg, 0)
                return pkg
            } catch (_: Exception) {
                // Continue checking other package names
            }
        }
        return null
    }

    private fun isChineseLanguageLocale(context: Context): Boolean {
        val configuration = context.resources.configuration
        val locale = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            configuration.locales[0]
        } else {
            @Suppress("DEPRECATION")
            configuration.locale
        }

        if (locale == null) {
            return false
        }

        val language = locale.language.lowercase(Locale.US)
        return language == "zh"
    }

    private fun promptInstallWps(context: Context) {
        val showToast = {
            Toast.makeText(
                context,
                "请安装 WPS Office 以打开此文档",
                Toast.LENGTH_LONG
            ).show()
        }

        if (context is Activity) {
            context.runOnUiThread { showToast() }
        } else {
            Handler(Looper.getMainLooper()).post { showToast() }
        }
    }
}
