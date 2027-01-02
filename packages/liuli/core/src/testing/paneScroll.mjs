import assert from 'node:assert/strict';

// The wire host has no layout. Model native scroll offsets by protocol::paths, including authored holes.
function scrollPath(node) {
  const path = [];
  for (let at = node; at; at = at.parent) {
    assert.notEqual(at.props.display, 'none', 'a scroll without layout loses its range');
    const slot = at.props.childSlot ?? at.parent?.children.indexOf(at) ?? 0;
    path.push([at.tag, at.key ? ['key', at.key] : String(slot)]);
  }
  return JSON.stringify(path);
}

export function scrollPanes(screen, ...offsets) {
  const paths = () => screen.queryAll(node => node.tag === 'scroll').map(scrollPath);
  const held = new Map(paths().map((path, i) => [path, offsets[i]]));
  return () => assert.deepEqual(paths().map(path => held.get(path) ?? 0), offsets);
}
