// A 2D OffscreenCanvas label drawn with three's CanvasTexture on a plane.
import * as THREE from 'three/webgpu';

export const config = { title: 'CanvasTexture label' };

let resize: ((size: { width: number; height: number; scale: number }) => void) | undefined;

async function labelScene(canvas: OffscreenCanvas, size: { width: number; height: number; scale: number }) {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: false });
  renderer.setDrawingBufferSize(size.width, size.height, size.scale);
  await renderer.init();

  const label = new OffscreenCanvas(256, 128);
  const ctx = label.getContext('2d');
  if (ctx) {
    ctx.fillStyle = '#1040c0';
    ctx.fillRect(0, 0, 256, 128);
    ctx.fillStyle = '#ffffff';
    ctx.font = 'bold 64px sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillText('HI', 128, 64);
  }

  const map = new THREE.CanvasTexture(label as unknown as HTMLCanvasElement);
  map.colorSpace = THREE.SRGBColorSpace;
  map.needsUpdate = true;

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x14141a);
  const geometry = new THREE.PlaneGeometry(2.4, 1.2);
  const material = new THREE.MeshBasicNodeMaterial({ map });
  scene.add(new THREE.Mesh(geometry, material));

  const camera = new THREE.PerspectiveCamera(45, size.width / size.height, 0.1, 20);
  camera.position.set(0, 0, 3);
  camera.lookAt(0, 0, 0);

  let handle = 0;
  const frame = () => {
    renderer.render(scene, camera);
    handle = requestAnimationFrame(frame);
  };
  handle = requestAnimationFrame(frame);

  return {
    resize(next: { width: number; height: number; scale: number }) {
      renderer.setDrawingBufferSize(next.width, next.height, next.scale);
      camera.aspect = next.width / next.height;
      camera.updateProjectionMatrix();
    },
    dispose() {
      cancelAnimationFrame(handle);
      geometry.dispose();
      material.dispose();
      map.dispose();
      renderer.dispose();
    },
  };
}

export function render() {
  return (
    <page className="p-4 gap-3">
      <text className="text-xl font-bold">CanvasTexture label</text>
      <canvas context="webgpu" aria-label="A CanvasTexture label plane" data-testid="label" className="w-full aspect-square rounded-lg"
        onContext={async ({ canvas, width, height, scale }) => {
          const scene = await labelScene(canvas, { width, height, scale });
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
