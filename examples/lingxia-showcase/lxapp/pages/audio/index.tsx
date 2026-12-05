import { t, type Child } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Item, ItemList } from '@liulidesign/core/Item';
import { ProgressBar } from '@liulidesign/core/ProgressBar';
import { Section } from '@liulidesign/core/Section';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import type { View } from './$types';

const VOLUMES = [0.25, 0.5, 1] as const;

function Shell({ children }: { children: Child }) {
  return (
    <page title={t('title.audio')} data-testid="audio-page" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">{children}</view>
      </scroll>
    </page>
  );
}

export function render({ data, actions }: View) {
  if (!data.supported) {
    return (
      <Shell>
        <Card data-testid="audio-unsupported">
          <text className="text-sm text-muted">{t('audio.unsupported')}</text>
        </Card>
      </Shell>
    );
  }

  const pct = Math.max(0, Math.min(100, Math.round(data.progress * 100)));

  return (
    <Shell>
      <Section title={t('audio.player')} description={t('audio.playerDesc')}>
        <text data-testid="audio-track" className="text-sm font-medium">
          {data.trackTitle || t('audio.nothingLoaded')}
        </text>
        <ProgressBar label={t('audio.player')} isLabelHidden value={pct} />
        <view className="flex-row items-center justify-between">
          <text data-testid="audio-position" className="text-xs text-muted">{data.positionText}</text>
          <text data-testid="audio-status" className="text-xs font-medium text-muted">{data.playback}</text>
          <text className="text-xs text-muted">{data.durationText}</text>
        </view>
        <view className="grid grid-cols-4 gap-2">
          <Button variant="secondary" size="sm" data-testid="audio-prev" clickAction={actions.previous} label={t('audio.prev')} />
          <Button variant="primary" size="sm" data-testid="audio-toggle" clickAction={actions.togglePlay} label={data.playback === 'playing' ? t('audio.pause') : t('audio.play')} />
          <Button
            variant="secondary"
            size="sm"
            data-testid="audio-next"
            isDisabled={!data.hasNext}
            clickAction={actions.next}
            label={t('audio.next')}
          />
          <Button variant="secondary" size="sm" data-testid="audio-stop" clickAction={actions.stop} label={t('audio.stop')} />
        </view>
        <view className="grid grid-cols-2 gap-2">
          <Button variant="secondary" size="sm" clickAction={() => actions.seekBy({ deltaMs: -1000 })} label={t('audio.seekBack')} />
          <Button variant="secondary" size="sm" clickAction={() => actions.seekBy({ deltaMs: 1000 })} label={t('audio.seekForward')} />
        </view>
      </Section>

      <Section title={t('audio.queue')}>
        <ItemList label={t('audio.queue')}>
          {data.tracks.map((track, idx) => (
            <Item
              key={track.id}
              data-testid={`audio-queue-${idx}`}
              label={track.title}
              isSelected={idx === data.index}
              onClick={() => actions.skipTo({ index: idx })}
            />
          ))}
        </ItemList>
      </Section>

      <Section
        title={t('audio.settings')}
        description={t('audio.routeLine', { route: data.routeText || t('audio.routeUnknown') })}
      >
        <text data-testid="audio-route" className="text-xs text-muted">
          {t('audio.routeLine', { route: data.routeText || t('audio.routeUnknown') })}
        </text>
        <SegmentedControl
          data-testid="audio-repeat"
          label={t('audio.repeat')}
          value={data.repeat}
          items={[
            { value: 'off', label: t('audio.repeatOff') },
            { value: 'all', label: t('audio.repeatAll') },
            { value: 'one', label: t('audio.repeatOne') },
          ]}
          onChange={repeat => actions.setRepeat({ repeat: repeat as typeof data.repeat })}
        />
        <view className="grid grid-cols-2 gap-2">
          <Button variant="secondary" size="sm" data-testid="audio-rate" clickAction={actions.cycleRate} label={t('audio.rateLabel', { rate: String(data.rate) })} />
          <Button variant="secondary" size="sm" data-testid="audio-mute" clickAction={actions.toggleMute} label={data.muted ? t('audio.unmute') : t('audio.mute')} />
        </view>
        <view className="grid grid-cols-3 gap-2">
          {VOLUMES.map((value) => (
            <Button
              key={String(value)}
              variant={data.volume === value ? 'primary' : 'secondary'}
              size="sm"
              clickAction={() => actions.setVolume({ volume: value })}
              label={t('audio.volumeLabel', { percent: String(Math.round(value * 100)) })}
            />
          ))}
        </view>
        {data.earpiece && (
          <Button variant="secondary" size="sm" data-testid="audio-output" clickAction={actions.toggleOutput} label={data.output === 'earpiece' ? t('audio.useSpeaker') : t('audio.useEarpiece')} />
        )}
      </Section>

      <Section title={t('audio.sounds')} description={t('audio.soundsDesc')}>
        <view className="grid grid-cols-4 gap-2">
          <Button
            variant="secondary"
            size="sm"
            isDisabled={!data.soundReady}
            clickAction={() => actions.playSound({ pan: -1 })}
            label={t('audio.panLeft')}
          />
          <Button
            variant="primary"
            size="sm"
            data-testid="audio-sound"
            isDisabled={!data.soundReady}
            clickAction={() => actions.playSound({ pan: 0 })}
            label={t('audio.beep')}
          />
          <Button
            variant="secondary"
            size="sm"
            isDisabled={!data.soundReady}
            clickAction={() => actions.playSound({ pan: 1 })}
            label={t('audio.panRight')}
          />
          <Button variant="secondary" size="sm" clickAction={actions.stopSounds} label={t('audio.stopAll')} />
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
    </Shell>
  );
}
