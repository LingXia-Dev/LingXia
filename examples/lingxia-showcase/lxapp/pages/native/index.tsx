import { t, useAction, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Section } from '@liulidesign/core/Section';
import type { View } from './$types';

function statusText(status: View['data']['status']) {
  switch (status.kind) {
    case 'added': return t('native.state.added', { id: status.id });
    case 'notFound': return t('native.state.notFound', { id: status.id });
    case 'emptyTitle': return t('native.state.emptyTitle');
    case 'exported': return t('native.state.exported');
    default: return t('native.state.ready');
  }
}

export function render({ data, actions }: View) {
  const title = useLocal('');
  const progress = useLocal('');
  const add = useAction(actions.add);
  const findMissing = useAction(actions.findMissing);
  const echo = useAction(actions.echo);
  const exporting = useAction(actions.export, {
    onData: step => progress.set(t('native.exportStep', { done: String(step.done), total: String(step.total) })),
  });
  const streaming = exporting.pending;
  const busy = add.pending || findMissing.pending || streaming || echo.pending;
  const error = add.error ?? findMissing.error ?? exporting.error ?? echo.error;
  const submit = async () => {
    if (busy) return;
    if ((await add.run({ title: title.value })).ok) title.set('');
  };
  return (
    <page title={t('title.native')} className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <text className="text-sm text-muted text-center line-clamp-3">{t('native.intro')}</text>
          <Section title={t('native.status')}>
            <text data-testid="native-status" className="text-sm">
              {statusText(data.status)}
            </text>
            <Banner error={error} />
          </Section>
          <Section title={t('native.call')} description={t('native.callDetail')}>
            <input
              data-testid="native-title"
              aria-label={t('native.titleLabel')}
              placeholder={t('native.titleLabel')}
              bind={title}
              onSubmit={submit}
              className="min-h-11 px-3 rounded-lg border border-line-strong bg-surface text-sm"
            />
            <view className="grid gap-3 grid-cols-2">
              <Button variant="primary" data-testid="native-add" isDisabled={busy} onClick={submit} label={t('native.add')} />
              <Button data-testid="native-missing" isDisabled={busy} onClick={() => findMissing.run()} label={t('native.findMissing')} />
            </view>
            {data.notes.map(note => (
              <text key={String(note.id)} data-testid={`native-note-${note.id}`} className="text-sm">{`${note.id}. ${note.title}`}</text>
            ))}
          </Section>
          <Section title={t('native.stream')} description={t('native.streamDetail')}>
            <Button variant="primary"
              data-testid="native-export"
              isDisabled={busy || data.notes.length === 0}
              onClick={() => { progress.set(''); exporting.run(); }}
              label={t('native.export')}
            />
            {progress.value ? <text data-testid="native-progress" className="text-xs text-muted">{progress.value}</text> : null}
            {data.exported ? (
              <text data-testid="native-exported" className="px-3 py-2 rounded-lg bg-surface-sunken text-xs">{data.exported}</text>
            ) : null}
          </Section>
          <Section title={t('native.extension')} description={t('native.extensionDetail')}>
            <Button data-testid="native-echo" isDisabled={busy} onClick={() => echo.run()} label={t('native.echo')} />
            {data.echoed ? <text data-testid="native-echoed" className="text-sm">{data.echoed}</text> : null}
          </Section>
        </view>
      </scroll>
    </page>
  );
}
