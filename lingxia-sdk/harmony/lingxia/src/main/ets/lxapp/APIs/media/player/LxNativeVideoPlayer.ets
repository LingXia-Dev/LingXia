import {
  videoPlayerCreate,
  videoPlayerSetUrl,
  videoPlayerSetSurface,
  videoPlayerPrepare,
  videoPlayerPlay,
  videoPlayerPause,
  videoPlayerSeek,
  videoPlayerSetVolume,
  videoPlayerSetLoop,
  videoPlayerGetCurrentTime,
  videoPlayerGetDuration,
  videoPlayerGetVideoWidth,
  videoPlayerGetVideoHeight,
  videoPlayerDestroy
} from 'liblingxia.so';
import { resolveLxUriForFileAccess } from '../LxUri';

const TAG = 'LingXia.NativeVideoPlayer';
function log(message: string): void { console.info(`${TAG}: ${message}`); }

interface VideoLayoutFrame {
  x: number;
  y: number;
  width: number;
  height: number;
}

interface NativeErrorPayload {
  code?: string;
  message?: string;
}

// Event details carry seconds; internal state keeps milliseconds.
export class VideoErrorDetail { code: string = ''; message: string = ''; }
export class VideoSeekingDetail { currentTime: number = 0; }
export class VideoMetadataDetail {
  width: number = 0;
  height: number = 0;
  duration: number = 0;
}
export class VideoEmptyDetail {}
export class VideoWaitingDetail { reason: string = ''; }

export type VideoEventDetail =
  | VideoErrorDetail
  | VideoSeekingDetail
  | VideoMetadataDetail
  | VideoEmptyDetail
  | VideoWaitingDetail;

export class LxNativeVideoConfig {
  src: string = '';
  autoplay: boolean = false;
  loop: boolean = false;
  muted: boolean = false;
  volume: number = 1.0;
  objectFit: string = 'contain';
}

export class LxNativeVideoState {
  isPlaying: boolean = false;
  isPaused: boolean = false;
  isBuffering: boolean = false;
  currentTime: number = 0;
  duration: number = 0;
}

/**
 * The OH_AVPlayer-backed player of media preview. Rust reports player state through
 * `handleNativeEvent`; the component forwards it to `onEvent`.
 */
@Component
export struct LxNativeVideoPlayer {
  @Prop @Watch('onPlayerIdChange') playerId: string = '';
  @Prop @Watch('onConfigChange') config: LxNativeVideoConfig = new LxNativeVideoConfig();
  @State state: LxNativeVideoState = new LxNativeVideoState();
  @State private layoutWidthVp: number = 0;
  @State private layoutHeightVp: number = 0;
  @State private videoWidth: number = 0;
  @State private videoHeight: number = 0;
  @State private xComponentId: string = '';
  private xComponentController: XComponentController = new XComponentController();
  private componentId: string = '';
  private playerCreated: boolean = false;
  private appliedVolume: number = -1;
  private appliedLoop: boolean = false;
  private autoplaySuppressed: boolean = false;
  private hasEnded: boolean = false;
  private hasRenderedFirstFrame: boolean = false;
  private lastTimeForFirstFrame: number = -1;
  private progressTimer: number = -1;
  private static instances: Map<string, LxNativeVideoPlayer> = new Map();
  private static nativePlayers: Set<string> = new Set();
  private static instanceCounter: number = 0;
  onEvent?: (event: string, detail: VideoEventDetail) => void;

  static handleNativeEvent(componentId: string, event: string, payload?: string): boolean {
    const instance = LxNativeVideoPlayer.instances.get(componentId);
    if (event !== 'buffering') {
      log(`nativeEvent: componentId=${componentId} event=${event} hasInstance=${!!instance}`);
    }
    switch (event) {
      case 'seekDone': {
        const position = parseInt(payload ?? '', 10);
        if (!Number.isFinite(position)) return false;
        instance?.handleSeekDone(position);
        return true;
      }
      case 'error':
        LxNativeVideoPlayer.onError(componentId, payload ?? '');
        return true;
      case 'buffering':
        instance?.handleBufferingChange((payload ?? '') === '1');
        return true;
      case 'prepared':
        instance?.handlePrepared();
        return true;
      case 'stop':
        instance?.handleStopped();
        return true;
      case 'playing':
        instance?.handlePlaying();
        return true;
      case 'pause':
        instance?.handlePaused();
        return true;
      case 'ended':
        instance?.onPlaybackEnded();
        return true;
      default:
        log(`nativeEvent: unknown event=${event}`);
        return false;
    }
  }

