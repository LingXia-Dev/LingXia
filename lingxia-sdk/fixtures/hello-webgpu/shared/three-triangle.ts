// The three.js triangle (phase-1 plan §5.2): `WebGPURenderer` on the canvas `onContext` hands,
// one `MeshBasicNodeMaterial` triangle, sized through `setDrawingBufferSize` (D2).
import * as THREE from 'three/webgpu';

export interface Size { width: number; height: number; scale: number }

declare function requestAnimationFrame(callback: (time: number) => void): number;
declare function cancelAnimationFrame(handle: number): void;

/** Opens the renderer and starts drawing; answers the resize handler and the disposer. */
export async function threeTriangle(canvas: unknown, size: Size, antialias: boolean) {
  const renderer = new THREE.WebGPURenderer({ canvas: canvas as HTMLCanvasElement, antialias });
  renderer.setDrawingBufferSize(size.width, size.height, size.scale);
  await renderer.init();
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x14141a);
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 2);
  camera.position.z = 1;
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute('position', new THREE.Float32BufferAttribute([0, 0.8, 0, -0.7, -0.6, 0, 0.7, -0.6, 0], 3));
  geometry.setAttribute('color', new THREE.Float32BufferAttribute([1, 0, 0, 0, 1, 0, 0, 0, 1], 3));
  const mesh = new THREE.Mesh(geometry, new THREE.MeshBasicNodeMaterial({ vertexColors: true }));
  scene.add(mesh);
  let handle = 0;
  const frame = (time: number) => {
    mesh.rotation.z = time / 1000;
    renderer.render(scene, camera);
    handle = requestAnimationFrame(frame);
  };
  handle = requestAnimationFrame(frame);
  return {
    resize(next: Size) {
      // D2: the drawing buffer follows the box at the canvas's scale; three sizes its own
      // depth and MSAA buffers from it.
      renderer.setDrawingBufferSize(next.width, next.height, next.scale);
    },
    dispose() {
      cancelAnimationFrame(handle);
      geometry.dispose();
      renderer.dispose();
    },
  };
}
