import { t, useEnv, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { MetadataList, type MetadataItem } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import { TextInput } from '@liulidesign/core/TextInput';
import type { View } from './$types';

/** A labelled value whose own text carries the test id specs read. */
const fact = (testId: string, label: string, value: string): MetadataItem => ({
  key: testId, label, value, content: <text data-testid={testId} className="text-body text-text break-all">{value}</text>,
});

export function render({ data, actions }: View) {
  const count = useLocal(0);
  const env = useEnv();
  const message = useLocal('');
  const send = async () => {
    await actions.logSurfaceMessage({ message: message.value.trim() });
    message.set('');
  };
  const intro = data.placement === 'window'
    ? t('surface.introWindow')
    : data.placement === 'float'
      ? t('surface.introFloat')
      : t('surface.introPage');
  return (
    <page title={t('title.surface')} data-testid="surface-page" className="bg-canvas text-text">
      <scroll data-testid="surface-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{intro}</text>
          <Section title={t('surface.queryString')} description={t('surface.queryStringLine')}>
            <text data-testid="surface-query" className="font-mono text-sm">
              {data.queryString || t('surface.none')}
            </text>
          </Section>
          <Section title={t('surface.pageLifecycle')} description={t('surface.pageLifecycleLine')}>
            <MetadataList
              label={t('surface.pageLifecycle')}
              items={[
                fact('surface-show-count', t('surface.onshow'), String(data.showCount)),
                fact('surface-hide-count', t('surface.onhide'), String(data.hideCount)),
                fact('surface-lifecycle', t('surface.lastEvent'), data.lastLifecycle),
                fact('surface-top-inset', t('surface.topInset'), String(env.insets.top)),
                fact('surface-appearance', t('surface.appearance'), env.appearance === 'dark' ? t('surface.dark') : t('surface.light')),
              ]}
            />
          </Section>
          <Section title={t('surface.inPageCounter')} description={t('surface.hidePreservesThisCounter')}>
            <text data-testid="surface-counter" className="font-mono text-2xl">
              {String(count.value)}
            </text>
            <Button variant="secondary" data-testid="surface-increment" label={t('surface.increment')} onClick={() => count.set(count.value + 1)} />
          </Section>
          {data.hasOpener ? (
            <Section title={t('surface.fromOpener')} description={t('surface.fromOpenerLine')}>
              <MetadataList label={t('surface.fromOpener')} items={[fact('surface-inbound-count', t('surface.received'), String(data.inboundCount))]} />
              <text data-testid="surface-inbound" className="font-mono text-sm">
                {data.lastInbound || t('surface.none')}
              </text>
            </Section>
          ) : null}
          {data.hasOpener ? (
            <Section title={t('surface.message')} description={t('surface.messageLine')}>
              <TextInput data-testid="surface-message" label={t('surface.messageToParentPage')} bind={message} placeholder={t('surface.messageToParentPage')} />
              <Button variant="primary" data-testid="surface-send-message" label={t('surface.sendThenClose')} isDisabled={!message.value.trim()} clickAction={send} />
            </Section>
          ) : null}
          {data.placement !== 'page' ? (
            <Section title={t('surface.selfActions')} description={t('surface.selfActionsLine')}>
              <Button variant="secondary" data-testid="surface-hide" label={t('surface.hide')} clickAction={actions.hideSelf} />
              <Button variant="destructive" data-testid="surface-close" label={t('surface.close')} clickAction={actions.closeSelf} />
            </Section>
          ) : null}
        </view>
      </scroll>
    </page>
  );
}
