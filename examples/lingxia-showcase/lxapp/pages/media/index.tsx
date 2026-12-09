import { cx, format, t, useAction, useLocal, type Child, type MessageKey } from '@lingxia/view';
import type { MediaObjectFit, MediaRotation, PreviewMediaAdvance, VideoCompressQuality } from '@lingxia/logic';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { MetadataList, type MetadataItem } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

type Actions = View['actions'];
type Option<T> = { value: T; label: string };

export function render({ data, actions }: View) {
  switch (data.mode) {
    case 'ScanCode': return <Scan actions={actions} />;
    case 'SaveToAlbum': return <SaveToAlbum actions={actions} />;
    case 'ImageInfo': return <ImageTools actions={actions} />;
    case 'VideoTools': return <VideoTools actions={actions} />;
    default: return <Gallery actions={actions} video={data.mode === 'Videos'} />;
  }
}

const seconds = (ms: number) => (ms > 0 ? `${(ms / 1000).toFixed(2)} s` : '--');
const dimensions = (value: { width?: number; height?: number }) => `${value.width ?? '--'} × ${value.height ?? '--'}`;
/** A whole number above zero typed into a field, else `undefined`. */
const positive = (text: string) => {
  const value = Number.parseInt(text, 10);
  return value > 0 ? value : undefined;
};

/** A setting the person changes from an action sheet: label, current value and a chevron. */
function Setting<T>({ 'data-testid': testId, label, value, options, onChange, actions, disabled }: {
  'data-testid': string;
  label: string;
  value: T;
  options: readonly Option<NoInfer<T>>[];
  onChange: (value: NoInfer<T>) => void;
  actions: Actions;
  disabled?: boolean;
}) {
  const shown = options.find(option => option.value === value)?.label ?? String(value);
  const choose = async () => {
    const index = await actions.choose(options.map(option => option.label));
    if (index !== null) onChange(options[index].value);
  };
  return (
    <button
      data-testid={testId}
      aria-label={`${label}: ${shown}`}
      disabled={disabled}
      onClick={choose}
      className="px-4 py-3.5 rounded-none bg-transparent text-text text-left active:bg-surface-sunken disabled:opacity-60"
    >
      <view className="flex-row items-center gap-4">
        <text className="grow basis-0 text-sm font-medium text-muted">{label}</text>
        <text className="text-sm font-semibold">{shown}</text>
        {!disabled && <text className="text-lg text-muted">›</text>}
      </view>
    </button>
  );
}

function Path({ value, 'data-testid': testId }: { value: string; 'data-testid'?: string }) {
  return <text data-testid={testId} className="px-3 py-2 rounded-lg bg-surface-sunken text-[11px] text-muted break-all">{value}</text>;
}

/** A value as text, `--` while there is none. */
const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));

/** Labeled values under a title; each value carries the test id `<testId>-<key>`. */
function Facts({ title, 'data-testid': testId, items, children }: { title: string; 'data-testid'?: string; items: MetadataItem[]; children?: Child }) {
  return (
    <Section title={title}>
      <MetadataList label={title} data-testid={testId} items={items} />
      {children}
    </Section>
  );
}

