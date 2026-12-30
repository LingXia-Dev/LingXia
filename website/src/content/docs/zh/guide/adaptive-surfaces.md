---
title: 自适应界面区域
description: 只声明一次宿主的界面区域，由 LingXia 按可用屏幕决定呈现形态，并让每个页面按可用空间调整布局。
sidebar:
  order: 9
---

原生宿主在 `lingxia.yaml` 中用一个扁平的 `surfaces:` 列表描述界面。你只声明内容以及它与主体验的关系；宿主根据可用尺寸，把它呈现为窗口、标签页、停靠面板、全屏浮层或托盘弹出框。

## 内容键与角色

每一项恰好有一个内容键，它的值同时就是这个界面区域的标识，没有单独的 `id` 字段。

| 内容键 | 打开什么 | 角色 |
|---|---|---|
| `lxapp` | 按 `appId` 打开一个 lxapp（可指定 `page` 和 `query`） | `main`、`aside`、`float` |
| `url` | 应用内浏览器页面（需要 `capabilities.browser`） | 仅可在 macOS 和 Windows 上声明为 `main`。所有平台都可在运行时用 `lx.nav.open({ url }, { placement: 'aside' })` 打开浏览器侧栏。 |
| `native` | `terminal` 或 `browser`，仅 macOS/Windows | `terminal`：`main` 或 `aside`；`browser`：`main` |

角色描述的是关系，而不是某个平台控件：

- `main` 是顶层目的地。最多一个 `main` 设置 `launch: true`。
- `aside` 辅助当前的 main。`edge` 和 `size` 是摆放提示。
- `float` 是挂在托盘上的弹出框，因此必须有 `tray:`。

## 一个合法的声明

```yaml
capabilities:
  browser: true
  terminal: true

surfaces:
  - lxapp: my-home
    role: main
    launch: true
    tray:
      icon: icons/tray.svg
      label: My App
      action: activate

  - lxapp: assistant
    role: aside
    edge: end
    size: { width: 320 }

  - native: terminal
    role: aside
    edge: bottom
    platforms: [macos, windows]
```

每个 lxapp 还必须列在 `resources.bundles` 中，除非它在运行时提供。`lingxia build` 会校验这份列表并生成运行时配置；不要修改生成的文件。

没有 `sidebar:` 字段。桌面侧栏的操作项由 [Control app](../control-app/) 在每次启动时用 `lx.control.sidebarActions.replace([...])` 设置，应用名称和图标用 `lx.control.appDisplay.update(...)` 设置。固定项（Pins）归用户所有，应用代码不能写入。

在外壳层面，同一份声明会有几种呈现：

- **宽桌面窗口**——完整侧栏，aside 停靠在 main 旁边。
- **中等桌面窗口**——侧栏收成图标栏，最多停靠一个 aside。
- **窄桌面窗口**——保留图标栏；无法停靠的 aside 覆盖在 main 之上。
- **平板或展开的折叠屏**——没有侧栏：标签页放在悬浮栏或边缘的一列中，aside 停靠在 main 旁的侧面板里，默认各占一半，折叠屏在铰链处分开。
- **手机**——`main` 全屏，底部是标签栏，aside 打开时覆盖在它之上。

## 尺寸类别

同一个 lxapp 的所有页面读取同一个尺寸类别，由 lxapp 的内容区域决定：

| `sizeClass` | 内容宽度 |
|---|---:|
| `compact` | 小于 600 逻辑像素 |
| `regular` | 600 及以上 |

在 600 附近有 24 像素的滞后（`compact` 保持到 624，`regular` 保持到低于 576），临界处调整窗口不会来回跳。它取自 lxapp 的内容区域，而不是窗口或设备：宽桌面窗口里的一个 aside 仍可能是 `compact`。`regular` 表示空间够大，不代表桌面——展开的折叠屏、平板和桌面工作区都是 `regular`。不要根据设备决定布局。

在 GPU View 中，从 `useEnv()` 读取它并调整布局；页面原地重新渲染，`data` 和本地状态都保留：

```tsx
export function render({ data }: View) {
  const env = useEnv();
  const regular = env.sizeClass === 'regular';
  return (
    <page className="p-4">
      <view className={regular ? 'grid grid-cols-[18rem_1fr] gap-6' : 'gap-4'}>
        <OrderList orders={data.orders} />
        {regular ? <OrderDetail order={data.selected} /> : null}
      </view>
    </page>
  );
}
```

- 类名变体 `regular:`（`grid-cols-1 regular:grid-cols-2`、`regular:hidden`）能在类名里做到同样的事。
- 琉璃（Liuli）的 `ListDetail`（`compact` 时点进详情，`regular` 时左右并排）和 `Split`（主区域加一个辅助面板）已经自适应——见 [设计系统](../design-system/)。
- `env.canDock` 表示窗口此刻能否停靠 aside，直接读取，不要从宽度推断。`env.pointer`（`fine` 或 `coarse`）决定悬停效果和密度。
- 逻辑用 `page.env.get()` 读取，只有逻辑自己要对变化做出反应时才调用 `page.env.watch(cb)`。不要用 `page.update` 把尺寸类别转发给视图。
- WebView 页面从 `@lingxia/webview/react` 的 `useEnv().sizeClass` 读取，间距和分栏用 CSS 控制。

## 运行时打开界面区域

页面、URL 和其他 lxapp 都通过 `lx.nav` 打开，并用 `placement` 指定位置：

```ts
lx.nav.go({ url: 'https://example.com' })                         // 主区域中的浏览器标签页
lx.nav.open({ url: 'https://example.com' }, { placement: 'aside' })  // 停靠在 main 旁边
lx.nav.open({ page: 'player' }, { placement: ['window', 'float'], key: 'player' })
lx.nav.open({ page: 'editor' }, { placement: 'window', chrome: 'full' })
lx.nav.surface('player')                                          // 带 key 的页面或标签页，不存在时为 undefined
```

- `lx.nav.open({ page }, { placement })` 把**本** lxapp 的一个页面以 `float` 或桌面 `window` 打开；传数组表示按顺序回退。页面不能成为 aside——自己的侧边面板要声明为一个 lxapp 界面区域。
- `chrome: 'full'` 让窗口中的页面铺到窗口边缘；先用 `lx.supports('nav.window.fullChrome')` 检查。
- 声明的界面区域归 Control app 管理：`lx.control.workspace.openDeclared('assistant')`、`lx.control.workspace.get({ declared, key? })`，以及 `collapse`、`restore`、`move`。`lx.control.terminal.open({ key, placement })` 打开或复用一个具名终端。

## 值得记住的构建规则

- 恰好一个声明的 `main`，或者一个 `role: float` 托盘弹出框且没有 main。macOS 和 Windows 以外，main 必须是 Control app。
- `launch` 只能用在 `main` 上；`edge` 和 `size` 只能用在 `aside` 上；`page` 和 `query` 只能配合 `lxapp`。
- `url` 和 `native: browser` 需要 `capabilities.browser`；`native: terminal` 需要 `capabilities.terminal`。
- 每个平台最多一个界面区域声明 `tray:`。托盘图标是相对项目路径的正方形 SVG 源文件。
- 启动时的 `main` 是窗口的根，不能关闭。

完整的字段定义请安装 LingXia skill（`lingxia skill install`），阅读其中的宿主项目参考。页面布局见 [LxApp 页面](../lxapp-pages/) 和 [Layout](../../../view/layout/)（英文）。
