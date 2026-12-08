import { t, useAction, useLocal } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';
import type { PageConfig } from '@lingxia/logic';

export const config = { navigationBar: 'none' } satisfies PageConfig;

// Pages are built from Liuli parts: `lingxia ui search <what the user sees>` finds one,
// `lingxia ui patterns` lists whole pages `lingxia ui scaffold` writes.
export function render({ data, actions }: View) {
  const name = useLocal('');
  const greeting = useLocal('');
  const greet = useAction(actions.greet, {
    onData: word => greeting.set(greeting.value ? `${greeting.value} ${word}` : word),
  });
  const reset = useAction(actions.reset);
  const trimmed = name.value.trim();
  const streaming = greet.pending;
  const submit = () => {
    if (!trimmed || streaming) return;
    greeting.set('');
    greet.run({ name: trimmed });
  };

  return (
    <page title={t('home.title')} className="p-4 gap-4">
      <view className="w-full gap-6 md:max-w-[440px] md:self-center">
        <view className="gap-1.5 pt-2">
          <text data-testid="home-title" role="heading" aria-level={1} className="text-display font-semibold tracking-tight text-text">
            {t('home.heading')}
          </text>
          <text className="text-body text-muted">{t('home.lead')}</text>
        </view>
        <Card padding="lg">
          <view className="gap-4">
            <TextInput
              bind={name}
              label={t('home.name')}
              placeholder={t('home.namePlaceholder')}
              enterKeyHint="send"
              onSubmit={submit}
              data-testid="home-name"
            />
            <Button
              label={t('home.greet')}
              variant="primary"
              width="fill"
              isDisabled={!trimmed}
              isLoading={streaming}
              onClick={submit}
              data-testid="home-greet"
            />
            {greeting.value ? (
              <text role="status" data-testid="home-greeting" className="text-body text-text">{greeting.value}</text>
            ) : null}
          </view>
        </Card>
        {data.greetCount > 0 ? (
          <view className="flex-row items-center justify-between gap-3">
            <text className="text-footnote text-muted">{t('home.greeted', { count: data.greetCount })}</text>
            <Button label={t('home.reset')} variant="ghost" size="sm" isDisabled={reset.pending} onClick={() => reset.run()} data-testid="home-reset" />
          </view>
        ) : null}
      </view>
    </page>
  );
}
