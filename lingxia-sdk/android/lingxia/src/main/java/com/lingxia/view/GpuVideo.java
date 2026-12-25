package com.lingxia.view;

import android.app.Application;
import android.content.Context;
import android.graphics.SurfaceTexture;
import android.net.Uri;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.view.Surface;
import androidx.media3.common.C;
import androidx.media3.common.MediaItem;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.PlaybackParameters;
import androidx.media3.common.Player;
import androidx.media3.common.Timeline;
import androidx.media3.common.Tracks;
import androidx.media3.common.VideoSize;
import androidx.media3.exoplayer.ExoPlaybackException;
import androidx.media3.exoplayer.ExoPlayer;
import java.io.File;

/**
 * One video the GPU renderer draws: ExoPlayer decodes into a detached SurfaceTexture that the
 * render thread attaches to its GL context and latches with {@link #update}. Rust calls every
 * method; only {@link #attach} and {@link #update} must run on the render thread.
 *
 * <p>On the CPU renderer a player is a layer instead ({@link #openLayer}): ExoPlayer renders into
 * a SurfaceView {@link GpuVideoLayer} places under the page, which clears the picture's box.
 */
final class GpuVideo implements SurfaceTexture.OnFrameAvailableListener {
    private static final String TAG = "LingXia.UI";
    private static HandlerThread thread;

    private static final java.util.concurrent.ConcurrentHashMap<String, GpuVideo> WEB_SINKS =
        new java.util.concurrent.ConcurrentHashMap<>();
    private static final java.util.concurrent.ConcurrentHashMap<Long, GpuVideo> LAYERS =
        new java.util.concurrent.ConcurrentHashMap<>();

    private final Handler handler;
    private final String webKey;
    /** The layer's id on the CPU renderer; 0 for a texture player. */
    private final long layer;
    /** A texture player's only: the layer route runs on systems without SurfaceTexture(boolean). */
    private final SurfaceTexture texture;
    private final Surface surface;
    /** A layer player's picture as shown (pixel aspect applied), and whether a frame is on it. */
    private volatile int pictureWidth;
    private volatile int pictureHeight;
    private volatile boolean rendered;
    /** Decoder restarts since the last picture: see {@link #lostToSurface}. */
    private int restarts;
    private static final int MAX_RESTARTS = 3;
    private final float[] matrix = new float[16];
    private ExoPlayer player;
    private final Object feedLock = new Object();
    private volatile GpuStreamFeedDecoder feedDecoder;
    private volatile boolean available;
    private volatile int width;
    private volatile int height;
    private boolean attached;
    /** The transport as the handler thread last saw it, so Rust reads it from any thread. */
    private volatile double[] snapshot = {0, -1, 1, 0, 0, 0, 1, 1, 0, 0, 0, 1};
    private volatile String error;
    /** Seeks asked, on the caller's thread; handed to the player and landed, on the handler. */
    private final java.util.concurrent.atomic.AtomicInteger seeksAsked = new java.util.concurrent.atomic.AtomicInteger();
    private int seeksSent;
    private volatile int seeksLanded;
    private boolean ended;
    private boolean muted;
    private float volume = 1f;
    /** The pinned rendition's height, 0 for adaptive; and the picture's box in device pixels. */
    private int pinned;
    private int viewWidth;
    private int viewHeight;
    /** An adaptive stream's video heights, highest first, as "720p,360p". */
    private volatile String qualities = "";
    private static final long SAMPLE_MS = 100;
    /** Frame 0 as RGBA rows, decoded while the player prepares; null until then or with none. */
    private volatile java.nio.ByteBuffer poster;
    private volatile int posterWidth;
    private volatile int posterHeight;
    private volatile boolean closed;
    /**
     * A web view's picture is queued and not yet latched; while it is, a capture waits. The
     * queue drops nothing, so another draw would block the main thread until the renderer
     * latched, which it does only for a drawn frame: a page not yet presented never would.
     */
    private volatile boolean webQueued;
    private volatile boolean webMissed;
    /** The frame queued last went into buffers made before a resize: dropped at the latch. */
    private volatile boolean webStale;
    private boolean webResized;
    private volatile java.util.concurrent.Future<?> posterTask;
    private static java.util.concurrent.ExecutorService posters;

    static GpuVideo open(String source) {
        return new GpuVideo(source);
    }

    /** The captures of the embedded web view with player key {@code webKey}. */
    static GpuVideo openWeb(String webKey) {
        return new GpuVideo(webKey, true);
    }

