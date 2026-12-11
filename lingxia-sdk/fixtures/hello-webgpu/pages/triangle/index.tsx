import { triangle } from '../../shared/triangle';

export const config = { title: 'WebGPU triangle' };

declare const navigator: { readonly gpu: GPU };
declare function requestAnimationFrame(callback: (time: number) => void): number;
declare function cancelAnimationFrame(handle: number): void;

// The raw WebGPU path (phase-1 plan §5.1): adapter, device and configure in `onContext`, a frame
// per `requestAnimationFrame`, and the device destroyed by the disposer.
export function render() {
  return (
    <page className="p-4 gap-3">
      <text className="text-xl font-bold">WebGPU triangle</text>
      <canvas context="webgpu" aria-label="A rotating triangle" data-testid="triangle" className="w-full aspect-square rounded-lg"
        onContext={async ({ canvas, signal }) => {
          const adapter = await navigator.gpu.requestAdapter();
          if (!adapter || signal.aborted) return;
          const device = await adapter.requestDevice({ label: 'triangle' });
          const scene = triangle(device, canvas.getContext('webgpu'), navigator.gpu.getPreferredCanvasFormat());
          let handle = 0;
          const frame = (time: number) => {
            scene.draw(time / 1000);
            handle = requestAnimationFrame(frame);
          };
          handle = requestAnimationFrame(frame);
          return () => {
            cancelAnimationFrame(handle);
            device.destroy();
          };
        }} />
    </page>
  );
}