  private static onError(componentId: string, message: string): void {
    let code = 'native_error';
    let msg = message;
    if (msg) {
      try {
        const parsed = JSON.parse(msg) as NativeErrorPayload;
        if (parsed && typeof parsed === 'object') {
          if (typeof parsed.code === 'string' && parsed.code.trim().length > 0) {
            code = parsed.code.trim();
          }
          if (typeof parsed.message === 'string') {
            msg = parsed.message;
          }
        }
      } catch (_) {
        // Plain string payload; treat as message.
      }
    }
    LxNativeVideoPlayer.instances.get(componentId)?.handleError(code, msg);
  }

  static togglePlayPause(componentId: string): void {
    LxNativeVideoPlayer.instances.get(componentId)?.togglePlayPause();
  }

  static pauseStatic(componentId: string): void {
    const instance = LxNativeVideoPlayer.instances.get(componentId);
    if (instance) {
      instance.pause();
    } else {
      videoPlayerPause(componentId);
    }
  }

  static destroyStatic(componentId: string): void {
    const instance = LxNativeVideoPlayer.instances.get(componentId);
    if (instance) {
      instance.destroyPlayer();
    } else if (LxNativeVideoPlayer.nativePlayers.has(componentId)) {
      videoPlayerDestroy(componentId);
      LxNativeVideoPlayer.nativePlayers.delete(componentId);
    }
  }

  static seekTo(componentId: string, timeMs: number): void {
    const instance = LxNativeVideoPlayer.instances.get(componentId);
    instance ? instance.seek(timeMs) : videoPlayerSeek(componentId, Math.round(timeMs));
  }

  static getCurrentTimeStatic(componentId: string): number {
    return LxNativeVideoPlayer.instances.get(componentId)?.getCurrentTime() ?? 0;
  }

  static getDuration(componentId: string): number {
    const duration = LxNativeVideoPlayer.instances.get(componentId)?.state.duration ?? 0;
    return duration > 0 ? duration : (videoPlayerGetDuration(componentId) as number);
  }

  static isLandscapeVideo(componentId: string): boolean {
    const width = videoPlayerGetVideoWidth(componentId) as number;
    const height = videoPlayerGetVideoHeight(componentId) as number;
    return width > 0 && height > 0 && width > height;
  }

  private resolvePlayerComponentId(explicitId?: string): string {
    return explicitId && explicitId.length > 0 ? explicitId : `native-video-${Date.now()}`;
  }

  private assignComponentIdentity(nextComponentId?: string): void {
    this.componentId = this.resolvePlayerComponentId(nextComponentId);
    LxNativeVideoPlayer.instanceCounter++;
    this.xComponentId = `${this.componentId}-xc-${LxNativeVideoPlayer.instanceCounter}`;
    LxNativeVideoPlayer.instances.set(this.componentId, this);
  }

  private releaseIdentity(): void {
    this.stopProgressTimer();
    if (LxNativeVideoPlayer.instances.get(this.componentId) === this) {
      LxNativeVideoPlayer.instances.delete(this.componentId);
      // A stale instance must never destroy the player a newer one owns.
      if (this.playerCreated) this.destroyPlayer();
    }
  }

