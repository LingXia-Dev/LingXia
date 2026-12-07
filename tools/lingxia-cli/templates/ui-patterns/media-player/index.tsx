import { t, useLocal, useVideo, useView } from '@lingxia/view';
import { Badge } from '@liulidesign/core/Badge';
import { Button } from '@liulidesign/core/Button';
import { Item, ItemList } from '@liulidesign/core/Item';
import { formatTimer } from '@liulidesign/core/Timer';
import { VideoPlayer } from '@liulidesign/core/VideoPlayer';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const { env } = useView();
  const player = useVideo();
  const playing = useLocal(data.episodes[0]?.id ?? '');
  const current = data.episodes.find(episode => episode.id === playing.value) ?? data.episodes[0];
  const index = current ? data.episodes.indexOf(current) : -1;
  const following = data.episodes[index + 1];
  const isWide = env.sizeClass === 'regular';

  return (
    <page title={t('__KEY__.title')}>
      <scroll className="grow">
        <view className={isWide ? 'grid grid-cols-[2fr_1fr] gap-6 p-4' : 'gap-4 pb-4'}>
          <view className="gap-3">
            {current ? (
              <VideoPlayer
                key={current.id}
                ref={player}
                label={current.title}
                src={current.src}
                poster={current.poster}
                isAutoPlay={index > 0}
                onEnded={() => { void actions.markWatched({ id: current.id }); }}
                data-testid="__PAGE__-player"
              />
            ) : null}
            <view className={isWide ? 'gap-1' : 'gap-1 px-4'}>
              <text role="heading" aria-level={1} className="text-title font-semibold tracking-tight text-text">{current?.title}</text>
              <text className="text-footnote text-muted">{t('__KEY__.position', { index: index + 1, count: data.episodes.length })}</text>
            </view>
            {following ? (
              <Button label={t('__KEY__.next', { title: following.title })} endIcon="chevron-end" width="content" className={isWide ? undefined : 'mx-4'} onClick={() => playing.set(following.id)} data-testid="__PAGE__-next" />
            ) : null}
          </view>
          <view className={isWide ? 'gap-2' : 'gap-2 px-4'}>
            <text role="heading" aria-level={2} className="text-footnote font-medium text-muted">{t('__KEY__.episodes')}</text>
            <ItemList label={t('__KEY__.episodes')}>
              {data.episodes.map(episode => (
                <Item
                  key={episode.id}
                  label={episode.title}
                  description={formatTimer(episode.duration)}
                  isSelected={episode.id === current?.id}
                  endContent={data.watched.includes(episode.id) ? <Badge label={t('__KEY__.watched')} tone="success" size="sm" /> : undefined}
                  onClick={() => playing.set(episode.id)}
                  data-testid={`__PAGE__-episode-${episode.id}`}
                />
              ))}
            </ItemList>
          </view>
        </view>
      </scroll>
    </page>
  );
}
