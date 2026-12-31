---
title: 架构
description: 视图/桥/逻辑的分工，以及原生 GPU 渲染器和宿主各自的位置。
sidebar:
  order: 3
---

lxapp 是一个边界严格的页面式应用。**视图（View）** 负责绘制，**逻辑（Logic）** 掌管状态和平台 API，**桥（bridge）** 一边送状态、一边送 action，界面工作因此不会与业务工作纠缠在一起。

## 三层

### 视图 —— 绘制页面

**GPU View（默认）。** 页面的 `index.tsx` 导出一个 `render`，用 LingXia 的 TSX 方言编写：在一组固定元素（`<page>`、`<view>`、`<text>`、`<input>`、`<scroll>`、`<List>`……）之上写 JSX，用 Tailwind 类名设置样式。构建时编译器会把每个类名转成原生样式，不支持的直接报出诊断。在设备上，由 LingXia 的 Rust 渲染器完成布局、文字排版并在 GPU 上绘制：iOS 和 macOS 用 Metal，Android 和 HarmonyOS 用 Vulkan，Windows 用 Direct3D 12。设备没有可用的 GPU，或驱动反复崩溃时，同一个页面改由 CPU 绘制。Android 应用还可以不带 GPU 渲染器：在 `lingxia.yaml` 中写 `android.gpu: false`，或列出仍要保留 GPU 的 ABI。库体积小得多，复杂动画会慢一些。其他平台计划在 0.42 支持。运行时没有 DOM，也没有 CSS。导航栏、标签栏、安全区、键盘、文字输入（输入法）和无障碍服务归宿主所有，页面在它们之内布局，页面的无障碍树交给平台的读屏软件。

**WebView。** 页面也可以用 React 或 HTML 跑在平台 WebView 中，通过 `@lingxia/webview` 实现。适用于已有的 Web 代码，或只有浏览器引擎才能做的事。一个 lxapp 的所有页面只能用同一种。

视图只渲染逻辑给它的 `data`，只保存短暂的界面状态（草稿、打开的菜单），并调用逻辑的 action。它从不调用 `lx.*`、`fetch` 或网络。

### 桥 —— 传递状态与 action

逻辑用 `page.update` 修改 `data`，桥每一轮把变化送到视图一次。视图调用 action，桥把它送到逻辑并带回结果。流式结果（`async *` action）和双向通道走同一条路径。

### 逻辑 —— 掌管状态与 API

JavaScript 逻辑（`index.ts`，`definePage`）运行在 LingXia 自研的 Rust JavaScript 运行时 [Rong](https://github.com/LingXia-Dev/Rong) 上：有系统自带引擎的平台用系统的（iOS 和 macOS 为 JavaScriptCore，HarmonyOS 为 JSVM），其他平台使用 QuickJS。逻辑掌管持久状态、网络、存储和可移植的 `lx.*` API，并提供 `fetch`、定时器、`URL` 等标准 Web API，但没有 DOM。原生宿主可以再加 **Rust**：以 `#[lingxia::native]` 路由暴露的宿主 API（逻辑通过生成的 `@lingxia/native` 客户端调用）、后台服务，或完全没有 JS 逻辑、由 Rust 控制的宿主。

| 视图 | 桥 | 逻辑 |
|---|---|---|
| GPU TSX，由原生 Rust 渲染器绘制；或 WebView 中的 React/HTML | ◄ `page.update(…)` 送来状态<br>`actions.x()` 送出 action ► | JS 运行时（`definePage`）：状态、`fetch`、`lx.*`；另有 Rust 路由与服务 |

三者都在宿主之内：导航栏与标签栏、键盘、输入法和读屏归宿主所有。

> 视图负责绘制 · 逻辑掌管状态 · 其余交给桥。

## 为什么要这样分

- **渲染保持简单。** 视图只是 `data` 加少量本地状态的函数，容易理解，也容易测试。
- **逻辑保持可移植。** 业务代码和平台调用集中在一处，在每个平台复用，还能在 Node 中测试。
- **边界有类型。** GPU View 从自己的逻辑导入 `data` 和 `actions` 的类型（`./$types`），调用不存在的 action 会让构建失败。
- **该原生的地方原生。** GPU 页面在五个平台共用一个渲染器，文字输入、无障碍和系统界面仍是各平台自己的。

## 下一步

- [构建形态](../what-you-build/) —— 独立 lxapp 还是原生宿主应用。
- [LxApp 页面](../lxapp-pages/) —— 编写视图和它的逻辑。
- [View 语言](../../../view/) —— 元素、布局、样式、状态等 GPU View 的全部能力（英文）。
- [Control app](../control-app/) —— 哪个会话可以调用产品级 API。
