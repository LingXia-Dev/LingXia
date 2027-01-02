package com.lingxia.view

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.media.MediaCodec
import android.media.MediaFormat
import android.os.Build
import android.os.Handler
import android.os.HandlerThread
import android.util.Log
import android.view.Surface
import org.json.JSONArray
import org.json.JSONObject
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * Hardware MediaCodec (H.264/H.265 -> Surface) + AudioTrack (PCM S16LE / AAC) decoder
 * backing GPU `<video>` pushed streams (`lx-stream://`) on Android.
 *
 * Push and poll calls return a status: the newest output frame's pts in ms (>= 0) since the
 * last status, [STATUS_IDLE], or [STATUS_FAILED] once the decoder failed ([takeError] says why).
 */
internal class GpuStreamFeedDecoder(
    private val surface: Surface,
    private val onVideoSize: (Int, Int) -> Unit,
) {
    private val videoLock = Any()
    private val audioLock = Any()
    private val audioGeneration = AtomicInteger(0)
    private val videoBufferInfo = MediaCodec.BufferInfo()
    private val audioBufferInfo = MediaCodec.BufferInfo()

    private val newestOutputPtsMs = AtomicLong(STATUS_IDLE)
    @Volatile private var pendingError: String? = null

    private var videoThread: HandlerThread? = null
    private var videoHandler: Handler? = null
    private var tailDrainTicks = 0
    private val tailDrain = Runnable { tailDrainTick() }

    private var videoCodec: MediaCodec? = null
    private var videoFailed: Boolean = false
    private var videoMime: String = MediaFormat.MIMETYPE_VIDEO_AVC
    private var videoFormatIsAvcc: Boolean = false
    private var nalLengthSize: Int = 4
    private var vps: ByteArray? = null
    private var sps: ByteArray? = null
    private var pps: ByteArray? = null
    private var awaitingKeyframe: Boolean = true
    private var lastWidth: Int = 0
    private var lastHeight: Int = 0

    private var audioThread: HandlerThread? = null
    private var audioHandler: Handler? = null
    private val audioQueue = ArrayDeque<AudioPacket>()
    private var audioQueuedUs: Long = 0
    private var audioDrainPosted: Boolean = false
    private var audioFailed: Boolean = false

    private var audioTrack: AudioTrack? = null
    private var audioCodec: MediaCodec? = null
    private var audioIsPcm: Boolean = true
    private var aacIsAdts: Boolean = false
    private var audioSampleRate: Int = 0
    private var audioChannels: Int = 0
    private var muted: Boolean = false
    private var volume: Float = 1.0f

    private class AudioPacket(val data: ByteArray, val ptsMs: Long, val durationUs: Long)

    fun configureVideo(configJson: String) = synchronized(videoLock) {
        releaseVideoCodecLocked()
        videoFailed = false
        pendingError = null
        val obj = JSONObject(configJson)
        val codecStr = obj.optString("codec", "h264")
        videoMime = if (codecStr == "h265") {
            MediaFormat.MIMETYPE_VIDEO_HEVC
        } else {
            MediaFormat.MIMETYPE_VIDEO_AVC
        }
        videoFormatIsAvcc = obj.optString("format", "annexb") == "avcc"
        nalLengthSize = obj.optInt("nalLengthSize", 4).coerceIn(1, 4)
        val w = obj.optInt("width", 0)
        val h = obj.optInt("height", 0)
        if (w > 0 && h > 0) {
            lastWidth = w
            lastHeight = h
            onVideoSize(w, h)
        } else {
            lastWidth = 0
            lastHeight = 0
        }

        vps = optBytes(obj, "vps")?.let { stripStartCode(it) }
        sps = optBytes(obj, "sps")?.let { stripStartCode(it) }
        pps = optBytes(obj, "pps")?.let { stripStartCode(it) }
        awaitingKeyframe = true

        if (hasRequiredCsdLocked()) {
            ensureVideoCodecLocked()
        }
    }

    fun configureAudio(configJson: String) = synchronized(audioLock) {
        releaseAudioLocked()
        audioFailed = false
        val gen = audioGeneration.incrementAndGet()
        val obj = JSONObject(configJson)
        audioIsPcm = obj.optString("codec", "pcm_s16le") != "aac"
        aacIsAdts = obj.optBoolean("aacIsAdts", false)
        val asc = optBytes(obj, "audioSpecificConfig")
        val ascInfo = asc?.let { parseAudioSpecificConfig(it) }
        val sampleRate = (optPositiveInt(obj, "sampleRate")
            ?: ascInfo?.first?.takeIf { it > 0 }
            ?: if (audioIsPcm) 8000 else 44100).coerceAtLeast(8000)
        val channels = (optPositiveInt(obj, "channels")
            ?: ascInfo?.second?.takeIf { it > 0 }
            ?: if (audioIsPcm) 1 else 2).coerceIn(1, 8)

        audioTrack = buildAudioTrack(sampleRate, channels)

        val ht = HandlerThread("lingxia-gpu-feed-audio-$gen").apply { start() }
        audioThread = ht
        audioHandler = Handler(ht.looper)

        if (!audioIsPcm) {
            val format = MediaFormat.createAudioFormat(
                MediaFormat.MIMETYPE_AUDIO_AAC,
                sampleRate,
                channels,
            )
            if (aacIsAdts) {
                format.setInteger(MediaFormat.KEY_IS_ADTS, 1)
            }
            // Raw AAC cannot be decoded without csd-0; assume AAC-LC when the provider sent none.
            val csd = asc ?: if (aacIsAdts) null else aacLcConfig(sampleRate, channels)
            csd?.let { format.setByteBuffer("csd-0", ByteBuffer.wrap(it)) }
            val codec = MediaCodec.createDecoderByType(MediaFormat.MIMETYPE_AUDIO_AAC)
            try {
                codec.configure(format, null, null, 0)
                codec.start()
            } catch (t: Throwable) {
                try { codec.release() } catch (_: Throwable) {}
                throw t
            }
            audioCodec = codec
        }
    }

    fun pushVideo(data: ByteArray, dtsMs: Long, ptsMs: Long, keyframe: Boolean): Long {
        synchronized(videoLock) {
            pushVideoLocked(data, ptsMs, keyframe)
        }
        return takeStatus()
    }

    private fun pushVideoLocked(data: ByteArray, ptsMs: Long, keyframe: Boolean) {
        if (data.isEmpty() || videoFailed) return
        val nals = if (videoFormatIsAvcc) splitAvcc(data, nalLengthSize) else splitAnnexB(data)
        if (nals.isEmpty()) return

        var csdChanged = false
        var isIdr = keyframe
        val slicePayload = ByteArrayOutputStream(data.size + 16)

        for (nal in nals) {
            if (nal.isEmpty()) continue
            if (videoMime == MediaFormat.MIMETYPE_VIDEO_AVC) {
                when (nal[0].toInt() and 0x1F) {
                    7 -> {
                        if (!nal.contentEquals(sps)) {
                            sps = nal
                            csdChanged = true
                        }
                        continue
                    }
                    8 -> {
                        if (!nal.contentEquals(pps)) {
                            pps = nal
                            csdChanged = true
                        }
                        continue
                    }
                    5 -> isIdr = true
                }
            } else {
                when ((nal[0].toInt() ushr 1) and 0x3F) {
                    32 -> {
                        if (!nal.contentEquals(vps)) {
                            vps = nal
                            csdChanged = true
                        }
                        continue
                    }
                    33 -> {
                        if (!nal.contentEquals(sps)) {
                            sps = nal
                            csdChanged = true
                        }
                        continue
                    }
                    34 -> {
                        if (!nal.contentEquals(pps)) {
                            pps = nal
                            csdChanged = true
                        }
                        continue
                    }
                    in 19..21 -> isIdr = true
                }
            }
            slicePayload.write(0)
            slicePayload.write(0)
            slicePayload.write(0)
            slicePayload.write(1)
            slicePayload.write(nal, 0, nal.size)
        }

        if (csdChanged) {
            releaseVideoCodecLocked()
            awaitingKeyframe = true
        }
        val annexB = slicePayload.toByteArray()
        if (annexB.isEmpty()) return
        if (awaitingKeyframe && !isIdr) return

        if (videoCodec == null) {
            if (!hasRequiredCsdLocked()) return
            try {
                ensureVideoCodecLocked()
            } catch (t: Throwable) {
                failVideoLocked(t)
                return
            }
        }
        val codec = videoCodec ?: return

        try {
            val inputIndex = codec.dequeueInputBuffer(10_000)
            if (inputIndex >= 0) {
                val inputBuf = codec.getInputBuffer(inputIndex)
                    ?: throw IllegalStateException("no input buffer at $inputIndex")
                if (annexB.size > inputBuf.capacity()) {
                    // Flushing returns the dequeued buffer without feeding a truncated access unit.
                    codec.flush()
                    awaitingKeyframe = true
                    return
                }
                inputBuf.clear()
                inputBuf.put(annexB)
                val flags = if (isIdr) MediaCodec.BUFFER_FLAG_KEY_FRAME else 0
                codec.queueInputBuffer(inputIndex, 0, annexB.size, ptsMs * 1000L, flags)
                awaitingKeyframe = false
            }
            drainVideoOutputLocked(codec)
        } catch (t: RuntimeException) {
            failVideoLocked(t)
            return
        }
        scheduleTailDrainLocked()
    }

    fun pushAudio(data: ByteArray, dtsMs: Long, ptsMs: Long): Long {
        if (data.isNotEmpty()) {
            synchronized(audioLock) {
                enqueueAudioLocked(data, ptsMs)
            }
        }
        return takeStatus()
    }

    /** The newest output frame's pts since the last status, or why the decoder failed. */
    fun takeStatus(): Long {
        if (pendingError != null) return STATUS_FAILED
        return newestOutputPtsMs.getAndSet(STATUS_IDLE)
    }

    fun takeError(): String? {
        val error = pendingError
        pendingError = null
        return error
    }

    fun resetStream(hard: Boolean) {
        synchronized(videoLock) {
            awaitingKeyframe = true
            pendingError = null
            newestOutputPtsMs.set(STATUS_IDLE)
            if (videoFailed) {
                videoFailed = false
            } else {
                try {
                    videoCodec?.flush()
                } catch (_: Throwable) {
                    if (hard) releaseVideoCodecLocked()
                }
            }
        }
        flushAudio()
        synchronized(audioLock) {
            audioFailed = false
        }
    }

    /** Drops queued and buffered audio so nothing plays on after the stream stops. */
    fun flushAudio() {
        synchronized(audioLock) {
            clearAudioQueueLocked()
            try {
                audioCodec?.flush()
                audioTrack?.pause()
                audioTrack?.flush()
                audioTrack?.play()
            } catch (_: Throwable) {
            }
        }
    }

    fun setMuted(muted: Boolean) = synchronized(audioLock) {
        this.muted = muted
        audioTrack?.setVolume(if (muted) 0f else volume)
    }

    fun setVolume(volume: Float) = synchronized(audioLock) {
        this.volume = volume.coerceIn(0f, 1f)
        audioTrack?.setVolume(if (muted) 0f else this.volume)
    }

    fun stop() {
        synchronized(videoLock) {
            releaseVideoCodecLocked()
            videoThread?.quitSafely()
            videoThread = null
            videoHandler = null
        }
        synchronized(audioLock) {
            releaseAudioLocked()
        }
    }

    private fun recordError(message: String) {
        if (pendingError == null) pendingError = message
    }

    private fun failVideoLocked(t: Throwable) {
        Log.w(TAG, "video decoder failed", t)
        releaseVideoCodecLocked()
        videoFailed = true
        recordError("video decoder failed: ${t.message ?: t.javaClass.simpleName}")
    }

    private fun failAudioLocked(t: Throwable) {
        Log.w(TAG, "audio decoder failed", t)
        clearAudioQueueLocked()
        audioCodec?.let {
            try { it.stop() } catch (_: Throwable) {}
            try { it.release() } catch (_: Throwable) {}
        }
        audioCodec = null
        audioFailed = true
        recordError("audio decoder failed: ${t.message ?: t.javaClass.simpleName}")
    }

    private fun hasRequiredCsdLocked(): Boolean =
        if (videoMime == MediaFormat.MIMETYPE_VIDEO_AVC) {
            sps != null && pps != null
        } else {
            vps != null && sps != null && pps != null
        }

    private fun ensureVideoCodecLocked() {
        if (videoCodec != null) return
        val initW = if (lastWidth > 0) lastWidth else 1280
        val initH = if (lastHeight > 0) lastHeight else 720
        val format = MediaFormat.createVideoFormat(videoMime, initW, initH)
        if (videoMime == MediaFormat.MIMETYPE_VIDEO_AVC) {
            sps?.let { format.setByteBuffer("csd-0", ByteBuffer.wrap(withStartCode(it))) }
            pps?.let { format.setByteBuffer("csd-1", ByteBuffer.wrap(withStartCode(it))) }
        } else {
            val combined = concatStartCoded(listOfNotNull(vps, sps, pps))
            if (combined.isNotEmpty()) {
                format.setByteBuffer("csd-0", ByteBuffer.wrap(combined))
            }
        }
        try {
            val codec = MediaCodec.createDecoderByType(videoMime)
            videoCodec = codec
            codec.configure(format, surface, null, 0)
            codec.start()
        } catch (t: Throwable) {
            Log.w(TAG, "ensureVideoCodec failed: ${t.message}")
            releaseVideoCodecLocked()
            throw t
        }
        if (videoHandler == null) {
            val ht = HandlerThread("lingxia-gpu-feed-video").apply { start() }
            videoThread = ht
            videoHandler = Handler(ht.looper)
        }
    }

    /** Keeps draining for a moment after the last push so the final frames before a pause or end show. */
    private fun scheduleTailDrainLocked() {
        val handler = videoHandler ?: return
        if (tailDrainTicks == 0) handler.postDelayed(tailDrain, TAIL_DRAIN_INTERVAL_MS)
        tailDrainTicks = TAIL_DRAIN_TICKS
    }

    private fun tailDrainTick() {
        synchronized(videoLock) {
            val codec = videoCodec
            if (codec == null || videoFailed) {
                tailDrainTicks = 0
                return
            }
            try {
                drainVideoOutputLocked(codec)
            } catch (t: RuntimeException) {
                tailDrainTicks = 0
                failVideoLocked(t)
                return
            }
            tailDrainTicks--
            if (tailDrainTicks > 0) {
                videoHandler?.postDelayed(tailDrain, TAIL_DRAIN_INTERVAL_MS)
            }
        }
    }

    private fun drainVideoOutputLocked(codec: MediaCodec) {
        while (true) {
            val outIndex = codec.dequeueOutputBuffer(videoBufferInfo, 0)
            when {
                outIndex >= 0 -> {
                    if (lastWidth == 0 || lastHeight == 0) {
                        updateSizeFromFormat(codec.outputFormat)
                    }
                    val ptsMs = (videoBufferInfo.presentationTimeUs / 1000L).coerceAtLeast(0L)
                    codec.releaseOutputBuffer(outIndex, true)
                    newestOutputPtsMs.set(ptsMs)
                }
                outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    updateSizeFromFormat(codec.outputFormat)
                }
                else -> break
            }
        }
    }

    private fun updateSizeFromFormat(fmt: MediaFormat) {
        val (w, h) = pictureSize(fmt)
        if (w > 0 && h > 0 && (w != lastWidth || h != lastHeight)) {
            lastWidth = w
            lastHeight = h
            onVideoSize(w, h)
        }
    }

    private fun releaseVideoCodecLocked() {
        videoHandler?.removeCallbacks(tailDrain)
        tailDrainTicks = 0
        videoCodec?.let {
            try { it.stop() } catch (_: Throwable) {}
            try { it.release() } catch (_: Throwable) {}
        }
        videoCodec = null
    }

    private fun enqueueAudioLocked(data: ByteArray, ptsMs: Long) {
        val handler = audioHandler ?: return
        if (audioFailed) return
        // JNI hands over a fresh array per call, so the packet is kept without copying.
        val packet = AudioPacket(data, ptsMs, audioPacketDurationUsLocked(data.size))
        audioQueue.addLast(packet)
        audioQueuedUs += packet.durationUs
        while (audioQueuedUs > MAX_AUDIO_BACKLOG_US && audioQueue.size > 1) {
            audioQueuedUs -= audioQueue.removeFirst().durationUs
        }
        if (!audioDrainPosted) {
            audioDrainPosted = true
            val gen = audioGeneration.get()
            handler.post { drainAudioQueue(gen) }
        }
    }

    private fun audioPacketDurationUsLocked(bytes: Int): Long {
        val rate = audioSampleRate.coerceAtLeast(1)
        return if (audioIsPcm) {
            bytes * 1_000_000L / (rate.toLong() * audioChannels.coerceAtLeast(1) * 2L)
        } else {
            AAC_FRAME_SAMPLES * 1_000_000L / rate
        }
    }

    private fun clearAudioQueueLocked() {
        audioGeneration.incrementAndGet()
        audioHandler?.removeCallbacksAndMessages(null)
        audioQueue.clear()
        audioQueuedUs = 0
        audioDrainPosted = false
    }

    private fun drainAudioQueue(gen: Int) {
        while (true) {
            val packet = synchronized(audioLock) {
                if (audioGeneration.get() != gen) return
                val next = audioQueue.removeFirstOrNull()
                if (next == null) {
                    audioDrainPosted = false
                    return
                }
                audioQueuedUs -= next.durationUs
                next
            }
            playAudioPacket(packet, gen)
        }
    }

    private fun playAudioPacket(packet: AudioPacket, gen: Int) {
        val pcmChunks = ArrayList<ByteArray>(2)
        val track = synchronized(audioLock) {
            if (audioGeneration.get() != gen) return
            if (audioIsPcm) {
                pcmChunks.add(packet.data)
            } else {
                val codec = audioCodec ?: return
                try {
                    decodeAacLocked(codec, packet, pcmChunks)
                } catch (t: RuntimeException) {
                    failAudioLocked(t)
                    return
                }
            }
            audioTrack
        } ?: return
        // Never hold audioLock during AudioTrack writes so stop()/close()/setMuted() never deadlock.
        for (pcm in pcmChunks) {
            if (audioGeneration.get() != gen) break
            writePcmNonBlocking(track, pcm, gen)
        }
    }

    private fun decodeAacLocked(codec: MediaCodec, packet: AudioPacket, out: MutableList<ByteArray>) {
        val inputIndex = codec.dequeueInputBuffer(5_000)
        if (inputIndex >= 0) {
            val inputBuf = codec.getInputBuffer(inputIndex)
                ?: throw IllegalStateException("no input buffer at $inputIndex")
            if (packet.data.size <= inputBuf.capacity()) {
                inputBuf.clear()
                inputBuf.put(packet.data)
                codec.queueInputBuffer(inputIndex, 0, packet.data.size, packet.ptsMs * 1000L, 0)
            } else {
                codec.flush()
            }
        }
        while (true) {
            val outIndex = codec.dequeueOutputBuffer(audioBufferInfo, 0)
            when {
                outIndex >= 0 -> {
                    val outBuf = codec.getOutputBuffer(outIndex)
                    if (outBuf != null && audioBufferInfo.size > 0) {
                        val pcm = ByteArray(audioBufferInfo.size)
                        outBuf.position(audioBufferInfo.offset)
                        outBuf.get(pcm, 0, audioBufferInfo.size)
                        out.add(pcm)
                    }
                    codec.releaseOutputBuffer(outIndex, false)
                }
                outIndex == MediaCodec.INFO_OUTPUT_FORMAT_CHANGED -> {
                    val fmt = codec.outputFormat
                    val rate = if (fmt.containsKey(MediaFormat.KEY_SAMPLE_RATE)) {
                        fmt.getInteger(MediaFormat.KEY_SAMPLE_RATE)
                    } else {
                        0
                    }
                    val channels = if (fmt.containsKey(MediaFormat.KEY_CHANNEL_COUNT)) {
                        fmt.getInteger(MediaFormat.KEY_CHANNEL_COUNT)
                    } else {
                        0
                    }
                    if (rate > 0 && channels > 0 &&
                        (rate != audioSampleRate || channels != audioChannels)
                    ) {
                        // Earlier chunks were decoded for the old layout; they would play garbled.
                        out.clear()
                        replaceAudioTrackLocked(rate, channels)
                    }
                }
                else -> break
            }
        }
    }

    private fun buildAudioTrack(sampleRate: Int, channels: Int): AudioTrack {
        val channelMask = channelMaskFor(channels)
        val minBuf = AudioTrack.getMinBufferSize(
            sampleRate,
            channelMask,
            AudioFormat.ENCODING_PCM_16BIT,
        ).coerceAtLeast(4096)
        val track = AudioTrack.Builder()
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MOVIE)
                    .build()
            )
            .setAudioFormat(
                AudioFormat.Builder()
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setSampleRate(sampleRate)
                    .setChannelMask(channelMask)
                    .build()
            )
            .setTransferMode(AudioTrack.MODE_STREAM)
            .setBufferSizeInBytes(minBuf * 4)
            .build()
        track.setVolume(if (muted) 0f else volume)
        track.play()
        audioSampleRate = sampleRate
        audioChannels = channels
        return track
    }

    private fun replaceAudioTrackLocked(sampleRate: Int, channels: Int) {
        audioTrack?.let { releaseTrack(it) }
        audioTrack = null
        audioTrack = buildAudioTrack(sampleRate, channels)
    }

    private fun writePcmNonBlocking(track: AudioTrack, pcm: ByteArray, expectedGen: Int) {
        var offset = 0
        var stalls = 0
        while (offset < pcm.size && audioGeneration.get() == expectedGen) {
            val written = try {
                track.write(pcm, offset, pcm.size - offset, AudioTrack.WRITE_NON_BLOCKING)
            } catch (_: Throwable) {
                break
            }
            when {
                written > 0 -> {
                    offset += written
                    stalls = 0
                }
                written == 0 -> {
                    stalls++
                    if (stalls > 40) break
                    try { Thread.sleep(4) } catch (_: InterruptedException) { break }
                }
                else -> break
            }
        }
    }

    private fun releaseAudioLocked() {
        clearAudioQueueLocked()
        audioHandler = null
        audioThread?.quitSafely()
        audioThread = null
        audioCodec?.let {
            try { it.stop() } catch (_: Throwable) {}
            try { it.release() } catch (_: Throwable) {}
        }
        audioCodec = null
        audioTrack?.let { releaseTrack(it) }
        audioTrack = null
    }

    companion object {
        private const val TAG = "LingXia.GpuStream"

        /**
         * The picture a decoder's output [format] shows: its crop, where it names one. Width and
         * height alone are the buffer's, which some decoders round up to whole macroblocks.
         */
        internal fun pictureSize(format: MediaFormat): Pair<Int, Int> {
            fun int(key: String) = if (format.containsKey(key)) format.getInteger(key) else null
            fun side(first: String, last: String, whole: String): Int {
                val from = int(first)
                val to = int(last)
                return if (from != null && to != null && to >= from) to - from + 1 else int(whole) ?: 0
            }
            return side("crop-left", "crop-right", MediaFormat.KEY_WIDTH) to
                side("crop-top", "crop-bottom", MediaFormat.KEY_HEIGHT)
        }

        const val STATUS_IDLE = -1L
        const val STATUS_FAILED = -2L

        private const val MAX_AUDIO_BACKLOG_US = 500_000L
        private const val AAC_FRAME_SAMPLES = 1024L
        private const val TAIL_DRAIN_INTERVAL_MS = 10L
        private const val TAIL_DRAIN_TICKS = 30

        private val AAC_SAMPLE_RATES = intArrayOf(
            96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
        )

        private fun releaseTrack(track: AudioTrack) {
            try { track.pause() } catch (_: Throwable) {}
            try { track.flush() } catch (_: Throwable) {}
            try { track.stop() } catch (_: Throwable) {}
            try { track.release() } catch (_: Throwable) {}
        }

        private fun channelMaskFor(channels: Int): Int = when (channels) {
            1 -> AudioFormat.CHANNEL_OUT_MONO
            4 -> AudioFormat.CHANNEL_OUT_QUAD
            6 -> AudioFormat.CHANNEL_OUT_5POINT1
            8 -> if (Build.VERSION.SDK_INT >= 23) AudioFormat.CHANNEL_OUT_7POINT1_SURROUND else AudioFormat.CHANNEL_OUT_STEREO
            else -> AudioFormat.CHANNEL_OUT_STEREO
        }

        private fun optPositiveInt(obj: JSONObject, key: String): Int? =
            if (obj.isNull(key)) null else obj.optInt(key, 0).takeIf { it > 0 }

        /** Sample rate and channel count from an AudioSpecificConfig; 0 where it leaves one out. */
        private fun parseAudioSpecificConfig(asc: ByteArray): Pair<Int, Int>? {
            var bit = 0
            fun read(n: Int): Int {
                var v = 0
                repeat(n) {
                    val b = asc[bit ushr 3].toInt() ushr (7 - (bit and 7))
                    v = (v shl 1) or (b and 1)
                    bit++
                }
                return v
            }
            return try {
                if (read(5) == 31) read(6)
                val freqIndex = read(4)
                val rate = if (freqIndex == 15) read(24) else AAC_SAMPLE_RATES.getOrElse(freqIndex) { 0 }
                rate to read(4)
            } catch (_: IndexOutOfBoundsException) {
                null
            }
        }

        /** An AAC-LC AudioSpecificConfig for `sampleRate` and `channels`. */
        private fun aacLcConfig(sampleRate: Int, channels: Int): ByteArray {
            val index = AAC_SAMPLE_RATES.indexOf(sampleRate)
            return if (index >= 0) {
                val v = (2 shl 11) or (index shl 7) or (channels shl 3)
                byteArrayOf((v ushr 8).toByte(), v.toByte())
            } else {
                val v = (2L shl 35) or (15L shl 31) or (sampleRate.toLong() shl 7) or
                    (channels.toLong() shl 3)
                ByteArray(5) { i -> (v ushr (8 * (4 - i))).toByte() }
            }
        }

        private fun optBytes(obj: JSONObject, key: String): ByteArray? {
            val arr: JSONArray = obj.optJSONArray(key) ?: return null
            if (arr.length() == 0) return null
            return ByteArray(arr.length()) { i -> (arr.optInt(i) and 0xFF).toByte() }
        }

        private fun stripStartCode(nal: ByteArray): ByteArray {
            if (nal.size >= 4 && nal[0].toInt() == 0 && nal[1].toInt() == 0 &&
                nal[2].toInt() == 0 && nal[3].toInt() == 1
            ) {
                return nal.copyOfRange(4, nal.size)
            }
            if (nal.size >= 3 && nal[0].toInt() == 0 && nal[1].toInt() == 0 && nal[2].toInt() == 1) {
                return nal.copyOfRange(3, nal.size)
            }
            return nal
        }

        private fun withStartCode(nal: ByteArray): ByteArray {
            val raw = stripStartCode(nal)
            val out = ByteArray(raw.size + 4)
            out[3] = 1
            System.arraycopy(raw, 0, out, 4, raw.size)
            return out
        }

        private fun concatStartCoded(nals: List<ByteArray>): ByteArray {
            val parts = nals.map { withStartCode(it) }
            val total = parts.sumOf { it.size }
            val out = ByteArray(total)
            var pos = 0
            for (p in parts) {
                System.arraycopy(p, 0, out, pos, p.size)
                pos += p.size
            }
            return out
        }

        private fun splitAnnexB(data: ByteArray): List<ByteArray> {
            val result = ArrayList<ByteArray>()
            var i = 0
            val len = data.size
            var nalStart = -1
            while (i + 2 < len) {
                val scLen = if (data[i].toInt() == 0 && data[i + 1].toInt() == 0) {
                    if (data[i + 2].toInt() == 1) 3
                    else if (i + 3 < len && data[i + 2].toInt() == 0 && data[i + 3].toInt() == 1) 4
                    else 0
                } else 0
                if (scLen > 0) {
                    if (nalStart in 0 until i) {
                        result.add(data.copyOfRange(nalStart, i))
                    }
                    i += scLen
                    nalStart = i
                } else {
                    i++
                }
            }
            if (nalStart in 0 until len) {
                result.add(data.copyOfRange(nalStart, len))
            } else if (nalStart < 0 && data.isNotEmpty()) {
                result.add(data)
            }
            return result
        }

        /** Splits length-prefixed NAL units; a packet with any malformed length is dropped whole. */
        private fun splitAvcc(data: ByteArray, lenSize: Int): List<ByteArray> {
            val result = ArrayList<ByteArray>()
            var pos = 0
            while (pos + lenSize <= data.size) {
                var nalLen = 0L
                for (i in 0 until lenSize) {
                    nalLen = (nalLen shl 8) or (data[pos + i].toLong() and 0xFF)
                }
                pos += lenSize
                if (nalLen <= 0L || pos + nalLen > data.size) return emptyList()
                result.add(data.copyOfRange(pos, pos + nalLen.toInt()))
                pos += nalLen.toInt()
            }
            return result
        }
    }
}
