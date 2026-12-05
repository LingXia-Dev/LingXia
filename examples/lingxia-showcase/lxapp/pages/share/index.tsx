import { cx, errorText, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button } from '@liulidesign/core/Button';
import { Section } from '@liulidesign/core/Section';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const shareText = useAction(actions.shareText);
  const shareCurrentPage = useAction(actions.shareCurrentPage);
  const chooseImage = useAction(actions.chooseImage);
  const shareSelectedImage = useAction(actions.shareSelectedImage);
  const chooseFile = useAction(actions.chooseFile);
  const shareSelectedFile = useAction(actions.shareSelectedFile);
  const calls = { shareText, shareCurrentPage, chooseImage, shareSelectedImage, chooseFile, shareSelectedFile };
  // The status line reports the call made last, so an older failure does not outlive a later success.
  const last = useLocal<keyof typeof calls | null>(null);
  const busy = Object.values(calls).some(call => call.pending);
  const lastCall = last.value && calls[last.value];
  const picking = last.value === 'chooseImage' || last.value === 'chooseFile';
  const failure = lastCall?.error
    ? errorText(lastCall.error, picking ? t(last.value === 'chooseImage' ? 'media.pickFailed' : 'file.pickFailed') : t('share.failed'))
    : null;
  const status = failure ?? (lastCall?.pending && !picking ? t('share.state.opening') : t(`share.state.${data.status}`));
  const press = (name: keyof typeof calls) => {
    last.set(name);
    calls[name].run();
  };
  const path = (value: unknown) => (
    <text className="px-3 py-2 rounded-lg bg-surface-sunken text-xs text-muted break-all">{String(value || t('share.noSelection'))}</text>
  );
  return (
    <page title={t('title.share')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('share.lxShareOpensThe')}</text>
          <text data-testid="share-status" className={cx('text-sm text-center', { 'text-danger': failure })}>
            {status}
          </text>
          <Section title={t('share.text')} description={t('share.someReceiversRejectText')}>
            <Button variant="primary" data-testid="share-text" isDisabled={busy} onClick={() => press('shareText')} label={t('share.shareText')} />
          </Section>
          <Section title={t('share.page')} description={t('share.shareTheCurrentPage')}>
            <Button variant="primary" data-testid="share-page" isDisabled={busy} onClick={() => press('shareCurrentPage')} label={t('share.shareCurrentPage')} />
          </Section>
          <Section title={t('share.image')} description={t('share.chooseOrCaptureAn')}>
            {path(data.selectedImagePath)}
            <view className="grid gap-3 grid-cols-2">
              <Button data-testid="share-choose-image" isDisabled={busy} onClick={() => press('chooseImage')} label={t('share.chooseImage')} />
              <Button variant="primary" data-testid="share-image" isDisabled={busy} onClick={() => press('shareSelectedImage')} label={t('share.shareImage')} />
            </view>
          </Section>
          <Section title={t('share.file')} description={t('share.pickAnImagePdf')}>
            {path(data.selectedFilePath)}
            <view className="grid gap-3 grid-cols-2">
              <Button data-testid="share-choose-file" isDisabled={busy} onClick={() => press('chooseFile')} label={t('share.chooseFile')} />
              <Button variant="primary" data-testid="share-file" isDisabled={busy} onClick={() => press('shareSelectedFile')} label={t('share.shareFile')} />
            </view>
          </Section>
        </view>
      </scroll>
    </page>
  );
}