function Shell({ intro, children }: { intro: string; children: Child }) {
  return (
    <page title={t('title.media')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{intro}</text>
          {children}
        </view>
      </scroll>
    </page>
  );
}


const FORMATS = ['ean_13', 'qr_code', 'data_matrix', 'pdf417'] as const;

function Scan({ actions }: { actions: Actions }) {
  const cameraOnly = useLocal(true);
  const codeFormat = useLocal<(typeof FORMATS)[number] | 'all'>('all');
  const scan = useAction(actions.scan);
  const result = scan.value;
  return (
    <Shell intro={t('media.scanIntro')}>
      <Card padding="none" className="divide-y divide-line">
        <Setting
          data-testid="media-openScanSourcePicker"
          label={t('media.source')}
          value={cameraOnly.value}
          options={[{ value: true, label: t('media.cameraOnly') }, { value: false, label: t('media.cameraPhoto') }]}
          onChange={cameraOnly.set}
          actions={actions}
        />
        <Setting
          data-testid="media-openScanTypePicker"
          label={t('media.scanType')}
          value={codeFormat.value}
          options={[{ value: 'all', label: t('media.all') }, ...FORMATS.map(value => ({ value, label: value }))]}
          onChange={codeFormat.set}
          actions={actions}
        />
      </Card>
      <Section title={t('media.scanResult')}>
        <text
          data-testid="media-scan-result"
          className={cx('min-h-32 px-4 py-3 rounded-xl border border-line bg-surface-sunken font-mono break-all', { 'text-muted': !result })}
        >
          {result?.value ?? t('media.noResult')}
        </text>
        <MetadataList label={t('media.scanResult')} data-testid="media-scan" items={[{ id: 'type', label: t('media.type'), value: shown(result?.format) }]} />
        <Button
          variant="primary"
          data-testid="media-startScan"
          disabled={scan.pending}
          onClick={() => scan.run({ onlyFromCamera: cameraOnly.value, format: codeFormat.value === 'all' ? undefined : codeFormat.value })}
          label={scan.pending ? t('media.scanning') : t('media.startScan')}
        />
        <Banner error={scan.error} fallback={t('media.pickCodeFailed')} />
      </Section>
    </Shell>
  );
}

function SaveToAlbum({ actions }: { actions: Actions }) {
  const save = useAction(actions.saveCapture);
  return (
    <Shell intro={t('media.captureIntro')}>
      <Section title={t('media.capture')} description={t('media.capturePhotoOrVideo')}>
        <view className="grid gap-3 grid-cols-2">
          <Button variant="primary" data-testid="media-captureImageForAlbum" disabled={save.pending} onClick={() => save.run('image')} label={save.pending ? t('media.saving') : t('media.captureImage')} />
          <Button variant="secondary" data-testid="media-captureVideoForAlbum" disabled={save.pending} onClick={() => save.run('video')} label={save.pending ? t('media.saving') : t('media.captureVideo')} />
        </view>
        <Banner error={save.error} fallback={t('media.saveImageFailed')} />
      </Section>
    </Shell>
  );
}

function ImageTools({ actions }: { actions: Actions }) {
  const info = useAction(actions.imageInfo);
  const compress = useAction(actions.compressImage);
  const preview = useAction(actions.preview);
  const quality = useLocal('80');
  const width = useLocal('');
  const height = useLocal('');
  const source = info.value;
  const result = compress.value;
  return (
    <Shell intro={t('media.lxMediaImageinfoAnd')}>
      <Button variant="primary" data-testid="media-pickImageForInfo" disabled={info.pending} onClick={info.run} label={info.pending ? t('media.gettingInfo') : t('media.pickImage')} />
      <Banner error={info.error} fallback={t('media.imageInfoFailed')} data-testid="media-imageInfoError" />
      {source && (
        <view className="gap-4">
          <Facts
            title={t('media.sourceImage')}
            data-testid="media-imageInfoResult"
            items={[
              { id: 'width', label: t('media.width'), value: shown(source.width) },
              { id: 'height', label: t('media.height'), value: shown(source.height) },
              { id: 'type', label: t('media.type'), value: shown(source.type) },
              { id: 'size', label: t('media.fileSize'), value: format.bytes(source.size ?? 0) },
            ]}
          >
            <Path value={source.path} data-testid="media-imageInfoResult-path" />
          </Facts>
          <Section title={t('media.compress')}>
            <view className="grid gap-3 grid-cols-3">
              <TextInput data-testid="media-compressQuality" label={t('media.quality')} bind={quality} type="number" />
              <TextInput data-testid="media-compressedWidth" label={t('media.width')} bind={width} type="number" placeholder={String(source.width)} />
              <TextInput data-testid="media-compressedHeight" label={t('media.height')} bind={height} type="number" placeholder={String(source.height)} />
            </view>
            <Button
              variant="primary"
              data-testid="media-compressSelectedImage"
              disabled={compress.pending}
              onClick={() => compress.run({ path: source.path, quality: Number.parseInt(quality.value, 10) || 80, maxWidth: positive(width.value), maxHeight: positive(height.value) })}
              label={compress.pending ? t('media.compressing') : t('media.compressImage')}
            />
            <Banner error={compress.error} fallback={t('media.compressImageFailed')} data-testid="media-compressError" />
          </Section>
        </view>
      )}
      {result && (
        <view className="gap-4">
          <Facts
            title={t('media.compressedImage')}
            data-testid="media-compressResult"
            items={[
              { id: 'width', label: t('media.width'), value: shown(result.width) },
              { id: 'height', label: t('media.height'), value: shown(result.height) },
              { id: 'type', label: t('media.type'), value: shown(result.type) },
              { id: 'size', label: t('media.fileSize'), value: format.bytes(result.size ?? 0) },
            ]}
          >
            <Path value={result.path} data-testid="media-compressResult-path" />
          </Facts>
          <Button variant="secondary" data-testid="media-previewCompressedImage" onClick={() => preview.run({ sources: [{ path: result.path }], advance: 'wait' })} label={t('media.previewImage')} />
          <Banner error={preview.error} fallback={t('media.previewFailed')} />
        </view>
      )}
    </Shell>
  );
}

const QUALITIES: readonly string[] = ['low', 'medium', 'high'] satisfies VideoCompressQuality[];

function VideoTools({ actions }: { actions: Actions }) {
  const info = useAction(actions.videoInfo);
  const thumbnail = useAction(actions.videoThumbnail);
  const compress = useAction(actions.compressVideo);
  const preview = useAction(actions.preview);
  const thumbQuality = useLocal('80');
  const thumbTime = useLocal('0');
  const thumbWidth = useLocal('');
  const thumbHeight = useLocal('');
  const videoQuality = useLocal('medium');
  const bitrate = useLocal('1200');
  const fps = useLocal('30');
  const resolution = useLocal('0.8');
  const video = info.value;
  const thumb = thumbnail.value;
  const result = compress.result;
  const progress = compress.value ?? 0;
  const ratio = thumb ? thumb.width / Math.max(1, thumb.height) : 1;
  const compressOptions = () => {
    const preset = videoQuality.value.trim().toLowerCase();
    if (QUALITIES.includes(preset)) return { quality: preset as VideoCompressQuality };
    const scale = Number.parseFloat(resolution.value);
    const kbps = positive(bitrate.value);
    return { bitrate: kbps && kbps * 1000, fps: positive(fps.value), resolution: scale > 0 && scale <= 1 ? scale : undefined };
  };
  return (
    <Shell intro={t('media.lxMediaVideoinfoLx')}>
      <Button variant="primary" data-testid="media-pickVideoForTools" disabled={info.pending || thumbnail.pending} onClick={info.run} label={video ? t('media.pickAnother') : t('media.pickVideo')} />
      <Banner error={info.error} fallback={t('media.videoInfoFailed')} data-testid="media-videoInfoError" />
      {video && (
        <Facts
          title={t('media.uploadPreflightMetadata')}
          data-testid="media-videoInfoResult"
          items={[
            { id: 'size', label: t('media.fileSize'), value: format.bytes(video.size ?? 0) },
            { id: 'resolution', label: t('media.resolution'), value: dimensions(video) },
            { id: 'durationMs', label: t('media.duration'), value: seconds(video.durationMs) },
            { id: 'rotation', label: t('media.rotation'), value: shown(video.rotation) },
            { id: 'bitrate', label: t('media.bitrate'), value: video.bitrate ? `${Math.round(video.bitrate / 100) / 10} kbps` : '--' },
            { id: 'fps', label: 'FPS', value: shown(video.fps) },
            { id: 'container', label: t('media.container'), value: video.type || t('media.notReported') },
            { id: 'videoCodec', label: t('media.videoCodec'), value: video.videoCodec || t('media.notReported') },
            { id: 'hasAudio', label: t('media.hasAudio'), value: video.hasAudio === undefined ? t('media.notReported') : video.hasAudio ? t('common.yes') : t('common.no') },
            { id: 'audioCodec', label: t('media.audioCodec'), value: video.hasAudio === false ? 'N/A' : video.audioCodec || t('media.notReported') },
          ]}
        >
          <text className="text-[11px] text-muted">{t('media.trackMetadataIsBest')}</text>
          <Path value={video.path} />
        </Facts>
      )}
      {video && (
        <Section title={t('media.thumbnail')} description={t('media.time0IsThe')}>
          <view className="grid gap-3 grid-cols-2">
            <TextInput data-testid="media-thumbnailQuality" label={t('media.quality')} bind={thumbQuality} type="number" placeholder="80" />
            <TextInput data-testid="media-thumbnailTimeMs" label={t('media.timeMs')} bind={thumbTime} type="number" placeholder="0" />
            <TextInput data-testid="media-thumbnailMaxWidth" label={t('media.maxWidth')} bind={thumbWidth} type="number" placeholder={t('media.example', { value: video.width })} />
            <TextInput data-testid="media-thumbnailMaxHeight" label={t('media.maxHeight')} bind={thumbHeight} type="number" placeholder={t('media.example', { value: video.height })} />
          </view>
          <Button
            variant="primary"
            data-testid="media-createVideoThumbnail"
            disabled={thumbnail.pending}
            onClick={() => thumbnail.run({
              path: video.path,
              options: {
                quality: Number.parseInt(thumbQuality.value, 10) || 80,
                positionMs: Math.max(0, Number.parseInt(thumbTime.value, 10) || 0),
                maxWidth: positive(thumbWidth.value),
                maxHeight: positive(thumbHeight.value),
              },
            })}
            label={thumbnail.pending ? t('media.generating') : t('media.generateThumbnail')}
          />
          <Banner error={thumbnail.error} fallback={t('media.thumbnailFailed')} data-testid="media-thumbnailError" />
        </Section>
      )}
      {thumb && (
        <Facts
          title={t('media.thumbnailResult')}
          data-testid="media-thumbnailResult"
          items={[
            { id: 'width', label: t('media.width'), value: `${thumb.width} px` },
            { id: 'height', label: t('media.height'), value: `${thumb.height} px` },
          ]}
        >
          <image
            data-testid="media-thumbnail-image"
            src={thumb.path}
            alt={t('media.thumbnailAlt')}
            className="w-full rounded-lg border border-line bg-text/5 object-contain"
            style={{ height: 280 / Math.max(0.25, ratio) }}
          />
          <Path value={thumb.path} />
          <Button variant="primary" data-testid="media-previewVideoThumbnail" onClick={() => preview.run({ sources: [{ path: thumb.path }], advance: 'wait' })} label={t('media.previewThumbnail')} />
        </Facts>
      )}
      {video && (
        <Section title={t('media.compressVideo')} description={t('media.qualityLowMediumOr')}>
          <view className="grid gap-3 grid-cols-2">
            <TextInput translate="no" data-testid="media-videoCompressQuality" label={t('media.quality')} bind={videoQuality} placeholder="medium" />
            <TextInput data-testid="media-videoCompressBitrate" label={t('media.bitrateKbps')} bind={bitrate} type="number" placeholder="1200" />
            <TextInput data-testid="media-videoCompressFps" label="FPS" bind={fps} type="number" placeholder="30" />
            <TextInput data-testid="media-videoCompressResolution" label={t('media.resolutionRatio')} bind={resolution} type="number" placeholder="0.8" />
          </view>
          <Button variant="primary" data-testid="media-compressSelectedVideo" disabled={compress.pending} onClick={() => compress.run({ path: video.path, options: compressOptions() })} label={compress.status === 'streaming' ? t('media.compressingPercent', { progress }) : compress.pending ? t('media.compressing') : t('media.compressVideo')} />
          {compress.pending && (
            <view className="gap-3">
              <view data-testid="media-compression-progress" className="flex-row h-2 rounded-full bg-surface-sunken">
                <view className="h-2 rounded-full bg-success" style={{ width: `${progress}%` }} />
              </view>
              <Button variant="secondary" data-testid="media-cancelVideoCompress" clickAction={actions.cancelCompression} label={t('media.cancel')} />
            </view>
          )}
          <Banner error={compress.error} fallback={t('media.compressVideoFailed')} data-testid="media-videoCompressError" />
        </Section>
      )}
      {result && (
        <Facts
          title={t('media.compressedVideo')}
          data-testid="media-videoCompressResult"
          items={[
            { id: 'resolution', label: t('media.resolution'), value: dimensions(result) },
            { id: 'durationMs', label: t('media.duration'), value: seconds(result.durationMs) },
            { id: 'size', label: t('media.fileSize'), value: format.bytes(result.size ?? 0) },
          ]}
        >
          <Path value={result.path} data-testid="media-videoCompressResult-path" />
          <Button variant="primary" data-testid="media-previewCompressedVideo" onClick={() => preview.run({ sources: [{ path: result.path, kind: 'video' }], advance: 'wait' })} label={t('media.previewCompressedVideo')} />
        </Facts>
      )}
      <Banner error={preview.error} fallback={t('media.previewFailed')} />
    </Shell>
  );
}

type Source = 'album' | 'camera' | 'either';
const SOURCES: Record<Source, ('library' | 'camera')[]> = { album: ['library'], camera: ['camera'], either: ['library', 'camera'] };
type Picked = { path: string; kind: 'image' | 'video'; width?: number; height?: number };

function Gallery({ actions, video }: { actions: Actions; video: boolean }) {
  const source = useLocal<Source>('album');
  const count = useLocal(video ? 3 : 9);
  const facing = useLocal<'back' | 'front'>('back');
  const duration = useLocal(60);
  const advance = useLocal<PreviewMediaAdvance>('next');
  const rotation = useLocal<MediaRotation | null>(null);
  const fit = useLocal<MediaObjectFit | null>(null);
  const hideIndex = useLocal(false);
  const imageDuration = useLocal('2000');
  const items = useLocal<Picked[]>([]);
  const pick = useAction(actions.pick);
  const preview = useAction(actions.preview);
  const cameraOnly = source.value === 'camera';
  const limit = cameraOnly ? 1 : count.value;
  const canAdd = items.value.length < limit;
  const keys: Record<'empty' | 'add', MessageKey> = video
    ? { empty: 'media.state.pickVideos', add: 'media.state.addVideos' }
    : { empty: 'media.state.pickPhotos', add: 'media.state.addPhoto' };
  const result = preview.value;

  const choose = (next: Source) => {
    if (next !== source.value) items.set([]);
    source.set(next);
  };
  const add = async () => {
    items.set([]);
    const camera = video ? { facing: facing.value, maxDurationMs: duration.value * 1000 } : undefined;
    const picked = await pick.run({ kind: video ? 'video' : 'image', sources: SOURCES[source.value], limit, camera });
    if (picked.ok && picked.value) items.set(picked.value);
  };
  const show = () => {
    const durationMs = positive(imageDuration.value);
    preview.run({
      sources: items.value.map(item => ({
        path: item.path,
        kind: item.kind,
        rotation: rotation.value ?? undefined,
        objectFit: fit.value ?? 'contain',
        durationMs: item.kind === 'image' ? durationMs : undefined,
      })),
      advance: advance.value,
      showIndexIndicator: hideIndex.value ? false : undefined,
    });
  };
  const addButton = (
    <button
      data-testid="media-launchMediaDemo"
      aria-label={t(keys.add)}
      disabled={pick.pending || !canAdd}
      onClick={add}
      className={cx('p-3 rounded-2xl border-2 border-accent/40 bg-accent-soft active:opacity-80 disabled:opacity-40', video ? 'h-28' : 'h-24')}
    >
      <view className="items-center-safe justify-center gap-2">
        <text className="text-4xl text-accent">+</text>
        <text className="text-xs font-medium text-accent">{pick.pending ? t('media.opening') : t(keys.add)}</text>
      </view>
    </button>
  );
  const option = <T,>(testId: string, label: 'media.previewFlow' | 'media.previewRotate' | 'media.previewFit', value: T, options: readonly Option<NoInfer<T>>[], onChange: (value: NoInfer<T>) => void) => {
    const shown = options.find(item => item.value === value)?.label ?? String(value);
    const choose = async () => {
      const index = await actions.choose(options.map(item => item.label));
      if (index !== null) onChange(options[index].value);
    };
    return (
      <Button variant="secondary" size="sm" data-testid={testId} onClick={choose} label={t(label, { value: shown })} />
    );
  };

  return (
    <Shell intro="lx.pick.media / lx.media.preview">
      <Card padding="none" className="divide-y divide-line">
        <Setting
          data-testid="media-openSourcePicker"
          label={video ? t('media.videoSource') : t('media.photoSource')}
          value={source.value}
          options={[
            { value: 'album', label: t('media.album') },
            { value: 'camera', label: t('media.camera') },
            { value: 'either', label: t('media.albumOrCamera') },
          ]}
          onChange={choose}
          actions={actions}
        />
        <Setting
          data-testid="media-openCountPicker"
          label={t('media.countLimit')}
          value={limit}
          options={Array.from({ length: 9 }, (_, index) => ({ value: index + 1, label: String(index + 1) }))}
          onChange={count.set}
          actions={actions}
          disabled={cameraOnly}
        />
        {video && (
          <Setting
            data-testid="media-openCameraPicker"
            label={t('media.camera')}
            value={facing.value}
            options={[{ value: 'back', label: t('media.rearCamera') }, { value: 'front', label: t('media.frontCamera') }]}
            onChange={facing.set}
            actions={actions}
          />
        )}
        {video && (
          <Setting
            data-testid="media-openDurationPicker"
            label={t('media.duration')}
            value={duration.value}
            options={[{ value: 15, label: t('media.s15') }, { value: 30, label: t('media.s30') }, { value: 60, label: t('media.s60') }]}
            onChange={duration.set}
            actions={actions}
          />
        )}
      </Card>
      <Section
        title={t('media.selection')}
        description={items.value.length ? t('media.state.tapPreview') : t(keys.empty)}
        action={
          <text data-testid="media-selection-count" className="px-3 py-1 rounded-full bg-accent-soft text-xs font-semibold text-accent">
            {`${items.value.length}/${limit}`}
          </text>
        }
      >
        <view className="grid gap-2 grid-cols-2">
          {option('media-openPreviewBehaviorPicker', 'media.previewFlow', advance.value, [
            { value: 'wait', label: t('media.manual') },
            { value: 'next', label: t('media.autoNext') },
            { value: 'loop', label: t('media.loop') },
          ], advance.set)}
          {option('media-openPreviewRotatePicker', 'media.previewRotate', rotation.value, [
            { value: null, label: t('media.metaDefault') },
            ...([0, 90, 180, 270] as const).map(value => ({ value, label: `${value}°` })),
          ], rotation.set)}
          {option('media-openPreviewObjectFitPicker', 'media.previewFit', fit.value, [
            { value: null, label: t('media.fitDefault') },
            ...(['contain', 'cover', 'fill', 'fit'] as const).map(value => ({ value, label: value })),
          ], fit.set)}
          <Button variant="secondary" size="sm" data-testid="media-preview-index" onClick={() => hideIndex.set(!hideIndex.value)} label={t('media.indexIndicator', { value: hideIndex.value ? t('media.hidden') : t('media.auto') })} />
        </view>
        <text className="text-[11px] text-muted">{t('media.nextAdvancesAndFinishes')}</text>
        {!video && <TextInput data-testid="media-previewImageDurationMs" label={t('media.imageDurationMs')} bind={imageDuration} type="number" />}
        <Button variant="primary" data-testid="media-previewSelectedMedia" disabled={!items.value.length || preview.pending} onClick={show} label={t('media.previewSelection')} />
        {preview.pending && (
          <Button variant="destructive" size="sm" data-testid="media-cancelPreviewSession" clickAction={actions.cancelPreview} label={t('media.cancelActivePreview')} />
        )}
        {result && (
          <MetadataList
            label={t('media.previewSelection')}
            data-testid="media-preview"
            items={[
              { id: 'reason', label: t('media.reason'), value: shown(result.reason) },
              { id: 'index-result', label: t('media.index'), value: shown(result.index) },
              { id: 'source', label: t('media.source'), value: shown(result.source.path) },
            ]}
          />
        )}
        <Banner error={preview.error} fallback={t('media.previewFailed')} data-testid="media-previewSessionError" />
        <Banner error={pick.error} fallback={t('media.operationFailed')} />
        {video ? (
          <view className="gap-3">
            {items.value.map((item, index) => (
              <Card key={item.path} padding="sm" className="gap-1">
                <text className="text-sm font-semibold">{t('media.videoNumber', { n: index + 1 })}</text>
                <text className="text-xs text-muted">{t('media.tapPreviewForFullscreen')}</text>
                {!!item.width && !!item.height && <text className="text-[11px] text-muted">{dimensions(item)}</text>}
              </Card>
            ))}
            {canAdd && addButton}
          </view>
        ) : (
          <view className="grid gap-3 grid-cols-2">
            {items.value.map((item, index) => (
              <Card key={item.path} padding="none" className="overflow-hidden">
                <image
                  data-testid={`media-image-${index}`}
                  src={item.path}
                  alt={t('media.selectedImage', { n: index + 1 })}
                  className="h-32 w-full bg-surface-sunken object-cover"
                />
                <text className="px-3 py-3 text-xs font-medium">{t('media.imageNumber', { n: index + 1 })}</text>
              </Card>
            ))}
            {canAdd && addButton}
          </view>
        )}
      </Section>
    </Shell>
  );
}