  private onPlayerIdChange(): void {
    if (!this.componentId) {
      return;
    }
    const nextComponentId = this.resolvePlayerComponentId(this.playerId);
    if (nextComponentId === this.componentId) {
      return;
    }
    const previousComponentId = this.componentId;
    this.releaseIdentity();
    this.state = new LxNativeVideoState();
    this.videoWidth = 0;
    this.videoHeight = 0;
    this.playerCreated = false;
    this.appliedVolume = -1;
    this.autoplaySuppressed = false;
    this.hasEnded = false;
    this.hasRenderedFirstFrame = false;
    this.lastTimeForFirstFrame = -1;
    // A new XComponent id brings a fresh surface, which creates the next player.
    this.assignComponentIdentity(nextComponentId);
    log(`[${previousComponentId}] onPlayerIdChange -> ${this.componentId}, xComponentId=${this.xComponentId}`);
  }

  aboutToAppear(): void {
    this.assignComponentIdentity(this.playerId);
  }

  aboutToDisappear(): void {
    this.releaseIdentity();
  }

  private onConfigChange(): void {
    if (!this.playerCreated) {
      return;
    }
    if (this.effectiveVolume() !== this.appliedVolume) {
      this.applyVolume();
    }
    if ((this.config.loop ?? false) !== this.appliedLoop) {
      this.applyLoop();
    }
  }

  /** Mute is volume 0 natively; the audio coordinator reads a silent player as not audible. */
  private effectiveVolume(): number {
    return this.config.muted ? 0 : (this.config.volume ?? 1);
  }

  private applyVolume(): void {
    this.appliedVolume = this.effectiveVolume();
    videoPlayerSetVolume(this.componentId, this.appliedVolume);
  }

  private applyLoop(): void {
    this.appliedLoop = this.config.loop ?? false;
    videoPlayerSetLoop(this.componentId, this.appliedLoop);
  }

  private onSurfaceCreated(surfaceId: string): void {
    if (LxNativeVideoPlayer.instances.get(this.componentId) !== this) {
      log(`[${this.componentId}] onSurfaceCreated ignored for stale instance: ${surfaceId}`);
      return;
    }
    if (this.playerCreated) {
      videoPlayerSetSurface(this.componentId, surfaceId);
      return;
    }
    this.createPlayer(surfaceId);
  }

  private createPlayer(surfaceId: string): void {
    if (!this.config.src) {
      return;
    }
    if ((videoPlayerCreate(this.componentId) as number) === 0) {
      this.emitError('create_failed', 'Failed to create native player');
      return;
    }
    this.playerCreated = true;
    LxNativeVideoPlayer.nativePlayers.add(this.componentId);

    if (!(videoPlayerSetUrl(this.componentId, resolveLxUriForFileAccess(this.config.src)) as boolean)) {
      this.emitError('set_url_failed', 'Failed to set URL source');
      return;
    }
    if (surfaceId && !(videoPlayerSetSurface(this.componentId, surfaceId) as boolean)) {
      this.emitError('set_surface_failed', 'Failed to set video surface');
      return;
    }
    this.applyVolume();
    this.applyLoop();
    // Autoplay waits for the native `prepared` event.
    videoPlayerPrepare(this.componentId);
  }

  destroyPlayer(): void {
    this.stopProgressTimer();
    videoPlayerDestroy(this.componentId);
    this.playerCreated = false;
    LxNativeVideoPlayer.nativePlayers.delete(this.componentId);
  }

  play(): void {
    this.autoplaySuppressed = false;
    if (videoPlayerPlay(this.componentId) as boolean) {
      // isPlaying waits for the native `playing` event so progress does not run while loading.
      this.state.isPaused = false;
      this.hasEnded = false;
      this.emitEvent('play', new VideoEmptyDetail());
    }
  }

  pause(): void {
    if (videoPlayerPause(this.componentId) as boolean) {
      this.state.isPlaying = false;
      this.state.isPaused = true;
      this.state.isBuffering = false;
      this.autoplaySuppressed = true;
      this.stopProgressTimer();
      this.emitEvent('pause', new VideoEmptyDetail());
    }
  }

  togglePlayPause(): void {
    this.state.isPlaying ? this.pause() : this.play();
  }

