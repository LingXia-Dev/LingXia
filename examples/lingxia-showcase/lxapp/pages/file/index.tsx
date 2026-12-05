import { errorText, t, useLocal, useAction } from '@lingxia/view';
import '../../theme/index.css';
import { Button, ErrorState, InfoList, InfoRow, Page, Section } from '../../shared/ui';
import type { View } from './$types';

type Progress = { readonly loaded: number; readonly total?: number; readonly fraction?: number };

function formatBytes(bytes: number) {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  const units = ['B', 'KB', 'MB', 'GB'];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value.toFixed(unit === 0 ? 0 : value >= 10 ? 1 : 2)} ${units[unit]}`;
}

const OFFICE_TYPES = ['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx'];
const typeOf = (url: string) => OFFICE_TYPES.find(type => url.toLowerCase().endsWith(`.${type}`));

function progressText(progress: Progress | null) {
  if (!progress) return t('file.startingTransfer');
  const loaded = formatBytes(progress.loaded);
  if (progress.total === undefined) return t('file.streamed', { downloaded: loaded });
  return `${Math.round((progress.fraction ?? 0) * 100)}% · ${loaded} / ${formatBytes(progress.total)}`;
}

function UrlField({
  testId,
  label,
  value,
  placeholder,
  disabled,
  onInput,
}: {
  testId: string;
  label: string;
  value: string;
  placeholder: string;
  disabled: boolean;
  onInput: (value: string) => void;
}) {
  return (
    <view className="gap-1.5">
      <text className="text-sm text-muted">{label}</text>
      <input
        data-testid={testId}
        aria-label={label}
        value={value}
        disabled={disabled}
        placeholder={placeholder}
        onInput={onInput}
        className="px-3 py-2 rounded-lg border border-line-strong bg-surface text-sm"
      />
    </view>
  );
}

export function render({ data, actions }: View) {
  const pdfUrl = useLocal('https://opensource.adobe.com/dc-acrobat-sdk-docs/pdfstandards/PDF32000_2008.pdf');
  const officeUrl = useLocal('https://example-files.online-convert.com/document/docx/example.docx');
  const officeType = useLocal('docx');
  const progress = useLocal<Progress | null>(null);
  const paused = useLocal(false);
  const download = useAction(actions.downloadPdf, { onData: value => progress.set(value) });
  const choose = useAction(actions.chooseFile);
  const openChosen = useAction(actions.openFile);
  const office = useAction(actions.openOffice);
  const streaming = download.pending;
  const fraction = progress.value?.fraction;
  const status =
    download.status === 'done' ? t('file.opened', { path: download.result?.path ?? '' })
      : download.status === 'failed' ? errorText(download.error, t('file.downloadFailed'))
        : download.status === 'canceled' ? t('file.downloadCanceled')
          : paused.value ? t('file.paused')
            : progressText(progress.value);
  const pdfLabel = paused.value ? t('file.downloadPaused') : streaming ? t('file.downloading') : t('file.downloadPdf');
  const chosen = choose.value;
  const chooseStatus = choose.error
    ? errorText(choose.error, t('file.pickFailed'))
    : choose.status === 'done' ? (chosen ? t('file.state.selected') : t('file.state.canceled')) : t('file.state.choose');
  const officeStatus = office.status === 'failed' ? errorText(office.error, t('file.fetchFailed'))
    : office.status === 'done' ? t('file.opened', { path: office.result })
      : office.status === 'streaming' ? t('file.fetchedOpening', { size: formatBytes(office.value) })
        : office.pending ? t('file.fetchingDocument') : null;
  const togglePause = async () => {
    if (paused.value) await actions.resumePdf();
    else await actions.pausePdf();
    paused.set(!paused.value);
  };
  const setOfficeUrl = (url: string) => {
    officeUrl.set(url);
    const type = typeOf(url);
    if (type) officeType.set(type);
  };
  return (
    <Page title={t('title.file')}>
      {data.activeDemo === 'chooseFile' ? (
        <Section title={t('file.chooseFile')} description={t('file.openTheHostChooser')}>
          <InfoRow label={t('file.defaultFolder')} value={data.defaultFolder} testId="file-default-path" />
          <Button testId="file-choose" disabled={choose.pending} onClick={choose.run}>
            {t('file.openFileChooser')}
          </Button>
          <InfoList>
            <InfoRow label={t('file.status')} value={chooseStatus} testId="file-choose-status" />
            <InfoRow label={t('file.selectedPath')} value={chosen?.path || 'None'} testId="file-selected-path" />
            <InfoRow label={t('file.detectedType')} value={chosen?.type || 'Unknown'} testId="file-selected-type" />
          </InfoList>
          <Button variant="secondary" testId="file-open-selected" disabled={!chosen} onClick={() => chosen && openChosen.run(chosen.path)}>
            {t('file.openSelectedFile')}
          </Button>
          <ErrorState error={openChosen.error && errorText(openChosen.error, t('common.requestFailed'))} />
        </Section>
      ) : (
        <view className="gap-4">
          <Section
            title={t('file.pdfViaLxNetwork')}
            description={t('file.downloadToATemporary')}
          >
            <UrlField
              testId="file-pdf-url"
              label={t('file.pdfUrl')}
              value={pdfUrl.value}
              placeholder={t('file.enterPdfUrl')}
              disabled={streaming}
              onInput={pdfUrl.set}
            />
            <Button
              testId="file-pdf-open"
              disabled={streaming || !pdfUrl.value.trim()}
              onClick={() => {
                progress.set(null);
                paused.set(false);
                download.run(pdfUrl.value);
              }}
            >
              {pdfLabel}
            </Button>
            {download.status !== 'idle' && (
              <view className="p-3 gap-2 rounded-xl border border-accent/20 bg-accent-soft">
                <view className="flex-row items-center justify-between">
                  <text className="text-xs text-accent">{t('file.pdfTransfer')}</text>
                  <text data-testid="file-pdf-progress" className="text-xs text-accent">
                    {fraction === undefined ? t('file.streaming') : `${Math.round(fraction * 100)}%`}
                  </text>
                </view>
                {fraction !== undefined && (
                  <view className="flex-row h-2 rounded-full bg-accent-soft">
                    <view data-testid="file-progress-bar" className="h-2 rounded-full bg-accent" style={{ width: `${fraction * 100}%` }} />
                  </view>
                )}
                <text data-testid="file-pdf-status" className="text-xs">{status}</text>
                {streaming && (
                  <view className="flex-row gap-2">
                    <Button size="sm" testId="file-pdf-transfer" onClick={togglePause}>
                      {paused.value ? t('file.continueDownload') : t('file.pauseDownload')}
                    </Button>
                    <Button size="sm" variant="secondary" testId="file-pdf-cancel" onClick={download.cancel}>
                      {t('common.cancel')}
                    </Button>
                  </view>
                )}
              </view>
            )}
          </Section>
          <Section
            title={t('file.officeViaFetch')}
            description={t('file.useWebStandardFetch')}
          >
            <UrlField
              testId="file-office-url"
              label={t('file.fileUrl')}
              value={officeUrl.value}
              placeholder={t('file.enterFileUrl')}
              disabled={office.pending}
              onInput={setOfficeUrl}
            />
            <UrlField
              testId="file-office-type"
              label={t('file.fileType')}
              value={officeType.value}
              placeholder={t('file.eGDocxXlsx')}
              disabled={office.pending}
              onInput={officeType.set}
            />
            <text className="text-xs text-muted">{t('file.autoDetectedFromUrl')}</text>
            <Button
              testId="file-office-open"
              disabled={office.pending || !officeUrl.value.trim() || !officeType.value.trim()}
              onClick={() => office.run({ url: officeUrl.value.trim(), type: officeType.value.trim() })}
            >
              {office.pending ? t('file.fetching') : t('file.fetchOpen')}
            </Button>
            {!!officeStatus && (
              <text data-testid="file-office-status" className="p-3 rounded-xl border border-accent/20 bg-accent-soft text-xs">
                {officeStatus}
              </text>
            )}
          </Section>
        </view>
      )}
    </Page>
  );
}
