import { starter } from '../../components/starter';

export const config = { title: 'three.js starter' };

let scene: Awaited<ReturnType<typeof starter>> | undefined;

export function render() {
  return (
    <page className="p-4 gap-3">
      <text className="text-xl font-bold">three.js starter</text>
      <canvas context="webgpu" aria-label="A lit, textured crate; drag to orbit" data-testid="starter" className="w-full aspect-square rounded-lg"
        onContext={async ({ canvas, width, height, scale, signal }) => {
          const built = await starter(canvas, { width, height, scale }, signal);
          scene = built;
          return () => {
            scene = undefined;
            built.dispose();
          };
        }}
        onResize={size => scene?.resize(size)}
        onPointer={event => scene?.pointer(event)} />
    </page>
  );
}
