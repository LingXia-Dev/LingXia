---
title: LxApp 页面
description: 用 GPU View 和它的逻辑编写页面——带类型的 data 与 actions、本地状态、导航，以及 WebView 方案。
sidebar:
  order: 5
---

lxapp 由一组页面组成。每个页面有一个负责绘制的视图和一个掌管状态的逻辑，中间由桥连接。

## 一个页面，两个文件

```text
pages/notes/
├── index.ts      # 逻辑：definePage({ data, actions })
└── index.tsx     # 视图：export function render({ data, actions })，以及页面配置
```

`pages/` 下每个含有 `index.tsx` 的目录就是一个页面，以目录名命名，无需注册。视图可以导出宿主在逻辑运行前绘制的界面配置，必须写成字面量：

```tsx
import type { PageConfig } from '@lingxia/view';

export const config = { navigationBar: 'none', orientation: 'portrait' } satisfies PageConfig;
```

只给逻辑用的模块放在 `logic/`，只给视图用的组件放在 `components/`，两边都会导入的类型和纯函数放在 `shared/`。跨目录的错误导入会被 `lingxia check` 报出。

## 逻辑掌管状态和 action

```ts
// pages/notes/index.ts
import { definePage } from '@lingxia/logic';

export default definePage({
  data: { notes: [] as { id: string; text: string }[] },
  actions: page => ({
    add({ text }: { text: string }) {
      page.update(d => { d.notes.push({ id: String(Date.now()), text }); });
    },
    async sync() {
      const res = await fetch('https://api.example.com/notes', { signal: page.signal });
      const notes = (await res.json()) as { id: string; text: string }[];
      page.update(d => { d.notes = notes; });
    },
  }),
});
```

`page.update` 是修改 `data` 的唯一方式，视图收到变化后重新渲染。只有写在 `actions` 下的函数能被视图调用。`data` 要保持可 JSON 序列化。页面还需要生命周期钩子（`onLoad`、`onShow`、`onUnload` 等）时，改用 `setup: page => ({ onLoad() { … }, actions: { … } })`。

## 视图负责渲染并调用 action

```tsx
// pages/notes/index.tsx
import { List, useAction, useLocal } from '@lingxia/view';
import type { View } from './$types';

export function render({ data, actions }: View) {
  const draft = useLocal('');
  const add = useAction(actions.add);
  const submit = () => {
    if (!draft.value.trim()) return;
    add.run({ text: draft.value });
    draft.set('');
  };

  return (
    <page title="Notes" className="p-4 gap-3">
      <view className="flex-row gap-2">
        <input bind={draft} onSubmit={submit} aria-label="New note" placeholder="New note" data-testid="note-title"
          className="flex-1 px-3 py-2 rounded-lg border border-line-strong" />
        <button onClick={submit} disabled={add.pending} data-testid="note-add"
          className="px-4 py-2 rounded-lg bg-accent-solid text-on-accent-solid active:opacity-80">
          Add
        </button>
      </view>
      <List className="flex-1" items={data.notes} getKey={note => note.id} data-testid="note-list"
        renderItem={note => <text className="py-2">{note.text}</text>} />
    </page>
  );
}
```

- `./$types` 由页面的逻辑生成，所以 `data` 和 `actions` 都有类型，调用不存在的 action 会让构建失败。
- `useLocal` 保存只有这一块界面用到的状态（草稿、打开的菜单），热重载后仍然保留。逻辑需要读取或保存的状态放进 `data`。
- `useAction(actions.x)` 为一次 action 调用加上 `pending` / `error`，`run` 永不抛错。`useRead(actions.x, { params })` 在组件出现时加载数据，`params` 变化时重新加载。`async *` action 会流式返回结果。
- 用 Tailwind 类名和主题角色（`bg-surface`、`text-muted`、`border-line`）设置样式，页面就会跟随浅色、深色和高对比度。构建会检查每个类名，并报出渲染器画不出来的那些。
- 没有 effect，也没有 DOM：事件处理函数负责行动，逻辑通过 `data` 给出回应。

