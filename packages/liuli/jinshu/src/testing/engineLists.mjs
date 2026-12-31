/**
 * Plays the native lists over a page's real tree: it lays the tree out, about as the device would, and gives each list
 * the rows its own rules ask for. A list first has one row, then takes the rest for the mean of those measured; it asks
 * for what shows of it and as much again on either side; it tells the rows on screen, or, inside another scroll, all it
 * has built, each by its place in the list. A row lifted to be moved stays built, and is told where it is held. The page
 * itself renders only when something it read changed; for a scroll or a row measured its lists alone build their new rows.
 */
const FIRST_GUESS = 64;
const CHAR = 0.5;

const px = (props, ...keys) => keys.reduce((total, key) => total + (typeof props[key] === 'number' ? props[key] : 0), 0);
const isOut = ({ props }) => props.position === 'absolute' || props.position === 'fixed' || props.topLayer === 1 || props.display === 'none';
const textIn = node => (node.text ?? '') + (node.children ?? []).map(textIn).join('');
/** How wide text runs, a wide character as two. */
const widthOf = (text, size) => [...text].reduce((total, char) => total + (char > '\u2e80' ? 2 : 1), 0) * size * CHAR;

/** `height` is the screen's; `stretch` makes all that much taller than laid out, as other fonts would; `textScale` is the reader's text size. */
export function engineLists(page, { height = 760, width = 1100, stretch = 1, textScale = 1 } = {}) {
  const { host } = page;
  const lists = new Map();
  let shown = new Map();
  let at = { row: 0, within: 0 };
  let main;
  let most = 0;
  let lifted;
  const focused = new Map();
  let renders = 0;
  let given;
  const laidOut = new Set();
  const heights = new WeakMap();

  host.__lingxiaDescribe = (render, view) => {
    host.__lingxiaWireAck(0);
    const windows = {};
    for (const [id, { window }] of lists) if (window) windows[id] = window;
    const now = JSON.stringify(view.env);
    const isSame = given?.env === now && Object.keys(view.data).length === Object.keys(given.data).length && Object.keys(view.data).every(key => view.data[key] === given.data[key]);
    const isChanged = host.__lingxiaTimersChanged() || !isSame;
    given = { env: now, data: view.data };
    if (isChanged) renders++;
    const wire = isChanged ? host.__lingxiaPrepare(render, view, windows) : host.__lingxiaPrepareWindows(windows);
    host.__lingxiaCommit();
    return wire;
  };

  /** The size `node` takes with `room` px beside it, as wide as what is in it; notes where each list stands, down from `top`. */
  function size(node, room, top, found) {
    const own = sizeOf(node, room, top, found);
    heights.set(node, own.h);
    return own;
  }
  function sizeOf(node, room, top, found) {
    const { props, tag } = node;
    const [padX, padY] = [px(props, 'paddingLeft', 'paddingRight', 'paddingInlineStart', 'paddingInlineEnd'), stretch * px(props, 'paddingTop', 'paddingBottom', 'borderTopWidth', 'borderBottomWidth')];
    let wide = Math.min((room * (props.widthPercent ?? 100)) / 100, props.width ?? Infinity, props.maxWidth ?? Infinity, props.maxWidthCh ? props.maxWidthCh * 8 * textScale : Infinity);
    if (tag === 'text' || tag === 'textarea' || tag === 'input') {
      const [fontSize, lineHeight] = [textScale * (props.fontSize ?? 15), textScale * (props.lineHeight ?? 22)];
      const isField = tag !== 'text';
      const lines = (isField ? props.inputValue ?? '' : textIn(node)).split('\n').map(line => widthOf(line, fontSize));
      const inner = Math.max(1, wide - padX);
      const count = lines.reduce((total, line) => total + (props.whiteSpace === 'pre' || tag === 'input' ? 1 : Math.max(1, Math.ceil(line / inner))), 0);
      const h = Math.min(Math.max(count, props.rows ?? 1), props.maxRows ?? props.maxLines ?? Infinity) * lineHeight * stretch;
      return { w: Math.min(wide, Math.max(...lines) + padX), h: Math.max(h, stretch * (props.minHeight ?? props.height ?? 0)) + padY };
    }
    if (tag === 'list') {
      const own = lists.get(props.listId);
      const metrics = own?.metrics ?? { guess: FIRST_GUESS, known: new Map() };
      const heightAt = i => metrics.known.get(i) ?? metrics.guess;
      const rows = [];
      let gap = 0;
      let y = props.listLeading;
      for (const child of node.children) {
        const index = child.props.listRowIndex;
        if (rows.length && (own?.window?.pinned?.includes(index) || own?.window?.pinned?.includes(rows.at(-1).index))) y += props.listGaps[gap++];
        const inner = { top: top + y, nested: [] };
        const h = size(child, wide - padX, top + y, inner.nested).h;
        rows.push({ index, y, h, node: child, nested: inner.nested });
        y += h;
      }
      const total = y + props.listTrailing;
      const h = Math.min(total, props.maxHeight ?? Infinity);
      found.push({ id: props.listId, node, top, h, total, rows, heightAt, isOwn: false, isCut: h < total });
      return { w: wide, h };
    }
    if (typeof props.height === 'number') {
      // An empty row is as high as the page says.
      return { w: props.width ?? 0, h: props.height * (node.parent?.props.listRowIndex === undefined ? stretch : 1) };
    }
    const children = (node.children ?? []).filter(child => !isOut(child));
    const innerRoom = wide - padX;
    const gap = props.gap ?? 0;
    const margins = child => stretch * px(child.props, 'marginTop', 'marginBottom');
    let [w, h] = [0, 0];
    if (props.flexDirection === 'row') {
      // What grows shares what the others leave.
      const sizes = children.map(child => {
        if (child.props.grow) return null;
        const lists = [];
        const { w: own, h: high } = size(child, innerRoom, top, lists);
        return { w: child.props.widthPercent ? (innerRoom * child.props.widthPercent) / 100 : own, h: high, lists };
      });
      const left = Math.max(0, innerRoom - sizes.reduce((total, each) => total + (each?.w ?? 0), 0) - gap * Math.max(0, children.length - 1));
      const grow = children.reduce((total, child) => total + (child.props.grow ?? 0), 0);
      let [lineW, lineH] = [0, 0];
      const wraps = props.flexWrap === 'wrap';
      children.forEach((child, i) => {
        if (sizes[i]) found.push(...sizes[i].lists);
        const each = sizes[i] ?? size(child, Math.max((left * child.props.grow) / grow, (child.props.minWidthCh ?? 0) * 7), top, found);
        const isNew = wraps && lineW > 0 && lineW + each.w > innerRoom;
        if (isNew) {
          h += lineH + stretch * (props.rowGap ?? 0);
          [lineW, lineH] = [0, 0];
        }
        lineW += each.w + gap + px(child.props, 'marginLeft', 'marginRight');
        lineH = Math.max(lineH, each.h + margins(child));
        w = Math.max(w, lineW);
      });
      h += lineH;
    } else {
      children.forEach((child, i) => {
        const before = h + stretch * ((i > 0 ? gap : 0) + px(child.props, 'marginTop'));
        const each = size(child, innerRoom, top + before + stretch * px(props, 'paddingTop'), found);
        w = Math.max(w, each.w);
        h = before + each.h + stretch * px(child.props, 'marginBottom');
      });
    }
    if (props.aspectRatio) h = (props.widthPercent ? wide : w) / props.aspectRatio;
    else if (tag === 'video') h = (wide * 9) / 16;
    return { w: Math.min(room, Math.max(w + padX, props.minWidth ?? 0, props.width ?? 0)), h: Math.max(h, stretch * (props.minHeight ?? 0)) + padY };
  }

  /** Lays the page out where it is scrolled to; gives each list its place and what shows of it. */
  function layout() {
    const root = page.nodes[0];
    const found = [];
    size(root, width, 0, found);
    const all = new Map();
    const place = (list, parent) => {
      all.set(list.id, { ...list, parent });
      for (const row of list.rows) for (const inner of row.nested) place(inner, list.id);
    };
    for (const list of found) place(list, null);
    main = root && [...all.values()].find(list => list.parent === null)?.id;
    return all;
  }

  const sum = (list, from, to) => {
    let total = 0;
    for (let i = from; i < to; i++) total += list.heightAt(i);
    return total;
  };

  /** Where the lifted row is held, from the top of the screen: in the middle, a high one by its top. */
  const heldAt = h => Math.max(0, (height - h) / 2);
  /** Each list around the focused field keeps its row. A drag can keep a second row. */
  const pinning = (list, window) => {
    const { start, end } = window;
    const n = list.node.props.listCount;
    const extra = new Set([focused.get(list.id), list.id === main ? lifted : undefined]);
    const pinned = [...extra].filter(i => i < n && (i < start || i >= end)).sort((a, b) => a - b);
    if (!pinned.length) return window;
    const spans = pinned.map(i => [i, i + 1]);
    if (end > start) spans.push([start, end]);
    spans.sort(([a], [b]) => a - b);
    const gaps = spans.slice(1).map(([from], i) => sum(list, spans[i][1], from));
    return { start, end, pinned, gaps, leading: sum(list, 0, spans[0][0]), trailing: sum(list, spans.at(-1)[1], n) };
  };

  /** One pass over the lists: measures what is built and finds the rows each needs; whether any changed. */
  function pass() {
    const all = layout();
    for (const id of [...lists.keys()]) if (!all.has(id)) lists.delete(id);
    if (!main) return { all, changed: false };
    // Measured first, with the first row on screen kept at its pixel.
    let changed = false;
    for (const [id, list] of all) {
      let own = lists.get(id);
      if (!own) lists.set(id, (own = { metrics: { guess: FIRST_GUESS, known: new Map() }, window: undefined, told: undefined }));
      const { known } = own.metrics;
      for (const i of [...known.keys()]) if (i >= list.node.props.listCount) known.delete(i);
      for (const row of list.rows) known.set(row.index, row.h);
      const mean = Math.round([...known.values()].reduce((total, h) => total + h, 0) / Math.max(1, known.size));
      if (Math.abs(mean - own.metrics.guess) > 1 && mean > 0) own.metrics.guess = mean;
      list.heightAt = i => known.get(i) ?? own.metrics.guess;
    }
    const top = all.get(main);
    const count = top.node.props.listCount;
    at.row = Math.min(at.row, count - 1);
    while (at.within < 0 && at.row > 0) at.within += top.heightAt(--at.row);
    at.within = Math.max(0, at.within);
    while (at.row < count - 1 && at.within >= top.heightAt(at.row)) at.within -= top.heightAt(at.row++);
    if (at.row === count - 1) at.within = Math.min(at.within, Math.max(0, top.heightAt(at.row) - height / 4));
    const offset = sum(top, 0, at.row) + at.within;
    // What shows of each list, from the page down.
    const view = new Map([[main, { from: offset, h: height }]]);
    for (const [id, list] of all) {
      if (id !== main) {
        const outer = view.get(list.parent);
        if (list.parent === null) view.set(id, { from: 0, h: 0 });
        else {
          const holder = all.get(list.parent);
          const row = holder.rows.find(each => each.nested.some(inner => inner.id === id));
          const isHeld = list.parent === main && row.index === lifted;
          const y = (isHeld ? outer.from + heldAt(holder.heightAt(row.index)) : sum(holder, 0, row.index)) + (list.top - holder.top - row.y);
          const [from, to] = [Math.max(0, outer.from - y), Math.min(list.h, outer.from + outer.h - y)];
          view.set(id, { from: Math.min(from, list.total), h: Math.max(0, to - from) });
        }
      }
      const { from, h } = view.get(id);
      const own = lists.get(id);
      const rowsIn = over => {
        const n = list.node.props.listCount;
        const [low, high] = [Math.max(0, from - over), from + h + over];
        let [start, y] = [0, 0];
        while (start < n - 1 && y + list.heightAt(start) <= low) y += list.heightAt(start++);
        let end = start;
        if (h > 0) for (; end < n && y < high; end++) y += list.heightAt(end);
        return [start, end];
      };
      const built = [list.node.props.listLeading, list.node.props.listTrailing];
      const apart = own.window?.pinned;
      const run = list.rows.filter(row => !apart?.includes(row.index));
      const [first, last] = run.length > 0 ? [run[0].index, run.at(-1).index + 1] : rowsIn(h);
      const [needFrom, needTo] = rowsIn(h / 2);
      const [wantFrom, wantTo] = rowsIn(h);
      const n = list.node.props.listCount;
      const hasLifted = id === main && lifted !== undefined;
      const isKept = !hasLifted && apart === undefined && first <= needFrom && last >= needTo && last - first <= wantTo - wantFrom + 2;
      const [start, end] = isKept ? [first, last] : [wantFrom, wantTo];
      let next = { start, end, leading: sum(list, 0, start), trailing: sum(list, end, n) };
      next = pinning(list, next);
      if (next.start !== first || next.end !== last || String(next.pinned) !== String(apart) || String(next.gaps) !== String(own.window?.gaps) || Math.abs(next.leading - built[0]) > 0.01 || Math.abs(next.trailing - built[1]) > 0.01) changed = true;
      own.window = next;
      list.view = { from, h };
    }
    return { all, changed };
  }

  const count = () => { most = Math.max(most, page.nodes.length); };
  /** Renders until the windows hold, as one frame does. */
  function frame() {
    let last = pass();
    for (let i = 0; i < 8 && last.changed; i++) {
      page.rerender();
      count();
      last = pass();
    }
    return last.all;
  }

  const itemsOf = (list, id) => {
    const isMain = id === main && isScroller(list.node);
    const items = [];
    for (const row of list.rows) {
      const h = list.heightAt(row.index);
      const top = isMain && row.index === lifted ? heldAt(h) : sum(list, 0, row.index) - (isMain ? list.view.from : 0);
      const showing = isMain ? Math.min(height, top + h) - Math.max(0, top) : h;
      if (showing > 0) items.push({ index: row.index, ratio: Math.round((showing / h) * 1000) / 1000, top });
    }
    return items.sort((a, b) => a.top - b.top);
  };
  /** A list that scrolls by itself fills what is left of its frame. */
  const isScroller = node => node.props.grow === 1;

  const isBox = row => {
    const inner = row.node.tag === 'view' && row.node.children?.length === 1 ? row.node.children[0] : row.node;
    return inner.tag === 'view' && typeof inner.props.height === 'number' && (inner.children ?? []).every(child => child.tag === 'view' && child.children.length === 0) && inner.props.ariaHidden !== 1;
  };
  /** Rows that are empty on screen, in any list. */
  const blankIn = all => boxesOf(all).filter(({ away }) => away < -1).map(({ index }) => index);
  /** The empty rows of every list that shows, and how far each is from the screen; less than none on it. */
  const boxesOf = all => {
    const out = [];
    for (const list of all.values()) {
      const { from, h } = list.view ?? { from: 0, h: 0 };
      if (h <= 0) continue;
      for (const row of list.rows) {
        const top = list.id === main && row.index === lifted ? heldAt(row.h) : sum(list, 0, row.index) - from;
        if (isBox(row)) out.push({ index: row.index, away: Math.max(top - h, -(top + row.h)) });
      }
    }
    return out;
  };

  /** An element with nothing in it that waits to be laid out, by its place. */
  const isMark = node => node.tag === 'view' && node.children.length === 0 && node.props.onLayout;
  const nameOf = node => (node ? `${nameOf(node.parent)}/${node.props.listRowIndex ?? node.parent?.children.indexOf(node)}:${node.key ?? ''}` : '');

  async function rest() {
    most = 0;
    const before = renders;
    let all;
    let settled = false;
    for (let turn = 0; turn < 16 && !settled; turn++) {
      all = frame();
      await page.settle();
      count();
      settled = true;
      for (const key of [...laidOut]) if (!page.nodes.some(node => nameOf(node) === key)) laidOut.delete(key);
      for (const node of page.nodes.filter(isMark)) {
        if (!page.nodes.includes(node) || laidOut.has(nameOf(node))) continue;
        laidOut.add(nameOf(node));
        settled = false;
        page.layout(node, { width: 1, height: 0 });
        await page.settle();
        count();
      }
      for (const [id, list] of all) {
        if (!list.node.props.onVisibleChange) continue;
        const own = lists.get(id);
        const items = itemsOf(list, id);
        const said = JSON.stringify(items);
        if (items.length === 0 || own.told === said) continue;
        own.told = said;
        settled = false;
        // What one hears may draw the others anew.
        const node = page.nodes.find(each => each.props.listId === id);
        if (node?.props.onVisibleChange) page.visible(node, items);
        count();
        await page.settle();
        count();
      }
    }
    shown = all;
    return { nodes: most, renders: renders - before, settled, blank: blankIn(all), nearest: Math.min(...boxesOf(all).map(({ away }) => away)) / height, row: at.row, isEnd: main === undefined || at.row >= all.get(main).node.props.listCount - 1 };
  }

  return {
    /** Scrolls row `row` of the page's list to the top, or stays, and lets it rest. */
    scrollTo(row = at.row, within = row === at.row ? at.within : 0) {
      at = { row, within };
      return rest();
    },
    scrollBy(distance) {
      at.within += distance;
      return rest();
    },
    focus(field) {
      focused.clear();
      for (let node = field; node; node = node.parent) {
        if (node.parent?.tag === 'list') focused.set(node.parent.props.listId, node.props.listRowIndex);
      }
    },
    /** Holds row `row` of the page's list, as one being dragged; none lets go. */
    lift(row) {
      lifted = row;
      return rest();
    },
    /** Row `row` of the page's list, while it is built. */
    rowAt: row => shown.get(main)?.rows.find(each => each.index === row)?.node,
    /** The rows of the page's list on screen, as built. */
    rows: () => {
      const list = shown.get(main);
      return list ? list.rows.filter(row => {
        const top = sum(list, 0, row.index) - list.view.from;
        return top < height && top + list.heightAt(row.index) > 0;
      }).map(row => row.node) : [];
    },
    /** The height `node` stands at. */
    heightOf(node) {
      layout();
      return heights.get(node);
    },
  };
}