  seek(time: number): void {
    if (isNaN(time) || time < 0) {
      log(`[${this.componentId}] seek ignored: invalid time=${time}`);
      return;
    }
    const timeMs = Math.round(time);
    if (videoPlayerSeek(this.componentId, timeMs) as boolean) {
      const detail = new VideoSeekingDetail();
      detail.currentTime = timeMs / 1000;
      this.emitEvent('seeking', detail);
    }
  }

  handleSeekDone(positionMs: number): void {
    const position = positionMs > 0 ? positionMs : this.getCurrentTime();
    this.state.currentTime = position;
    const detail = new VideoSeekingDetail();
    detail.currentTime = position / 1000;
    this.emitEvent('seeked', detail);
  }

  handleBufferingChange(isBuffering: boolean): void {
    if (this.state.isBuffering === isBuffering) {
      return;
    }
    this.state.isBuffering = isBuffering;
    if (!this.state.isPlaying) {
      return;
    }
    if (isBuffering) {
      const detail = new VideoWaitingDetail();
      detail.reason = 'buffering';
      this.emitEvent('waiting', detail);
    } else {
      this.emitEvent('playing', new VideoEmptyDetail());
    }
  }

  handlePrepared(): void {
    this.syncVideoSize();
    const duration = videoPlayerGetDuration(this.componentId) as number;
    if (duration > 0) {
      this.state.duration = duration;
    }
    const detail = new VideoMetadataDetail();
    detail.width = this.videoWidth;
    detail.height = this.videoHeight;
    detail.duration = Math.max(0, duration) / 1000;
    this.emitEvent('loadedmetadata', detail);

    if (this.config.autoplay && !this.autoplaySuppressed && !this.state.isPlaying) {
      this.play();
    }
  }

  handleStopped(): void {
    this.state.isPlaying = false;
    this.state.isPaused = true;
    this.state.isBuffering = false;
    this.state.currentTime = 0;
    this.hasEnded = false;
    this.stopProgressTimer();
  }

  handlePlaying(): void {
    this.state.isPlaying = true;
    this.state.isPaused = false;
    this.state.isBuffering = false;
    this.hasEnded = false;
    if (this.videoWidth <= 0 || this.videoHeight <= 0) {
      this.syncVideoSize();
    }
    this.startProgressTimer();
    this.emitEvent('playing', new VideoEmptyDetail());
  }

  handlePaused(): void {
    this.state.isPlaying = false;
    this.state.isPaused = true;
    this.state.isBuffering = false;
    this.stopProgressTimer();
    this.emitEvent('pause', new VideoEmptyDetail());
  }

  onPlaybackEnded(): void {
    // A looping source restarts natively.
    if (this.hasEnded || this.config.loop) return;
    this.hasEnded = true;
    this.markFirstFrameRendered();
    if (this.state.duration > 0) {
      this.state.currentTime = this.state.duration;
    }
    this.state.isPlaying = false;
    this.state.isPaused = true;
    this.state.isBuffering = false;
    this.stopProgressTimer();
    this.emitEvent('ended', new VideoEmptyDetail());
  }

  handleError(code: string, message: string): void {
    log(`[${this.componentId}] handleError: code=${code} message=${message}`);
    this.stopProgressTimer();
    this.hasEnded = false;
    this.state.isPlaying = false;
    this.state.isPaused = true;
    this.state.isBuffering = false;
    this.emitError(code || 'unknown', message || 'unknown error');
  }

  getCurrentTime(): number {
    return videoPlayerGetCurrentTime(this.componentId) as number;
  }

  private syncVideoSize(): void {
    const width = videoPlayerGetVideoWidth(this.componentId) as number;
    const height = videoPlayerGetVideoHeight(this.componentId) as number;
    if (width > 0 && height > 0) {
      this.videoWidth = width;
      this.videoHeight = height;
    }
  }

