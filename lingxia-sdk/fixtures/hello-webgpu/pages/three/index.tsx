import { threeTriangle } from '../../components/three-triangle';

export const config = { title: 'three.js triangle' };

let resize: ((size: { width: number; height: number; scale: number }) => void) | undefined;

export function render() {
  return (
    <page className="p-4 gap-3">
      <text className="text-xl font-bold">three.js triangle</text>
      <canvas context="webgpu" aria-label="A rotating three.js triangle" data-testid="three" className="w-full aspect-square rounded-lg"
        onContext={async ({ canvas, width, height, scale }) => {
          const scene = await threeTriangle(canvas, { width, height, scale }, false);
          resize = scene.resize;
          return () => {
            resize = undefined;
            scene.dispose();
          };
        }}
        onResize={size => resize?.(size)} />
    </page>
  );
}
