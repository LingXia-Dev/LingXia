import * as THREE from 'three/webgpu';

export function render() {
  return (
    <page title="three.js">
      <canvas context="webgpu" className="grow" aria-label="A turning knot"
        onContext={async ({ canvas, width, height, scale, signal }) => {
          const renderer = new THREE.WebGPURenderer({ canvas, antialias: true });
          renderer.setDrawingBufferSize(width, height, scale);

          const scene = new THREE.Scene();
          const camera = new THREE.PerspectiveCamera(45, width / height);
          camera.position.z = 8;
          const knot = new THREE.Mesh(
            new THREE.TorusKnotGeometry(),
            new THREE.MeshNormalMaterial(),
          );
          scene.add(knot);
          await renderer.init();

          let frame = 0;
          const draw = () => {
            if (signal.aborted) return;
            knot.rotation.y = performance.now() / 1000;
            renderer.render(scene, camera);
            frame = requestAnimationFrame(draw);
          };
          draw();
          return () => { cancelAnimationFrame(frame); renderer.dispose(); };
        }}
      />
    </page>
  );
}