    static GpuVideo openFeed() {
        return new GpuVideo();
    }

    private GpuVideo() {
        this.webKey = null;
        this.layer = 0;
        this.texture = detachedTexture();
        this.surface = new Surface(texture);
        this.handler = handler();
        texture.setOnFrameAvailableListener(this, handler);
        this.feedDecoder = new GpuStreamFeedDecoder(this.surface, (w, h) -> {
            this.width = w;
            this.height = h;
            return kotlin.Unit.INSTANCE;
        });
    }

    void configureFeedVideo(String configJson) {
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.configureVideo(configJson);
        }
    }

    void configureFeedAudio(String configJson) {
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.configureAudio(configJson);
        }
    }

    /** A feed status: see {@link GpuStreamFeedDecoder#takeStatus}. */
    long pushFeedVideo(byte[] data, long dtsMs, long ptsMs, boolean keyframe) {
        synchronized (feedLock) {
            if (closed || feedDecoder == null) return GpuStreamFeedDecoder.STATUS_IDLE;
            return feedDecoder.pushVideo(data, dtsMs, ptsMs, keyframe);
        }
    }

    long pushFeedAudio(byte[] data, long dtsMs, long ptsMs) {
        synchronized (feedLock) {
            if (closed || feedDecoder == null) return GpuStreamFeedDecoder.STATUS_IDLE;
            return feedDecoder.pushAudio(data, dtsMs, ptsMs);
        }
    }

    // Lock-free: the render thread polls this and must not wait behind a push.
    long takeFeedStatus() {
        GpuStreamFeedDecoder decoder = feedDecoder;
        return closed || decoder == null ? GpuStreamFeedDecoder.STATUS_IDLE : decoder.takeStatus();
    }

    String takeFeedError() {
        GpuStreamFeedDecoder decoder = feedDecoder;
        return decoder == null ? null : decoder.takeError();
    }

    void flushFeedAudio() {
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.flushAudio();
        }
    }

    void resetFeed(boolean hard) {
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.resetStream(hard);
        }
    }

    void setFeedMuted(boolean muted) {
        this.muted = muted;
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.setMuted(muted);
        }
    }

    void setFeedVolume(float volume) {
        this.volume = volume;
        synchronized (feedLock) {
            if (!closed && feedDecoder != null) feedDecoder.setVolume(volume);
        }
    }

    void stopFeed() {
        synchronized (feedLock) {
            if (feedDecoder != null) feedDecoder.stop();
        }
    }

    static GpuVideo webSink(String key) {
        return key == null ? null : WEB_SINKS.get(key);
    }

    private static void recaptureWeb(String key) {
        com.lingxia.lxapp.WebViewModule module = com.lingxia.lxapp.WebViews.module();
        if (module != null) module.recaptureGpuWeb(key);
    }

    /** A player for the CPU renderer, shown on its own layer under the page. */
    static GpuVideo openLayer(String source, long layer) {
        return new GpuVideo(source, layer);
    }

    static GpuVideo layer(long layer) {
        return LAYERS.get(layer);
    }

    private static SurfaceTexture detachedTexture() {
        return new SurfaceTexture(false);
    }

    private static synchronized Handler handler() {
        if (thread == null) {
            thread = new HandlerThread("lingxia-video");
            thread.start();
        }
        return new Handler(thread.getLooper());
    }

    private GpuVideo(String webKey, boolean webview) {
        this.webKey = webKey;
        this.layer = 0;
        this.texture = detachedTexture();
        this.surface = new Surface(texture);
        this.handler = handler();
        texture.setOnFrameAvailableListener(this, handler);
        snapshot = new double[] {0, -1, 0, 0, 0, 0, 1, 1, 0, 0, 1, 1};
        WEB_SINKS.put(webKey, this);
        recaptureWeb(webKey);
    }

    private GpuVideo(String source) {
        this(source, 0);
    }

    private GpuVideo(String source, long layer) {
        this.webKey = null;
        this.layer = layer;
        this.texture = layer == 0 ? detachedTexture() : null;
        this.surface = texture != null ? new Surface(texture) : null;
        handler = handler();
        if (texture != null) {
            texture.setOnFrameAvailableListener(this, handler);
        }
        Context context = application();
        Uri uri = resolve(context, source);
        if (layer == 0) {
            decodePoster(context, uri);
        } else {
            LAYERS.put(layer, this);
        }
        handler.post(() -> {
            // Built on the handler thread, which becomes the player's application thread.
            player = new ExoPlayer.Builder(context).build();
            if (surface != null) {
                player.setVideoSurface(surface);
            }
            player.addListener(new Player.Listener() {
                @Override
                public void onVideoSizeChanged(VideoSize size) {
                    width = size.width;
                    height = size.height;
                    float aspect = size.pixelWidthHeightRatio > 0 ? size.pixelWidthHeightRatio : 1f;
                    pictureWidth = Math.round(size.width * aspect);
                    pictureHeight = size.height;
                    Log.i(TAG, "GpuVideo: playing " + width + "x" + height + " in a viewport of " + viewWidth + "x" + viewHeight);
                }

                @Override
                public void onRenderedFirstFrame() {
                    rendered = true;
                    restarts = 0;
                }

                @Override
                public void onPlaybackStateChanged(int state) {
                    if (state == Player.STATE_ENDED && player != null) {
                        ended = true;
                        player.setPlayWhenReady(false);
                    }
                    sample();
                }

                @Override
                public void onTracksChanged(Tracks tracks) {
                    java.util.TreeSet<Integer> heights = new java.util.TreeSet<>(java.util.Collections.reverseOrder());
                    for (Tracks.Group group : tracks.getGroups()) {
                        if (group.getType() != C.TRACK_TYPE_VIDEO || !group.isAdaptiveSupported()) {
                            continue;
                        }
                        for (int i = 0; i < group.length; i++) {
                            int height = group.getTrackFormat(i).height;
                            if (height > 0 && group.isTrackSupported(i)) {
                                heights.add(height);
                            }
                        }
                    }
                    StringBuilder text = new StringBuilder();
                    for (int height : heights) {
                        text.append(text.length() == 0 ? "" : ",").append(height).append('p');
                    }
                    qualities = text.toString();
                }

                @Override
                public void onPlayerError(PlaybackException failure) {
                    if (layer != 0 && restarts < MAX_RESTARTS && lostToSurface(failure)) {
                        restarts++;
                        Log.w(TAG, "GpuVideo: decoder restarts after a surface change, " + restarts + " of " + MAX_RESTARTS);
                        // Goes on from where it was, on the surface it has by now.
                        player.prepare();
                        return;
                    }
                    error = code(failure) + ": " + failure.getMessage();
                    sample();
                }
            });
            player.setMediaItem(MediaItem.fromUri(uri));
            player.prepare();
            sampleLoop();
        });
    }

    /** play, pause, seek (seconds), muted and loop (0/1), volume, rate; in order on the handler. */
    void command(String op, double value) {
        int seek = op.equals("seek") ? seeksAsked.incrementAndGet() : 0;
        handler.post(() -> {
            if (player == null) {
                return;
            }
            if (op.equals("play")) {
                setPlaying(true);
            } else if (op.equals("pause")) {
                setPlaying(false);
            } else if (op.equals("seek")) {
                ended = false;
                player.seekTo((long) (value * 1000));
                seeksSent = seek;
            } else if (op.equals("muted")) {
                muted = value != 0;
                player.setVolume(muted ? 0f : volume);
            } else if (op.equals("volume")) {
                volume = (float) value;
                player.setVolume(muted ? 0f : volume);
            } else if (op.equals("quality")) {
                pinHeight((int) value);
            } else if (op.equals("loop")) {
                player.setRepeatMode(value != 0 ? Player.REPEAT_MODE_ONE : Player.REPEAT_MODE_OFF);
            } else if (op.equals("rate")) {
                player.setPlaybackParameters(new PlaybackParameters((float) value));
            }
            sample();
        });
    }

    /** Pins the video rendition of this height; 0 gives adaptive selection back. Needs no tracks yet. */
    private void pinHeight(int height) {
        pinned = height;
        selectVideoSize();
    }

    /** The picture's box in device pixels: adaptive selection climbs no higher than fills it. */
    void viewport(int width, int height) {
        handler.post(() -> {
            if (player == null || (width == viewWidth && height == viewHeight)) {
                return;
            }
            viewWidth = width;
            viewHeight = height;
            if (pinned == 0) {
                selectVideoSize();
            }
        });
    }

    private void selectVideoSize() {
        androidx.media3.common.TrackSelectionParameters.Builder params =
            player.getTrackSelectionParameters().buildUpon().clearOverridesOfType(C.TRACK_TYPE_VIDEO);
        if (pinned > 0) {
            params.setMinVideoSize(0, pinned).setMaxVideoSize(Integer.MAX_VALUE, pinned)
                .clearViewportSizeConstraints();
        } else {
            params.clearVideoSizeConstraints().setMinVideoSize(0, 0);
            // The smallest track at least this large stays allowed, so the picture never upscales.
            if (viewWidth > 0 && viewHeight > 0) {
                params.setViewportSize(viewWidth, viewHeight, false);
            }
        }
        player.setTrackSelectionParameters(params.build());
    }

    String qualities() {
        return qualities;
    }

    private void setPlaying(boolean playing) {
        if (playing && ended) {
            ended = false;
            player.seekTo(0);
        }
        player.setPlayWhenReady(playing);
        sample();
    }

    /** currentTime, duration (-1 unknown, +∞ live), paused, ended, buffering, buffered, rate, volume, muted, seeking, ready, seekable (-1 unknown). */
    double[] status() {
        // Read before the sample, which is written first: a seek that is over shows its place.
        boolean seeking = seeksAsked.get() != seeksLanded;
        double[] now = snapshot.clone();
        now[9] = seeking ? 1 : 0;
        return now;
    }

    String error() {
        return error;
    }

    private void sampleLoop() {
        if (player == null) {
            return;
        }
        sample();
        handler.postDelayed(this::sampleLoop, SAMPLE_MS);
    }

    static double durationSeconds(long duration, boolean live, boolean dynamic) {
        // A moving window has a length. Once it stops moving the live flag can stay set.
        if (live && (dynamic || duration == C.TIME_UNSET)) {
            return Double.POSITIVE_INFINITY;
        }
        return duration == C.TIME_UNSET ? -1 : duration / 1000.0;
    }

    /** 1 or 0, -1 until the source has told its timeline: the player shows a placeholder before. */
    private double seekable() {
        Timeline timeline = player.getCurrentTimeline();
        if (timeline.isEmpty()) {
            return -1;
        }
        Timeline.Window window = timeline.getWindow(player.getCurrentMediaItemIndex(), new Timeline.Window());
        return window.isPlaceholder ? -1 : window.isSeekable ? 1 : 0;
    }

    private void sample() {
        if (player == null) {
            return;
        }
        boolean live = player.isCurrentMediaItemLive();
        int state = player.getPlaybackState();
        boolean ready = state == Player.STATE_READY || state == Player.STATE_ENDED;
        snapshot = new double[] {
            Math.max(0, player.getCurrentPosition()) / 1000.0,
            durationSeconds(player.getDuration(), live, player.isCurrentMediaItemDynamic()),
            player.getPlayWhenReady() ? 0 : 1,
            ended ? 1 : 0,
            state == Player.STATE_BUFFERING && player.getPlayWhenReady() ? 1 : 0,
            Math.max(0, player.getBufferedPosition() - player.getCurrentPosition()) / 1000.0,
            player.getPlaybackParameters().speed,
            volume,
            muted ? 1 : 0,
            0,
            ready ? 1 : 0,
            seekable(),
        };
        // A seek leaves the player buffering until the last one asked has its picture.
        if (state != Player.STATE_BUFFERING) {
            seeksLanded = seeksSent;
        }
    }

    /**
     * Whether a decoder refused another surface. A box swiped past gains and loses its layer's
     * surface while the decoder starts; some (HiSilicon's) throw at that switch.
     */
    private static boolean lostToSurface(PlaybackException failure) {
        return failure instanceof ExoPlaybackException
            && ((ExoPlaybackException) failure).type == ExoPlaybackException.TYPE_UNEXPECTED
            && (failure.getCause() instanceof IllegalArgumentException
                || failure.getCause() instanceof IllegalStateException);
    }

    private static String code(PlaybackException failure) {
        int code = failure.errorCode;
        if (code >= 2000 && code < 3000) {
            return code == PlaybackException.ERROR_CODE_IO_FILE_NOT_FOUND ? "VIDEO_NOT_FOUND" : "VIDEO_NETWORK";
        }
        if (code >= 3000 && code < 4000) {
            return "VIDEO_FORMAT";
        }
        if (code >= 4000 && code < 5000) {
            return code == PlaybackException.ERROR_CODE_DECODER_INIT_FAILED ? "VIDEO_DECODERS" : "VIDEO_DECODE";
        }
        return "VIDEO_SOURCE";
    }

    private static synchronized java.util.concurrent.ExecutorService posters() {
        if (posters == null) {
            // A few at once, so a page of players does not wait on one queue; each holds a decoder.
            int threads = Math.max(2, Math.min(4, Runtime.getRuntime().availableProcessors() / 2));
            posters = java.util.concurrent.Executors.newFixedThreadPool(threads, task -> {
                Thread worker = new Thread(task, "lingxia-video-poster");
                worker.setDaemon(true);
                return worker;
            });
        }
        return posters;
    }

    /** Decodes frame 0 off the player's thread; the first video frame then need not wait for prepare. */
    private void decodePoster(Context context, Uri uri) {
        // Only sources read in place: a stream's first frame comes with its first segment, and a
        // retriever on an http file would download it a second time beside the player.
        String scheme = uri.getScheme();
        if (!"file".equals(scheme) && !"content".equals(scheme)) {
            return;
        }
        posterTask = posters().submit(() -> {
            // The player got its own frame first: an early one would only be dropped.
            if (closed || available) {
                return;
            }
            android.media.MediaMetadataRetriever retriever = new android.media.MediaMetadataRetriever();
            try {
                retriever.setDataSource(context, uri);
                android.graphics.Bitmap frame = retriever.getFrameAtTime(0, android.media.MediaMetadataRetriever.OPTION_CLOSEST_SYNC);
                if (frame == null || closed) {
                    return;
                }
                frame = upright(frame, retriever);
                if (frame.getConfig() != android.graphics.Bitmap.Config.ARGB_8888) {
                    frame = frame.copy(android.graphics.Bitmap.Config.ARGB_8888, false);
                }
                java.nio.ByteBuffer rows = java.nio.ByteBuffer.allocateDirect(frame.getByteCount());
                frame.copyPixelsToBuffer(rows);
                rows.rewind();
                int width = frame.getWidth(), height = frame.getHeight();
                frame.recycle();
                if (closed || available) {
                    return;
                }
                posterWidth = width;
                posterHeight = height;
                poster = rows;
            } catch (RuntimeException failure) {
                Log.d(TAG, "GpuVideo: no early frame: " + failure.getMessage());
            } finally {
                try {
                    retriever.release();
                } catch (java.io.IOException | RuntimeException ignored) {
                }
            }
        });
    }

    /** The player shows a rotated video turned upright; a retriever frame may still lie as stored.
     *  Only a quarter turn shows in the frame's size; newer retrievers apply the rotation themselves. */
    private static android.graphics.Bitmap upright(android.graphics.Bitmap frame, android.media.MediaMetadataRetriever retriever) {
        int rotation = parse(retriever.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_VIDEO_ROTATION));
        int stored = parse(retriever.extractMetadata(android.media.MediaMetadataRetriever.METADATA_KEY_VIDEO_WIDTH));
        boolean quarter = rotation == 90 || rotation == 270;
        if (!quarter || frame.getWidth() != stored) {
            return frame;
        }
        android.graphics.Matrix turn = new android.graphics.Matrix();
        turn.postRotate(rotation);
        return android.graphics.Bitmap.createBitmap(frame, 0, 0, frame.getWidth(), frame.getHeight(), turn, true);
    }

    private static int parse(String value) {
        try {
            return value == null ? 0 : Integer.parseInt(value);
        } catch (NumberFormatException ignored) {
            return 0;
        }
    }

    /** Frame 0's RGBA rows (posterWidth × posterHeight), or null while none is decoded. */
    java.nio.ByteBuffer poster() {
        return poster;
    }

    int posterWidth() {
        return posterWidth;
    }

    int posterHeight() {
        return posterHeight;
    }

    /** The player has shown its own frame: the early one is not needed again. */
    void dropPoster() {
        poster = null;
    }

    /** Main thread: the layer's SurfaceView has its surface, or (null) is losing it. */
    void showOn(Surface target) {
        java.util.concurrent.CountDownLatch done = new java.util.concurrent.CountDownLatch(1);
        handler.post(() -> {
            try {
                if (player == null) {
                    return;
                }
                if (target != null) {
                    player.setVideoSurface(target);
                } else {
                    rendered = false;
                    player.clearVideoSurface();
                }
            } finally {
                done.countDown();
            }
        });
        // The surface goes once the callback returns: the decoder must be off it by then.
        if (target == null) {
            try {
                done.await(500, java.util.concurrent.TimeUnit.MILLISECONDS);
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            }
        }
    }

    /** A layer player's picture size as {@code width << 32 | height}, once a frame is on the layer; else 0. */
    long layerPicture() {
        int w = pictureWidth, h = pictureHeight;
        return rendered && w > 0 && h > 0 ? ((long) w << 32) | (h & 0xffffffffL) : 0;
    }

    @Override
    public void onFrameAvailable(SurfaceTexture ignored) {
        available = true;
    }

    boolean available() {
        return available;
    }

    int width() {
        return width;
    }

    int height() {
        return height;
    }

    void attach(int name) {
        if (!attached) {
            texture.attachToGLContext(name);
            attached = true;
        }
    }

    /** Latches the newest frame into the attached texture; its transform, or null with none. */
    float[] update() {
        if (!attached || !available) {
            return null;
        }
        available = false;
        texture.updateTexImage();
        texture.getTransformMatrix(matrix);
        if (webKey != null) {
            boolean stale = webStale;
            webStale = false;
            webQueued = false;
            if (webMissed || stale) {
                webMissed = false;
                recaptureWeb(webKey);
            }
            if (stale) {
                return null;
            }
        }
        return matrix;
    }

    /** Sizes the web sink's buffers for a capture at [w]x[h]; true when that changed them. */
    synchronized boolean resizeWebSink(int w, int h) {
        if (closed || w <= 0 || h <= 0 || (width == w && height == h)) {
            return false;
        }
        texture.setDefaultBufferSize(w, h);
        width = w;
        height = h;
        webResized = true;
        return true;
    }

    synchronized boolean drawWebView(android.view.View target, int w, int h) {
        if (closed || w <= 0 || h <= 0 || !surface.isValid()) {
            return false;
        }
        if (webQueued) {
            webMissed = true;
            // Latched meanwhile: either update() saw the miss and recaptures, or this draws now.
            if (webQueued) {
                return false;
            }
            webMissed = false;
        }
        if (width != w || height != h) {
            texture.setDefaultBufferSize(w, h);
            webResized = width > 0;
            width = w;
            height = h;
        }
        android.graphics.Canvas canvas = android.os.Build.VERSION.SDK_INT >= 23
            ? surface.lockHardwareCanvas()
            : surface.lockCanvas(null);
        if (canvas == null) {
            return false;
        }
        // The first buffer queued after a resize can still be the old size, the page drawn
        // into its corner; the sink scales it into the new size, so it is drawn again instead.
        boolean stale = webResized;
        webResized = false;
        if (stale) {
            Log.i(TAG, "web sink " + webKey + " drops its first frame at " + w + "x" + h
                + ", canvas " + canvas.getWidth() + "x" + canvas.getHeight());
        }
        try {
            canvas.drawColor(android.graphics.Color.TRANSPARENT, android.graphics.PorterDuff.Mode.CLEAR);
            target.draw(canvas);
        } finally {
            webStale = stale;
            surface.unlockCanvasAndPost(canvas);
            webQueued = true;
        }
        return true;
    }

    void close() {
        synchronized (feedLock) {
            closed = true;
            if (feedDecoder != null) {
                feedDecoder.stop();
                feedDecoder = null;
            }
        }
        synchronized (this) {
            closed = true;
            if (webKey != null) {
                WEB_SINKS.remove(webKey, this);
            }
            if (layer != 0) {
                LAYERS.remove(layer, this);
            }
        }
        poster = null;
        if (posterTask != null) {
            posterTask.cancel(true);
        }
        handler.post(() -> {
            if (player != null) {
                player.release();
                player = null;
            }
            synchronized (GpuVideo.this) {
                if (surface != null) {
                    surface.release();
                }
                if (texture != null) {
                    texture.release();
                }
            }
        });
    }

    private static Uri resolve(Context context, String source) {
        if (source.startsWith("local:")) {
            String name = source.substring("local:".length());
            File external = context.getExternalFilesDir(null);
            File file = external != null ? new File(external, name) : null;
            if (file == null || !file.exists()) {
                file = new File(context.getFilesDir(), name);
            }
            return Uri.fromFile(file);
        }
        return Uri.parse(source);
    }

    private static Context application() {
        try {
            Application application = (Application) Class.forName("android.app.ActivityThread")
                .getMethod("currentApplication")
                .invoke(null);
            return application;
        } catch (ReflectiveOperationException error) {
            Log.w(TAG, "GpuVideo: no application", error);
            throw new IllegalStateException(error);
        }
    }
}
