import { cx, errorText, t, useChannel, useLocal } from '@lingxia/view';
import '../../theme/index.css';
import { Banner } from '@liulidesign/core/Banner';
import { Button } from '@liulidesign/core/Button';
import { Card } from '@liulidesign/core/Card';
import { Section } from '@liulidesign/core/Section';
import { StatusDot } from '@liulidesign/core/StatusDot';
import type { TickerUpdate } from '../../shared/channel-types';
import type { View } from './$types';

const changeClass = (value: number) => (value < 0 ? 'text-danger' : value > 0 ? 'text-success' : 'text-muted');
const formatChange = (value: number) => `${value > 0 ? '+' : ''}${value.toFixed(2)}`;

export function render({ actions }: View) {
  const symbols = useLocal<string[]>([]);
  const symbol = useLocal('');
  const history = useLocal<TickerUpdate[]>([]);
  const latest = useLocal<TickerUpdate | null>(null);
  const channel = useChannel(actions.tickerSession, {
    params: {},
    onData(message) {
      if (message.type === 'init') {
        symbols.set(message.symbols);
        symbol.set(message.active);
        history.set([]);
        latest.set(null);
      } else if (message.symbol === symbol.value) {
        latest.set(message);
        history.set([...history.value.slice(-29), message]);
      }
    },
  });
  const subscribe = (value: string) => {
    if (channel.status !== 'connected' || value === symbol.value) return;
    channel.send({ type: 'subscribe', symbol: value });
    symbol.set(value);
    history.set([]);
    latest.set(null);
  };
  const status = channel.status === 'connected' ? t('channel.connected') : channel.status === 'connecting' ? t('channel.connecting') : t('channel.disconnected');
  const failure = channel.error && errorText(channel.error);
  return (
    <page title={t('title.channel')} data-testid="channel-page" className="bg-canvas text-text">
      <scroll data-testid="page-scroll" className="grow basis-0">
        <view className="w-full max-w-3xl self-center px-4 pt-5 pb-10 gap-4">
          <StatusDot
            data-testid="channel-status"
            label={status}
            tone={channel.status === 'connected' ? 'success' : channel.status === 'connecting' ? 'warning' : 'neutral'}
            size="sm"
          />
          <scroll data-testid="channel-symbols" className="overflow-x-auto">
            <view className="flex-row gap-2">
              {symbols.value.map(value => (
                <Button
                  key={value}
                  size="sm"
                  variant={value === symbol.value ? 'primary' : 'secondary'}
                  data-testid={`channel-symbol-${value}`}
                  label={value}
                  isDisabled={channel.status !== 'connected'}
                  onClick={() => subscribe(value)}
                  className="rounded-full"
                />
              ))}
            </view>
          </scroll>
          <Card padding="lg" className="gap-1">
            <text data-testid="channel-active" className="text-xs font-medium tracking-wider text-muted">
              {symbol.value || '---'}
            </text>
            <view className="flex-row items-baseline gap-3">
              <text data-testid="channel-price" className="text-4xl font-bold">
                {latest.value ? `$${latest.value.price.toFixed(2)}` : '---'}
              </text>
              {latest.value && (
                <text data-testid="channel-change" className={cx('text-lg font-semibold', changeClass(latest.value.change))}>
                  {formatChange(latest.value.change)}
                </text>
              )}
            </view>
            {latest.value && (
              <text data-testid="channel-last-time" className="text-xs text-muted">
                {new Date(latest.value.timestamp).toLocaleTimeString()}
              </text>
            )}
          </Card>
          <Section title={t('channel.recentTicks')}>
            <scroll data-testid="channel-history" className="max-h-64">
              {!history.value.length ? (
                <text className="py-6 text-sm text-center text-muted">{t('channel.waitingForData')}</text>
              ) : (
                <view className="divide-y divide-line">
                  {history.value
                    .slice()
                    .reverse()
                    .map(tick => (
                      <view key={`${tick.timestamp}-${tick.symbol}`} className="flex-row items-center justify-between gap-3 py-2.5">
                        <text className="text-sm font-mono">{`$${tick.price.toFixed(2)}`}</text>
                        <view className="flex-row items-center gap-3">
                          <text className={cx('text-sm font-medium', changeClass(tick.change))}>{formatChange(tick.change)}</text>
                          <text className="text-xs text-muted">{new Date(tick.timestamp).toLocaleTimeString()}</text>
                        </view>
                      </view>
                    ))}
                </view>
              )}
            </scroll>
          </Section>
          <view className="grid gap-3 grid-cols-2">
            <Button variant="secondary" data-testid="channel-disconnect" label={t('channel.disconnect')} isDisabled={channel.status !== 'connected'} onClick={channel.close} />
            <Button variant="primary" data-testid="channel-reconnect" label={t('channel.reconnect')} isDisabled={channel.status === 'connecting' || channel.status === 'connected'} onClick={channel.connect} />
          </view>
          {failure ? <Banner tone="danger" title={failure} /> : null}
        </view>
      </scroll>
    </page>
  );
}