  private startProgressTimer(): void {
    if (this.progressTimer !== -1) return;
    this.lastTimeForFirstFrame = -1;
    this.progressTimer = setInterval(() => {
      const currentTime = this.getCurrentTime();
      if (currentTime >= 0) {
        this.state.currentTime = currentTime;
      }
      // The first frame is on screen once the clock advances past the start.
      if (!this.hasRenderedFirstFrame && this.state.isPlaying) {
        if (currentTime > 200 && this.lastTimeForFirstFrame >= 0 && currentTime > this.lastTimeForFirstFrame) {
          this.markFirstFrameRendered();
        }
        this.lastTimeForFirstFrame = currentTime;
      }
    }, 250);
  }

  private stopProgressTimer(): void {
    if (this.progressTimer !== -1) {
      clearInterval(this.progressTimer);
      this.progressTimer = -1;
    }
  }

  private markFirstFrameRendered(): void {
    if (this.hasRenderedFirstFrame) return;
    this.hasRenderedFirstFrame = true;
    this.emitEvent('firstframerendered', new VideoEmptyDetail());
  }

  private emitError(code: string, message: string): void {
    const detail = new VideoErrorDetail();
    detail.code = code;
    detail.message = message;
    this.emitEvent('error', detail);
  }

  private emitEvent(event: string, detail: VideoEventDetail): void {
    this.onEvent?.(event, detail);
  }

  private getObjectFitMode(): string {
    const fit = (this.config.objectFit || 'contain').toLowerCase();
    if (fit === 'cover' || fit === 'fill') {
      return fit;
    }
    return 'contain';
  }

  // The surface stretches its picture, so object-fit is applied by sizing the surface.
  private computeVideoLayerFrame(): VideoLayoutFrame {
    const containerW = this.layoutWidthVp;
    const containerH = this.layoutHeightVp;
    const full: VideoLayoutFrame = { x: 0, y: 0, width: containerW, height: containerH };
    if (containerW <= 0 || containerH <= 0) {
      return full;
    }
    const fit = this.getObjectFitMode();
    if (fit === 'fill' || this.videoWidth <= 0 || this.videoHeight <= 0) {
      return full;
    }
    const contentAspect = this.videoWidth / this.videoHeight;
    const containerAspect = containerW / containerH;
    const useContain = fit === 'contain';
    let width = containerW;
    let height = containerH;
    if ((useContain && contentAspect > containerAspect) || (!useContain && contentAspect < containerAspect)) {
      height = containerW / contentAspect;
    } else {
      width = containerH * contentAspect;
    }
    const frame: VideoLayoutFrame = {
      x: (containerW - width) / 2,
      y: (containerH - height) / 2,
      width: width,
      height: height
    };
    return frame;
  }

  private getLayerWidth(): string | number {
    const frame = this.computeVideoLayerFrame();
    return frame.width > 0 ? frame.width : '100%';
  }

  private getLayerHeight(): string | number {
    const frame = this.computeVideoLayerFrame();
    return frame.height > 0 ? frame.height : '100%';
  }

  private getLayerPosition(): Position {
    const frame = this.computeVideoLayerFrame();
    if (frame.width > 0 && frame.height > 0) {
      return { x: frame.x, y: frame.y };
    }
    return { x: 0, y: 0 };
  }

  build() {
    Stack() {
      XComponent({ id: this.xComponentId, type: XComponentType.TEXTURE, controller: this.xComponentController })
        .onLoad(() => this.onSurfaceCreated(this.xComponentController.getXComponentSurfaceId()))
        .width(this.getLayerWidth())
        .height(this.getLayerHeight())
        .position(this.getLayerPosition())
        .hitTestBehavior(HitTestMode.Transparent)
        .zIndex(0)

      if (this.state.isBuffering && this.state.isPlaying) {
        Row() {
          LoadingProgress().width(40).height(40).color(Color.White)
        }
        .width('100%').height('100%').justifyContent(FlexAlign.Center)
        .zIndex(1).hitTestBehavior(HitTestMode.Transparent)
      }
    }
    .width('100%').height('100%')
    .onAreaChange((_, newValue) => {
      this.layoutWidthVp = Number(newValue.width) || 0;
      this.layoutHeightVp = Number(newValue.height) || 0;
    })
    .clip(true)
    .backgroundColor(Color.Black).hitTestBehavior(HitTestMode.Transparent)
  }
}
