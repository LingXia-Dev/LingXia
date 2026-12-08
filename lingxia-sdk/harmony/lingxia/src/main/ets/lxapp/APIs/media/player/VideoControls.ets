/**
 * Video controls for the media preview player: progress, play/pause and volume.
 */

// Milliseconds as M:SS.
function formatVideoTime(ms: number): string {
  const totalSeconds = Math.floor(ms / 1000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${seconds.toString().padStart(2, '0')}`;
}

const PROGRESS_HEIGHT = 32;
const CONTROL_HEIGHT = 36;
const ICON_SIZE = 22;
const BUTTON_SIZE = 40;
const VOLUME_WIDTH = 60;
const TRACK_THICKNESS = 3;
const BLOCK_SIZE = 14;
const FONT_SIZE = 11;

@Component
export struct VideoControlsView {
  @Prop isPlaying: boolean = false;
  @Prop currentTime: number = 0;
  @Prop duration: number = 0;
  @Prop sliderValue: number = 0;
  @Prop volume: number = 0.8;
  @Prop muted: boolean = false;

  onSliderChange: (value: number, mode: SliderChangeMode) => void = () => {};
  onPlayPauseClick: () => void = () => {};
  onMuteClick: () => void = () => {};
  onVolumeChange: (value: number) => void = () => {};

  build() {
    Stack({ alignContent: Alignment.BottomEnd }) {
      Column() {
        Row() {
          Slider({ value: this.sliderValue, min: 0, max: 100, step: 0.1 })
            .layoutWeight(1)
            .blockColor(Color.White)
            .trackColor('rgba(255,255,255,0.3)')
            .selectedColor(Color.White)
            .trackThickness(TRACK_THICKNESS)
            .blockSize({ width: BLOCK_SIZE, height: BLOCK_SIZE })
            .sliderInteractionMode(SliderInteraction.SLIDE_AND_CLICK)
            .onChange((value: number, mode: SliderChangeMode) => this.onSliderChange(value, mode))

          Text(formatVideoTime(this.duration))
            .fontSize(FONT_SIZE)
            .fontColor(Color.White)
            .margin({ left: 6 })
        }
        .width('100%')
        .height(PROGRESS_HEIGHT)
        .alignItems(VerticalAlign.Center)

        Row() {
          Row() {
            Image(this.isPlaying ? $rawfile('icons/icon_pause.svg') : $rawfile('icons/icon_play.svg'))
              .width(ICON_SIZE)
              .height(ICON_SIZE)
              .fillColor(Color.White)
          }
          .width(BUTTON_SIZE)
          .height(CONTROL_HEIGHT)
          .justifyContent(FlexAlign.Center)
          .onClick(() => this.onPlayPauseClick())

          Row() {
            Image(this.muted ? $rawfile('icons/icon_volume_off.svg') : $rawfile('icons/icon_volume_on.svg'))
              .width(ICON_SIZE - 4)
              .height(ICON_SIZE - 4)
              .fillColor(Color.White)
          }
          .width(BUTTON_SIZE - 4)
          .height(CONTROL_HEIGHT)
          .justifyContent(FlexAlign.Center)
          .onClick(() => this.onMuteClick())

          Slider({ value: this.muted ? 0 : this.volume * 100, min: 0, max: 100, step: 1 })
            .width(VOLUME_WIDTH)
            .blockColor(Color.White)
            .trackColor('rgba(255,255,255,0.3)')
            .selectedColor(Color.White)
            .trackThickness(TRACK_THICKNESS - 1)
            .blockSize({ width: BLOCK_SIZE - 2, height: BLOCK_SIZE - 2 })
            .onChange((value: number) => this.onVolumeChange(value))

          Blank().layoutWeight(1)
        }
        .width('100%')
        .height(CONTROL_HEIGHT)
        .alignItems(VerticalAlign.Center)
        .margin({ top: 2 })
      }
      .width('100%')
      .padding({ left: 8, right: 8, bottom: 8, top: 6 })
      .linearGradient({
        direction: GradientDirection.Bottom,
        colors: [['rgba(0,0,0,0)', 0], ['rgba(0,0,0,0.7)', 1]]
      })
    }
    .width('100%')
    .height('100%')
  }
}
