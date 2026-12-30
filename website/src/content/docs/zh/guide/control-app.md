---
title: Control app
description: 哪个 lxapp 受信任、只有该会话能调用什么，以及为什么 app id 不等于授权。
sidebar:
  order: 8
---

对用户来说，一个产品就是一个应用；对运行时来说，它是好几个 lxapp：宿主自带的 Control app、宿主内置的设置界面，以及用户之后打开的访客应用。它们共用同一套 `lx.*`，甚至可以共用 app id。**一次调用是否被允许，取决于宿主创建会话时赋予的会话类别**，而不是正在运行的代码。

## 三种会话类别

| 类别 | 哪个会话 | 如何指定 |
|---|---|---|
| **Control app** | 产品自己的 lxapp——最多一个，且产品得有。主界面是 lxapp 时它在启动时打开，且只有它能调用 `lx.control` | `lingxia.yaml` 中的 `app.controlAppId` |
| **Control surface** | 宿主自己内置的设置界面（例如终端设置） | 由 Control app 打开；必须是宿主内置的 lxapp |
| **Standard app** | 访客、下载的 lxapp、用户打开的任何应用 | 默认 |

这三类互不重叠：control surface 用不了 Control app 的任何调用，反之亦然。Control app 在别处以访客身份重新打开时，就是一个 Standard app——app id 相同，代码也相同。使用 `--control native` 的桌面宿主，不存在 Control app 会话。

## 提供产品设置前先检查

```ts
if (lx.app.info.role !== 'control') return  // 不提供依赖它的功能
await lx.control.preferences.appearance.set('dark')
```

`lx.app.info.role` 的值为 `'control'`、`'controlSurface'` 或 `'guest'`。`lx.control` 对每个 lxapp 都存在，只是类别不对时调用会被拒绝，所以显示依赖它们的界面之前先检查角色。

## 只有 Control app 能调用的

`lx.control` 下的全部成员，即作用于产品本身、而非调用方 lxapp 的调用：

- `exit()`、`activate()`、`screenshot()`、`badge`、`tray`、`cache`、`update`、`autostart`
- `preferences`——产品的 `language`、`appearance`、`contrast`（control surface 也可以调用）
- `sidebarActions` 和 `appDisplay`（宿主显示的应用名称与图标）
- `workspace`——把另一个 lxapp 或声明的界面打开到主区域或侧栏（`lx.control.workspace.open({ app }, { placement: 'main' | 'aside' })`），以及查找、列出、折叠、恢复、移动界面区域

服务环境不属于 `lx`。Control app 和 control surface 通过原生路由读取和切换它：`@lingxia/native` 的 `native.serviceEnv.get()` 和 `native.serviceEnv.set({ env: 'dev' | 'prod' })`。`set` 把环境保存到下次启动使用，并请求应用退出。

`lx.control` 之外的成员对每个 lxapp 开放。每个 lxapp 从 `lx.app.language` 和 `lx.app.appearance` 读取自己实际使用的语言和外观，GPU 页面从 `env.highContrast` 读取对比度。lxapp 自身 bundle 的更新仍走 `lx.app.update`。

终端的设置、配色方案和字体只由终端设置界面修改。它是一个 control surface，由宿主通过 `lingxia.yaml` 的 `terminal.settings` 提供。这些设置不属于公开的 `lx`；Control app 打开那个界面，而不是自己调用。

## 拒绝

类别不对的调用会以 `E_PERMISSION_DENIED` 拒绝，并指明允许的类别：

```text
lx.control.exit is only available in the Control app
```

把它当作设计信号：请 Control app 去做产品层面的事，不要重试，也不要冒充它。它既不是用户拒绝（那会以 `status: 'canceled'` 返回），也不是能力缺失（那由 `lx.supports()` 回答）。

`downloads`、`automation` 等特权由宿主授予，与会话类别无关，每次使用都会重新检查当前授权。

`controlAppId` 的设置见 [原生宿主应用](../native-host-apps/)，侧栏操作和界面区域见 [自适应界面区域](../adaptive-surfaces/)。
