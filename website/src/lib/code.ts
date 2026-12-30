import type { ShikiTransformer } from 'shiki';

/** Tells each line how far it is indented, so a wrapped one can go on under its own start (`.hanging`). */
export const hanging: ShikiTransformer = {
  line(node, line) {
    const indent = this.source.split('\n')[line - 1]?.match(/^ */)?.[0].length ?? 0;
    node.properties.style = `--in:${indent}`;
  },
};
