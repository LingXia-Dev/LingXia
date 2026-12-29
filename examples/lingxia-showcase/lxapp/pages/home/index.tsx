import { cx, errorText, t, useAction, useEnv, useLocal } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { SegmentedControl } from '@liulidesign/core/SegmentedControl';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render({ data, actions }: View) {
  const env = useEnv();
  const name = useLocal('');
  const send = useAction(actions.greet);
  const setAppearance = useAction(actions.setAppearance);
  const setLanguage = useAction(actions.setDisplayLanguage);
  const openLiquidGlass = useAction(actions.openLiquidGlass);
  const photo = useLocal(false);
  const trimmed = name.value.trim();
  const greet = () => {
    if (trimmed && !send.pending) send.run({ name: trimmed });
  };
  const greeting = send.error
    ? t('home.sendFailed')
    : data.greetCount > 0
      ? t('home.greeting', { name: data.greetName, count: data.greetCount, at: data.greetedAt })
      : t('home.defaultGreeting');
  return (
    <page title={t('title.home')} data-testid="home-page" className="bg-canvas">
      {Boolean(data.imageUrl) && <image data-testid="home-background" src={data.imageUrl} alt="" className="absolute inset-0 object-cover" onLoad={() => photo.set(true)} onError={() => photo.set(false)} />}
      {/* In dark the photo's bright sky would sit under light status-bar glyphs: dim it toward the canvas. */}
      {photo.value && env.appearance === 'dark' && <view data-testid="home-background-dim" className="absolute inset-0 bg-canvas/55" />}
      {photo.value && <view data-testid="home-background-overlay" className="absolute inset-0 bg-linear-to-b from-transparent via-transparent to-scrim" />}
      <scroll data-testid="home-scroll" className="grow basis-0">
        <view className="min-h-full px-5 py-10 items-center justify-center gap-4">
          <Card data-testid="home-card" padding="lg" className="w-full max-w-sm gap-3 bg-surface/80 backdrop-blur-xl shadow-lg border-line/60">
            <view data-testid="home-header" className="items-center gap-1 pb-3">
              <image data-testid="home-logo" src="public/AppIcon.png" alt="" className="w-16 h-16 mb-2 rounded-2xl object-contain" />
              <text translate="no" data-testid="home-title" className="text-[17px] font-semibold">
                LingXia
              </text>
              <text data-testid="home-tagline" className="text-[13px] text-muted text-center line-clamp-2">
                {t('home.tagline')}
              </text>
            </view>
            <input
              data-testid="home-name"
              aria-label={t('home.nameLabel')}
              bind={name}
              disabled={send.pending}
              placeholder={t('home.namePlaceholder')}
              onSubmit={greet}
              className="min-h-11 px-4 py-2 rounded-lg bg-surface-sunken text-[17px] placeholder:text-muted focus:ring-2 focus:ring-focus"
            />
            <Button
              variant="primary"
              size="lg"
              data-testid="home-greet"
              label={send.pending ? t('home.sending') : t('home.sayHello')}
              disabled={!trimmed || send.pending}
              onClick={greet}
            />
            <Button variant="secondary" size="md" data-testid="home-liquid-glass" label="Liquid Glass" onClick={() => openLiquidGlass.run()} />
            {Boolean(greeting) && <Banner tone={send.error ? 'danger' : 'success'} data-testid="home-greeting" title={greeting} />}
            <view className="gap-1.5 pt-2">
              <view className="flex-row justify-between">
                <text className="text-[11px] font-medium text-muted">{t('home.appearance')}</text>
                <text data-testid="home-appearance-resolved" className="text-[11px] text-muted">
                  {env.appearance === 'dark' ? t('home.appearanceDark') : t('home.appearanceLight')}
                </text>
              </view>
              <SegmentedControl
                data-testid="home-appearance"
                label={t('home.appearance')}
                size="sm"
                value={data.appearancePreference}
                onChange={setAppearance.run}
                items={[
                  { value: 'auto', label: t('home.appearanceAuto') },
                  { value: 'light', label: t('home.appearanceLight') },
                  { value: 'dark', label: t('home.appearanceDark') },
                ]}
              />
              {setAppearance.error && <text className="text-[11px] text-danger">{errorText(setAppearance.error, t('home.appearanceUnavailable'))}</text>}
            </view>
            <view className="gap-1.5 pt-1">
              <view className="flex-row justify-between">
                <text className="text-[11px] font-medium text-muted">{t('home.language')}</text>
                <text data-testid="home-language-resolved" className="text-[11px] text-muted">
                  {env.language.startsWith('zh') ? t('home.languageZh') : t('home.languageEn')}
                </text>
              </view>
              <SegmentedControl
                data-testid="home-language"
                label={t('home.language')}
                size="sm"
                value={data.languagePreference}
                onChange={setLanguage.run}
                items={[
                  { value: 'auto', label: t('home.languageAuto') },
                  { value: 'en-US', label: t('home.languageEn') },
                  { value: 'zh-CN', label: t('home.languageZh') },
                ]}
              />
              {setLanguage.error && <text className="text-[11px] text-danger">{errorText(setLanguage.error, t('home.languageUnavailable'))}</text>}
            </view>
            {Boolean(data.appVersion) && (
              <text data-testid="home-version" className="text-[10px] font-medium text-muted">
                {data.appVersion}
              </text>
            )}
          </Card>
          <view className="flex-row max-w-full px-4 py-2 gap-2 items-center rounded-full bg-surface/70 backdrop-blur-md">
            <view className={cx('shrink-0 w-1.5 h-1.5 rounded-full', data.publicIp === null ? 'bg-danger' : 'bg-success')} />
            <text className="shrink-0 text-xs font-medium tracking-wide text-text">{t('home.myIp')}</text>
            <text data-testid="home-ip" className="min-w-0 grow truncate text-xs font-mono text-muted">
              {data.publicIp === null ? t('home.ipUnavailable') : data.publicIp || t('home.ipLoading')}
            </text>
          </view>
        </view>
      </scroll>
    </page>
  );
}
