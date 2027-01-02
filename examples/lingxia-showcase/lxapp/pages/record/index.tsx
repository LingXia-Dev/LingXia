import { cx, t, useAction, useEnv, useLocal, type Child } from '@lingxia/view';
import { AlertDialog } from '@liulidesign/core/AlertDialog';
import { AudioPlayer } from '@liulidesign/core/AudioPlayer';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Dialog } from '@liulidesign/core/Dialog';
import { Icon, type IconRef } from '@liulidesign/core/Icon';
import { IconButton } from '@liulidesign/core/IconButton';
import { Item, ItemList } from '@liulidesign/core/Item';
import { Progress } from '@liulidesign/core/Progress';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import { Combobox } from '@liulidesign/core/Combobox';
import { Spinner } from '@liulidesign/core/Spinner';
import { StatusDot, type StatusDotTone } from '@liulidesign/core/StatusDot';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';
import { languages } from './languages';

const providers = { openai: 'OpenAI', qwen: 'Qwen', deepseek: 'DeepSeek' } as const;

const unspaced = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}\u3000-\u303f\uff00-\uffef]/u;

/** What goes between settled words and the ones still changing: a space, in scripts that separate words. */
const gap = (text: string, partial: string) =>
  (/\S$/.test(text) && /^[\p{L}\p{N}]/u.test(partial) && !unspaced.test(text.slice(-1)) && !unspaced.test(partial.slice(0, 1)) ? ' ' : '');

type WaveTone = 'danger-mark' | 'accent' | 'line-strong';

/** The latest input peaks, newest at the end and fading with age; a row of dots while there are none. */
function Waveform({ levels, tone }: { levels: readonly number[]; tone: WaveTone }) {
  return (
    <canvas
      aria-label={t('speech.level')}
      data-testid="record-waveform"
      className="h-16"
      paint={(ctx, { width, height }) => {
        const pitch = width / levels.length;
        const bar = Math.min(6, pitch * 0.5);
        const fade = ctx.createLinearGradient(0, 0, width, 0);
        fade.addColorStop(0, `${tone}/20`);
        fade.addColorStop(0.6, tone);
        ctx.strokeStyle = fade;
        ctx.lineWidth = bar;
        ctx.lineCap = 'round';
        ctx.beginPath();
        levels.forEach((level, index) => {
          const x = (index + 0.5) * pitch;
          // A peak is linear amplitude; its root keeps quiet speech visible.
          const reach = Math.max(0.1, (Math.sqrt(level) * (height - bar)) / 2);
          ctx.moveTo(x, height / 2 - reach);
          ctx.lineTo(x, height / 2 + reach);
        });
        ctx.stroke();
      }}
    />
  );
}

/** One button for both, so keyboard and screen reader focus stays on it from start to stop. */
function RecordButton({ recording, opening, disabled, level, onStart, onStop }: {
  recording: boolean;
  opening: boolean;
  disabled: boolean;
  level: number;
  onStart: () => void;
  onStop: () => void;
}) {
  const { reducedMotion } = useEnv();
  return (
    <view className="relative size-14 items-center justify-center">
      {recording && (
        <view
          aria-hidden
          className="absolute inset-0 rounded-full bg-danger-mark/20 transition-transform duration-fast ease-standard"
          style={{ scale: reducedMotion ? 1.15 : 1.1 + Math.sqrt(level) * 0.3 }}
        />
      )}
      <button
        aria-label={t(recording ? 'audio.stop' : opening ? 'record.opening' : 'record.start')}
        aria-busy={opening || undefined}
        data-testid={recording ? 'record-stop' : 'record-start'}
        disabled={disabled}
        onClick={() => {
          if (recording) onStop();
          else if (!opening) onStart();
        }}
        className={cx(
          'size-14 items-center justify-center rounded-full transition-[transform,background-color] duration-fast ease-standard motion-safe:active:scale-95 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 disabled:bg-text/8 disabled:text-muted',
          recording
            ? 'bg-danger-solid text-on-danger-solid hover:bg-danger-solid-hover active:bg-danger-solid-pressed'
            : 'bg-accent-solid text-on-accent-solid hover:bg-accent-solid-hover active:bg-accent-solid-pressed',
        )}
      >
        <Icon
          name={recording ? 'stop' : 'microphone'}
          size="lg"
          className={cx(opening && 'motion-safe:animate-pulse')}
        />
      </button>
    </view>
  );
}

