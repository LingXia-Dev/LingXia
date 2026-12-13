import { t } from '@lingxia/view';
import type { CanvasContext, CanvasSize } from '@lingxia/view';
import { ClickableCard } from '@liulidesign/core/Card';
import { Icon } from '@liulidesign/core/Icon';
import type { PageConfig } from '@lingxia/logic';
import { useNoGpu } from '../../components/shared/gpu';
import type { View } from './$types';

export const config = { navigationBar: 'none' } satisfies PageConfig;

export function render({ data }: View) {
  const { pond, rides, marble } = data.scores;
  // All games draw with WebGPU: without it the cards stay, marked and not openable.
  const noGpu = useNoGpu().value;
  return (
    <page title={t('home.title')} className="p-4">
      <view className="w-full gap-5 pt-2 md:max-w-[720px] md:self-center">
        <view className="gap-1">
          <text role="heading" aria-level={1} className="font-display text-display text-text">{t('home.heading')}</text>
          <text className="text-sm text-muted">{t('home.lead')}</text>
        </view>
        <view className="grid grid-cols-2 gap-3">
          <ClickableCard
            label={t('planet.title')}
            description={noGpu ? t('home.unavailable') : t('home.planetAbout')}
            to={{ page: 'planet' }}
            disabled={noGpu}
            padding="none"
            data-testid="home-planet"
          >
            <image src="public/planet.png" alt="" className="w-full h-28 rounded-t-lg bg-[#142854] object-contain" />
            <view className="grow gap-1.5 p-3">
              <view className="flex items-center justify-between gap-2">
                <text className="font-display text-lg text-text">{t('planet.title')}</text>
              </view>
              <text className="text-sm text-muted">{t('home.planetAbout')}</text>
              <GameFooter game="planet" unavailable={noGpu} />
            </view>
          </ClickableCard>
          <ClickableCard
            label={t('marble.title')}
            description={noGpu ? t('home.unavailable') : marble > 0 ? t('pond.best', { score: marble }) : t('home.marbleAbout')}
            to={{ page: 'marble' }}
            disabled={noGpu}
            padding="none"
            data-testid="home-marble"
          >
            <canvas aria-label={t('marble.title')} className="w-full h-28 rounded-t-lg" paint={paintMarble} />
            <view className="grow gap-1.5 p-3">
              <view className="flex items-center justify-between gap-2">
                <text className="font-display text-lg text-text">{t('marble.title')}</text>
              </view>
              <text className="text-sm text-muted">{t('home.marbleAbout')}</text>
              <GameFooter game="marble" unavailable={noGpu} result={marble > 0 ? t('pond.best', { score: marble }) : undefined} />
            </view>
          </ClickableCard>
          <ClickableCard
            label={t('pond.title')}
            description={noGpu ? t('home.unavailable') : pond > 0 ? t('pond.best', { score: pond }) : t('home.pondAbout')}
            to={{ page: 'pond' }}
            disabled={noGpu}
            padding="none"
            data-testid="home-pond"
          >
            <canvas aria-label={t('home.pondPicture')} className="w-full h-28 rounded-t-lg" paint={paintPond} />
            <view className="grow gap-1.5 p-3">
              <view className="flex items-center justify-between gap-2">
                <text className="font-display text-lg text-text">{t('pond.title')}</text>
              </view>
              <text className="text-sm text-muted">{t('home.pondAbout')}</text>
              <GameFooter game="pond" unavailable={noGpu} result={pond > 0 ? t('pond.best', { score: pond }) : undefined} />
            </view>
          </ClickableCard>
          <ClickableCard
            label={t('coaster.title')}
            description={noGpu ? t('home.unavailable') : t('home.coasterAbout')}
            to={{ page: 'coaster' }}
            disabled={noGpu}
            padding="none"
            data-testid="home-coaster"
          >
            <canvas aria-label={t('home.coasterPicture')} className="w-full h-28 rounded-t-lg" paint={paintCoaster} />
            <view className="grow gap-1.5 p-3">
              <view className="flex items-center justify-between gap-2">
                <text className="font-display text-lg text-text">{t('coaster.title')}</text>
              </view>
              <text className="text-sm text-muted">{t('home.coasterAbout')}</text>
              <GameFooter game="coaster" unavailable={noGpu} result={rides > 0 ? t('home.rides', { count: rides }) : undefined} />
            </view>
          </ClickableCard>
        </view>
      </view>
    </page>
  );
}

