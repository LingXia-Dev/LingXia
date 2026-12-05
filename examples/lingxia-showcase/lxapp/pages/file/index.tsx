import { errorText, format, t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { MetadataList } from '@liulidesign/core/MetadataList';
import { Section } from '@liulidesign/core/Section';
import type { View } from './$types';

type Progress = { readonly loaded: number; readonly total?: number; readonly fraction?: number };

const shown = (value: unknown) => (value === undefined || value === null || value === '' ? '--' : String(value));

const OFFICE_TYPES = ['pdf', 'doc', 'docx', 'xls', 'xlsx', 'ppt', 'pptx'];
const typeOf = (url: string) => OFFICE_TYPES.find(type => url.toLowerCase().endsWith(`.${type}`));

function progressText(progress: Progress | null) {
  if (!progress) return t('file.startingTransfer');
  const loaded = format.bytes(progress.loaded);
  if (progress.total === undefined) return t('file.streamed', { downloaded: loaded });
  return `${Math.round((progress.fraction ?? 0) * 100)}% · ${loaded} / ${format.bytes(progress.total)}`;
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
      : office.status === 'streaming' ? t('file.fetchedOpening', { size: format.bytes(office.value) })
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
  const openFailure = openChosen.error && errorText(openChosen.error, t('common.requestFailed'));
  return (
    <page title={t('title.file')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          {data.activeDemo === 'chooseFile' ? (
            <Section title={t('file.chooseFile')} description={t('file.openTheHostChooser')}>
              <MetadataList label={t('file.defaultFolder')} items={[
                { key: 'folder', label: t('file.defaultFolder'), value: shown(data.defaultFolder), content: <text data-testid="file-default-path" className="text-body text-text break-all">{shown(data.defaultFolder)}</text> },
              ]} />
              <Button variant="primary" data-testid="file-choose" isDisabled={choose.pending} onClick={choose.run} label={t('file.openFileChooser')} />
              <MetadataList label={t('file.chooseFile')} items={[
                { key: 'status', label: t('file.status'), value: shown(chooseStatus), content: <text data-testid="file-choose-status" className="text-body text-text break-all">{shown(chooseStatus)}</text> },
                { key: 'path', label: t('file.selectedPath'), value: shown(chosen?.path || 'None'), content: <text data-testid="file-selected-path" className="text-body text-text break-all">{shown(chosen?.path || 'None')}</text> },
                { key: 'type', label: t('file.detectedType'), value: shown(chosen?.type || 'Unknown'), content: <text data-testid="file-selected-type" className="text-body text-text break-all">{shown(chosen?.type || 'Unknown')}</text> },
              ]} />
              <Button data-testid="file-open-selected" isDisabled={!chosen} onClick={() => chosen && openChosen.run(chosen.path)} label={t('file.openSelectedFile')} />
              {openFailure ? <Banner tone="danger" title={openFailure} /> : null}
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
                <Button variant="primary"
                  data-testid="file-pdf-open"
                  isDisabled={streaming || !pdfUrl.value.trim()}
                  onClick={() => {
                    progress.set(null);
                    paused.set(false);
                    download.run(pdfUrl.value);
                  }}
                  label={pdfLabel}
                />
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
                        <Button variant="primary" size="sm" data-testid="file-pdf-transfer" onClick={togglePause} label={paused.value ? t('file.continueDownload') : t('file.pauseDownload')} />
                        <Button size="sm" data-testid="file-pdf-cancel" onClick={download.cancel} label={t('common.cancel')} />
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
                <Button variant="primary"
                  data-testid="file-office-open"
                  isDisabled={office.pending || !officeUrl.value.trim() || !officeType.value.trim()}
                  onClick={() => office.run({ url: officeUrl.value.trim(), type: officeType.value.trim() })}
                  label={office.pending ? t('file.fetching') : t('file.fetchOpen')}
                />
                {!!officeStatus && (
                  <text data-testid="file-office-status" className="p-3 rounded-xl border border-accent/20 bg-accent-soft text-xs">
                    {officeStatus}
                  </text>
                )}
              </Section>
            </view>
          )}
        </view>
      </scroll>
    </page>
  );
}
