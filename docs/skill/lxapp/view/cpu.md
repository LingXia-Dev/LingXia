# Pages the CPU draws

The CPU draws every View page of an app built with [`gpu: false`](../../app/project.md#without-the-gpu-renderer), and of
any app on a device whose GPU is missing or fails. Write the page the same way: layout, text, inputs, gestures, motion,
images, `<vector>`, 2D `<canvas>`, sound, dialogs and `<webview>` work alike. Glass, WebGPU and `<video>` do not:
[gpu.md](./gpu.md). A build with `gpu: false` names the pages that use the last two.

## Cost

Only what moves, or lies over or under it, is drawn again, so cost counts while scrolling and animating. On TV boxes
and old 32-bit phones:

- Use freely: solid and translucent colours, rounded corners, `shadow-*`, upright photos, linear gradients.
- Use sparingly: a screen full of text; `opacity-*` on a box with children.
- Keep out of anything that moves, and from under it: `mask-*`, `backdrop-blur-*`.
- Small or never: `blur-*`; a photo at an angle (`rotate-*`).

Instead:

- glass over a photo: a translucent colour (`bg-surface/80`) without the blur;
- a dimmed box: an alpha on its colours, not `opacity-*`;
- a faded scroll edge: a gradient of the page's colour over it;
- photos: ship them at the size they are shown, since a large one is slow to decode whatever its box.
