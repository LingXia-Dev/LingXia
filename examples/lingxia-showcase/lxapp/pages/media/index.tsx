import { cx, errorText, t, useAction, useLocal, type Child, type MessageKey } from '@lingxia/view';
import type { MediaObjectFit, MediaRotation, PreviewMediaAdvance, VideoCompressQuality } from '@lingxia/logic';
import '../../theme/index.css';
import { Button, Card, ErrorState, Field, InfoList, InfoRow, Page, Section } from '../../shared/ui';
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

function fileSize(value = 0) {
  if (!value) return '0 B';
  const unit = Math.min(3, Math.floor(Math.log(value) / Math.log(1024)));
  return `${(value / Math.pow(1024, unit)).toFixed(2)} ${['B', 'KB', 'MB', 'GB'][unit]}`;
}
const seconds = (ms: number) => (ms > 0 ? `${(ms / 1000).toFixed(2)} s` : '--');
const dimensions = (value: { width?: number; height?: number }) => `${value.width ?? '--'} × ${value.height ?? '--'}`;
/** A whole number above zero typed into a field, else `undefined`. */
const positive = (text: string) => {
  const value = Number.parseInt(text, 10);
  return value > 0 ? value : undefined;
};

/** A setting the person changes from an action sheet: label, current value and a chevron. */
function Setting<T>({ testId, label, value, options, onChange, actions, disabled }: {
  testId: string;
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

function Path({ value, testId }: { value: string; testId?: string }) {
  return <text data-testid={testId} className="px-3 py-2 rounded-lg bg-surface-sunken text-[11px] text-muted break-all">{value}</text>;
}

function Facts({ title, rows, children }: { title: string; rows: [label: string, value: unknown, testId?: string][]; children?: Child }) {
  return (
    <Section title={title}>
      <InfoList>
        {rows.map(([label, value, testId]) => <InfoRow key={label} label={label} value={value} testId={testId} />)}
      </InfoList>
      {children}
    </Section>
  );
}

const FORMATS = ['ean_13', 'qr_code', 'data_matrix', 'pdf417'] as const;

function Scan({ actions }: { actions: Actions }) {
  const cameraOnly = useLocal(true);
  const format = useLocal<(typeof FORMATS)[number] | 'all'>('all');
  const scan = useAction(actions.scan);
  const result = scan.value;
  return (
    <Page title={t('title.media')} intro={t('media.scanIntro')}>
      <Card className="divide-y divide-line">
        <Setting
          testId="media-openScanSourcePicker"
          label={t('media.source')}
          value={cameraOnly.value}
          options={[{ value: true, label: t('media.cameraOnly') }, { value: false, label: t('media.cameraPhoto') }]}
          onChange={cameraOnly.set}
          actions={actions}
        />
        <Setting
          testId="media-openScanTypePicker"
          label={t('media.scanType')}
          value={format.value}
          options={[{ value: 'all', label: t('media.all') }, ...FORMATS.map(value => ({ value, label: value }))]}
          onChange={format.set}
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
        <InfoRow label={t('media.type')} value={result?.format} testId="media-scan-type" />
        <Button
          testId="media-startScan"
          disabled={scan.pending}
          onClick={() => scan.run({ onlyFromCamera: cameraOnly.value, format: format.value === 'all' ? undefined : format.value })}
        >
          {scan.pending ? t('media.scanning') : t('media.startScan')}
        </Button>
        <ErrorState error={scan.error && errorText(scan.error, t('media.pickCodeFailed'))} />
      </Section>
    </Page>
  );
}

function SaveToAlbum({ actions }: { actions: Actions }) {
  const save = useAction(actions.saveCapture);
  return (
    <Page title={t('title.media')} intro={t('media.captureIntro')}>
      <Section title={t('media.capture')} description={t('media.capturePhotoOrVideo')}>
        <view className="grid gap-3 grid-cols-2">
          <Button testId="media-captureImageForAlbum" disabled={save.pending} onClick={() => save.run('image')}>
            {save.pending ? t('media.saving') : t('media.captureImage')}
          </Button>
          <Button variant="secondary" testId="media-captureVideoForAlbum" disabled={save.pending} onClick={() => save.run('video')}>
            {save.pending ? t('media.saving') : t('media.captureVideo')}
          </Button>
        </view>
        <ErrorState error={save.error && errorText(save.error, t('media.saveImageFailed'))} />
      </Section>
    </Page>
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
    <Page title={t('title.media')} intro={t('media.lxMediaImageinfoAnd')}>
      <Button testId="media-pickImageForInfo" disabled={info.pending} onClick={info.run}>
        {info.pending ? t('media.gettingInfo') : t('media.pickImage')}
      </Button>
      <ErrorState testId="media-imageInfoError" error={info.error && errorText(info.error, t('media.imageInfoFailed'))} />
      {source && (
        <view className="gap-4">
          <Facts
            title={t('media.sourceImage')}
            rows={[
              [t('media.width'), source.width, 'media-imageInfoResult-width'],
              [t('media.height'), source.height, 'media-imageInfoResult-height'],
              [t('media.type'), source.type, 'media-imageInfoResult-type'],
              [t('media.fileSize'), fileSize(source.size), 'media-imageInfoResult-size'],
            ]}
          >
            <Path value={source.path} testId="media-imageInfoResult-path" />
          </Facts>
          <Section title={t('media.compress')}>
            <view className="grid gap-3 grid-cols-3">
              <Field testId="media-compressQuality" label={t('media.quality')} bind={quality} type="number" />
              <Field testId="media-compressedWidth" label={t('media.width')} bind={width} type="number" placeholder={String(source.width)} />
              <Field testId="media-compressedHeight" label={t('media.height')} bind={height} type="number" placeholder={String(source.height)} />
            </view>
            <Button
              testId="media-compressSelectedImage"
              disabled={compress.pending}
              onClick={() => compress.run({ path: source.path, quality: Number.parseInt(quality.value, 10) || 80, maxWidth: positive(width.value), maxHeight: positive(height.value) })}
            >
              {compress.pending ? t('media.compressing') : t('media.compressImage')}
            </Button>
            <ErrorState testId="media-compressError" error={compress.error && errorText(compress.error, t('media.compressImageFailed'))} />
          </Section>
        </view>
      )}
      {result && (
        <view className="gap-4">
          <Facts
            title={t('media.compressedImage')}
            rows={[
              [t('media.width'), result.width, 'media-compressResult-width'],
              [t('media.height'), result.height, 'media-compressResult-height'],
              [t('media.type'), result.type, 'media-compressResult-type'],
              [t('media.fileSize'), fileSize(result.size), 'media-compressResult-size'],
            ]}
          >
            <Path value={result.path} testId="media-compressResult-path" />
          </Facts>
          <Button variant="secondary" testId="media-previewCompressedImage" onClick={() => preview.run({ sources: [{ path: result.path }], advance: 'manual' })}>
            {t('media.previewImage')}
          </Button>
          <ErrorState error={preview.error && errorText(preview.error, t('media.previewFailed'))} />
        </view>
      )}
    </Page>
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
    <Page title={t('title.media')} intro={t('media.lxMediaVideoinfoLx')}>
      <Button testId="media-pickVideoForTools" disabled={info.pending || thumbnail.pending} onClick={info.run}>
        {video ? t('media.pickAnother') : t('media.pickVideo')}
      </Button>
      <ErrorState testId="media-videoInfoError" error={info.error && errorText(info.error, t('media.videoInfoFailed'))} />
      {video && (
        <Facts
          title={t('media.uploadPreflightMetadata')}
          rows={[
            [t('media.fileSize'), fileSize(video.size), 'media-videoInfoResult-size'],
            [t('media.resolution'), dimensions(video), 'media-videoInfoResult-resolution'],
            [t('media.duration'), seconds(video.durationMs), 'media-videoInfoResult-durationMs'],
            [t('media.rotation'), video.rotation],
            [t('media.bitrate'), video.bitrate ? `${Math.round(video.bitrate / 100) / 10} kbps` : '--'],
            ['FPS', video.fps],
            [t('media.container'), video.type || t('media.notReported')],
            [t('media.videoCodec'), video.videoCodec || t('media.notReported')],
            [t('media.hasAudio'), video.hasAudio === undefined ? t('media.notReported') : video.hasAudio ? t('common.yes') : t('common.no')],
            [t('media.audioCodec'), video.hasAudio === false ? 'N/A' : video.audioCodec || t('media.notReported')],
          ]}
        >
          <text className="text-[11px] text-muted">{t('media.trackMetadataIsBest')}</text>
          <Path value={video.path} />
        </Facts>
      )}
      {video && (
        <Section title={t('media.thumbnail')} description={t('media.time0IsThe')}>
          <view className="grid gap-3 grid-cols-2">
            <Field testId="media-thumbnailQuality" label={t('media.quality')} bind={thumbQuality} type="number" placeholder="80" />
            <Field testId="media-thumbnailTimeMs" label={t('media.timeMs')} bind={thumbTime} type="number" placeholder="0" />
            <Field testId="media-thumbnailMaxWidth" label={t('media.maxWidth')} bind={thumbWidth} type="number" placeholder={t('media.example', { value: video.width })} />
            <Field testId="media-thumbnailMaxHeight" label={t('media.maxHeight')} bind={thumbHeight} type="number" placeholder={t('media.example', { value: video.height })} />
          </view>
          <Button
            testId="media-createVideoThumbnail"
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
          >
            {thumbnail.pending ? t('media.generating') : t('media.generateThumbnail')}
          </Button>
          <ErrorState testId="media-thumbnailError" error={thumbnail.error && errorText(thumbnail.error, t('media.thumbnailFailed'))} />
        </Section>
      )}
      {thumb && (
        <Facts
          title={t('media.thumbnailResult')}
          rows={[
            [t('media.width'), `${thumb.width} px`, 'media-thumbnailResult-width'],
            [t('media.height'), `${thumb.height} px`, 'media-thumbnailResult-height'],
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
          <Button testId="media-previewVideoThumbnail" onClick={() => preview.run({ sources: [{ path: thumb.path }], advance: 'manual' })}>
            {t('media.previewThumbnail')}
          </Button>
        </Facts>
      )}
      {video && (
        <Section title={t('media.compressVideo')} description={t('media.qualityLowMediumOr')}>
          <view className="grid gap-3 grid-cols-2">
            <Field testId="media-videoCompressQuality" label={t('media.quality')} bind={videoQuality} placeholder="medium" />
            <Field testId="media-videoCompressBitrate" label={t('media.bitrateKbps')} bind={bitrate} type="number" placeholder="1200" />
            <Field testId="media-videoCompressFps" label="FPS" bind={fps} type="number" placeholder="30" />
            <Field testId="media-videoCompressResolution" label={t('media.resolutionRatio')} bind={resolution} type="number" placeholder="0.8" />
          </view>
          <Button testId="media-compressSelectedVideo" disabled={compress.pending} onClick={() => compress.run({ path: video.path, options: compressOptions() })}>
            {compress.status === 'streaming' ? t('media.compressingPercent', { progress }) : compress.pending ? t('media.compressing') : t('media.compressVideo')}
          </Button>
          {compress.pending && (
            <view className="gap-3">
              <view data-testid="media-compression-progress" className="flex-row h-2 rounded-full bg-surface-sunken">
                <view className="h-2 rounded-full bg-success" style={{ width: `${progress}%` }} />
              </view>
              <Button variant="secondary" testId="media-cancelVideoCompress" onClick={actions.cancelCompression}>
                {t('media.cancel')}
              </Button>
            </view>
          )}
          <ErrorState testId="media-videoCompressError" error={compress.error && errorText(compress.error, t('media.compressVideoFailed'))} />
        </Section>
      )}
      {result && (
        <Facts
          title={t('media.compressedVideo')}
          rows={[
            [t('media.resolution'), dimensions(result), 'media-videoCompressResult-resolution'],
            [t('media.duration'), seconds(result.durationMs), 'media-videoCompressResult-durationMs'],
            [t('media.fileSize'), fileSize(result.size), 'media-videoCompressResult-size'],
          ]}
        >
          <Path value={result.path} testId="media-videoCompressResult-path" />
          <Button testId="media-previewCompressedVideo" onClick={() => preview.run({ sources: [{ path: result.path, type: 'video' }], advance: 'manual' })}>
            {t('media.previewCompressedVideo')}
          </Button>
        </Facts>
      )}
      <ErrorState error={preview.error && errorText(preview.error, t('media.previewFailed'))} />
    </Page>
  );
}

type Source = 'album' | 'camera' | 'either';
const SOURCES: Record<Source, ('library' | 'camera')[]> = { album: ['library'], camera: ['camera'], either: ['library', 'camera'] };
type Picked = { path: string; type: 'image' | 'video'; width?: number; height?: number };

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
    const picked = await pick.run({ type: video ? 'video' : 'image', sources: SOURCES[source.value], limit, camera });
    if (picked.ok && picked.value) items.set(picked.value);
  };
  const show = () => {
    const durationMs = positive(imageDuration.value);
    preview.run({
      sources: items.value.map(item => ({
        path: item.path,
        type: item.type,
        rotation: rotation.value ?? undefined,
        objectFit: fit.value ?? 'contain',
        durationMs: item.type === 'image' ? durationMs : undefined,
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
      <Button variant="secondary" size="sm" testId={testId} onClick={choose}>
        {t(label, { value: shown })}
      </Button>
    );
  };

  return (
    <Page title={t('title.media')} intro="lx.pick.media / lx.media.preview">
      <Card className="divide-y divide-line">
        <Setting
          testId="media-openSourcePicker"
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
          testId="media-openCountPicker"
          label={t('media.countLimit')}
          value={limit}
          options={Array.from({ length: 9 }, (_, index) => ({ value: index + 1, label: String(index + 1) }))}
          onChange={count.set}
          actions={actions}
          disabled={cameraOnly}
        />
        {video && (
          <Setting
            testId="media-openCameraPicker"
            label={t('media.camera')}
            value={facing.value}
            options={[{ value: 'back', label: t('media.rearCamera') }, { value: 'front', label: t('media.frontCamera') }]}
            onChange={facing.set}
            actions={actions}
          />
        )}
        {video && (
          <Setting
            testId="media-openDurationPicker"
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
            { value: 'manual', label: t('media.manual') },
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
          <Button variant="secondary" size="sm" testId="media-preview-index" onClick={() => hideIndex.set(!hideIndex.value)}>
            {t('media.indexIndicator', { value: hideIndex.value ? t('media.hidden') : t('media.auto') })}
          </Button>
        </view>
        <text className="text-[11px] text-muted">{t('media.nextAdvancesAndFinishes')}</text>
        {!video && <Field testId="media-previewImageDurationMs" label={t('media.imageDurationMs')} bind={imageDuration} type="number" />}
        <Button testId="media-previewSelectedMedia" disabled={!items.value.length || preview.pending} onClick={show}>
          {t('media.previewSelection')}
        </Button>
        {preview.pending && (
          <Button variant="destructive" size="sm" testId="media-cancelPreviewSession" onClick={actions.cancelPreview}>
            {t('media.cancelActivePreview')}
          </Button>
        )}
        {result && (
          <InfoList>
            <InfoRow label={t('media.reason')} value={result.reason} testId="media-preview-reason" />
            <InfoRow label={t('media.index')} value={result.index} testId="media-preview-index-result" />
            <InfoRow label={t('media.source')} value={result.source.path} testId="media-preview-source" />
          </InfoList>
        )}
        <ErrorState testId="media-previewSessionError" error={preview.error && errorText(preview.error, t('media.previewFailed'))} />
        <ErrorState error={pick.error && errorText(pick.error, t('media.operationFailed'))} />
        {video ? (
          <view className="gap-3">
            {items.value.map((item, index) => (
              <Card key={item.path} className="px-4 py-3 gap-1">
                <text className="text-sm font-semibold">{`Video ${index + 1}`}</text>
                <text className="text-xs text-muted">{t('media.tapPreviewForFullscreen')}</text>
                {!!item.width && !!item.height && <text className="text-[11px] text-muted">{dimensions(item)}</text>}
              </Card>
            ))}
            {canAdd && addButton}
          </view>
        ) : (
          <view className="grid gap-3 grid-cols-2">
            {items.value.map((item, index) => (
              <Card key={item.path} className="overflow-hidden">
                <image
                  data-testid={`media-image-${index}`}
                  src={item.path}
                  alt={t('media.selectedImage', { n: index + 1 })}
                  className="h-32 w-full bg-surface-sunken object-cover"
                />
                <text className="px-3 py-3 text-xs font-medium">{`Image ${index + 1}`}</text>
              </Card>
            ))}
            {canAdd && addButton}
          </view>
        )}
      </Section>
    </Page>
  );
}
