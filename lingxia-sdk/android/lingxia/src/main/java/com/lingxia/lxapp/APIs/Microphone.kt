package com.lingxia.lxapp.APIs

import android.Manifest
import android.annotation.SuppressLint
import android.content.pm.PackageManager
import android.media.AudioFormat
import android.media.AudioRecord
import android.media.MediaRecorder
import android.os.Build
import androidx.core.content.ContextCompat
import com.lingxia.app.Lingxia
import com.lingxia.app.NativeApi
import com.lingxia.app.PermissionFeature
import com.lingxia.app.PermissionGates
import com.lingxia.app.PermissionManager
import com.lingxia.lxapp.LxApp
import java.util.concurrent.Executors

/** Posts a `RecordStatus` word per change. `start`, `stop` and `interrupt` run on the main thread. */
internal object Microphone {
    // One thread: an input is released before the next one opens.
    private val worker = Executors.newSingleThreadExecutor()
    @Volatile private var active = 0L

    fun start(id: Long) {
        active = id
        val context = Lingxia.applicationContext()
        if (context == null) {
            post(id, "failed")
            return
        }
        if (!context.packageManager.hasSystemFeature(PackageManager.FEATURE_MICROPHONE)) {
            post(id, "missing")
            return
        }
        val permission = Manifest.permission.RECORD_AUDIO
        if (ContextCompat.checkSelfPermission(context, permission) == PackageManager.PERMISSION_GRANTED) {
            PermissionGates.markBlocked(context, permission, false)
            open(id)
            return
        }
        val activity = LxApp.getCurrentActivity() ?: Lingxia.getLastResumedActivity()
        if (activity == null) {
            post(id, "failed")
            return
        }
        PermissionManager.ensurePermissions(
            activity, PermissionFeature.MICROPHONE, arrayOf(permission)
        ) { granted -> if (granted) open(id) else post(id, "denied") }
    }

    private fun open(id: Long) {
        if (active != id) return
        post(id, "opening")
        if (LxAppAudio.beginRecording()) worker.execute { if (active == id) capture(id) }
        else post(id, "interrupted")
    }

    fun stop(id: Long) {
        if (active != id) return
        active = 0L
        LxAppAudio.endRecording()
    }

    fun interrupt() {
        val id = active
        if (id != 0L) post(id, "interrupted")
    }

    private fun post(id: Long, status: String) {
        if (active == id) NativeApi.onCallback(id, true, status)
    }

    @SuppressLint("MissingPermission")
    private fun capture(id: Long) {
        var end = "failed"
        try {
            val mono = AudioFormat.CHANNEL_IN_MONO
            val format = AudioFormat.ENCODING_PCM_16BIT
            val rate = listOf(48000, 44100, 16000).firstOrNull {
                AudioRecord.getMinBufferSize(it, mono, format) > 0
            } ?: return
            val minimum = AudioRecord.getMinBufferSize(rate, mono, format)
            val input = AudioRecord(
                MediaRecorder.AudioSource.MIC, rate, mono, format, maxOf(minimum, 19200)
            )
            try {
                if (active != id) return
                input.startRecording()
                val packet = ByteArray(rate / 10)
                while (active == id && input.recordingState == AudioRecord.RECORDSTATE_RECORDING) {
                    val length = input.read(packet, 0, packet.size)
                    if (length <= 0) break
                    if (Build.VERSION.SDK_INT >= 29 &&
                        input.activeRecordingConfiguration?.isClientSilenced == true) {
                        end = "interrupted"
                        break
                    }
                    val bytes = if (length == packet.size) packet else packet.copyOf(length)
                    if (!NativeApi.onAudioPcm(id, rate, bytes)) break
                }
            } finally {
                input.release()
            }
        } catch (_: SecurityException) {
            end = "denied"
        } catch (_: RuntimeException) {
            // A route can disappear between probing the format and starting the recorder.
        } finally {
            post(id, end)
        }
    }
}
