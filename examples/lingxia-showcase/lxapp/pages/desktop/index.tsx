import { t, useAction, useEnv, type CallAction } from '@lingxia/view';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import type { View } from './$types';

/** One thing only a desktop does: what it is, one line, one button. */
function Demo({ id, title, line, button, onClick, said }: {
  id: string;
  title: string;
  line: string;
  button: string;
  onClick: CallAction<[], unknown>;
  said?: string;
}) {
  const open = useAction(onClick);
  return (
    <Card data-testid={`desktop-${id}`}>
      <view className="flex-row items-center gap-4">
        <view className="grow basis-0 min-w-0 gap-0.5">
          <text role="heading" aria-level={2} className="text-sm font-semibold">{title}</text>
          <text className="text-xs text-muted line-clamp-2">{line}</text>
        </view>
        <Button size="sm" variant="secondary" data-testid={`desktop-${id}-open`} label={button} onClick={open.run} className="shrink-0" />
      </view>
      <Banner error={open.error} fallback={t('desktop.openFailed')} />
      {said ? <Banner tone="success" data-testid={`desktop-${id}-said`} title={t('desktop.said', { message: said })} /> : null}
    </Card>
  );
}

export function render({ data, actions }: View) {
  const env = useEnv();
  return (
    <page title={t('title.desktop')} data-testid="desktop-page" className="bg-canvas text-text">
      <scroll data-testid="desktop-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('desktop.intro')}</text>
          {data.canWindow ? (
            <Demo id="window" title={t('desktop.window')} line={t('desktop.windowLine')} button={t('desktop.open')}
              onClick={actions.openWindow} said={data.windowMessage} />
          ) : null}
          <Demo id="float" title={t('desktop.float')} line={t('desktop.floatLine')} button={t('desktop.open')}
            onClick={actions.openFloat} said={data.floatMessage} />
          {data.webview ? (
            <Demo id="aside" title={t('desktop.aside')} line={t('desktop.asideLine')} button={t('desktop.open')}
              onClick={actions.openAside} />
          ) : null}
          {data.webview ? (
            <Demo id="app" title={t('desktop.app')} line={t('desktop.appLine')} button={t('desktop.open')}
              onClick={actions.openShowcaseWeb} />
          ) : null}
          {data.canTab ? (
            <Demo id="tab" title={t('desktop.tab')} line={t('desktop.tabLine')} button={t('desktop.open')}
              onClick={actions.openTab} />
          ) : null}
          {data.terminal ? (
            <Demo id="terminal" title={t('desktop.terminal')} line={t('desktop.terminalLine')} button={t('desktop.open')}
              onClick={actions.openTerminal} />
          ) : null}
          <Demo id="appearance" title={t('desktop.appearance')} line={t('desktop.appearanceLine')}
            button={env.appearance === 'dark' ? t('desktop.toLight') : t('desktop.toDark')}
            onClick={actions.switchAppearance} />
        </view>
      </scroll>
    </page>
  );
}
