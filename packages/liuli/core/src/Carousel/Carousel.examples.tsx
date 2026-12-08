import { useLocal, useVideo } from '@lingxia/view';
import { Button } from '../Button/Button';
import { VideoPlayer } from '../VideoPlayer/VideoPlayer';
import { Carousel, type CarouselProps } from './Carousel';

const photo = (n: number) => `public/photos/photo-${n}.png`;
const photos = [
  [1, 'The bay at sunrise'],
  [2, 'Fields behind the house'],
  [3, 'Dusk over the ridge'],
  [4, 'Morning fog in the valley'],
] as const;

/** Photos of one place: the dots lie over the pictures. */
export function Photos() {
  return (
    <Carousel label="Photos of the house" dots="over" itemLabel={(page, count) => `Photo ${page + 1} of ${count}`} data-testid="photos">
      {photos.map(([n, alt]) => (
        <view key={alt} className="relative w-full aspect-4/3">
          <image src={photo(n)} alt={alt} className="absolute inset-0 size-full object-cover" />
        </view>
      ))}
    </Carousel>
  );
}

const steps = [
  ['Write anywhere', 'Notes open in a tap and save as you type.'],
  ['Find it again', 'Search reads every note, list and photo.'],
  ['Share what you choose', 'Each note is private until you invite someone.'],
] as const;

/** Pages of content, with the page held by the caller (`value`, `onChange`) so a button can move it. */
export function Welcome() {
  const page = useLocal(0);
  const isLast = Math.round(page.value) === steps.length - 1;
  return (
    <view className="gap-3">
      <Carousel label="Welcome" value={page.value} onChange={next => page.set(next)} itemLabel={(at, count) => `Step ${at + 1} of ${count}`} data-testid="welcome">
        {steps.map(([title, body]) => (
          <view key={title} className="gap-1 bg-surface-sunken p-5 min-h-28">
            <text className="text-callout font-semibold text-text">{title}</text>
            <text className="text-footnote text-muted">{body}</text>
          </view>
        ))}
      </Carousel>
      <Button label={isLast ? 'Get started' : 'Next'} variant="primary" width="fill" onClick={() => { if (!isLast) page.set(Math.round(page.value) + 1); }} data-testid="next" />
    </view>
  );
}

/** With a pointer: round buttons over the edges, and past the last photo comes the first. */
export function Looping() {
  return (
    <Carousel
      label="Photos of the house"
      dots="over"
      hasButtons
      hasLoop
      previousLabel="Previous photo"
      nextLabel="Next photo"
      itemLabel={(page, count) => `Photo ${page + 1} of ${count}`}
      data-testid="looping"
    >
      {photos.map(([n, alt]) => (
        <view key={alt} className="relative w-full aspect-4/3">
          <image src={photo(n)} alt={alt} className="absolute inset-0 size-full object-cover" />
        </view>
      ))}
    </Carousel>
  );
}

const albums = [
  [1, 'Coast, November', '48 photos'],
  [4, 'The valley', '112 photos'],
  [2, 'Fields', '23 photos'],
  [3, 'The ridge at dusk', '61 photos'],
  [1, 'Harbour walk', '17 photos'],
] as const;

/** A rail of cards, several in view, that stops on each; the buttons move one card. */
export function Rail() {
  return (
    <Carousel
      label="Albums"
      itemWidth={160}
      dots="none"
      hasButtons
      previousLabel="Previous albums"
      nextLabel="More albums"
      itemLabel={(page, count) => `Album ${page + 1} of ${count}`}
      data-testid="rail"
    >
      {albums.map(([n, title, count]) => (
        <view key={title} className="gap-2">
          <image src={photo(n)} alt="" className="w-full aspect-square rounded-control object-cover" />
          <view className="gap-0.5">
            <text className="text-footnote font-medium text-text truncate">{title}</text>
            <text className="text-caption text-muted">{count}</text>
          </view>
        </view>
      ))}
    </Carousel>
  );
}

/** Photos mixed with a video: a page out of view stops its video, and it picks up where it was. */
export function PhotosAndVideo() {
  const player = useVideo();
  return (
    <Carousel label="Trip highlights" dots="over" hasButtons pageLabel={(page, count) => `Slide ${page + 1} of ${count}`} data-testid="photos-and-video">
      <view className="relative w-full aspect-4/3">
        <image src={photo(1)} alt="The bay at sunrise" className="absolute inset-0 size-full object-cover" />
      </view>
      <VideoPlayer player={player} src="public/videos/clip.mp4" poster={photo(2)} label="Clip from the trail" className="w-full aspect-4/3" />
      <view className="relative w-full aspect-4/3">
        <image src={photo(3)} alt="Dusk over the ridge" className="absolute inset-0 size-full object-cover" />
      </view>
    </Carousel>
  );
}

/** The home tile. */
export function Specimen() {
  return (
    <view className="w-32">
      <Carousel label="Sample" itemLabel={page => `Page ${page + 1}`}>
        <view className="h-12 bg-accent-soft" />
        <view className="h-12 bg-surface-sunken" />
        <view className="h-12 bg-accent-soft" />
      </Carousel>
    </view>
  );
}

/** The playground's props that are not plain values. */
export function playground() {
  return {
    itemLabel: (page: number, count: number) => `Photo ${page + 1} of ${count}`,
    children: photos.map(([n, alt]) => (
      <view key={alt} className="relative w-full aspect-4/3">
        <image src={photo(n)} alt={alt} className="absolute inset-0 size-full object-cover" />
      </view>
    )),
  } satisfies Partial<CarouselProps>;
}
