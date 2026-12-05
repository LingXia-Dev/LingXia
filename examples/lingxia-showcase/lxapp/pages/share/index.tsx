import { cx, errorText, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Button, Page, Section } from '../../shared/ui';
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
    <Page title={t('title.share')} intro={t('share.lxShareOpensThe')}>
      <text data-testid="share-status" className={cx('text-sm text-center', { 'text-danger': failure })}>
        {status}
      </text>
      <Section title={t('share.text')} description={t('share.someReceiversRejectText')}>
        <Button testId="share-text" disabled={busy} onClick={() => press('shareText')}>
          {t('share.shareText')}
        </Button>
      </Section>
      <Section title={t('share.page')} description={t('share.shareTheCurrentPage')}>
        <Button testId="share-page" disabled={busy} onClick={() => press('shareCurrentPage')}>
          {t('share.shareCurrentPage')}
        </Button>
      </Section>
      <Section title={t('share.image')} description={t('share.chooseOrCaptureAn')}>
        {path(data.selectedImagePath)}
        <view className="grid gap-3 grid-cols-2">
          <Button variant="secondary" testId="share-choose-image" disabled={busy} onClick={() => press('chooseImage')}>
            {t('share.chooseImage')}
          </Button>
          <Button testId="share-image" disabled={busy} onClick={() => press('shareSelectedImage')}>
            {t('share.shareImage')}
          </Button>
        </view>
      </Section>
      <Section title={t('share.file')} description={t('share.pickAnImagePdf')}>
        {path(data.selectedFilePath)}
        <view className="grid gap-3 grid-cols-2">
          <Button variant="secondary" testId="share-choose-file" disabled={busy} onClick={() => press('chooseFile')}>
            {t('share.chooseFile')}
          </Button>
          <Button testId="share-file" disabled={busy} onClick={() => press('shareSelectedFile')}>
            {t('share.shareFile')}
          </Button>
        </view>
      </Section>
    </Page>
  );
}
