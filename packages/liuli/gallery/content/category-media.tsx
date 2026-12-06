// Generated from the doc file by scripts/generate.mjs; do not edit.
import { Specimen as VideoPlayerSpecimen } from '../../core/src/VideoPlayer/VideoPlayer.examples';
import { Specimen as VideoControlsSpecimen } from '../../core/src/VideoControls/VideoControls.examples';
import { Specimen as CarouselSpecimen } from '../../core/src/Carousel/Carousel.examples';
import { Specimen as ThumbnailSpecimen } from '../../core/src/Thumbnail/Thumbnail.examples';
import { Specimen as LightboxSpecimen } from '../../core/src/Lightbox/Lightbox.examples';
import { Specimen as WebViewSpecimen } from '../../core/src/WebView/WebView.examples';
import { Category, Tile } from '../components/Layout';

export function Content({ onSelect }: { onSelect?: (page: string) => void }) {
  return (
    <>
      <text className="text-body text-muted">{"Video and its controls."}</text>
      <Category title={"6 components"}>
        <Tile
          name={"VideoPlayer"}
          tagline={"Watch a video"}
          page={"video-player"}
          onSelect={onSelect}
          testId={"open-video-player"}
        >
          <VideoPlayerSpecimen />
        </Tile>
        <Tile
          name={"VideoControls"}
          tagline={"Drive a video"}
          page={"video-controls"}
          onSelect={onSelect}
          testId={"open-video-controls"}
        >
          <VideoControlsSpecimen />
        </Tile>
        <Tile
          name={"Carousel"}
          tagline={"Swipe through a few"}
          page={"carousel"}
          onSelect={onSelect}
          testId={"open-carousel"}
        >
          <CarouselSpecimen />
        </Tile>
        <Tile
          name={"Thumbnail"}
          tagline={"A small picture"}
          page={"thumbnail"}
          onSelect={onSelect}
          testId={"open-thumbnail"}
        >
          <ThumbnailSpecimen />
        </Tile>
        <Tile
          name={"Lightbox"}
          tagline={"A picture, whole"}
          page={"lightbox"}
          onSelect={onSelect}
          testId={"open-lightbox"}
        >
          <LightboxSpecimen />
        </Tile>
        <Tile
          name={"WebView"}
          tagline={"Embed a web page"}
          page={"web-view"}
          onSelect={onSelect}
          testId={"open-web-view"}
        >
          <WebViewSpecimen />
        </Tile>
      </Category>
    </>
  );
}
