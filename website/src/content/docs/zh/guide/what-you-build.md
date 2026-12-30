---
title: 构建形态
description: 在独立 lxapp 与原生宿主应用之间选择，再按宿主需求接入 Rust 能力。
sidebar:
  order: 4
---

LingXia 只有**两种项目形态**。Rust 原生代码是原生宿主内部的扩展层，而不是第三种脚手架类型。

## 01 · 独立 lxapp

运行在任意 LingXia 宿主中的页面式应用，适合纯界面和页面开发。

```bash
lingxia new my-lxapp -t lxapp -y
```

页面默认是 GPU View；不加 `-y` 时可以改选 WebView 中的 React 或 HTML。状态和平台调用放在逻辑里。`lingxia dev` 在 macOS 或 Windows 的 LingXia Runner 中运行它，`lingxia dev -p android|ios|harmony` 则在已安装开发宿主的手机上运行它。

## 02 · 原生宿主应用

一个可安装的 Android / iOS / macOS / HarmonyOS / Windows 应用，内嵌一个或多个 lxapp。大多数产品交付的就是它。

```bash
lingxia new my-app -t native-app -p macos --package-id com.example.myapp -y
```

`-p` 接受逗号分隔的列表：`-p android,ios,macos,harmony,windows`，或 `-p all`。

### 以终端或浏览器为主界面的产品

在 macOS 和 Windows 上，主界面可以是内置的原生界面区域，而不是 lxapp：

```bash
lingxia new my-terminal -t native-app --main terminal --control native -y
```

`--main terminal`（或 `--main browser`）把该界面区域设为主界面，并默认使用原生控制。`--control native` 不内嵌控制用的 lxapp（没有 `controlAppId`、对应的 bundle 和 `lxapp/`）。`--control lxapp` 则即使可见的主界面是浏览器，也保留一个内嵌 lxapp 作为受信任的 [Control app](../control-app/)。它仍是原生宿主应用——之后可以打开内置或下载的 lxapp。

## 用 Rust 扩展宿主

通过 `#[lingxia::native]` 路由和 `HostAddon`，为原生宿主加入宿主 API、后台服务、原生媒体或由 Rust 掌管的应用逻辑。

```rust
#[lingxia::native("notes.export")]
async fn export(/* … */) { /* 原生工作 */ }
```

构建会生成带类型的 `@lingxia/native` 客户端。逻辑在 action 中调用它，再通过 `data` 把结果交给视图；GPU View 从不直接调用路由。WebView 视图也可以直接调用。

要在多个宿主之间共享路由，可以把它们打包成**原生扩展**：一个 crate，宿主添加依赖即可链接。lxapp 声明自己需要哪些扩展，缺少其中任何一个的宿主会拒绝安装它。

## 如何组合

真实产品通常是一个原生宿主应用：内嵌一个 Control app（一个 lxapp），之后可能再打开更多内置或下载的 lxapp，需要原生能力的部分由 Rust 扩展支撑。视图/桥/逻辑的分工始终不变——见 [架构](../architecture/) 和 [LxApp 页面](../lxapp-pages/)。
