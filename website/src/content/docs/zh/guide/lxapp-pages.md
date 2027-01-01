---
title: 页面与逻辑
description: 添加页面、在页面间跳转、从服务器取数据，并把状态放在合适的地方。
---

如果还没做过，请先[做第一个应用](../first-app/)。那里讲了数据、操作和 `render`，这一页会一直用到。

## 添加页面

一个页面就是 `pages/` 下的一个目录，里面有两个文件。不需要在别处登记。

```text
pages/
├── home/
└── notes/
    ├── index.ts      做什么
    └── index.tsx     长什么样
```

设置、登录、聊天这类常见页面，可以从现成的样板开始：

```bash
lingxia ui patterns
lingxia ui scaffold settings prefs   # 生成 pages/prefs/
```

## 在页面间跳转

在 View 里，给按钮一个去处：

```tsx
<button to={{ page: 'detail', params: { id: item.id } }}>
  <text>{item.text}</text>
</button>
```

在一段文字中间，用法相同的是 `<link to>`。要打开的页面写明自己接受哪些参数，构建时会检查两边是否一致：

```ts
// pages/detail/index.ts
import { definePage, type } from '@lingxia/logic';

export default definePage({
  params: type<{ id: string }>(),
  data: { id: '' },
  setup: page => ({
    onLoad({ id }) {
      page.update(d => { d.id = id; });
    },
  }),
});
```

如果由 Logic 决定去哪里，比如登录之后，就由它来跳转：

```ts
await lx.nav.go({ page: 'detail', params: { id } });
```

被盖在下面的页面会保留数据，返回时和原来一样。已经离开的页面就没有了，再打开是全新的。所以，按东西需要留多久，来决定放在哪里：

| 内容 | 放在哪里 |
|---|---|
| 输入到一半的字、打开着的菜单 | View 里的 `useLocal` |
| 这个页面显示的内容 | Logic 里的 `data` |
| 几个页面共用的，比如购物车 | 一个 store，见下文 |
| 重启后还要在的 | `lx.storage` |

store 是一个小对象，每个页面的 Logic 都能引入：

```ts
// logic/cart.ts
import { defineStore } from '@lingxia/logic';

export const cart = defineStore({ items: [] as string[] });
```

用 `cart.update(d => { … })` 修改它。页面加上 `follow: { cart: cart.pick(s => s.items) }`，就能以 `data.cart` 显示它。

## 从服务器取数据

请求由 Logic 发出。加上 `page.signal`，页面提前关闭时请求会自动取消。

```ts
// pages/notes/index.ts
import { definePage } from '@lingxia/logic';

type Note = { id: string; text: string };

export default definePage({
  data: { notes: [] as Note[] },
  actions: page => ({
    async sync() {
      const res = await fetch('https://api.example.com/notes', {
        signal: page.signal,
      });
      if (!res.ok) throw new Error(`The server answered ${res.status}`);
      const notes = (await res.json()) as Note[];
      page.update(d => { d.notes = notes; });
    },
  }),
});
```

服务器返回错误时，`fetch` 本身不会报错，所以要检查 `res.ok`。

在 View 里，`useAction` 告诉你调用是否还在进行、有没有失败，两种情况都能显示出来：

```tsx
// pages/notes/index.tsx
import { List, useAction } from '@lingxia/view';
import { Button } from '@liulidesign/core/Button';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const sync = useAction(actions.sync);
  return (
    <page title="Notes" className="p-4 gap-3">
      <Button label="Refresh" loading={sync.pending} onClick={() => sync.run()} />
      {sync.error
        ? <text className="text-danger">没有成功，请再试一次。</text>
        : null}
      <List className="flex-1" items={data.notes} getKey={note => note.id}
        renderItem={note => <text className="py-2">{note.text}</text>} />
    </page>
  );
}
```

`List` 只画屏幕上看得见的行，再长也流畅。想让页面一出现就加载，不需要按钮，可以让操作直接返回数据，再在 View 里读取：`const notes = useRead(actions.notes)`。它有 `value`、`pending` 和 `error`。

## 设置样式

用 Tailwind 类名。颜色尽量用说明用途的名字，比如 `bg-surface`、`text-muted`、`border-line`，不要写死颜色值：这样会自动跟随主题、深色模式和高对比度。构建时会检查每个类名，画不出来的会告诉你。

## 让每个人都能用

页面结构也是读屏软件读到的内容。按钮以上面的文字为名称，输入框需要标签，图片需要 `alt`。控件没有名称，构建会停下并报 `VIEW_A11Y`。测试也用这些名称来找东西，写一次，两处都用得上。

## 使用设备能力

`lx` 提供文件、相机、剪贴板、通知等能力。在终端里就能查：

```bash
lingxia api clipboard
lingxia api lx.nav.go
```

也可以浏览 [Logic API](../../reference/logic-api/)。

倾斜、朝向和摇晃在 `page` 上，页面隐藏时会暂停：`lingxia api page.sensors`。View 里用 [`useMotion` 和 `useCompass`](../../view/state-and-data/#tilt-and-heading-usemotion-and-usecompass)。

## 还有几点

- 共用代码有固定的位置：`logic/` 只给 Logic 用，`components/` 只给 View 用，两边都用的类型和普通函数放在 `shared/`。越界引用时，`lingxia check` 会提醒。
- `data` 以 JSON 的形式在两边传递。日期用字符串或数字，不要放函数。
- 页面可以不要导航栏，或固定方向：

  ```tsx
  import type { PageConfig } from '@lingxia/view';

  export const config = {
    navigationBar: 'none',
    orientation: 'portrait',
  } satisfies PageConfig;
  ```

- 写成 `async *` 的操作会分段返回，View 每收到一段就显示一段。新项目里的问候语就是这样出现的。

## React 或 HTML 页面

已经有 Web 代码的话，运行 `lingxia new` 时不加 `-y`，选择 React 或 HTML。Logic 不变。React 页面是这样的：

```tsx
// pages/home/index.tsx
import { useView } from '@lingxia/webview/react';
import type page from './index.ts';

export default function Home() {
  const { data, actions } = useView<typeof page>();
  return <button onClick={() => actions.increment()}>{data.count}</button>;
}
```

`@lingxia/webview/react` 里有同样的 `useEnv`、`useAction`、`useRead`。HTML 页面用 `@lingxia/webview` 的 `getView` 和 `subscribeView` 读取数据，自己更新画面。

## 接下来

页面能画的一切都在 [View 语言](../../view/)里：[布局](../../view/layout/)、[样式](../../view/styling/)、[列表](../../view/lists-and-scrolling/)、[表单](../../view/inputs-and-forms/)、[动效](../../view/motion/)。熟悉 React 的话，从[从 React 过来](../../view/coming-from-react/)开始。