function GameFooter({ game, unavailable, result }: {
  game: 'planet' | 'marble' | 'pond' | 'coaster';
  unavailable: boolean;
  result?: string;
}) {
  return (
    <view className="grow justify-end pt-1">
      <view className="flex flex-wrap items-center gap-1.5">
        {unavailable ? <Unavailable /> : result ? <text className="text-footnote text-accent">{result}</text> : null}
        <text translate="no" data-testid={`engine-${game}`} className="ms-auto rounded-md bg-muted/10 px-1.5 py-0.5 text-xs font-semibold text-muted">
          {game === 'pond' ? 'PixiJS' : 'three.js'}
        </text>
      </view>
    </view>
  );
}

/** On a game's card when this device has no WebGPU. */
function Unavailable() {
  return (
    <view className="flex items-center gap-1.5" data-testid="home-unavailable">
      <Icon name="devices" size="sm" className="text-muted" />
      <text className="text-footnote text-muted">{t('home.unavailable')}</text>
    </view>
  );
}

/** Koi on a pond, drawn in the card: a picture of the game, not a screenshot. */
function paintPond(ctx: CanvasContext, { width, height }: CanvasSize) {
  const water = ctx.createLinearGradient(0, 0, 0, height);
  water.addColorStop(0, '#2f8ea3');
  water.addColorStop(1, '#16627a');
  ctx.fillStyle = water;
  ctx.fillRect(0, 0, width, height);
  ctx.strokeStyle = 'rgba(216, 243, 255, 0.45)';
  ctx.lineWidth = 1.5;
  for (const r of [14, 30]) {
    ctx.beginPath();
    ctx.arc(width * 0.62, height * 0.42, r, 0, Math.PI * 2);
    ctx.stroke();
  }
  const pad = (x: number, y: number, r: number) => {
    ctx.fillStyle = '#5fae74';
    ctx.beginPath();
    ctx.moveTo(x, y);
    ctx.arc(x, y, r, 0.22, Math.PI * 2 - 0.04);
    ctx.closePath();
    ctx.fill();
  };
  pad(width * 0.12, height * 0.3, 26);
  pad(width * 0.9, height * 0.78, 22);
  ctx.fillStyle = '#f4a6c0';
  ctx.beginPath();
  ctx.arc(width * 0.14, height * 0.26, 6, 0, Math.PI * 2);
  ctx.fill();
  const koi = (x: number, y: number, angle: number, size: number, spot: `#${string}`) => {
    ctx.save();
    ctx.translate(x, y);
    ctx.rotate(angle);
    ctx.scale(size, size);
    ctx.fillStyle = '#fff4ea';
    ctx.beginPath();
    ctx.moveTo(-22, 0);
    ctx.lineTo(-34, -9);
    ctx.lineTo(-31, 0);
    ctx.lineTo(-34, 9);
    ctx.closePath();
    ctx.fill();
    ctx.beginPath();
    ctx.ellipse(0, 0, 24, 9, 0, 0, Math.PI * 2);
    ctx.fill();
    ctx.fillStyle = spot;
    ctx.beginPath();
    ctx.ellipse(6, -1, 9, 6, 0.3, 0, Math.PI * 2);
    ctx.fill();
    ctx.beginPath();
    ctx.ellipse(-10, 2, 6, 4, -0.2, 0, Math.PI * 2);
    ctx.fill();
    ctx.restore();
  };
  koi(width * 0.36, height * 0.55, -0.35, 1.1, '#f26b2a');
  koi(width * 0.7, height * 0.3, 2.6, 0.9, '#e5252d');
  koi(width * 0.58, height * 0.75, 0.4, 0.8, '#f2a33a');
  ctx.fillStyle = '#f2d57e';
  for (const [fx, fy] of [[0.62, 0.42], [0.66, 0.47], [0.58, 0.46]]) {
    ctx.beginPath();
    ctx.arc(width * fx, height * fy, 3, 0, Math.PI * 2);
    ctx.fill();
  }
}

