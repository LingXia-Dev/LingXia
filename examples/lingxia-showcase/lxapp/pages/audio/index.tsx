import { t } from '@lingxia/view';
import '../../theme/index.css';
import { Button, Card, Page, Section, Segmented } from '../../shared/ui';
import type { View } from './$types';

const VOLUMES = [0.25, 0.5, 1] as const;

export function render({ data, actions }: View) {
  if (!data.supported) {
    return (
      <Page title={t('title.audio')} testId="audio-page">
        <Card testId="audio-unsupported">
          <text className="text-sm text-muted">{t('audio.unsupported')}</text>
        </Card>
      </Page>
    );
  }

  const pct = Math.max(0, Math.min(100, Math.round(data.progress * 100)));

  return (
    <Page title={t('title.audio')} testId="audio-page">
      <Section title={t('audio.player')} description={t('audio.playerDesc')}>
        <text data-testid="audio-track" className="text-sm font-medium">
          {data.trackTitle || t('audio.nothingLoaded')}
        </text>
        <view className="h-2 rounded-full bg-surface-sunken overflow-hidden">
          <view className="h-full bg-accent-solid" style={{ width: `${pct}%` }} />
        </view>
        <view className="flex-row items-center justify-between">
          <text data-testid="audio-position" className="text-xs text-muted">{data.positionText}</text>
          <text data-testid="audio-status" className="text-xs font-medium text-muted">{data.playback}</text>
          <text className="text-xs text-muted">{data.durationText}</text>
        </view>
        <view className="grid grid-cols-4 gap-2">
          <Button variant="secondary" size="sm" testId="audio-prev" onClick={() => actions.previous()}>
            {t('audio.prev')}
          </Button>
          <Button size="sm" testId="audio-toggle" onClick={() => actions.togglePlay()}>
            {data.playback === 'playing' ? t('audio.pause') : t('audio.play')}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            testId="audio-next"
            disabled={!data.hasNext}
            onClick={() => actions.next()}
          >
            {t('audio.next')}
          </Button>
          <Button variant="secondary" size="sm" testId="audio-stop" onClick={() => actions.stop()}>
            {t('audio.stop')}
          </Button>
        </view>
        <view className="grid grid-cols-2 gap-2">
          <Button variant="secondary" size="sm" onClick={() => actions.seekBy({ deltaMs: -1000 })}>
            {t('audio.seekBack')}
          </Button>
          <Button variant="secondary" size="sm" onClick={() => actions.seekBy({ deltaMs: 1000 })}>
            {t('audio.seekForward')}
          </Button>
        </view>
      </Section>

      <Section title={t('audio.queue')}>
        <view className="divide-y divide-line">
          {data.tracks.map((track, idx) => (
            <button
              key={track.id}
              data-testid={`audio-queue-${idx}`}
              onClick={() => void actions.skipTo({ index: idx })}
              className="py-2.5 px-2 rounded-lg bg-transparent text-left active:bg-surface-sunken"
            >
              <text className={idx === data.index ? 'text-sm font-semibold text-accent' : 'text-sm text-text'}>
                {track.title}
              </text>
            </button>
          ))}
        </view>
      </Section>

      <Section
        title={t('audio.settings')}
        description={t('audio.routeLine', { route: data.routeText || t('audio.routeUnknown') })}
      >
        <text data-testid="audio-route" className="text-xs text-muted">
          {t('audio.routeLine', { route: data.routeText || t('audio.routeUnknown') })}
        </text>
        <Segmented
          testId="audio-repeat"
          value={data.repeat}
          options={[
            { value: 'off', label: t('audio.repeatOff') },
            { value: 'all', label: t('audio.repeatAll') },
            { value: 'one', label: t('audio.repeatOne') },
          ]}
          onChange={(repeat) => actions.setRepeat({ repeat })}
        />
        <view className="grid grid-cols-2 gap-2">
          <Button variant="secondary" size="sm" testId="audio-rate" onClick={() => actions.cycleRate()}>
            {t('audio.rateLabel', { rate: String(data.rate) })}
          </Button>
          <Button variant="secondary" size="sm" testId="audio-mute" onClick={() => actions.toggleMute()}>
            {data.muted ? t('audio.unmute') : t('audio.mute')}
          </Button>
        </view>
        <view className="grid grid-cols-3 gap-2">
          {VOLUMES.map((value) => (
            <Button
              key={String(value)}
              variant={data.volume === value ? 'primary' : 'secondary'}
              size="sm"
              onClick={() => actions.setVolume({ volume: value })}
            >
              {t('audio.volumeLabel', { percent: String(Math.round(value * 100)) })}
            </Button>
          ))}
        </view>
        {data.earpiece && (
          <Button variant="secondary" size="sm" testId="audio-output" onClick={() => actions.toggleOutput()}>
            {data.output === 'earpiece' ? t('audio.useSpeaker') : t('audio.useEarpiece')}
          </Button>
        )}
      </Section>

      <Section title={t('audio.sounds')} description={t('audio.soundsDesc')}>
        <view className="grid grid-cols-4 gap-2">
          <Button
            variant="secondary"
            size="sm"
            disabled={!data.soundReady}
            onClick={() => actions.playSound({ pan: -1 })}
          >
            {t('audio.panLeft')}
          </Button>
          <Button
            size="sm"
            testId="audio-sound"
            disabled={!data.soundReady}
            onClick={() => actions.playSound({ pan: 0 })}
          >
            {t('audio.beep')}
          </Button>
          <Button
            variant="secondary"
            size="sm"
            disabled={!data.soundReady}
            onClick={() => actions.playSound({ pan: 1 })}
          >
            {t('audio.panRight')}
          </Button>
          <Button variant="secondary" size="sm" onClick={() => actions.stopSounds()}>
            {t('audio.stopAll')}
          </Button>
        </view>
      </Section>

      <Section title={t('audio.events')}>
        <view data-testid="audio-events" className="gap-1">
          {data.eventLog.length === 0 ? (
            <text className="text-xs text-muted">{t('audio.noEvents')}</text>
          ) : (
            data.eventLog.map((line, idx) => (
              <text key={`${idx}-${line}`} className="text-xs font-mono text-muted">
                {line}
              </text>
            ))
          )}
        </view>
      </Section>
    </Page>
  );
}
