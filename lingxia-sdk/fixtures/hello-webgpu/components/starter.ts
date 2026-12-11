// The three starter scene: a lit, textured crate on WebGPURenderer with MSAA. The texture comes
// from a package PNG through ImageBitmapLoader; a drag orbits the camera.
import * as THREE from 'three/webgpu';
import type { PointerInputEvent } from '@lingxia/view';

export interface Size { width: number; height: number; scale: number }

/** Opens the renderer, loads the texture and starts drawing; answers the handlers and the disposer. */
export async function starter(canvas: OffscreenCanvas, size: Size, signal: AbortSignal) {
  const renderer = new THREE.WebGPURenderer({ canvas, antialias: true });
  renderer.setDrawingBufferSize(size.width, size.height, size.scale);
  await renderer.init();

  // With three's cache on, a repeat load answers from it through setTimeout.
  THREE.Cache.enabled = true;
  const loader = new THREE.ImageBitmapLoader();
  loader.setOptions({ imageOrientation: 'flipY' });
  // The page closing mid-load aborts the fetch.
  signal.addEventListener('abort', () => loader.abort());
  await loader.loadAsync('public/crate.png');
  const bitmap = await loader.loadAsync('public/crate.png');
  const map = new THREE.Texture(bitmap);
  map.colorSpace = THREE.SRGBColorSpace;
  map.flipY = false;
  map.needsUpdate = true;

  const scene = new THREE.Scene();
  scene.background = new THREE.Color(0x14141a);
  scene.add(new THREE.HemisphereLight(0xffffff, 0x303040, 1.2));
  const sun = new THREE.DirectionalLight(0xffffff, 2.5);
  sun.position.set(3, 4, 2);
  scene.add(sun);
  const geometry = new THREE.BoxGeometry(1, 1, 1);
  const material = new THREE.MeshStandardNodeMaterial({ map, roughness: 0.7, metalness: 0 });
  scene.add(new THREE.Mesh(geometry, material));

  const camera = new THREE.PerspectiveCamera(45, size.width / size.height, 0.1, 20);
  const orbit = { azimuth: 0.6, elevation: 0.45, from: null as null | { x: number; y: number } };
  const place = () => {
    const r = 3.2, c = Math.cos(orbit.elevation);
    camera.position.set(r * c * Math.sin(orbit.azimuth), r * Math.sin(orbit.elevation), r * c * Math.cos(orbit.azimuth));
    camera.lookAt(0, 0, 0);
  };
  place();

  let handle = 0;
  let uploaded = false;
  const frame = () => {
    renderer.render(scene, camera);
    if (!uploaded) {
      // The first render uploaded the texture; the GPU copy is all three needs from here.
      uploaded = true;
      bitmap.close();
    }
    handle = requestAnimationFrame(frame);
  };
  handle = requestAnimationFrame(frame);

  return {
    resize(next: Size) {
      renderer.setDrawingBufferSize(next.width, next.height, next.scale);
      camera.aspect = next.width / next.height;
      camera.updateProjectionMatrix();
    },
    pointer(event: PointerInputEvent) {
      // Normalized device coordinates: -1 to 1 across the canvas, y up.
      const ndc = { x: (event.x / event.width) * 2 - 1, y: 1 - (event.y / event.height) * 2 };
      if (event.phase === 'down') orbit.from = ndc;
      else if (event.phase === 'move' && orbit.from) {
        orbit.azimuth -= (ndc.x - orbit.from.x) * Math.PI;
        orbit.elevation = Math.min(1.4, Math.max(-1.4, orbit.elevation - (ndc.y - orbit.from.y) * Math.PI / 2));
        orbit.from = ndc;
        place();
      } else if (event.phase !== 'move') orbit.from = null;
    },
    dispose() {
      cancelAnimationFrame(handle);
      if (!uploaded) bitmap.close();
      geometry.dispose();
      material.dispose();
      map.dispose();
      renderer.dispose();
    },
  };
}
