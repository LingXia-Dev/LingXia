// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as VideoPlayerSpecimen } from '../../core/src/VideoPlayer/VideoPlayer.examples';
import { Specimen as CarouselSpecimen } from '../../core/src/Carousel/Carousel.examples';
import { Specimen as ThumbnailSpecimen } from '../../core/src/Thumbnail/Thumbnail.examples';
import { Specimen as LightboxSpecimen } from '../../core/src/Lightbox/Lightbox.examples';
import { Specimen as WebViewSpecimen } from '../../core/src/WebView/WebView.examples';
import { Specimen as AudioPlayerSpecimen } from '../../core/src/AudioPlayer/AudioPlayer.examples';
import { t } from '@lingxia/view';
import { Category, Tile } from '../components/Layout';
import { doc } from '../components/docText';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{t("category.media.lead")}</text>
      <Category title={t("count.components", { count: 6 })}>
        <Tile
          name={"VideoPlayer"}
          tagline={doc("VideoPlayer.tagline", "Watch a video")}
          page={"video-player"}
          onSelect={onSelect}
          testId={"open-video-player"}
        >
          <VideoPlayerSpecimen />
        </Tile>
        <Tile
          name={"Carousel"}
          tagline={doc("Carousel.tagline", "Swipe through a few")}
          page={"carousel"}
          onSelect={onSelect}
          testId={"open-carousel"}
        >
          <CarouselSpecimen />
        </Tile>
        <Tile
          name={"Thumbnail"}
          tagline={doc("Thumbnail.tagline", "A small picture")}
          page={"thumbnail"}
          onSelect={onSelect}
          testId={"open-thumbnail"}
        >
          <ThumbnailSpecimen />
        </Tile>
        <Tile
          name={"Lightbox"}
          tagline={doc("Lightbox.tagline", "A picture, whole")}
          page={"lightbox"}
          onSelect={onSelect}
          testId={"open-lightbox"}
        >
          <LightboxSpecimen />
        </Tile>
        <Tile
          name={"WebView"}
          tagline={doc("WebView.tagline", "Embed a web page")}
          page={"web-view"}
          onSelect={onSelect}
          testId={"open-web-view"}
        >
          <WebViewSpecimen />
        </Tile>
        <Tile
          name={"AudioPlayer"}
          tagline={doc("AudioPlayer.tagline", "Draw a player")}
          page={"audio-player"}
          onSelect={onSelect}
          testId={"open-audio-player"}
        >
          <AudioPlayerSpecimen />
        </Tile>
      </Category>
    </>
  );
}