[View 语言指南](../../../view/)（英文）详细介绍了[布局](../../../view/layout/)、[样式](../../../view/styling/)、[状态与数据](../../../view/state-and-data/)、[列表](../../../view/lists-and-scrolling/)、[输入](../../../view/inputs-and-forms/)、[浮层](../../../view/overlays/)、[动效](../../../view/motion/)、[无障碍](../../../view/accessibility/)等内容；所有元素和工具类见 [View 参考](../../../reference/view/)。需要现成的无障碍组件时，用 [琉璃（Liuli）](../design-system/)。

## 导航

在视图中，`<link to={{ page: 'detail', params: { id } }}>` 即可跳转，目标会按应用的页面做类型检查。由逻辑决定去向时，调用 `lx.nav.go({ page: 'detail', params: { id } })`。离开页面会卸载它：再次进入是一个全新的实例，`data` 回到默认值。多个页面共享的状态放进 `defineStore`，需要跨重启保留的放进 `lx.storage`。

## 无障碍是构建的一部分

GPU 页面的无障碍树来自它的元素：按钮以其文字命名，输入框和滑块需要 `aria-label`，图片需要 `alt`。控件没有名称时，构建会以 `VIEW_A11Y` 失败。读屏软件读的、`lxdev page snapshot` 和测试查询的，都是这同一棵树。

## 按可用空间调整

从 render 的 `env` 读取 `env.sizeClass`（宽度小于 600 逻辑像素为 `compact`，600 及以上为 `regular`，临界处有少量滞后）并调整布局；页面原地重新渲染，状态保留。`regular` 表示空间够大，不代表桌面。琉璃的 `ListDetail` 和 `Split` 提供已经自适应的列表–详情与双栏布局。见 [自适应界面区域](../adaptive-surfaces/)。

## 平台 API

逻辑从 `@lingxia/logic` 导入 `lx`、`definePage`、`defineApp` 和所有 API 类型。它有标准 Web API（`fetch`、定时器、`URL`、流、`console`），但没有 DOM。用 `lingxia api` 查任意成员：

```bash
lingxia api lx.nav.go
lingxia api clipboard
```

网络访问和特权由宿主授予，不写在 `lxapp.json` 里：默认情况下 lxapp 可以访问公网。作用于**产品**本身的 API（退出、Dock 角标、宿主更新）只有 [Control app](../control-app/) 能调用。

## WebView 页面

已有 Web 代码，或需要只有浏览器引擎才能做的事时，可以用 `@lingxia/webview` 把视图写成 WebView 中的 React 或 HTML。逻辑、导航和标签栏完全一样；一个 lxapp 的所有页面只能用同一种。`index.tsx` 默认导出一个组件的页面就是 WebView 页面：

```tsx
// pages/home/index.tsx
import { useView } from '@lingxia/webview/react';
import type page from './index.ts';

export default function Home() {
  const { data, actions } = useView<typeof page>();
  return <button onClick={() => actions.increment()}>{data.count}</button>;
}
```

`@lingxia/webview/react` 提供与 GPU View 同名同形的 hooks（`useEnv`、`useAction`、`useRead`、`useChannel`）；HTML 页面使用 `@lingxia/webview` 的 `getView`、`subscribeView` 和 `pageReady`。间距和分栏用 CSS 与容器查询控制。

三种视图取页面数据和文案的方式不同：

| 视图 | 页面数据与动作 | 文案 | 原因 |
| --- | --- | --- | --- |
| GPU | `import type { View } from './$types'` | `@lingxia/view` 的 `t(key)` | 构建按页面逻辑生成 `$types`；每次更新和切换语言都会重新执行 `render`。 |
| React WebView | `useView<typeof page>()` | `@lingxia/webview/react` 的 `useText()` | hooks 在更新或切换语言时重新渲染。 |
| HTML WebView | `getView<typeof page>()` 配合 `subscribeView` | `@lingxia/webview/bridge` 的 `t(key)` 配合 `subscribeLanguage` | 没有框架替你重新渲染，页面要自己订阅并重绘。 |

## 开发与验证

保存 GPU View 文件后，运行中的页面会原地替换，页面与逻辑的状态都保留；修改逻辑或 `lxapp.json` 会重新构建并重新打开 lxapp。然后操作这个改动并做断言——完整循环见 [开发工作流](../development-workflow/)。
