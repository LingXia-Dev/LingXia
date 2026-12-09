// What a page knows about its screen: the environment values it lays out from, one readout each.
import { useEnv } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Readout, useSay } from './demo';
import { labels } from './text';

const round = (n: number) => String(Math.round(n * 10) / 10);
const edges = (box: { top: number; right: number; bottom: number; left: number }) =>
  ([['top', box.top], ['right', box.right], ['bottom', box.bottom], ['left', box.left]] as const);

/** The capsule as a readout value: `x,y,width,height`, or `none`. */
export function capsuleState(capsule: { x: number; y: number; width: number; height: number } | null): string {
  return capsule ? [capsule.x, capsule.y, capsule.width, capsule.height].map(round).join(',') : 'none';
}

export function ScreenFacts() {
  const env = useEnv();
  const t = useSay();
  const row = 'flex-row gap-2 items-baseline';
  const name = 'w-24 text-xs text-muted';
  const capsule = capsuleState(env.capsule);
  return (
    <view className="gap-1">
      {([['safe', labels.envSafe, env.safeArea], ['insets', labels.envInsets, env.insets]] as const).map(([key, label, box]) => (
        <view key={key} className={row}>
          <text className={name}>{t(label)}</text>
          {edges(box).map(([edge, value]) => (
            <Readout key={edge} data-testid={`lab-env-${key}-${edge}`} state={round(value)}>{`${edge[0]} ${round(value)}`}</Readout>
          ))}
        </view>
      ))}
      <view className={row}>
        <text className={name}>{t(labels.envCapsule)}</text>
        <Readout data-testid="lab-env-capsule" state={capsule}>{capsule === 'none' ? t(labels.envNone) : capsule}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envSize)}</text>
        <Readout translate="no" data-testid="lab-env-size-class" state={env.sizeClass ?? 'compact'}>{env.sizeClass ?? 'compact'}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envTextScale)}</text>
        <Readout data-testid="lab-env-text-scale" state={String(env.textScale)}>{`×${env.textScale}`}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envContrast)}</text>
        <Readout translate="no" data-testid="lab-env-contrast" state={env.highContrast ? 'high' : 'standard'}>{env.highContrast ? 'high' : 'standard'}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envTheme)}</text>
        <Readout data-testid="lab-env-appearance" state={env.appearance}>{env.appearance}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envMotion)}</text>
        <Readout translate="no" data-testid="lab-env-reduced-motion" state={env.reducedMotion ? 'reduce' : 'full'}>{env.reducedMotion ? 'reduce' : 'full'}</Readout>
        <Readout data-testid="lab-env-duration-scale" state={round(env.animatorDurationScale)}>{`×${round(env.animatorDurationScale)}`}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envViewport)}</text>
        <Readout data-testid="lab-env-viewport" state={`${round(env.viewport.width)},${round(env.viewport.height)}`}>{`${round(env.viewport.width)} × ${round(env.viewport.height)}`}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envKeyboard)}</text>
        <Readout data-testid="lab-env-keyboard" state={round(env.keyboard.height)}>{round(env.keyboard.height)}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envDevice)}</text>
        <Readout data-testid="lab-env-pointer" state={env.pointer}>{env.pointer}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envLanguage)}</text>
        <Readout data-testid="lab-env-language" state={env.language}>{env.language}</Readout>
        <Readout data-testid="lab-env-direction" state={env.direction}>{env.direction}</Readout>
        <Readout data-testid="lab-env-hour-cycle" state={env.hourCycle}>{env.hourCycle}</Readout>
      </view>
      <view className={row}>
        <text className={name}>{t(labels.envRenderer)}</text>
        <Readout translate="no" data-testid="lab-env-renderer" state={env.renderer?.fallback ?? 'gpu'}>{env.renderer?.fallback ? `cpu (${env.renderer.fallback})` : 'gpu'}</Readout>
      </view>
    </view>
  );
}

export function ScreenDemo() {
  const t = useSay();
  return (
    <>
      <ScreenFacts />
      <view className="flex-row">
        <Button data-testid="lab-env-open" size="sm" variant="secondary" to={{ page: 'view-screen' }} label={t(labels.envOpen)} />
      </view>
    </>
  );
}
