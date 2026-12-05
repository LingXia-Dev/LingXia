import { cx, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { Section } from '@liulidesign/core/Section';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal(t('clipboard.draft'));
  const writeText = useAction(actions.writeText);
  const readText = useAction(actions.readText);
  const writeTypedText = useAction(actions.writeTypedText);
  const writeSampleImage = useAction(actions.writeSampleImage);
  const chooseAndWriteImage = useAction(actions.chooseAndWriteImage);
  const peekTypes = useAction(actions.peekTypes);
  const readAll = useAction(actions.readAll);
  const clearClipboard = useAction(actions.clearClipboard);
  const calls = { writeText, readText, writeTypedText, writeSampleImage, chooseAndWriteImage, peekTypes, readAll, clearClipboard };
  // The status line reports the call made last, so an older failure does not outlive a later success.
  const last = useLocal<keyof typeof calls | null>(null);
  const busy = Object.values(calls).some(call => call.pending);
  const failure = last.value && calls[last.value].error ? t('clipboard.failed') : '';
  const press = (name: keyof typeof calls, text?: string) => {
    last.set(name);
    if (name === 'writeText' || name === 'writeTypedText') calls[name].run({ text: text ?? '' });
    else calls[name].run();
  };
  const status = failure || (busy ? t('clipboard.working')
    : data.status === 'readTypes' ? t('clipboard.state.readTypes', { types: data.readTypes })
      : t(`clipboard.state.${data.status}`));
  const types = data.types === null ? t('clipboard.state.notPeeked') : data.types.join(', ') || t('clipboard.state.empty');
  return (
    <page title={t('title.clipboard')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('clipboard.lxClipboardReadsAnd')}</text>
          <Section title={t('clipboard.status')}>
            <text data-testid="clipboard-status" className={cx('text-sm', { 'text-danger': failure })}>
              {status}
            </text>
            <text data-testid="clipboard-types-value" className="text-xs text-muted">{t('clipboard.typesLine', { types })}</text>
          </Section>
          <Section title={t('clipboard.text')} description={t('clipboard.writetextReadtextAnEmpty')}>
            <textarea
              data-testid="clipboard-draft"
              aria-label={t('clipboard.textToCopy')}
              bind={draft}
              placeholder={t('clipboard.textToCopy')}
              className="h-20 px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm"
            />
            <view className="grid gap-3 grid-cols-2">
              <Button variant="primary" data-testid="clipboard-write-text" isDisabled={busy} onClick={() => press('writeText', draft.value)} label={t('clipboard.writeText')} />
              <Button data-testid="clipboard-read-text" isDisabled={busy} onClick={() => press('readText')} label={t('clipboard.readText')} />
            </view>
            <Button
              data-testid="clipboard-write-typed"
              isDisabled={busy}
              onClick={() => press('writeTypedText', draft.value)}
              label={t('clipboard.writeTypedItem')}
            />
            {!!data.readTextValue && (
              <text data-testid="clipboard-read-value" className="px-3 py-2 rounded-lg bg-surface-sunken text-xs text-muted break-all">
                {String(data.readTextValue)}
              </text>
            )}
          </Section>
          <Section title={t('clipboard.image')} description={t('clipboard.writeA11')}>
            <view className="grid gap-3 grid-cols-2">
              <Button variant="primary" data-testid="clipboard-write-sample-image" isDisabled={busy} onClick={() => press('writeSampleImage')} label={t('clipboard.writeSamplePng')} />
              <Button data-testid="clipboard-choose-image" isDisabled={busy} onClick={() => press('chooseAndWriteImage')} label={t('clipboard.chooseImage')} />
            </view>
            {!!data.imagePath && (
              <view className="items-center gap-2">
                <image
                  data-testid="clipboard-image"
                  src={String(data.imagePath)}
                  alt={t('clipboard.imageAlt')}
                  className="w-40 h-40 rounded border border-line object-contain"
                />
                <text className="text-xs text-muted break-all">{String(data.imagePath)}</text>
              </view>
            )}
          </Section>
          <Section title={t('clipboard.inspect')} description={t('clipboard.peekTypesWithoutThe')}>
            <view className="grid gap-3 grid-cols-3">
              <Button data-testid="clipboard-types" isDisabled={busy} onClick={() => press('peekTypes')} label={t('clipboard.types')} />
              <Button variant="primary" data-testid="clipboard-read-all" isDisabled={busy} onClick={() => press('readAll')} label={t('clipboard.read')} />
              <Button variant="destructive" data-testid="clipboard-clear" isDisabled={busy} onClick={() => press('clearClipboard')} label={t('clipboard.clear')} />
            </view>
          </Section>
        </view>
      </scroll>
    </page>
  );
}
