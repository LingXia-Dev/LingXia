---
title: 原生宿主应用
description: 配置可安装的多平台宿主、内嵌 lxapp、capabilities、界面区域与 Rust 扩展。
sidebar:
  order: 7
---

原生宿主应用是面向 Android、iOS、macOS、HarmonyOS 和 Windows 的可安装产品外壳。它拥有 `lingxia.yaml`、各平台原生工程和一个 Rust 宿主 crate。大多数产品还会内嵌一个 Control app（一个 lxapp）；以终端或浏览器为主界面的桌面宿主可以不带。

## 生成项目

```bash
lingxia new my-app -t native-app -p macos,windows \
  --package-id com.example.myapp -y
```

主界面是内置终端或浏览器的桌面产品，可以不内嵌控制用的 lxapp：

```bash
lingxia new my-terminal -t native-app --main terminal --control native -y
lingxia new my-browser -t native-app -p windows --main browser --control lxapp -y
```

`--main terminal|browser` 仅支持 macOS/Windows。`--control native` 不生成 `controlAppId`、`resources.bundles` 和 `lxapp/` 目录。`--control lxapp` 则即使可见的主界面是浏览器，也保留一个内嵌 lxapp 作为受信任的 [Control app](../control-app/)。

以生成的 `lingxia.yaml` 为准，查看你安装的命令行支持哪些字段。`lingxia build` 会把它编译成运行时使用的生成配置；不要手动修改这些生成文件。

## 保持 Control app 的 id 一致

宿主内嵌 Control app 时，下面三处必须一致：

- `app.controlAppId`
- 某一项 `resources.bundles[].appId`
- 该 bundle 中 `lxapp.json` 的 `appId`

启动时的 `main` 界面区域的 `lxapp:` 也必须指向同一个应用。不一致要么构建失败，要么启动了错误的内容。这个会话就是 Control app；其他 lxapp 都是访客，即使 app id 相同。

## 页面在宿主中原生渲染

内嵌的 lxapp 默认使用 GPU View 页面，由各平台 SDK 自带的原生渲染器绘制；宿主在页面周围保留自己的导航栏、标签栏、键盘、文字输入和读屏支持。`lingxia dev` 期间保存内嵌 lxapp 的源码，会在运行中的宿主里直接重载，无需重新原生构建。

## 能力声明与界面区域

使用宿主集成前先声明：`capabilities.webview` 允许 WebView 页面和 `<webview>` 元素，`browser`（依赖 `webview`）启用应用内浏览器，`terminal` 在 macOS 和 Windows 上启用原生终端，`notifications` 启用本地与推送通知，`autostart` 提供由用户控制的开机启动。相机等普通 API 在调用时申请权限，不需要写在这里。

浏览器自己的页面（起始页、历史记录、书签、下载、设置）是一个普通的 lxapp，由宿主通过 `browser.webui` 提供；LingXia 不自带，未提供时浏览器会隐藏这些入口。`lingxia.yaml` 和 `lxapp.json` 拒绝未知字段；开发会话之外，明文 `http` 和 `ws` 会被拒绝。

用顶层的 `surfaces:` 列表描述主界面、侧栏（aside）和托盘内容。见 [自适应界面区域](../adaptive-surfaces/)。

## JavaScript 逻辑，或纯 Rust

大多数宿主保持 `features.appService: true`，内嵌带 JavaScript 逻辑的 lxapp。纯原生宿主需要两边同时改：

- `lingxia.yaml` 中设 `features.appService: false`
- Control app 的 `lxapp.json` 中设 `"logic": false`——或者对于桌面 `native: terminal|browser` 主界面，干脆不带控制 lxapp

这种形态保留一个 HTML 控制 lxapp（如果有的话），逻辑放在 Rust 里。宿主设了 `appService: false`，却带着启用逻辑的 lxapp，会在启动时被拒绝。

## 添加宿主专属的 Rust API

用 `#[lingxia::native("namespace.method")]` 定义宿主路由，并通过你的 `HostAddon` 注册。`lingxia build`、`check` 和 `dev` 会生成带类型的 `@lingxia/native` 客户端，逻辑在 action 或 `setup` 中调用它。GPU View 不直接调用路由——由 action 调用，结果经 `data` 到达视图。这些路由不会加入 `lx.*`。

## 环境与发布构建

`--env dev|prod` 选择宿主环境，包括包名后缀和服务端配置；`--release` 选择编译配置。两者相互独立，可交付的构建通常两个都用：

```bash
lingxia build --env prod --release
```

需要可分发产物时用 `lingxia package`（默认 `--env prod`）。平台与签名相关的参数见 `lingxia build --help` 和 `lingxia package --help`。