/** A red coaster over green hills under a summer sky. */
function paintCoaster(ctx: CanvasContext, { width, height }: CanvasSize) {
  const sky = ctx.createLinearGradient(0, 0, 0, height);
  sky.addColorStop(0, '#3f93e6');
  sky.addColorStop(1, '#cfe9fb');
  ctx.fillStyle = sky;
  ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = '#ffd36b';
  ctx.beginPath();
  ctx.arc(width * 0.84, height * 0.24, 14, 0, Math.PI * 2);
  ctx.fill();
  const ground = height * 0.82;
  // The track: a lift hill, a drop and two camel humps.
  const y = (x: number) => {
    const u = x / width;
    const lift = Math.max(0, 1 - Math.abs(u - 0.22) / 0.2);
    return ground - height * (0.62 * Math.pow(lift, 1.4) + 0.28 * Math.max(0, Math.sin((u - 0.42) * Math.PI * 3.2)) * (u > 0.42 ? 1 : 0)) - 6;
  };
  ctx.strokeStyle = 'rgba(255, 246, 221, 0.9)';
  ctx.lineWidth = 1.5;
  for (let x = 8; x < width; x += 14) {
    ctx.beginPath();
    ctx.moveTo(x, ground);
    ctx.lineTo(x, y(x));
    ctx.stroke();
  }
  ctx.fillStyle = '#58b368';
  ctx.beginPath();
  ctx.moveTo(0, ground - 6);
  ctx.bezierCurveTo(width * 0.3, ground - 22, width * 0.6, ground + 6, width, ground - 12);
  ctx.lineTo(width, height);
  ctx.lineTo(0, height);
  ctx.closePath();
  ctx.fill();
  ctx.strokeStyle = '#e5252d';
  ctx.lineWidth = 5;
  ctx.lineCap = 'round';
  ctx.beginPath();
  for (let x = 0; x <= width; x += 4) {
    if (x === 0) ctx.moveTo(x, y(x));
    else ctx.lineTo(x, y(x));
  }
  ctx.stroke();
  ctx.fillStyle = '#10305c';
  for (const fx of [0.31, 0.335, 0.36]) {
    const x = width * fx;
    ctx.beginPath();
    ctx.arc(x, y(x) - 6, 5, 0, Math.PI * 2);
    ctx.fill();
  }
}

function paintMarble(ctx: CanvasContext, { width, height }: CanvasSize) {
  ctx.fillStyle = '#243b65';
  ctx.fillRect(0,0,width,height);
  ctx.lineWidth = 4;
  ctx.strokeStyle = '#63e2d0';
  ctx.beginPath();
  ctx.moveTo(-4, height * 0.52);
  ctx.bezierCurveTo(width * 0.32, -30, width * 0.55, height + 40, width + 4, height * 0.39);
  ctx.stroke();
  const r = Math.min(width * 0.125, height * 0.2);
  for (const [x,y,color] of [[0.22,0.7,'#ff638c'],[0.76,0.29,'#ffb325'],[0.46,0.31,'#b8f0ff']] as const) {
    const radius = color === '#b8f0ff' ? r * 0.68 : r;
    ctx.fillStyle = color;
    ctx.strokeStyle = '#fff0d5';
    ctx.beginPath();
    ctx.arc(width*x,height*y,radius,0,Math.PI*2);
    ctx.fill();
    ctx.stroke();
    ctx.fillStyle = '#ffffff';
    ctx.beginPath();
    ctx.arc(width*x-radius*0.3,height*y-radius*0.3,radius*0.22,0,Math.PI*2);
    ctx.fill();
  }
}