/** A quieter action beside the record button. */
function DockAction({ label, icon, action, 'data-testid': testId }: {
  label: string;
  icon: IconRef;
  action: () => void | Promise<unknown>;
  'data-testid': string;
}) {
  return (
    <view className="items-center transition-opacity duration-base ease-standard starting:opacity-0">
      <IconButton
        label={label}
        icon={icon}
        size="lg"
        variant="tonal"
        clickAction={action}
        className="rounded-full"
        data-testid={testId}
      />
    </view>
  );
}

/** Downloads the chosen language's model: the button, then its progress, and why it failed. */
function ModelDownload({ data, actions, testId }: View & { testId: string }) {
  return (
    <>
      {data.modelError && (
        <Banner tone="danger" title={t('speech.modelErrorTitle')} description={t('speech.modelError')} data-testid={`${testId}-error`} />
      )}
      {data.downloading ? (
        <>
          <Progress label={t('speech.downloading')} value={data.progress} valueLabel={`${data.progress}%`} data-testid={`${testId}-progress`} />
          <Button variant="tonal" label={t('common.cancel')} clickAction={actions.cancelDownload} data-testid={`${testId}-cancel`} />
        </>
      ) : data.downloadBytes > 0 ? (
        <Button
          variant="primary"
          size="lg"
          startIcon="download"
          label={t('speech.install', { mb: (data.downloadBytes / 1048576).toFixed(1) })}
          // Not a clickAction: the download outlives the press, and its progress takes the button's place.
          onClick={() => { void actions.install(); }}
          data-testid={testId}
        />
      ) : (
        <Button
          variant="tonal"
          startIcon="refresh"
          label={t('common.retry')}
          clickAction={() => actions.language({ language: data.language })}
          data-testid={`${testId}-retry`}
        />
      )}
    </>
  );
}

function CopyText({ text, copy }: { text: string; copy: (payload: { text: string }) => unknown }) {
  const copied = useLocal(false);
  return (
    <IconButton
      size="sm"
      edge="end"
      icon={copied.value ? 'check' : 'copy'}
      label={t(copied.value ? 'speech.copied' : 'speech.copy')}
      disabled={!text}
      clickAction={async () => {
        await copy({ text });
        copied.set(true);
      }}
    />
  );
}

/** A labeled choice in the settings sheet; the control inside carries the same name. */
function Setting({ label, note, children }: { label: string; note?: string; children: Child }) {
  return (
    <view className="gap-2">
      <text aria-hidden className="text-sm font-medium">{label}</text>
      {children}
      {note !== undefined && <text className="text-sm text-muted">{note}</text>}
    </view>
  );
}

function LanguageChoice({ value, disabled, onChange }: {
  value: string;
  disabled: boolean;
  onChange: (language: string) => void;
}) {
  const query = useLocal('');
  const term = query.value.trim().toLowerCase();
  return (
    <Combobox
      onQueryChange={query.set}
      hasCloseButton
      label={t('speech.language')}
      labelHidden
      value={value}
      disabled={disabled}
      onChange={next => { if (next) onChange(next); }}
      data-testid="speech-language"
      items={languages.filter(item => item.search.includes(term) || item.label.toLowerCase().includes(term))}
    />
  );
}

