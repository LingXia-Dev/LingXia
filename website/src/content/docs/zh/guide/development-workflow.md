---
title: 开发工作流
description: 启动 LingXia 开发会话，按改动的层重载，驱动运行中的应用并验证结果。
sidebar:
  order: 10
---

LingXia 把会话的生命周期和实时自动化分开：

- `lingxia dev` 负责构建、安装或启动，并持有开发会话。
- `lxdev` 连接到这个会话，用来检查、驱动、测试和读日志。它从不启动或结束会话。

## 启动会话

在交互式终端中：

```bash
lingxia dev                  # Ctrl-C 结束会话
lingxia dev -p android       # 在已连接的手机上运行宿主应用
```

脚本和 agent 用后台方式启动。命令在会话就绪后返回；如果构建失败或应用没有及时就绪，它会停掉自己启动的内容，以非零状态退出，并打印日志末尾：

```bash
lingxia dev --background
lxdev status --check         # 会话、宿主与应用是否就绪
lingxia dev stop
```

每个项目在每个平台上只有一个会话：再次运行 `lingxia dev` 会接管旧会话，不同平台可以并行。要在已安装开发宿主的手机上开发独立 lxapp，在 lxapp 目录中运行 `lingxia dev -p android`、`ios` 或 `harmony`；首次使用时会先配对手机。

## 按改动的层重载

| 你改了 | 会发生什么 |
|---|---|
| GPU View 代码（`index.tsx`、`components/`） | 保存——页面原地替换，页面与逻辑的状态保留 |
| 逻辑、`lxapp.json`、lxapp 中的其他文件 | 保存——lxapp 重新构建并重新打开 |
| `theme.json` | 保存——打开的页面直接换样式，无需重新构建 |
| `lingxia.yaml`、原生 Rust、平台工程 | 重新运行 `lingxia dev` |

编译失败的页面会继续运行旧版本，错误连同 `file:line:col` 打印在 `lingxia dev` 的终端里。`lingxia check` 不构建，直接列出所有类型错误和编写问题。

## 闭合验证循环

构建成功只是开始。亲眼看到改动生效才算完成：

1. 进入页面：`lxdev app nav go notes`。
2. 操作它：`lxdev page fill '[data-testid="note-title"]' Groceries`、`lxdev page click '[data-testid="note-add"]'`。
3. 断言效果：页面大纲（`lxdev page snapshot`、`lxdev page snapshot --role button --name Add`；用 `--ref eN` 操作某个节点）和逻辑状态（`lxdev app eval`）。
4. 用 `lxdev logs` 检查有没有新的警告和错误（`lxdev logs --level warn`）。

在 GPU 页面上，选择器匹配测试 id、角色、标签和 `data-*` 属性。GPU 页面没有 DOM：`lxdev page eval` 只用于 WebView 页面，逻辑状态始终用 `lxdev app eval`。只有改动是视觉上的，才去截图（`lxdev page screenshot`，整个窗口用 `lxdev host screenshot`）。

## 命令族

| 命令族 | 对象 |
|---|---|
| `status` | 正在运行的会话；`--check`：会话、宿主与应用是否就绪 |
| `logs` | 合并后的原生、视图、逻辑与自动化日志（`-f` 持续跟随） |
| `app` | lxapp 生命周期、按页面名导航、逻辑 `eval` |
| `page` | 当前页面，GPU View 或 WebView：`snapshot`、`query`、`click`、`fill`、`select-option`、`type`、`press`、`scroll`、`wait`、`screenshot`；GPU 帧节奏用 `frame` 和 `hud` |
| `test` | 在运行中的应用里执行 `@lingxia/test` 用例 |
| `mock` / `network` | 应用的请求由谁应答（mock、真实后端、某个场景）；逻辑请求了什么、由谁应答 |
| `host` | 宿主窗口、系统界面（标签栏、导航栏）、toast 与对话框、真实的系统手势、App Link |
| `browser` | 应用内浏览器的标签页 |
| `simulate` | Runner 模拟的设备、折叠姿态、方向、外观、语言和字号 |
| `desktop` | 应用之外的本机桌面系统；不需要会话 |

具体参数用 `lxdev <命令族> <命令> --help` 查看。

## 多个会话

在项目目录内，`lxdev` 使用该项目的会话；在其他位置，使用唯一正在运行的会话。有多个候选时它不会猜：

```bash
lxdev status
lxdev --session ios app current
```

`--session` 接受会话名（`lingxia dev --name`）、平台、`平台@<项目目录>` 或 `lxdev status` 中的序号，并且要写在命令族之前。

## Mock

在 `mocks/` 下放置处理函数，开发时由它们应答应用的网络请求。`lingxia dev --mock all` 从第一个请求起就全部由 mock 应答；`lxdev mock all|none|use <场景>|reset` 可以实时切换。

## 把可重复的行为留成测试

把验证过的行为写成 `@lingxia/test` 用例，用 `lxdev test` 运行；页面逻辑和 GPU View 组件可以在 Node 中做单元测试。见 [测试](../testing/)。
