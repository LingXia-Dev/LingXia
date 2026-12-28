package com.lingxia.lxapp.APIs

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.provider.DocumentsContract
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
import com.lingxia.lxapp.R
import com.lingxia.lxapp.HostFileDialogResult
import com.lingxia.app.NativeApi
import com.lingxia.lxapp.APIs.document.PdfViewerActivity
import com.lingxia.lxapp.APIs.document.LingxiaDocumentProvider
import com.lingxia.lxapp.APIs.file.LocalFileChooserActivity
import com.lingxia.lxapp.APIs.file.PersistedGrantLedger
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
    /** "Changed mid-read twice in a row" is the contract's failure. */
    private const val FILE_HANDLE_READ_ATTEMPTS = 2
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
        val activity = LxApp.awaitCurrentActivity()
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

    // JNI gets acceptance now. The callback carries the result, including a failed launch.
    private fun withPickerActivity(block: (LxAppActivity?) -> Unit): Boolean {
        LxApp.withCurrentActivity(block)
        return true
    }

    @JvmStatic
    fun chooseFile(
        multiple: Boolean,
        title: String?,
        startIn: String?,
        filtersJson: String?,
        callbackId: Long
    ): Boolean = withPickerActivity { activity ->
        if (activity == null) {
            LxLog.w(TAG, "chooseFile: current activity is null")
            NativeApi.onCallback(callbackId, false, "1000")
            return@withPickerActivity
        }

        if (!multiple) {
            val chooserRoot = resolveLocalChooserRoot(startIn)
            if (chooserRoot != null) {
                launchLocalFileChooser(
                    activity = activity,
                    rootDir = chooserRoot,
                    chooserMode = LocalFileChooserActivity.MODE_FILE,
                    title = title,
                    allowedExtensions = parseExtensions(filtersJson),
                    filtersJson = filtersJson,
                    callbackId = callbackId,
                )
                return@withPickerActivity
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
    ): Boolean = withPickerActivity { activity ->
        if (activity == null) {
            LxLog.w(TAG, "chooseDirectory: current activity is null")
            NativeApi.onCallback(callbackId, false, "1000")
            return@withPickerActivity
        }

        val chooserRoot = resolveLocalChooserRoot(startIn)
        if (chooserRoot != null) {
            launchLocalFileChooser(
                activity = activity,
                rootDir = chooserRoot,
                chooserMode = LocalFileChooserActivity.MODE_DIRECTORY,
                title = title,
                allowedExtensions = emptySet(),
                filtersJson = null,
                callbackId = callbackId,
            )
            return@withPickerActivity
        }

        // ACTION_OPEN_DOCUMENT_TREE yields a SAF tree URI, which no LingXia
        // file API can list or read, so refuse before showing a picker whose
        // result would be unusable.
        NativeApi.onCallback(callbackId, false, ERR_FEATURE_NOT_SUPPORTED)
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
    fun fileHandleCall(
        callbackId: Long,
        op: String,
        argsJson: String,
    ): Boolean {
        val args = try {
            JSONObject(argsJson)
        } catch (e: Throwable) {
            emitHandleError(callbackId, "E_INVALID_ARG", null, "invalid argsJson: ${e.message}")
            return true
        }
        return when (op) {
            "open" -> openEditableHandle(callbackId, args)
            "save" -> saveEditableHandle(callbackId, args)
            "stat", "read", "replace", "retain", "release", "retained" -> {
                val context = Lingxia.applicationContext()
                if (context == null) {
                    emitHandleError(callbackId, "E_IO", null, "applicationContext unavailable")
                    return true
                }
                Thread {
                    when (op) {
                        "retain", "release", "retained" -> handleGrantCall(context, callbackId, op, args)
                        else -> handleSafIO(context, callbackId, op, args)
                    }
                }.start()
                true
            }
            else -> {
                emitHandleError(callbackId, "E_NOT_SUPPORTED", null, "unknown op $op")
                true
            }
        }
    }

    /** The picked document, or null after reporting a cancel or a failed picker. */
    private fun pickedUri(callbackId: Long, result: HostFileDialogResult): Uri? = when (result) {
        is HostFileDialogResult.Selected -> result.paths.firstOrNull()?.let(Uri::parse)
            ?: null.also { emitHandleError(callbackId, "E_IO", null, "picker returned no document") }
        HostFileDialogResult.Canceled -> null.also {
            NativeApi.onCallback(callbackId, true, JSONObject().put("canceled", true).toString())
        }
        HostFileDialogResult.Failed -> null.also { emitHandleError(callbackId, "E_IO", null, "document picker failed") }
    }

    private fun emitHandleError(callbackId: Long, code: String, reason: String?, message: String) {
        val err = JSONObject().put("code", code).put("message", message)
        if (reason != null) err.put("reason", reason)
        NativeApi.onCallback(callbackId, true, JSONObject().put("error", err).toString())
    }

    private fun openEditableHandle(callbackId: Long, args: JSONObject): Boolean = withPickerActivity { activity ->
        if (activity == null) {
            emitHandleError(callbackId, "E_IO", null, "no active activity")
            return@withPickerActivity
        }
        val filtersJson = args.optJSONArray("filters")?.toString()
        val startIn = args.optString("startIn", "")
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            addFlags(
                Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                    Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
            )
            type = "*/*"
            val mimeTypes = parseMimeTypes(filtersJson)
            if (mimeTypes.isNotEmpty()) {
                type = mimeTypes.first()
                if (mimeTypes.size > 1 && Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
                    putExtra(Intent.EXTRA_MIME_TYPES, mimeTypes.toTypedArray())
                }
            }
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && startIn.startsWith("content://")) {
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, Uri.parse(startIn))
            }
        }
        val launched = activity.openHostFileDialog(intent) { result ->
            val uri = pickedUri(callbackId, result) ?: return@openHostFileDialog
            val name = runCatching { querySafMeta(activity, uri).name }
                .getOrElse { uri.lastPathSegment ?: "file" }
            val payload = JSONObject()
                .put("canceled", false)
                .put("grant", uri.toString())
                .put("name", name)
            activity.contentResolver.getType(uri)?.let { payload.put("mimeType", it) }
            NativeApi.onCallback(callbackId, true, payload.toString())
        }
        if (!launched) {
            emitHandleError(callbackId, "E_IO", null, "failed to launch document open picker")
        }
    }

    private fun saveEditableHandle(callbackId: Long, args: JSONObject): Boolean = withPickerActivity { activity ->
        if (activity == null) {
            emitHandleError(callbackId, "E_IO", null, "no active activity")
            return@withPickerActivity
        }
        val suggestedName = args.optString("suggestedName", "untitled")
        val payloadPath = args.optString("payloadPath", "")
        val startIn = args.optString("startIn", "")
        val ext = suggestedName.substringAfterLast('.', "").lowercase(Locale.US)
        val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            addFlags(
                Intent.FLAG_GRANT_READ_URI_PERMISSION or
                    Intent.FLAG_GRANT_WRITE_URI_PERMISSION or
                    Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
            )
            type = mime
            putExtra(Intent.EXTRA_TITLE, suggestedName)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && startIn.startsWith("content://")) {
                putExtra(DocumentsContract.EXTRA_INITIAL_URI, Uri.parse(startIn))
            }
        }
        val launched = activity.openHostFileDialog(intent) { result ->
            val uri = pickedUri(callbackId, result) ?: return@openHostFileDialog
            Thread {
                // An abort while the dialog was open deleted the staged payload: drop the late choice.
                val payload = File(payloadPath)
                if (!payload.isFile) {
                    try {
                        DocumentsContract.deleteDocument(activity.contentResolver, uri)
                    } catch (_: Throwable) {}
                    NativeApi.onCallback(callbackId, true, JSONObject().put("canceled", true).toString())
                    return@Thread
                }
                try {
                    writeSafFromFile(activity, uri, payload)
                    val stamp = buildSafStamp(activity, uri, null)
                    val meta = querySafMeta(activity, uri)
                    val reply = JSONObject()
                        .put("canceled", false)
                        .put("grant", uri.toString())
                        .put("name", meta.name)
                        .put("stamp", stamp)
                    activity.contentResolver.getType(uri)?.let { reply.put("mimeType", it) }
                    NativeApi.onCallback(callbackId, true, reply.toString())
                } catch (e: Throwable) {
                    try {
                        DocumentsContract.deleteDocument(activity.contentResolver, uri)
                    } catch (_: Throwable) {}
                    emitHandleError(callbackId, "E_IO", null, "save write failed")
                }
            }.start()
        }
        if (!launched) {
            emitHandleError(callbackId, "E_IO", null, "failed to launch document create picker")
        }
    }

    private data class SafMeta(
        val name: String,
        val size: Long,
        val lastModifiedMs: Long?,
        val writable: Boolean,
    )

    /**
     * Works for editable handles and read-only picked references alike: null projection, because
     * non-document providers reject unknown columns. A missing row means the file is gone.
     */
    private fun querySafMeta(context: Context, uri: Uri): SafMeta {
        var name = uri.lastPathSegment ?: "file"
        var size = 0L
        var lastMod: Long? = null
        var supportsWrite = true
        val cursor = context.contentResolver.query(uri, null, null, null, null)
            ?: throw java.io.FileNotFoundException("No metadata for URI: $uri")
        cursor.use {
            if (!it.moveToFirst()) throw java.io.FileNotFoundException("No such document: $uri")
            val nameIdx = it.getColumnIndex(OpenableColumns.DISPLAY_NAME)
            if (nameIdx >= 0 && !it.isNull(nameIdx)) name = it.getString(nameIdx)
            val sizeIdx = it.getColumnIndex(OpenableColumns.SIZE)
            if (sizeIdx >= 0 && !it.isNull(sizeIdx)) size = it.getLong(sizeIdx)
            val modIdx = it.getColumnIndex(DocumentsContract.Document.COLUMN_LAST_MODIFIED)
            val mediaModIdx = it.getColumnIndex(android.provider.MediaStore.MediaColumns.DATE_MODIFIED)
            if (modIdx >= 0 && !it.isNull(modIdx)) {
                val v = it.getLong(modIdx)
                if (v > 0L) lastMod = v
            } else if (mediaModIdx >= 0 && !it.isNull(mediaModIdx)) {
                // MediaStore reports seconds.
                val v = it.getLong(mediaModIdx)
                if (v > 0L) lastMod = v * 1000L
            }
            val flagsIdx = it.getColumnIndex(DocumentsContract.Document.COLUMN_FLAGS)
            if (flagsIdx >= 0 && !it.isNull(flagsIdx)) {
                supportsWrite = (it.getInt(flagsIdx) and DocumentsContract.Document.FLAG_SUPPORTS_WRITE) != 0
            }
        }
        // A read-only pick holds no write grant even when the provider supports writing.
        val writeGranted = context.checkUriPermission(
            uri,
            android.os.Process.myPid(),
            android.os.Process.myUid(),
            Intent.FLAG_GRANT_WRITE_URI_PERMISSION,
        ) == android.content.pm.PackageManager.PERMISSION_GRANTED
        return SafMeta(name, size, lastMod, supportsWrite && writeGranted)
    }

    private fun sha256Hex(bytes: ByteArray): String =
        bytes.joinToString("") { "%02x".format(it) }

    private fun streamDigestHex(context: Context, uri: Uri): String {
        val md = java.security.MessageDigest.getInstance("SHA-256")
        val input = context.contentResolver.openInputStream(uri)
            ?: throw java.io.FileNotFoundException("Cannot open URI: $uri")
        input.use { stream ->
            val buf = ByteArray(64 * 1024)
            while (true) {
                val n = stream.read(buf)
                if (n < 0) break
                md.update(buf, 0, n)
            }
        }
        return sha256Hex(md.digest())
    }

    private fun buildSafStamp(context: Context, uri: Uri, precomputedDigest: String?): JSONObject =
        safStamp(context, uri, querySafMeta(context, uri), precomputedDigest)

    private fun safStamp(context: Context, uri: Uri, meta: SafMeta, precomputedDigest: String?): JSONObject {
        val stamp = JSONObject()
            .put("name", meta.name)
            .put("size", meta.size)
            .put("writable", meta.writable)
        if (meta.lastModifiedMs != null) {
            stamp.put("modifiedNs", (meta.lastModifiedMs * 1_000_000L).toString())
        } else {
            val digest = precomputedDigest ?: streamDigestHex(context, uri)
            stamp.put("digest", digest)
        }
        uri.authority?.let { stamp.put("location", it) }
        return stamp
    }

    /** Opens [src] before truncating the target, so a missing source never empties it. */
    private fun writeSafFromFile(context: Context, uri: Uri, src: File) {
        val input = try {
            src.inputStream()
        } catch (e: java.io.FileNotFoundException) {
            throw java.io.IOException("staged content is gone: ${src.path}", e)
        }
        input.use { inp ->
            val pfd = context.contentResolver.openFileDescriptor(uri, "rwt")
                ?: throw java.io.FileNotFoundException("Cannot open URI for write: $uri")
            pfd.use { fd ->
                java.io.FileOutputStream(fd.fileDescriptor).use { out ->
                    val buf = ByteArray(64 * 1024)
                    while (true) {
                        val n = inp.read(buf)
                        if (n < 0) break
                        out.write(buf, 0, n)
                    }
                    out.flush()
                    fd.fileDescriptor.sync()
                }
            }
        }
    }

    /** Copies [uri] into [dest] with its SHA-256; null when it exceeds [maxBytes]. */
    private fun copySafToFile(context: Context, uri: Uri, dest: File, maxBytes: Long): Pair<Long, String>? {
        val md = java.security.MessageDigest.getInstance("SHA-256")
        val input = context.contentResolver.openInputStream(uri)
            ?: throw java.io.FileNotFoundException("Cannot open URI: $uri")
        var total = 0L
        input.use { stream ->
            dest.outputStream().use { out ->
                val buf = ByteArray(64 * 1024)
                while (true) {
                    val n = stream.read(buf)
                    if (n < 0) break
                    total += n
                    if (total > maxBytes) return null
                    md.update(buf, 0, n)
                    out.write(buf, 0, n)
                }
                out.flush()
            }
        }
        return Pair(total, sha256Hex(md.digest()))
    }

    /**
     * Durable handles hold persisted URI grants recorded in [PersistedGrantLedger]; only those are
     * listed or released. A provider that will not persist read+write answers E_NOT_SUPPORTED: the
     * core keeps that handle for this launch only. Messages never carry the URI.
     */
    private fun handleGrantCall(context: Context, callbackId: Long, op: String, args: JSONObject) {
        try {
            when (op) {
                "retain" -> {
                    val grant = args.optString("grant", "")
                    if (PersistedGrantLedger.retainHandle(context, Uri.parse(grant))) {
                        NativeApi.onCallback(callbackId, true, JSONObject().put("grant", grant).toString())
                    } else {
                        emitHandleError(callbackId, "E_NOT_SUPPORTED", null, "grant not persistable")
                    }
                }
                "release" -> {
                    PersistedGrantLedger.releaseHandle(context, Uri.parse(args.optString("grant", "")))
                    NativeApi.onCallback(callbackId, true, "{}")
                }
                "retained" -> {
                    val grants = JSONArray()
                    PersistedGrantLedger.handleGrants(context).forEach { grants.put(it) }
                    NativeApi.onCallback(callbackId, true, JSONObject().put("grants", grants).toString())
                }
            }
        } catch (_: Throwable) {
            emitHandleError(callbackId, "E_IO", null, "grant call failed")
        }
    }

    private fun handleSafIO(context: Context, callbackId: Long, op: String, args: JSONObject) {
        val grant = args.optString("grant", "")
        val uri = Uri.parse(grant)
        try {
            when (op) {
                "stat" -> {
                    val stamp = buildSafStamp(context, uri, null)
                    NativeApi.onCallback(callbackId, true, JSONObject().put("stamp", stamp).toString())
                }
                "read" -> {
                    val dest = File(args.optString("destPath", ""))
                    val maxBytes = args.optLong("maxBytes", 16L * 1024L * 1024L)
                    dest.parentFile?.mkdirs()
                    // A read that raced a writer must not be paired with the writer's version.
                    repeat(FILE_HANDLE_READ_ATTEMPTS) {
                        val before = querySafMeta(context, uri)
                        val copied = copySafToFile(context, uri, dest, maxBytes)
                        if (copied == null) {
                            dest.delete()
                            emitHandleError(callbackId, "E_QUOTA", "fileTooLarge", "file exceeds $maxBytes byte limit")
                            return
                        }
                        val after = querySafMeta(context, uri)
                        val (total, digest) = copied
                        if (before.lastModifiedMs == after.lastModifiedMs && before.size == after.size) {
                            val stamp = safStamp(context, uri, after, digest)
                            stamp.put("size", total)
                            NativeApi.onCallback(callbackId, true, JSONObject().put("stamp", stamp).toString())
                            return
                        }
                    }
                    dest.delete()
                    emitHandleError(callbackId, "E_IO", null, "file changed while reading twice in a row")
                }
                "replace" -> {
                    val meta = querySafMeta(context, uri)
                    if (!meta.writable) {
                        emitHandleError(callbackId, "E_PERMISSION_DENIED", "fileReadOnly", "file is read-only")
                        return
                    }
                    val src = File(args.optString("srcPath", ""))
                    writeSafFromFile(context, uri, src)
                    val stamp = buildSafStamp(context, uri, null)
                    NativeApi.onCallback(callbackId, true, JSONObject().put("stamp", stamp).toString())
                }
            }
        } catch (e: java.io.FileNotFoundException) {
            emitHandleError(callbackId, "E_NOT_FOUND", null, "file not found")
        } catch (e: SecurityException) {
            emitHandleError(callbackId, "E_PERMISSION_DENIED", "accessRevoked", "access revoked")
        } catch (e: Throwable) {
            emitHandleError(callbackId, "E_IO", null, "file operation failed")
        }
    }

    @JvmStatic
    fun readFileReference(
        reference: String,
        destPath: String,
        maxBytes: Long,
        callbackId: Long,
    ): Boolean {
        val context = Lingxia.applicationContext()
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
                Lingxia.localizedString(context, R.string.lx_document_install_wps),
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