export function render({ data, actions }: View) {
  const source = useLocal<'local' | 'cloud' | 'recorder'>('local');
  const provider = useLocal<keyof typeof providers>('openai');
  const mode = useLocal<'live' | 'file'>('live');
  const code = useLocal('');
  const rate = useLocal<'16' | '24'>('16');
  const sheet = useLocal<'closed' | 'settings' | 'key'>('closed');
  const removing = useLocal(false);
  const start = useAction(actions.start);

  const busy = data.opening || data.recording || data.working || data.downloading;
  const local = source.value === 'local';
  const cloud = source.value === 'cloud';
  const plain = source.value === 'recorder';
  const live = mode.value === 'live' && (!cloud || provider.value !== 'deepseek');
  const engine = local ? 'tiny' : provider.value;
  const sampleRate = plain ? (rate.value === '16' ? 16000 : 24000) : engine === 'openai' && live ? 24000 : 16000;
  const hasKey = code.value.trim() !== '';
  const ready = local ? data.installed : !cloud || hasKey;
  const asr = () => ({ engine, live, apiKey: cloud ? code.value : '' } as const);

  const selected = languages.find(item => item.value === data.language);
  const language = selected?.label ?? data.language;
  const shared = languages.filter(item => item.pack === selected?.pack).map(item => item.label).join(', ');
  const service = providers[provider.value];
  const timing = t(live ? 'speech.live' : 'speech.file');
  const summary = (local
    ? ['TinyASR', language, timing]
    : cloud
      ? [service, timing]
      : [`${sampleRate / 1000} kHz`, t('record.local')]).join(' · ');

  // Nothing is known of the pack until its size or a failure arrives.
  const needsModel = local && !data.installed && (data.downloading || data.downloadBytes > 0 || data.modelError);
  const needsKey = cloud && !hasKey;

  const saved = data.size > 0;
  const taken = data.recording || saved;
  // Until a model or a key is there, setting it up is the whole page: no recorder that cannot record.
  const recorder = ready || taken || data.opening || !data.supported;
  const status: { label: string; tone: StatusDotTone } = data.recording
    ? { label: t('record.recording'), tone: 'danger' }
    : data.opening
      ? { label: t('record.opening'), tone: 'neutral' }
      : saved
        ? { label: t('record.saved', { kb: Math.ceil(data.size / 1024), khz: data.clipRate / 1000 }), tone: 'success' }
        : !data.supported
          ? { label: t('record.unavailable'), tone: 'warning' }
          : { label: t('record.ready'), tone: 'accent' };

  const spoken = data.text !== '' || data.partial !== '';
  const latest = spoken || data.recording || data.working ? undefined : data.results[0];
  const others = latest ? data.results.slice(1) : data.results;
  const wrongRate = local && saved && data.clipRate !== 16000;
  const showsTranscript = !plain && ((!needsModel && !needsKey) || saved || data.recording);

  return (
    <page title={t('record.title')} data-testid="record-page" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-xl self-center gap-4 px-4 pt-4 pb-6">
          <view className="gap-2">
            <SegmentedControl
              label={t('speech.source')}
              bind={source}
              onChange={() => code.set('')}
              data-testid="speech-source"
              items={[
                { value: 'local', label: t('speech.local'), disabled: busy },
                { value: 'cloud', label: t('speech.cloud'), disabled: busy },
                { value: 'recorder', label: t('speech.recorder'), disabled: busy },
              ]}
            />
            <button
              aria-label={t('speech.settingsFor', { summary })}
              data-testid="record-settings"
              disabled={busy}
              onClick={() => sheet.set('settings')}
              className="self-center max-w-full min-h-control-sm flex-row items-center gap-2 px-3 py-1.5 rounded-full bg-text/6 transition-colors duration-fast ease-standard hover:bg-text/10 active:bg-text/14 focus-visible:ring-2 focus-visible:ring-focus focus-visible:ring-offset-2 disabled:opacity-60"
            >
              <Icon name={local ? 'lock' : cloud ? 'cloud' : 'microphone'} size="sm" className="text-muted" />
              <text className="min-w-0 text-sm font-medium truncate">{summary}</text>
              <Icon name="sliders" size="sm" className="text-muted" />
            </button>
            {cloud && (
              <text data-testid="speech-shared" className="text-xs text-muted text-center">
                {t('speech.shared', { provider: service })}
              </text>
            )}
          </view>

          {recorder && (
            <view className="gap-4">
              <view className="items-center gap-1">
                <view role="status">
                  <StatusDot size="sm" label={status.label} tone={status.tone} pulsing={data.recording} data-testid="record-status" />
                </view>
                <text data-testid="record-time" className="text-6xl font-light tracking-tight tabular-nums text-center">
                  {t.rich('record.seconds', {
                    time: (taken ? data.durationMs / 1000 : 0).toFixed(1),
                    unit: contents => <span className="text-2xl font-normal tracking-normal text-muted">{contents}</span>,
                  })}
                </text>
              </view>
              <Waveform
                levels={taken ? data.levels : data.levels.map(() => 0)}
                tone={data.recording ? 'danger-mark' : saved ? 'accent' : 'line-strong'}
              />
            </view>
          )}

          {data.denied && <Banner tone="warning" title={t('record.deniedTitle')} description={t('record.denied')} action={{ label: t('record.openSettings'), onClick: () => { void actions.openSettings(); } }} data-testid="record-denied" />}
          {data.failed && <Banner tone="danger" title={t('record.failedTitle')} description={t('record.failed')} data-testid="record-failed" />}
          {data.asrFailed && !plain && taken && (
            <Banner tone="danger" title={t('speech.failedTitle')} description={t('speech.failed')} data-testid="speech-failed" />
          )}
          {saved && data.audio && (
            <AudioPlayer
              variant="compact"
              label={t('record.clip')}
              state={data.audio}
              onPlay={() => { void actions.play(); }}
              onPause={() => { void actions.pause(); }}
              data-testid="record-player"
            />
          )}
          {local && data.modelError && !needsModel && (
            <Banner tone="danger" title={t('speech.modelErrorTitle')} description={t('speech.modelError')} data-testid="speech-model-error" />
          )}

          {needsModel && (
            <Card data-testid="speech-model-setup">
              <view className="gap-1">
                <text role="heading" aria-level={2} className="text-lg font-semibold">{t('speech.modelTitle')}</text>
                <text className="text-sm text-muted">{t('speech.privacy')}</text>
              </view>
              <LanguageChoice value={data.language} disabled={busy} onChange={next => actions.language({ language: next })} />
              <ModelDownload data={data} actions={actions} testId="speech-install" />
            </Card>
          )}

          {needsKey && (
            <Card data-testid="speech-key-setup">
              <view className="gap-1">
                <text role="heading" aria-level={2} className="text-lg font-semibold">{t('speech.keyTitle')}</text>
                <text className="text-sm text-muted">{t('speech.keyDetail')}</text>
              </view>
              <Button
                variant="primary"
                size="lg"
                startIcon="key"
                label={t('speech.key')}
                disabled={busy}
                onClick={() => sheet.set('key')}
                data-testid="speech-key"
              />
            </Card>
          )}

          {showsTranscript && (
            <Card className="min-h-44" data-testid="speech-transcript">
              <view className="flex-row items-center justify-between gap-3 min-h-control-sm">
                <text role="heading" aria-level={2} className="shrink min-w-0 text-sm font-semibold text-muted truncate">
                  {latest ? latest.engine : t('speech.transcript')}
                </text>
                {latest && <CopyText key={`${latest.engine}-${latest.elapsed}`} text={latest.text} copy={actions.copy} />}
              </view>
              {spoken || latest ? (
                // One text from first word to final result, so settling neither moves it nor announces each guess.
                <text
                  dir="auto"
                  aria-live={latest ? 'polite' : 'off'}
                  className={cx('text-xl leading-relaxed select-text break-words', latest && !latest.text && 'text-muted')}
                >
                  {latest ? latest.text || t('speech.empty') : data.text}
                  {gap(data.text, data.partial)}
                  <span className="text-muted">{data.partial}</span>
                </text>
              ) : data.working && !data.recording ? (
                <view className="flex-row items-center gap-3">
                  <Spinner size="sm" label={t('speech.working')} labelHidden />
                  <text aria-hidden className="text-lg text-muted">{t('speech.working')}</text>
                </view>
              ) : (
                <text className="text-lg text-muted">
                  {t(saved ? 'speech.none' : live ? 'speech.hintLive' : 'speech.hintFile')}
                </text>
              )}
              {latest && (
                <text className="text-xs text-muted tabular-nums">
                  {t('speech.latency', { first: latest.first, total: latest.elapsed })}
                </text>
              )}
              {saved && !busy && (
                <Button
                  variant="tonal"
                  startIcon={cloud ? 'send' : 'refresh'}
                  disabled={!ready || wrongRate}
                  label={cloud ? t('speech.send', { provider: service }) : t('speech.retry')}
                  clickAction={() => actions.retry(asr())}
                  data-testid="speech-retry"
                />
              )}
              {wrongRate && <text className="text-sm text-muted">{t('speech.rate')}</text>}
            </Card>
          )}

          {!plain && others.length > 0 && (
            <view className="gap-2">
              <text role="heading" aria-level={2} className="px-1 text-sm font-semibold text-muted">{t('speech.compare')}</text>
              <view className="rounded-container border border-line bg-surface divide-y divide-line">
                {others.map((result, index) => (
                  <view key={others.length - index} className="gap-1 px-4 py-3">
                    <view className="flex-row items-center justify-between gap-3">
                      <text className="shrink min-w-0 text-sm font-medium truncate">{result.engine}</text>
                      <CopyText text={result.text} copy={actions.copy} />
                    </view>
                    <text dir="auto" className={cx('text-base select-text break-words', !result.text && 'text-muted')}>
                      {result.text || t('speech.empty')}
                    </text>
                    <text className="text-xs text-muted tabular-nums">
                      {t('speech.latency', { first: result.first, total: result.elapsed })}
                    </text>
                  </view>
                ))}
              </view>
            </view>
          )}

          <Dialog
            placement="bottom"
            hasCloseButton
            open={sheet.value !== 'closed'}
            onOpenChange={open => { if (!open) sheet.set('closed'); }}
            label={t('speech.settings')}
            data-testid="record-sheet"
          >
            <view className="gap-5">
              {cloud && (
                <Setting
                  label={t('speech.provider')}
                  note={provider.value === 'deepseek' ? t('speech.fileOnly', { provider: service }) : undefined}
                >
                  <SegmentedControl
                    label={t('speech.provider')}
                    bind={provider}
                    onChange={() => code.set('')}
                    data-testid="speech-provider"
                    items={[
                      { value: 'openai', label: providers.openai, disabled: busy },
                      { value: 'qwen', label: providers.qwen, disabled: busy },
                      { value: 'deepseek', label: providers.deepseek, disabled: busy },
                    ]}
                  />
                </Setting>
              )}
              {local && (
                <Setting label={t('speech.language')}>
                  <LanguageChoice value={data.language} disabled={busy} onChange={next => actions.language({ language: next })} />
                </Setting>
              )}
              {!plain && (
                <Setting label={t('speech.mode')}>
                  <SegmentedControl
                    label={t('speech.mode')}
                    value={live ? 'live' : 'file'}
                    onChange={next => mode.set(next)}
                    data-testid="speech-mode"
                    items={[
                      { value: 'live', label: t('speech.live'), disabled: busy || engine === 'deepseek' },
                      { value: 'file', label: t('speech.file'), disabled: busy },
                    ]}
                  />
                </Setting>
              )}
              {cloud && (
                <>
                  <TextInput
                    bind={code}
                    type="password"
                    spellCheck={false}
                    hasClear
                    label={t('speech.code', { provider: service })}
                    description={t('speech.codeHint')}
                    disabled={busy}
                    autoFocus={sheet.value === 'key'}
                    autoCapitalize="none"
                    enterKeyHint="done"
                    onSubmit={() => sheet.set('closed')}
                    data-testid="speech-code"
                  />
                  <text className="text-sm text-muted">{t('speech.notice')}</text>
                </>
              )}
              {needsModel && (
                <Setting label={t('speech.model', { language })} note={t('speech.privacy')}>
                  <ModelDownload data={data} actions={actions} testId="speech-sheet-install" />
                </Setting>
              )}
              {local && data.installed && (
                <ItemList label={t('speech.model', { language })} description={t('speech.privacy')}>
                  <Item
                    startIcon="check"
                    label={t('speech.model', { language })}
                    description={t('speech.modelReady')}
                    data-testid="speech-model"
                  />
                  <Item
                    variant="destructive"
                    label={t('speech.remove', { language })}
                    disabled={busy}
                    onClick={() => {
                      sheet.set('closed');
                      removing.set(true);
                    }}
                    data-testid="speech-remove"
                  />
                </ItemList>
              )}
              {plain && (
                <Setting label={t('record.rate')}>
                  <SegmentedControl
                    label={t('record.rate')}
                    bind={rate}
                    data-testid="record-rate"
                    items={[
                      { value: '16', label: '16 kHz', disabled: busy },
                      { value: '24', label: '24 kHz', disabled: busy },
                    ]}
                  />
                </Setting>
              )}
            </view>
          </Dialog>
          <AlertDialog
            open={removing.value}
            onOpenChange={next => removing.set(next)}
            label={t('speech.removeTitle', { language })}
            description={t('speech.removeDetail', { language: shared })}
            confirmLabel={t('speech.removeConfirm')}
            confirmAction={() => actions.remove()}
            destructive
            data-testid="speech-remove-confirm"
          />
        </view>
      </scroll>

      {/* Outside the scroll: Stop stays in reach however long the transcript grows. */}
      {recorder && (
        <view className="shrink-0 border-t border-line">
          <view className="w-full max-w-md self-center grid grid-cols-3 items-center px-4 py-3">
            <view>
              {(data.recording || data.working) && (
                <DockAction label={t('common.cancel')} icon="close" action={actions.cancel} data-testid="record-cancel" />
              )}
            </view>
            <view className="items-center">
              <RecordButton
                recording={data.recording}
                opening={data.opening}
                disabled={!data.recording && !data.opening && (!data.supported || busy || !ready)}
                level={data.levels[data.levels.length - 1] ?? 0}
                onStart={() => {
                  void start.run({ rate: sampleRate, asr: plain ? undefined : asr() });
                }}
                onStop={() => { void actions.stop(); }}
              />
            </view>
          </view>
        </view>
      )}
    </page>
  );
}
