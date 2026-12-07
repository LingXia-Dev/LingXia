import { t, useLocal, useView, type Child, type VectorPath } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Progress, Spinner } from '@liulidesign/core/Progress';
import { PageSection } from '../components/Layout';

const file: VectorPath[] = [{ d: 'M7 3.5h6.5L18 8v12.5H7zM13.5 3.5V8H18', fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, strokeLinejoin: 'round' }];

function FileIcon() {
  return (
    <view className="size-10 items-center justify-center rounded-control bg-surface-sunken">
      <vector aria-hidden paths={file} viewBox={[0, 0, 24, 24]} className="size-5 text-muted" />
    </view>
  );
}

/** The top of every upload card: the file, its size and where it stands. */
function Heading({ name, detail, status }: { name: string; detail: string; status?: Child }) {
  return (
    <view className="flex-row items-center gap-3">
      <FileIcon />
      <view className="grow shrink min-w-0 gap-0.5">
        <view className="flex-row items-center gap-2">
          <text className="grow shrink min-w-0 line-clamp-1 text-body font-medium text-text">{name}</text>
          {status}
        </view>
        <text className="text-footnote text-muted">{detail}</text>
      </view>
    </view>
  );
}

export function Content() {
  // Photos moves on each "Send more" press; nothing on this page runs a timer.
  const sent = useLocal(116);
  const paused = useLocal(false);
  const retried = useLocal(false);

  const isWide = useView().env.sizeClass === 'regular';
  const photosDone = sent.value >= 182;
  const active = (photosDone || paused.value ? 0 : 1) + (retried.value ? 1 : 0);

  return (
    <>
      <view className="flex-row items-center justify-between gap-3">
        {/* Beside the sidebar the workspace already shows the page's title. */}
        {isWide ? <view /> : <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{t('guide.uploads.title')}</text>}
        <Badge label={active === 0 ? t('content.uploads.idle') : t('content.uploads.active', { count: active })} tone={active === 0 ? 'neutral' : 'info'} data-testid="active" />
      </view>

      <PageSection title={t('content.uploads.inProgress')}>
        <view role="list" aria-label={t('content.uploads.inProgress')} className="gap-3" data-testid="in-progress">
          <view role="listitem">
            <Card padding="sm">
              <view className="gap-3">
                <Heading
                  name="Site photos.zip"
                  detail={photosDone ? '182 MB' : t('content.uploads.sentOf', { sent: sent.value, total: 182 })}
                  status={photosDone ? <Badge label={t('content.uploads.uploaded')} tone="success" size="sm" /> : paused.value ? <Badge label={t('content.uploads.paused')} tone="warning" size="sm" /> : undefined}
                />
                {!photosDone && (
                  <>
                    <Progress label="Site photos.zip" isLabelHidden value={sent.value} max={182} data-testid="photos" />
                    <view className="flex-row justify-end gap-2">
                      <Button label={paused.value ? t('content.uploads.resume') : t('content.uploads.pause')} size="sm" variant="ghost" onClick={() => paused.set(!paused.value)} data-testid="pause" />
                      <Button label={t('content.uploads.sendMore')} size="sm" isDisabled={paused.value} onClick={() => sent.set(Math.min(182, sent.value + 22))} data-testid="send-more" />
                    </view>
                  </>
                )}
              </view>
            </Card>
          </view>

          <view role="listitem">
            <Card padding="sm">
              <view className="gap-3">
                <Heading name="Interview.mov" detail="1.4 GB" />
                <view className="flex-row items-center gap-2">
                  <Spinner label={t('content.uploads.waiting')} isLabelHidden size="sm" />
                  <text className="text-footnote text-muted">{t('content.uploads.waitingForWifi')}</text>
                </view>
              </view>
            </Card>
          </view>

          <view role="listitem">
            <Card padding="sm">
              <view className="gap-3">
                <Heading
                  name="Budget 2026.xlsx"
                  detail={retried.value ? t('content.uploads.tryingAgain') : t('content.uploads.connectionDropped')}
                  status={retried.value ? undefined : <Badge label={t('content.uploads.failed')} tone="danger" size="sm" />}
                />
                {retried.value ? (
                  <Progress label="Budget 2026.xlsx" isLabelHidden data-testid="budget" />
                ) : (
                  <view className="flex-row justify-end">
                    <Button label={t('content.uploads.retry')} size="sm" onClick={() => retried.set(true)} data-testid="retry" />
                  </view>
                )}
              </view>
            </Card>
          </view>
        </view>
      </PageSection>

      <PageSection title={t('content.uploads.doneToday')}>
        <view role="list" aria-label={t('content.uploads.doneToday')} data-testid="done-today">
          <view role="listitem">
            <Card padding="sm">
              <Heading name="Quarterly report.pdf" detail="4.2 MB · 09:12" status={<Badge label={t('content.uploads.uploaded')} tone="success" size="sm" />} />
            </Card>
          </view>
        </view>
      </PageSection>
    </>
  );
}
